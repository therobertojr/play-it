// Play It! — camada Tauri (comandos finos).
//
// REGRA DO GUIA (§3.2): esta camada NÃO tem lógica de rádio.
// Cada comando só valida a entrada, chama o radio-core e devolve o
// resultado à UI. O motor vive em `radio-core` (`PlayoutEngine`);
// a saída de áudio e a thread produtora vivem em `audio.rs`.
//
// API real do `radio_core` 0.1.0 (confirmada contra o core):
//   `PlayoutEngine::novo(EngineConfig, Box<dyn Decodificador>,
//     Box<dyn Clock>)`; `carregar_mapa(&mut self, &str,
//     &RegistroCodigos, &mut Resolver) -> Vec<ParseError>`;
//   `adicionar_manual(kind, titulo, caminho, origem)`;
//   `adicionar_urgente(...)` (a seguir ao item atual);
//   `tocar/pausar/retomar/parar/pular/limpar_fila`;
//   `precarregar_proximo()`; `renderizar(n_frames) -> Vec<f32>`;
//   `estado() -> EstadoMotor` (serializável, para a UI a ~1 Hz);
//   `log_csv() -> String` (CSV RFC 4180, fonte do Record It!).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait};
use radio_core::{
    EngineConfig, EstadoMotor, FicheiroRegistado, FsFileStore, Pastas, PlayoutEngine,
    QueueItemKind, QueueOrigin, RegistroCodigos, RegistroFicheiros, RelogioSistema, Resolver,
    NOME_FICHEIRO_REGISTO,
};
use tauri::{Manager, State};

pub mod audio;
pub mod registrar;

use audio::{entrada_manual, DecodificadorComFallback, RuntimeAudio};

/// Estado partilhado da app. O motor é `Arc<Mutex<…>>` porque a
/// thread produtora de áudio o usa ao mesmo tempo que os comandos
/// Tauri; a UI lê `estado()` a ~1 Hz.
pub struct EstadoApp {
    motor: Arc<Mutex<PlayoutEngine>>,
    pastas: Mutex<Option<Pastas>>,
    registro: Mutex<RegistroCodigos>,
    pasta_base: Mutex<Option<PathBuf>>,
    audio: Mutex<RuntimeAudio>,
    /// Cadastro de pastas do Gestor (`pastas.json` na pasta base),
    /// partilhado com o Make It! — ver `listar_pastas`.
    registro_pastas: Mutex<Option<Vec<PastaRegistada>>>,
    /// Cadastro de ficheiros (`registos.json` na pasta base): tipo,
    /// código único e validade — ver `listar_ficheiros_registados`.
    /// É carregado ao carregar o mapa e usado pelo resolvedor para
    /// não veicular ficheiros fora da validade.
    registro_ficheiros: Mutex<RegistroFicheiros>,
}

impl EstadoApp {
    fn novo() -> Self {
        let motor = PlayoutEngine::novo(
            EngineConfig::default(),
            Box::new(DecodificadorComFallback),
            Box::new(RelogioSistema::default()),
        );
        Self {
            motor: Arc::new(Mutex::new(motor)),
            pastas: Mutex::new(None),
            registro: Mutex::new(RegistroCodigos::padrao()),
            pasta_base: Mutex::new(None),
            audio: Mutex::new(RuntimeAudio::novo()),
            registro_pastas: Mutex::new(None),
            registro_ficheiros: Mutex::new(RegistroFicheiros::novo()),
        }
    }

    fn estado_motor(&self) -> Result<EstadoMotor, String> {
        self.motor
            .lock()
            .map(|m| m.estado())
            .map_err(|e| format!("Motor bloqueado: {e}"))
    }
}

/// Semente do sorteio, a partir do nome do mapa (`2026-12-08` →
/// 20261208). O sorteio é determinístico por dia (guia §4.2): o
/// mesmo mapa, no mesmo dia, dá a mesma ordem de vinhetas.
fn semente_do_mapa(caminho: &Path) -> u64 {
    let nome = caminho
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let digitos: String = nome.chars().filter(|c| c.is_ascii_digit()).collect();
    digitos.parse::<u64>().unwrap_or(0)
}

/// Converte o `tipo` vindo da UI ("musica" | "comercial" | ...) no
/// `QueueItemKind` do core.
fn tipo_para_kind(tipo: &str) -> Result<QueueItemKind, String> {
    match tipo.to_lowercase().as_str() {
        "musica" | "música" => Ok(QueueItemKind::Musica),
        "comercial" | "spot" => Ok(QueueItemKind::Comercial),
        "vinheta" => Ok(QueueItemKind::Vinheta),
        "vinheta_hora" | "vhc" => Ok(QueueItemKind::VinhetaHoraCerta),
        "hora_certa" | "hc" => Ok(QueueItemKind::HoraCerta),
        "texto" | "texto_ao_vivo" => Ok(QueueItemKind::TextoAoVivo),
        "trilha" => Ok(QueueItemKind::Trilha),
        "programa" => Ok(QueueItemKind::Programa),
        "externo" => Ok(QueueItemKind::Externo),
        outro => Err(format!("Tipo de item desconhecido: \"{outro}\"")),
    }
}

