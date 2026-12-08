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
    EngineConfig, EstadoMotor, FsFileStore, Pastas, PlayoutEngine, QueueItemKind, QueueOrigin,
    RegistroCodigos, RelogioSistema, Resolver,
};
use tauri::State;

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
        "temperatura" | "temp" => Ok(QueueItemKind::Temperatura),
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

// ─── Comandos Tauri: motor ─────────────────────────────────────────────

/// Carrega o mapa do dia (`.txt`) na pasta base da rádio.
///
/// `pasta_base` é a pasta da rádio (ex.: `~/Radio/` ou, para os
/// testes, `play-it/fixtures/radio/`), com as subpastas
/// `Musicas/Vinhetas/Comerciais/…` e o `codigos.json` (quando
/// existe; sem ele, usam-se os códigos padrão VH/VHC/HC/TEMP).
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
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, semente_do_mapa(&caminho));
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
        *b = Some(base);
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
fn motor_botoneria(estado: State<EstadoApp>, codigo: String) -> Result<EstadoMotor, String> {
    let (pastas, registro) = {
        let p = estado
            .pastas
            .lock()
            .map_err(|e| format!("Pastas bloqueadas: {e}"))?;
        let r = estado
            .registro
            .lock()
            .map_err(|e| format!("Registro bloqueado: {e}"))?;
        match (&*p, &*r) {
            (Some(pastas), registro) => (pastas.clone(), registro.clone()),
            _ => {
                return Err("carregue primeiro o mapa do dia (motor_carregar_mapa), \
                     para o Play It! saber as pastas e os códigos"
                    .to_string());
            }
        }
    };
    let ficheiros = FsFileStore;
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, 0);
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
            return Err(format!(
                "Sem ficheiro para o código \"{codigo}\" nas pastas registadas"
            ));
        }
    };
    let kind = match item {
        radio_core::MapItemKind::Comercial(_) => QueueItemKind::Comercial,
        radio_core::MapItemKind::Vinheta => QueueItemKind::Vinheta,
        radio_core::MapItemKind::VinhetaHoraCerta => QueueItemKind::VinhetaHoraCerta,
        radio_core::MapItemKind::HoraCerta => QueueItemKind::HoraCerta,
        radio_core::MapItemKind::Temperatura => QueueItemKind::Temperatura,
        radio_core::MapItemKind::Musica(_) => QueueItemKind::Musica,
        radio_core::MapItemKind::Texto(_) => QueueItemKind::TextoAoVivo,
        radio_core::MapItemKind::Trilha(_) => QueueItemKind::Trilha,
        radio_core::MapItemKind::Personalizado { .. } => QueueItemKind::Vinheta,
    };
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.adicionar_urgente(kind, codigo, caminho, QueueOrigin::Manual);
    Ok(motor.estado())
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