/// Converte a `origem` vinda da UI no `QueueOrigin` do core.
///
/// A botoneira é inserção manual: o core define `Manual` como
/// "inserido à mão pelo operador/locutor (ou pela botoneira)".
fn origem_para_origin(origem: &str) -> QueueOrigin {
    match origem.to_lowercase().as_str() {
        "manual" | "botoneira" => QueueOrigin::Manual,
        "sorteio" => QueueOrigin::Sorteio,
        "emergencia" | "emergência" => QueueOrigin::Emergencia,
        _ => QueueOrigin::Programado,
    }
}

/// Uma pasta de trabalho registada no Gestor (e no Make It!).
///
/// Formato de `pastas.json` na pasta base — o mesmo que o Make It! lê
/// e escreve. `icone` e `comando` são opcionais e ignorados pelo
/// Make It! (que ainda não os conhece): se o Make It! voltar a guardar
/// o ficheiro, esses dois campos perdem-se — ver `docs/EXECUCAO.md`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PastaRegistada {
    pub codigo: String,
    pub nome: String,
    pub caminho: String,
    pub tipo: String,
    #[serde(default)]
    pub icone: Option<String>,
    #[serde(default)]
    pub comando: Option<String>,
}

fn caminho_pastas_json(base: &Path) -> PathBuf {
    base.join("pastas.json")
}

/// As 6 pastas padrão da rádio, quando não há `pastas.json`.
fn pastas_padrao(pasta_base: &Path) -> Vec<PastaRegistada> {
    let base = pasta_base.to_string_lossy().to_string();
    vec![
        PastaRegistada {
            codigo: "MUS_FM".into(),
            nome: "Músicas FM".into(),
            caminho: format!("{base}/Musicas"),
            tipo: "musica".into(),
            icone: None,
            comando: None,
        },
        PastaRegistada {
            codigo: "VIN".into(),
            nome: "Vinhetas".into(),
            caminho: format!("{base}/Vinhetas"),
            tipo: "vinheta".into(),
            icone: None,
            comando: None,
        },
        PastaRegistada {
            codigo: "COM".into(),
            nome: "Comerciais".into(),
            caminho: format!("{base}/Comerciais"),
            tipo: "comercial".into(),
            icone: None,
            comando: None,
        },
        PastaRegistada {
            codigo: "TRI".into(),
            nome: "Trilhas".into(),
            caminho: format!("{base}/Trilhas"),
            tipo: "trilha".into(),
            icone: None,
            comando: None,
        },
        PastaRegistada {
            codigo: "HC".into(),
            nome: "Hora certa".into(),
            caminho: format!("{base}/HoraCerta"),
            tipo: "hora_certa".into(),
            icone: None,
            comando: None,
        },
        PastaRegistada {
            codigo: "TXT".into(),
            nome: "Textos ao vivo".into(),
            caminho: format!("{base}/Textos"),
            tipo: "texto".into(),
            icone: None,
            comando: None,
        },
    ]
}

fn ler_pastas_json(base: &Path) -> Result<Vec<PastaRegistada>, String> {
    let caminho = caminho_pastas_json(base);
    if caminho.exists() {
        let texto = std::fs::read_to_string(&caminho)
            .map_err(|e| format!("Não foi possível ler {}: {e}", caminho.display()))?;
        serde_json::from_str(&texto)
            .map_err(|e| format!("pastas.json inválido em {}: {e}", caminho.display()))
    } else {
        Ok(pastas_padrao(base))
    }
}

// ─── Comandos Tauri: motor ─────────────────────────────────────────────

/// Carrega o mapa do dia (`.txt`) na pasta base da rádio.
///
/// `pasta_base` é a pasta da rádio (ex.: `~/Radio/` ou, para os
/// testes, `play-it/fixtures/radio/`), com as subpastas
/// `Musicas/Vinhetas/Comerciais/…` e o `codigos.json` (quando
/// existe; sem ele, usam-se os códigos padrão VH/VHC/HC).
/// Devolve o estado do motor e os avisos do parser (não-fatais).
#[tauri::command]
fn motor_carregar_mapa(
    estado: State<EstadoApp>,
    caminho_mapa: String,
    pasta_base: String,
) -> Result<(EstadoMotor, Vec<String>), String> {
    let caminho = PathBuf::from(&caminho_mapa);
    let base = PathBuf::from(&pasta_base);
    let conteudo = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("Não foi possível ler o mapa \"{caminho_mapa}\": {e}"))?;

    // Registro de códigos: `codigos.json` na pasta base, quando existe.
    let registro = {
        let caminho_codigos = base.join("codigos.json");
        if caminho_codigos.exists() {
            RegistroCodigos::carregar_de_ficheiro(&caminho_codigos).map_err(|e| {
                format!(
                    "codigos.json inválido em {}: {e}",
                    caminho_codigos.display()
                )
            })?
        } else {
            RegistroCodigos::padrao()
        }
    };

    let pastas = Pastas::nova(base.clone());
    let ficheiros = FsFileStore;
    // Cadastro de ficheiros (`registos.json`): tipo, código único e
    // validade. Sem ele, o resolvedor comporta-se como antes.
    let registros = RegistroFicheiros::carregar_de_ficheiro(base.join(NOME_FICHEIRO_REGISTO))
        .unwrap_or_else(|_| RegistroFicheiros::novo());
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, semente_do_mapa(&caminho));
    resolver.com_registros(&registros, agora);
    let emergencia = resolver.ficheiros_emergencia();

    let avisos = {
        let mut motor = estado
            .motor
            .lock()
            .map_err(|e| format!("Motor bloqueado: {e}"))?;
        motor.definir_emergencia(emergencia);
        let erros = motor.carregar_mapa(&conteudo, &registro, &mut resolver);
        erros
            .iter()
            .map(|e| format!("Aviso (linha {}): {}", e.line, e.message))
            .collect::<Vec<String>>()
    };

    if let Ok(mut p) = estado.pastas.lock() {
        *p = Some(pastas);
    }
    if let Ok(mut r) = estado.registro.lock() {
        *r = registro;
    }
    if let Ok(mut b) = estado.pasta_base.lock() {
        *b = Some(base.clone());
    }
    if let Ok(mut rp) = estado.registro_pastas.lock() {
        *rp = ler_pastas_json(&base).ok();
    }
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registros;
    }
    Ok((estado.estado_motor()?, avisos))
}

/// Estado atual do motor (No Ar, próximo, fila, silêncio, log).
#[tauri::command]
fn motor_estado(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    estado.estado_motor()
}

/// Log de execução em CSV (fonte da verdade do Record It!).
#[tauri::command]
fn motor_log_csv(estado: State<EstadoApp>) -> Result<String, String> {
    estado
        .motor
        .lock()
        .map(|m| m.log_csv())
        .map_err(|e| format!("Motor bloqueado: {e}"))
}

#[tauri::command]
fn motor_tocar(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.tocar();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_pausar(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.pausar();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_retomar(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.retomar();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_parar(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.parar();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_pular(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.pular();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_limpar_fila(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.limpar_fila();
    Ok(motor.estado())
}

/// Adiciona um item manual ao fim da fila (ou a seguir ao item
/// atual, com `urgente = true`).
#[tauri::command]
fn motor_adicionar_manual(
    estado: State<EstadoApp>,
    rotulo: String,
    tipo: String,
    origem: String,
    caminho: Option<String>,
    urgente: bool,
) -> Result<EstadoMotor, String> {
    let kind = tipo_para_kind(&tipo)?;
    let origin = origem_para_origin(&origem);
    let caminho = caminho.map(PathBuf::from);
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    if urgente {
        motor.adicionar_urgente(kind, rotulo, caminho, origin);
    } else {
        motor.adicionar_manual(kind, rotulo, caminho, origin);
    }
    Ok(motor.estado())
}

/// Dispara um código da botoneira (ex.: `VH`, `55`, `VHTVP1`):
/// resolve o código para ficheiro com as pastas e o registro
/// carregados, e insere o item a seguir ao item atual, sem parar
/// o ar. Um único caminho canónico por ação (guia §3.2).
#[tauri::command]
fn motor_botoneria(
    estado: State<EstadoApp>,
    codigo: String,
    volume: Option<f64>,
    repetir: Option<bool>,
) -> Result<EstadoMotor, String> {
    let (pastas, registro, registros) = {
        let p = estado
            .pastas
            .lock()
            .map_err(|e| format!("Pastas bloqueadas: {e}"))?;
        let r = estado
            .registro
            .lock()
            .map_err(|e| format!("Registro bloqueado: {e}"))?;
        let rf = estado
            .registro_ficheiros
            .lock()
            .map_err(|e| format!("Registro de ficheiros bloqueado: {e}"))?;
        match (&*p, &*r) {
            (Some(pastas), registro) => (pastas.clone(), registro.clone(), rf.clone()),
            _ => {
                return Err("carregue primeiro o mapa do dia (motor_carregar_mapa), \
                     para o Play It! saber as pastas e os códigos"
                    .to_string());
            }
        }
    };
    let ficheiros = FsFileStore;
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, 0);
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    resolver.com_registros(&registros, agora);
    // Um código sozinho, passado pelo parser real (uma linha de mapa
    // fictícia), para reutilizar a gramática em vez de a reimplementar.
    let (mapa_um_item, erros) =
        radio_core::parse_map_com_registro(&format!("00:00 {codigo}"), &registro);
    if !erros.is_empty() {
        return Err(format!(
            "Código inválido \"{codigo}\": {}",
            erros[0].message
        ));
    }
    let item = mapa_um_item
        .entries
        .first()
        .and_then(|e| e.items.first())
        .map(|i| i.kind.clone())
        .ok_or_else(|| format!("Código desconhecido ou inválido: \"{codigo}\""))?;
    let caminho = match resolver.resolver_item(&item, 0, 0) {
        Some(radio_core::Resolucao::Audio(c)) => Some(c),
        Some(radio_core::Resolucao::Texto(_)) => {
            return Err(format!(
                "O código \"{codigo}\" é um texto ao vivo, sem áudio"
            ));
        }
        None => {
            let motivo = resolver
                .motivo_ultimo_salto()
                .unwrap_or("Sem ficheiro para o código nas pastas registadas");
            return Err(format!("Código \"{codigo}\": {motivo}"));
        }
    };
    let kind = match item {
        radio_core::MapItemKind::Comercial(_) => QueueItemKind::Comercial,
        radio_core::MapItemKind::Vinheta => QueueItemKind::Vinheta,
        radio_core::MapItemKind::VinhetaHoraCerta => QueueItemKind::VinhetaHoraCerta,
        radio_core::MapItemKind::HoraCerta => QueueItemKind::HoraCerta,
        radio_core::MapItemKind::Musica(_) => QueueItemKind::Musica,
        radio_core::MapItemKind::Texto(_) => QueueItemKind::TextoAoVivo,
        radio_core::MapItemKind::Trilha(_) => QueueItemKind::Trilha,
        radio_core::MapItemKind::Personalizado { .. } => QueueItemKind::Vinheta,
    };
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    let ganho = volume.map(|v| (v / 100.0) as f32).unwrap_or(1.0);
    motor.adicionar_urgente_com_opcoes(
        kind,
        codigo,
        caminho,
        QueueOrigin::Manual,
        ganho,
        repetir.unwrap_or(false),
    );
    Ok(motor.estado())
}

/// Reordena a fila do motor (`de` → `para`, 0 = próximo a ir ao ar).
/// O item no ar não se move. Devolve o estado atualizado.
#[tauri::command]
fn motor_mover_fila(
    estado: State<EstadoApp>,
    de: usize,
    para: usize,
) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    if !motor.mover_na_fila(de, para) {
        return Err(format!("Não foi possível mover o item {de} para {para}"));
    }
    Ok(motor.estado())
}

/// Volume (0–100) do item no ar, aplicado já — sem esperar pelo fim.
#[tauri::command]
fn motor_definir_volume_atual(
    estado: State<EstadoApp>,
    volume: f64,
) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.definir_ganho_atual((volume / 100.0) as f32);
    Ok(motor.estado())
}

/// Volume (0–100) de um item da fila, por índice (0 = próximo).
#[tauri::command]
fn motor_definir_volume_fila(
    estado: State<EstadoApp>,
    indice: usize,
    volume: f64,
) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.definir_ganho_na_fila(indice, (volume / 100.0) as f32);
    Ok(motor.estado())
}

/// Liga/desliga o loop do item no ar.
#[tauri::command]
fn motor_definir_repetir_atual(
    estado: State<EstadoApp>,
    repetir: bool,
) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.definir_repetir_atual(repetir);
    Ok(motor.estado())
}

/// Liga/desliga o loop de um item da fila, por índice (0 = próximo).
#[tauri::command]
fn motor_definir_repetir_fila(
    estado: State<EstadoApp>,
    indice: usize,
    repetir: bool,
) -> Result<EstadoMotor, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.definir_repetir_na_fila(indice, repetir);
    Ok(motor.estado())
}

/// Dispara uma pasta registada no Gestor (atalho do Spaces criado a
/// partir de uma pasta): sorteia um ficheiro da pasta e insere-o a
/// seguir ao item atual, sem parar o ar. `tipo` decide o que fazer:
/// vinheta/música/comercial sorteiam; trilha sorteia e entra em loop
/// quando `repetir` é verdadeiro; hora certa procura o ficheiro da
/// hora atual (`HHMM.mp3`); texto, pausa e comando não têm áudio —
/// devolvem erro explicativo. Não precisa de reiniciar nada.
#[tauri::command]
fn motor_disparar_pasta(
    estado: State<EstadoApp>,
    codigo: String,
    volume: f64,
    repetir: bool,
) -> Result<EstadoMotor, String> {
    let pasta = {
        let rp = estado
            .registro_pastas
            .lock()
            .map_err(|e| format!("Pastas bloqueadas: {e}"))?;
        rp.as_ref()
            .and_then(|lista| lista.iter().find(|p| p.codigo == codigo).cloned())
            .ok_or_else(|| {
                format!(
                    "Pasta \"{codigo}\" sem registo no Gestor — carregue primeiro o mapa do dia"
                )
            })?
    };
    match pasta.tipo.as_str() {
        "texto" => {
            return Err(format!(
                "A pasta \"{}\" é de textos ao vivo, sem áudio para disparar",
                pasta.nome
            ));
        }
        "pausa" => {
            return Err("A pasta é do tipo pausa — não tem áudio para disparar".to_string());
        }
        "comando" => {
            return Err(format!(
                "A pasta \"{}\" é do tipo comando ({}); comandos ainda não são executados pelo Play It! — ver docs/EXECUCAO.md",
                pasta.nome,
                pasta.comando.as_deref().unwrap_or("")
            ));
        }
        "temperatura" => {
            return Err(format!(
                "A pasta \"{}\" é de temperatura — categoria descontinuada em 08/12/2026 e sem leitura de sensor; mude a categoria no Gestor ou remova o cadastro",
                pasta.nome
            ));
        }
        _ => {}
    }
    let dir = PathBuf::from(&pasta.caminho);
    let entradas = std::fs::read_dir(&dir)
        .map_err(|e| format!("Não foi possível ler a pasta \"{}\": {e}", pasta.caminho))?;
    let mut ficheiros: Vec<PathBuf> = entradas
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|c| {
            c.extension()
                .map(|e| {
                    matches!(
                        e.to_string_lossy().to_lowercase().as_str(),
                        "mp3" | "wav" | "ogg" | "opus" | "m4a" | "flac"
                    )
                })
                .unwrap_or(false)
        })
        .collect();
    ficheiros.sort();
    if ficheiros.is_empty() {
        return Err(format!(
            "A pasta \"{}\" está vazia (sem áudios)",
            pasta.nome
        ));
    }
    // Ficheiros registados fora da validade não entram no sorteio
    // do Spaces (ver `registos.json`).
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ficheiros_validos: Vec<PathBuf> = {
        let rf = estado
            .registro_ficheiros
            .lock()
            .map_err(|e| format!("Registro de ficheiros bloqueado: {e}"))?;
        ficheiros
            .into_iter()
            .filter(|c| {
                rf.procurar_por_caminho(c)
                    .map(|f| f.esta_valido(agora))
                    .unwrap_or(true)
            })
            .collect()
    };
    if ficheiros_validos.is_empty() {
        return Err(format!(
            "A pasta \"{}\" só tem ficheiros fora da validade (ver o cadastro no Gestor)",
            pasta.nome
        ));
    }
    let mut ficheiros = ficheiros_validos;
    let escolhido = if pasta.tipo == "hora_certa" {
        // Hora atual (HHMM); se não houver, o ficheiro mais próximo.
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let minutos = (agora / 60).saturating_sub(180 * 60); // UTC-3
        let hhmm = format!("{:02}{:02}", (minutos / 60) % 24, minutos % 60);
        ficheiros
            .iter()
            .find(|c| {
                c.file_stem()
                    .map(|s| s.to_string_lossy().starts_with(&hhmm))
                    .unwrap_or(false)
            })
            .cloned()
            .unwrap_or_else(|| ficheiros[0].clone())
    } else {
        let semente = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize)
            .unwrap_or(0);
        ficheiros.remove(semente % ficheiros.len())
    };
    let kind = tipo_para_kind(match pasta.tipo.as_str() {
        "locucao" => "musica", // Locução ainda não tem tipo próprio no motor — ver docs.
        outro => outro,
    })?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.adicionar_urgente_com_opcoes(
        kind,
        format!(
            "{} — {}",
            pasta.nome,
            escolhido
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ),
        Some(escolhido),
        QueueOrigin::Manual,
        (volume / 100.0) as f32,
        repetir || pasta.tipo == "trilha",
    );
    Ok(motor.estado())
}

// ─── Comandos Tauri: Gestor (pastas.json + ícones + layout) ───────────

/// Lista as pastas registadas (`pastas.json` na pasta base; sem
/// ficheiro, devolve as 6 pastas padrão). Também alimenta o registo
/// em memória usado por `motor_disparar_pasta`.
#[tauri::command]
fn listar_pastas(
    estado: State<EstadoApp>,
    pasta_base: String,
) -> Result<Vec<PastaRegistada>, String> {
    let base = PathBuf::from(&pasta_base);
    let pastas = ler_pastas_json(&base)?;
    if let Ok(mut rp) = estado.registro_pastas.lock() {
        *rp = Some(pastas.clone());
    }
    Ok(pastas)
}

/// Guarda as pastas registadas em `pastas.json` na pasta base — o
/// mesmo ficheiro que o Make It! lê. Remover aqui só remove o
/// cadastro; os ficheiros no disco ficam intactos.
#[tauri::command]
fn guardar_pastas(
    estado: State<EstadoApp>,
    pasta_base: String,
    pastas: Vec<PastaRegistada>,
) -> Result<(), String> {
    let base = PathBuf::from(&pasta_base);
    let caminho = caminho_pastas_json(&base);
    let json = serde_json::to_string_pretty(&pastas)
        .map_err(|e| format!("Não foi possível serializar as pastas: {e}"))?;
    std::fs::write(&caminho, json)
        .map_err(|e| format!("Não foi possível escrever {}: {e}", caminho.display()))?;
    if let Ok(mut rp) = estado.registro_pastas.lock() {
        *rp = Some(pastas);
    }
    Ok(())
}

// ─── Cadastro de ficheiros (tipo, código único, validade) ──────────────
// O registro central é `registos.json` na pasta base da rádio, lido
// pelo resolvedor ao carregar o mapa: ficheiros fora da validade
// não vão ao ar. O Gestor edita este cadastro; o Registrar
// (menu de contexto) escreve-o ao registar um ficheiro.

/// Todos os ficheiros registados (`registos.json` na pasta base).
/// Sem o ficheiro, devolve lista vazia.
#[tauri::command]
fn listar_ficheiros_registados(
    estado: State<EstadoApp>,
    pasta_base: String,
) -> Result<Vec<FicheiroRegistado>, String> {
    let base = PathBuf::from(&pasta_base);
    let registro = RegistroFicheiros::carregar_de_ficheiro(base.join(NOME_FICHEIRO_REGISTO))?;
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro.clone();
    }
    Ok(registro.ficheiros)
}

/// Guarda (cria ou actualiza) o registo de um ficheiro e devolve a
/// lista completa. O código é único por ficheiro (só os comerciais
/// partilham código, para o rodízio); um código já usado por outro
/// ficheiro é recusado com erro. Também reescreve o sidecar
/// `<ficheiro>.registro.json` ao lado do ficheiro, quando ele existe.
#[tauri::command]
fn guardar_registo_ficheiro(
    estado: State<EstadoApp>,
    pasta_base: String,
    registo: FicheiroRegistado,
) -> Result<Vec<FicheiroRegistado>, String> {
    let base = PathBuf::from(&pasta_base);
    let caminho_registo = base.join(NOME_FICHEIRO_REGISTO);
    let mut registro = RegistroFicheiros::carregar_de_ficheiro(&caminho_registo)?;
    // Validar o código e a validade antes de guardar (a UI envia o
    // registo já desserializado, que contorna `FicheiroRegistado::novo`).
    if let Some(codigo) = &registo.codigo {
        radio_core::validar_codigo_arquivo(codigo)?;
    }
    if let (Some(de), Some(ate)) = (registo.valido_de, registo.valido_ate) {
        if ate <= de {
            return Err(
                "A validade termina antes de começar: o fim tem de ser depois do início."
                    .to_string(),
            );
        }
    }
    registro.adicionar(registo.clone())?;
    registro.guardar_em_ficheiro(&caminho_registo)?;
    if Path::new(&registo.ficheiro).is_file() {
        escrever_sidecar(&registo)?;
    }
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro.clone();
    }
    Ok(registro.ficheiros)
}

/// Remove o registo de um ficheiro (pelo caminho do ficheiro) e
/// devolve a lista completa. Só remove o cadastro — o ficheiro no
/// disco (e o seu sidecar) ficam intactos. Remover por ficheiro, e
/// não por código, é de propósito: vários comerciais em rodízio
/// partilham o mesmo código, e remover por código apagaria o cadastro
/// de todos os spots do cliente.
#[tauri::command]
fn remover_registo_ficheiro(
    estado: State<EstadoApp>,
    pasta_base: String,
    ficheiro: String,
) -> Result<Vec<FicheiroRegistado>, String> {
    let base = PathBuf::from(&pasta_base);
    let caminho_registo = base.join(NOME_FICHEIRO_REGISTO);
    let mut registro = RegistroFicheiros::carregar_de_ficheiro(&caminho_registo)?;
    if !registro.remover_por_ficheiro(&ficheiro) {
        return Err(format!(
            "Não há nenhum ficheiro registado com o caminho \"{ficheiro}\"."
        ));
    }
    registro.guardar_em_ficheiro(&caminho_registo)?;
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro.clone();
    }
    Ok(registro.ficheiros)
}

/// Importa os sidecars `<ficheiro>.registro.json` das pastas da
/// rádio para o registro central (migração do formato antigo, que
/// só tinha sidecars). Devolve quantos ficheiros foram importados
/// ou actualizados.
#[tauri::command]
fn importar_sidecars(estado: State<EstadoApp>, pasta_base: String) -> Result<usize, String> {
    let base = PathBuf::from(&pasta_base);
    let caminho_registo = base.join(NOME_FICHEIRO_REGISTO);
    let mut registro = RegistroFicheiros::carregar_de_ficheiro(&caminho_registo)?;
    let mut importados = 0usize;
    let pastas = [
        "Musicas",
        "Vinhetas",
        "Comerciais",
        "Trilhas",
        "Textos",
        "Locucoes",
        "HoraCerta",
        "Entrada",
    ];
    for pasta in pastas {
        let dir = base.join(pasta);
        let Ok(entradas) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entrada in entradas.filter_map(|e| e.ok()) {
            let caminho = entrada.path();
            let nome = caminho
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let Some(ficheiro_nome) = nome.strip_suffix(".registro.json") else {
                continue;
            };
            let Ok(texto) = std::fs::read_to_string(&caminho) else {
                continue;
            };
            let ficheiro = dir.join(ficheiro_nome).to_string_lossy().into_owned();
            match FicheiroRegistado::a_partir_de_sidecar(&texto, &ficheiro) {
                Ok(registo) => {
                    if registro.adicionar(registo).is_ok() {
                        importados += 1;
                    }
                }
                Err(_) => continue,
            }
        }
    }
    registro.guardar_em_ficheiro(&caminho_registo)?;
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro;
    }
    Ok(importados)
}

/// Escreve (ou reescreve) o sidecar `<ficheiro>.registro.json` ao
/// lado do ficheiro, com tipo, código e validade.
fn escrever_sidecar(registo: &FicheiroRegistado) -> Result<(), String> {
    let caminho = Path::new(&registo.ficheiro);
    let sidecar = caminho.with_extension(format!(
        "{}.registro.json",
        caminho
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let iso = |epoch: Option<u64>| match epoch {
        Some(e) => format!(
            "\"{}\"",
            radio_core::iso8601_de_epoch(e, radio_core::FUSO_EMISSORA_MIN)
        ),
        None => "null".to_string(),
    };
    let json = format!(
        "{{\n  \"ficheiro\": \"{}\",\n  \"sha256\": {},\n  \"md5\": {},\n  \"duracao_ms\": {},\n  \"registado_em\": \"{}\",\n  \"codigo\": {},\n  \"tipo\": \"{}\",\n  \"valido_de\": {},\n  \"valido_ate\": {}\n}}",
        registo.nome,
        registo
            .sha256
            .as_deref()
            .map(|s| format!("\"{s}\""))
            .unwrap_or_else(|| "null".to_string()),
        registo
            .md5
            .as_deref()
            .map(|s| format!("\"{s}\""))
            .unwrap_or_else(|| "null".to_string()),
        registo
            .duracao_ms
            .map(|ms| ms.to_string())
            .unwrap_or_else(|| "null".to_string()),
        radio_core::iso8601_de_epoch(registo.registado_em, radio_core::FUSO_EMISSORA_MIN),
        registo
            .codigo
            .as_deref()
            .map(|c| format!("\"{c}\""))
            .unwrap_or_else(|| "null".to_string()),
        registo.tipo.id(),
        iso(registo.valido_de),
        iso(registo.valido_ate),
    );
    std::fs::write(&sidecar, json)
        .map_err(|e| format!("Não foi possível escrever {}: {e}", sidecar.display()))
}

/// Nomes dos ícones disponíveis na pasta `Icones` da pasta base
/// (`<pasta base>/Icones/*.png|*.ico|*.svg|*.jpg`). Sem a pasta,
/// devolve lista vazia — o Gestor explica como a criar.
#[tauri::command]
fn listar_icones(pasta_base: String) -> Result<Vec<String>, String> {
    let dir = PathBuf::from(&pasta_base).join("Icones");
    let Ok(entradas) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut icones: Vec<String> = entradas
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().to_string();
            let ext = nome.rsplit('.').next().unwrap_or("").to_lowercase();
            matches!(
                ext.as_str(),
                "png" | "ico" | "icns" | "svg" | "jpg" | "jpeg"
            )
            .then_some(nome)
        })
        .collect();
    icones.sort();
    Ok(icones)
}

/// Lê o layout/preferências guardado (`playit-layout.json` na pasta
/// de configuração da app). Sem ficheiro, devolve `null` e a UI usa
/// o `localStorage` / os valores por omissão.
#[tauri::command]
fn ler_config_layout(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Sem pasta de configuração: {e}"))?;
    let caminho = dir.join("playit-layout.json");
    match std::fs::read_to_string(&caminho) {
        Ok(conteudo) => Ok(Some(conteudo)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Não foi possível ler {}: {e}", caminho.display())),
    }
}

/// Guarda o layout/preferências (`playit-layout.json` na pasta de
/// configuração da app). A UI guarda sempre também em `localStorage`.
#[tauri::command]
fn guardar_config_layout(app: tauri::AppHandle, conteudo: String) -> Result<(), String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Sem pasta de configuração: {e}"))?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Não foi possível criar {}: {e}", dir.display()))?;
    let caminho = dir.join("playit-layout.json");
    std::fs::write(&caminho, conteudo)
        .map_err(|e| format!("Não foi possível escrever {}: {e}", caminho.display()))
}

// ─── Comandos Tauri: áudio ──────────────────────────────────────────────

/// Arranca a saída de áudio (cpal) e a thread produtora.
#[tauri::command]
fn motor_iniciar_audio(estado: State<EstadoApp>) -> Result<String, String> {
    let mut audio = estado
        .audio
        .lock()
        .map_err(|e| format!("Áudio bloqueado: {e}"))?;
    audio.iniciar(Arc::clone(&estado.motor))
}

/// Para a saída de áudio (o motor, a fila e o log ficam intactos).
#[tauri::command]
fn motor_parar_audio(estado: State<EstadoApp>) -> Result<String, String> {
    let mut audio = estado
        .audio
        .lock()
        .map_err(|e| format!("Áudio bloqueado: {e}"))?;
    audio.parar();
    Ok("áudio parado".to_string())
}

/// Dispositivos de saída disponíveis (nomes do cpal).
#[tauri::command]
fn motor_dispositivos() -> Vec<String> {
    let host = cpal::default_host();
    match host.output_devices() {
        Ok(dispositivos) => dispositivos
            .filter_map(|d| d.name().ok())
            .collect::<Vec<String>>(),
        Err(_) => Vec::new(),
    }
}

/// Liga/desliga a gravação do mix bus (PCM que sai do motor).
/// `corte_ms`: intervalo de corte em ms (ex.: 900000 = 15 min).
#[tauri::command]
fn motor_gravar_mix(
    estado: State<EstadoApp>,
    ligar: bool,
    pasta: String,
    corte_ms: u64,
) -> Result<String, String> {
    let mut audio = estado
        .audio
        .lock()
        .map_err(|e| format!("Áudio bloqueado: {e}"))?;
    audio.gravar_mix(ligar, PathBuf::from(pasta), corte_ms)
}

/// Renderiza o motor, sem hardware, para um ficheiro WAV (teste do
/// motor e do mapa do dia sem placa de som). Devolve
/// `"caminho|sha256|duracao_ms"`.
#[tauri::command]
fn motor_renderizar_offline(
    estado: State<EstadoApp>,
    segundos: u64,
    pasta_saida: String,
) -> Result<String, String> {
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    let (caminho, sha256, duracao_ms) =
        audio::renderizar_offline(&mut motor, segundos, Path::new(&pasta_saida))?;
    Ok(format!("{}|{sha256}|{duracao_ms}", caminho.display()))
}

// ─── Comandos Tauri: compatibilidade / utilidade ────────────────────────

/// Lê um mapa `.txt` e devolve-o como texto legível (sem carregar
/// no motor) — útil para pré-visualizar na UI antes de ir ao ar.
#[tauri::command]
fn carregar_mapa(caminho: String) -> Result<Vec<String>, String> {
    let conteudo = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("Não foi possível ler o mapa \"{caminho}\": {e}"))?;
    let (mapa, erros) = radio_core::parse_map(&conteudo);
    let mut resultado = vec![format!(
        "Mapa \"{caminho}\" carregado: {} entradas, {} avisos.",
        mapa.entries.len(),
        erros.len()
    )];
    for entrada in &mapa.entries {
        let itens: Vec<&str> = entrada.items.iter().map(|i| i.raw.as_str()).collect();
        resultado.push(format!(
            "{:02}:{:02} — {}",
            entrada.hour,
            entrada.minute,
            itens.join(", ")
        ));
    }
    for erro in &erros {
        resultado.push(format!("Aviso (linha {}): {}", erro.line, erro.message));
    }
    Ok(resultado)
}

/// Regista uma execução manual no log (o motor é a fonte da verdade
/// do log; este comando só regista o que o operador marcou à mão).
#[tauri::command]
fn registrar_execucao(
    estado: State<EstadoApp>,
    descricao: String,
    origem: String,
    operador: String,
) -> Result<String, String> {
    let agora = radio_core::iso8601_de_epoch(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        -180,
    );
    let entrada = entrada_manual(&descricao, &agora, origem_para_origin(&origem), &operador);
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.registar_entrada(entrada);
    Ok(format!("Execução registada: {descricao}"))
}

/// Versão/origem do radio-core ligado a este build.
#[tauri::command]
fn versao_core() -> String {
    format!(
        "radio-core (path local ../../radio-core) · Play It! {} · motor: PlayoutEngine + Symphonia, fallback ffmpeg para Opus/WMA",
        env!("CARGO_PKG_VERSION")
    )
}

/// Arranque da aplicação Tauri.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(EstadoApp::novo())
        .invoke_handler(tauri::generate_handler![
            motor_carregar_mapa,
            motor_estado,
            motor_log_csv,
            motor_tocar,
            motor_pausar,
            motor_retomar,
            motor_parar,
            motor_pular,
            motor_limpar_fila,
            motor_adicionar_manual,
            motor_botoneria,
            motor_mover_fila,
            motor_definir_volume_atual,
            motor_definir_volume_fila,
            motor_definir_repetir_atual,
            motor_definir_repetir_fila,
            motor_disparar_pasta,
            listar_pastas,
            guardar_pastas,
            listar_ficheiros_registados,
            guardar_registo_ficheiro,
            remover_registo_ficheiro,
            importar_sidecars,
            listar_icones,
            ler_config_layout,
            guardar_config_layout,
            motor_iniciar_audio,
            motor_parar_audio,
            motor_dispositivos,
            motor_gravar_mix,
            motor_renderizar_offline,
            carregar_mapa,
            registrar_execucao,
            versao_core
        ])
        .run(tauri::generate_context!())
        .expect("erro ao correr a aplicação Play It!");
}
