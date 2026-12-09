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
use radio_core::operadores::{pode, BancoOperadores, NivelOperador, Permissao, Sessao};
use radio_core::{
    EngineConfig, EstadoMotor, FicheiroRegistado, FsFileStore, GradeBlock, MapEntry, Pastas,
    PlayoutEngine, QueueItemKind, QueueOrigin, RegistroCodigos, RegistroFicheiros, RelogioSistema,
    Resolver, NOME_FICHEIRO_REGISTO,
};
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;

pub mod agendador;
pub mod audio;
pub mod mapa_dia;
pub mod registrar;
pub mod rodizio;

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
    /// Última verificação da pasta Entrada (AU-A11): (mtime de
    /// `registos.json`, mtime da pasta `Entrada`). Quando nada mudou
    /// desde a última verificação, `verificar_entrada` não faz nada.
    entrada_ultima: Mutex<Option<(Option<std::time::SystemTime>, Option<std::time::SystemTime>)>>,
    /// Semente do sorteio da grade (o dia do mapa carregado, em
    /// `AAAAMMDD`) — a reposição da grade usa-a como base para o
    /// sorteio não repetir o mesmo ficheiro em cada reposição.
    semente_mapa: Mutex<u64>,
    /// Deslocamento da semente da grade: avança com cada reposição
    /// (o resolvedor da grade nasce com o contador a zero em cada
    /// chamada — sem isto, o sorteio caía sempre no primeiro
    /// ficheiro; ver `resolver_para_grade`).
    grade_extra: Mutex<u64>,
    /// Última tentativa de repor a grade (a reposição é no máximo
    /// 1×/30 s — ver `agendador::repor_grade_devido`).
    ultima_reposicao: Mutex<Option<std::time::Instant>>,
    /// Sessão do operador autenticado (`None` = sem sessão: o log
    /// regista "sem operador" e o Gestor é só de consulta — ver
    /// `exigir_permissao`). A sessão expira ao fechar o programa;
    /// não há "lembrar admin" entre operadores no mesmo PC.
    sessao: Mutex<Option<Sessao>>,
    /// Entradas do log de execução já gravadas no CSV diário (A3)
    /// — ver `descarregar_log_diario`. O log só cresce (append); este
    /// contador diz onde o disco ficou, para o flush seguinte só
    /// escrever as entradas novas — e para o log sobreviver a um
    /// reinício sem duplicar.
    log_diario: Mutex<EstadoLogDiario>,
}

/// Estado do log diário em disco (A3).
struct EstadoLogDiario {
    /// Índice até onde o log em memória já está no disco.
    gravadas: usize,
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
            entrada_ultima: Mutex::new(None),
            semente_mapa: Mutex::new(0),
            grade_extra: Mutex::new(0),
            ultima_reposicao: Mutex::new(None),
            sessao: Mutex::new(None),
            log_diario: Mutex::new(EstadoLogDiario { gravadas: 0 }),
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

/// Preferências persistentes do Play It! (`playit-preferencias.json`
/// na pasta de configuração da app): o último mapa carregado e a
/// pasta base da rádio. É o que permite sugerir o mapa do dia ao
/// arranque sem fixar nenhum mapa de exemplo (AU-C1).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferencias {
    #[serde(default)]
    pub ultimo_mapa: Option<String>,
    #[serde(default)]
    pub pasta_base: Option<String>,
}

/// Resultado de `preparar_base`: as pastas registadas e o estado da
/// fila de emergência (M38: aviso quando está vazia).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparacaoBase {
    pub pastas: Vec<PastaRegistada>,
    pub emergencia_vazia: bool,
    pub emergencia_total: usize,
    pub pasta_base: String,
}

fn dir_config(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map_err(|e| format!("Sem pasta de configuração: {e}"))
}

fn caminho_preferencias(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(dir_config(app)?.join("playit-preferencias.json"))
}

fn caminho_rodizio(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(dir_config(app)?.join(rodizio::NOME_FICHEIRO_RODIZIO))
}

/// Lê as preferências; sem ficheiro (ou corrompido), devolve as
/// omissões — nunca falha o arranque por causa disto.
fn ler_preferencias_arquivo(app: &tauri::AppHandle) -> Preferencias {
    let Ok(caminho) = caminho_preferencias(app) else {
        return Preferencias::default();
    };
    let Ok(texto) = std::fs::read_to_string(&caminho) else {
        return Preferencias::default();
    };
    serde_json::from_str(&texto).unwrap_or_default()
}

fn guardar_preferencias_arquivo(
    app: &tauri::AppHandle,
    preferencias: &Preferencias,
) -> Result<(), String> {
    let dir = dir_config(app)?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Não foi possível criar {}: {e}", dir.display()))?;
    let caminho = caminho_preferencias(app)?;
    let json = serde_json::to_string_pretty(preferencias)
        .map_err(|e| format!("Não foi possível serializar as preferências: {e}"))?;
    std::fs::write(&caminho, json)
        .map_err(|e| format!("Não foi possível escrever {}: {e}", caminho.display()))
}

/// Pasta base da rádio por omissão: `~/Radio` (ou `%USERPROFILE%\Radio`
/// no Windows). O operador pode mudar com o seletor de pasta.
fn pasta_base_por_omissao_interno() -> PathBuf {
    let base = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("Radio")
}

/// O que `preparar_base_interno` deixa pronto no estado.
struct BasePreparada {
    pastas: Pastas,
    pastas_registadas: Vec<PastaRegistada>,
    emergencia: Vec<PathBuf>,
    registro: RegistroCodigos,
    registros: RegistroFicheiros,
}

/// Prepara a pasta base no estado partilhado — pastas, registro de
/// códigos, cadastro de pastas (`pastas.json`) e de ficheiros
/// (`registos.json`) — sem carregar nenhum mapa. É o que permite aos
/// Spaces disparar ao arranque, sem depender do mapa do dia (AU-M13),
/// e o que `motor_carregar_mapa` reutiliza antes de ler o mapa.
fn preparar_base_interno(estado: &EstadoApp, base: &Path) -> Result<BasePreparada, String> {
    // M1 (como o Make It!): as pastas registadas (`pastas.json`) valem;
    // sem ele, os nomes fixos do guia §7. Um `pastas.json` inválido cai
    // também para os nomes fixos, para o arranque não falhar por isso
    // — o Gestor é que avisa do ficheiro corrompido.
    let pastas = Pastas::carregar_de_ficheiro(base)
        .unwrap_or_else(|_| Pastas::nova(base.to_path_buf()));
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
    let registros = RegistroFicheiros::carregar_de_ficheiro(base.join(NOME_FICHEIRO_REGISTO))
        .unwrap_or_else(|_| RegistroFicheiros::novo());
    let ficheiros = FsFileStore;
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, 0);
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    resolver.com_registros(&registros, agora);
    let emergencia = resolver.ficheiros_emergencia();
    let pastas_registadas = ler_pastas_json(base).unwrap_or_else(|_| pastas_padrao(base));
    if let Ok(mut p) = estado.pastas.lock() {
        *p = Some(pastas.clone());
    }
    if let Ok(mut r) = estado.registro.lock() {
        *r = registro.clone();
    }
    if let Ok(mut b) = estado.pasta_base.lock() {
        *b = Some(base.to_path_buf());
    }
    if let Ok(mut rp) = estado.registro_pastas.lock() {
        *rp = Some(pastas_registadas.clone());
    }
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registros.clone();
    }
    Ok(BasePreparada {
        pastas,
        pastas_registadas,
        emergencia,
        registro,
        registros,
    })
}

/// Dados em memória para construir um resolvedor da grade
/// (pastas, registro de códigos, cadastro de ficheiros). `None` sem
/// pasta base preparada.
fn dados_resolver(estado: &EstadoApp) -> Option<(Pastas, RegistroCodigos, RegistroFicheiros)> {
    let pastas = estado.pastas.lock().ok()?.clone()?;
    let registro = estado.registro.lock().ok()?.clone();
    let registros = estado.registro_ficheiros.lock().ok()?.clone();
    Some((pastas, registro, registros))
}

/// Instante actual (segundos desde a época Unix, UTC).
fn agora_epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Sugere o mapa do dia para a pasta base (ordem de busca em
/// `mapa_dia.rs`): procura em `<pasta base>/Mapas/` e depois na
/// própria pasta base. Devolve `None` se não houver nenhum.
fn sugerir_mapa_do_dia_interno(base: &Path) -> Option<String> {
    let (ano, mes, dia, dia_semana, _, _) = mapa_dia::data_hora_emissora(agora_epoch());
    for dir in [base.join("Mapas"), base.to_path_buf()] {
        if let Some(caminho) = mapa_dia::sugerir_mapa(&dir, ano, mes, dia, dia_semana) {
            return Some(caminho.to_string_lossy().into_owned());
        }
    }
    None
}

/// Repõe a grade quando a fila está curta (0.6 — AU-C6): no máximo
/// 1×/30 s e só com menos de 4 itens na fila. Devolve quantos itens
/// foram repostos (0 quando não havia nada a repor). O resolvedor
/// nasce de novo em cada chamada, com a semente a avançar
/// (`grade_extra`) para o sorteio não repetir o mesmo ficheiro; os
/// contadores sequenciais são semeados do ficheiro persistente e
/// guardados de volta (NF-A2), por isso os blocos com
/// `REGRA=sequencial` continuam de onde pararam.
/// Semeia um `Resolver` novo com os contadores sequenciais
/// persistentes da pasta base (NF-A2): sem isto, cada carga/reposição
/// recomeçava a sequência do primeiro ficheiro. Ficheiro em falta =
/// contadores a zero.
fn semear_sequencial(resolver: &mut Resolver, base: &Path) {
    for (pasta, indice) in radio_core::sequencial::carregar(base) {
        resolver.definir_sequencial(&pasta, indice);
    }
}

/// Guarda os contadores sequenciais do resolvedor na pasta base
/// (NF-A2). Falha ao guardar não quebra o ar: regista-se em log e a
/// sequência continua na sessão (NF-B2).
fn guardar_sequencial(resolver: &Resolver, base: &Path) {
    if let Err(erro) = radio_core::sequencial::guardar(base, &resolver.sequencial_atual()) {
        eprintln!("play-it: sequencial: {erro}");
    }
}

/// Grava no disco as entradas novas do log de execução (A3): CSV
/// diário em append, `<pasta base>/Logs/log-AAAA-MM-DD.csv`, com
/// rotação por dia — a data do ficheiro é a da entrada
/// (`started_at`), não a do flush, para as entradas da véspera não
/// caírem no ficheiro de hoje quando o dia vira entre flushes.
/// Best-effort: falha de escrita (disco cheio, pasta sem escrita)
/// regista-se em log e NÃO quebra o playout; as entradas ficam para
/// o flush seguinte. Sem pasta base, não há onde gravar.
///
/// Append puro (3ª bateria, A3): o flush escreve só as entradas do
/// log em memória a partir de `gravadas` — nunca salta linhas do
/// ficheiro. O salto antigo (`min(linhas no ficheiro, entradas do
/// grupo)`) assumia que o log em memória continha as entradas do
/// ficheiro — falso após um reinício real, com o motor recriado e o
/// `PlayLog` vazio: a entrada nova era saltada e perdida. Com append
/// puro não há duplicação: após o reinício o log em memória só tem
/// as entradas novas, e dentro da sessão o contador `gravadas` já
/// impede reescrever as que lá estão.
fn descarregar_log_diario(estado: &EstadoApp) {
    let Some(base) = estado
        .pasta_base
        .lock()
        .ok()
        .and_then(|b| b.clone())
    else {
        return;
    };
    let Ok(mut diario) = estado.log_diario.lock() else {
        return;
    };
    let Ok(motor) = estado.motor.lock() else {
        return;
    };
    let log = motor.log();
    let total = log.len();
    if total <= diario.gravadas {
        return;
    }
    let dir_logs = base.join("Logs");
    if let Err(erro) = std::fs::create_dir_all(&dir_logs) {
        eprintln!("play-it: log diário: não foi possível criar {}: {erro}", dir_logs.display());
        return;
    }
    // Agrupar as entradas novas por dia (quase sempre um só dia):
    // um ficheiro por dia, aberto uma vez por grupo.
    let mut inicio_grupo = diario.gravadas;
    let mut data_grupo = data_da_entrada(&log.entries[inicio_grupo]);
    let mut i = diario.gravadas;
    let mut escritas_ate = diario.gravadas;
    while i <= total {
        let data = if i < total {
            data_da_entrada(&log.entries[i])
        } else {
            String::new()
        };
        if i == total || data != data_grupo {
            let caminho = dir_logs.join(format!("log-{data_grupo}.csv"));
            let grupo = &log.entries[inicio_grupo..i];
            // Append puro (A3, 3ª bateria): sem salto — ver o
            // comentário da função. As entradas do grupo são todas
            // novas nesta sessão (ou num motor recriado).
            if let Err(erro) = anexar_entradas_log(&caminho, grupo) {
                eprintln!("play-it: log diário: {erro}");
                return;
            }
            escritas_ate = i;
            inicio_grupo = i;
            data_grupo = data;
        }
        i += 1;
    }
    diario.gravadas = escritas_ate;
}

/// Data (`AAAA-MM-DD`) de uma entrada do log, da `started_at`
/// (ISO local). Sem data legível, usa-se a data corrente da emissora.
fn data_da_entrada(entrada: &radio_core::PlayLogEntry) -> String {
    if entrada.started_at.len() >= 10 && entrada.started_at.as_bytes()[4] == b'-' {
        entrada.started_at[..10].to_string()
    } else {
        let (ano, mes, dia, _, _, _) = mapa_dia::data_hora_emissora(agora_epoch());
        format!("{ano:04}-{mes:02}-{dia:02}")
    }
}

/// Anexa entradas ao CSV do dia (cria o ficheiro com cabeçalho
/// quando ainda não existe ou está vazio). Erro → `Err`, sem pânico.
fn anexar_entradas_log(caminho: &Path, entradas: &[radio_core::PlayLogEntry]) -> Result<(), String> {
    use std::io::Write;
    let vazio = std::fs::metadata(caminho)
        .map(|m| m.len() == 0)
        .unwrap_or(true);
    let mut ficheiro = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(caminho)
        .map_err(|e| format!("não foi possível abrir {}: {e}", caminho.display()))?;
    if vazio {
        ficheiro
            .write_all(radio_core::PlayLog::cabecalho_csv().as_bytes())
            .map_err(|e| format!("não foi possível escrever {}: {e}", caminho.display()))?;
    }
    for entrada in entradas {
        ficheiro
            .write_all(radio_core::PlayLog::linha_csv(entrada).as_bytes())
            .map_err(|e| format!("não foi possível escrever {}: {e}", caminho.display()))?;
    }
    Ok(())
}

fn repor_grade_se_devido(estado: &EstadoApp) -> Result<usize, String> {
    let (fila_len, ultima) = {
        let motor = estado
            .motor
            .lock()
            .map_err(|e| format!("Motor bloqueado: {e}"))?;
        (
            // NF-C1: contam os itens devidos — uma fila cheia de itens
            // com hora futura não tem nada para tocar e precisa de reposição.
            motor.tamanho_fila_devida(),
            *estado
                .ultima_reposicao
                .lock()
                .map_err(|e| format!("Reposicao bloqueada: {e}"))?,
        )
    };
    if !agendador::repor_grade_devido(fila_len, ultima, std::time::Instant::now()) {
        return Ok(0);
    }
    let Some((pastas, registro, registros)) = dados_resolver(estado) else {
        return Ok(0);
    };
    let base = estado
        .pasta_base
        .lock()
        .ok()
        .and_then(|b| b.clone());
    let semente = {
        let base = estado
            .semente_mapa
            .lock()
            .map_err(|e| format!("Semente bloqueada: {e}"))?;
        let extra = estado
            .grade_extra
            .lock()
            .map_err(|e| format!("Semente bloqueada: {e}"))?;
        base.wrapping_add(*extra)
    };
    let ficheiros = FsFileStore;
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, semente);
    resolver.com_registros(&registros, agora_epoch());
    if let Some(base) = base.as_ref() {
        semear_sequencial(&mut resolver, base);
    }
    let repostos = {
        let mut motor = estado
            .motor
            .lock()
            .map_err(|e| format!("Motor bloqueado: {e}"))?;
        motor.repor_grade(&mut resolver)
    };
    if let Some(base) = base.as_ref() {
        guardar_sequencial(&resolver, base);
    }
    if let Ok(mut extra) = estado.grade_extra.lock() {
        *extra = extra.wrapping_add(repostos.max(1) as u64);
    }
    if let Ok(mut ultima) = estado.ultima_reposicao.lock() {
        *ultima = Some(std::time::Instant::now());
    }
    Ok(repostos)
}

// ─── Sessão do operador (login — 0.4, AU-C3) ─────────────────────────
// O banco de operadores (`operadores.db`, SQLite local, senhas só
// como hash Argon2) vive na pasta de configuração da app. A tela de
// login é de outro esquadrão; esta secção é a LIGAÇÃO sessão→motor
// e a verificação de permissão nos comandos de escrita do Gestor:
//   * `iniciar_sessao_operador(nome, senha)` — o comando mínimo que
//     a UI usa para abrir a sessão (e que define o operador do log);
//   * sem sessão, o log regista "sem operador" e o Gestor é só de
//     consulta: os comandos de escrita recusam (ver
//     `exigir_permissao`).

/// Caminho do banco de operadores (`operadores.db` na pasta de
/// configuração da app). Abrir o banco cria-o (e o administrador
/// inicial, com troca obrigatória de senha) quando está vazio.
fn caminho_banco_operadores(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(dir_config(app)?.join(radio_core::operadores::NOME_FICHEIRO_BANCO))
}

/// O que a UI recebe da sessão: nome, nível e se a senha é
/// temporária (a UI deve forçar a troca antes de deixar operar).
/// O hash da senha NUNCA sai do backend.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessaoInfo {
    pub nome: String,
    /// "admin" | "operador" | "visitante".
    pub nivel: String,
    pub trocar_senha: bool,
}

fn sessao_info(sessao: &Sessao) -> SessaoInfo {
    SessaoInfo {
        nome: sessao.operador.nome.clone(),
        nivel: sessao.operador.nivel.como_texto().to_string(),
        trocar_senha: sessao.operador.trocar_senha,
    }
}

/// Autentica com um banco já aberto, guarda a sessão no estado e
/// define o operador do log do motor (contrato login↔motor). Erro
/// com nome/senha errados ou operador desativado — sem tocar na
/// sessão anterior.
fn iniciar_sessao_com_banco(
    estado: &EstadoApp,
    banco: &BancoOperadores,
    nome: &str,
    senha: &str,
) -> Result<SessaoInfo, String> {
    let sessao = banco.autenticar(nome, senha)?;
    if let Ok(mut motor) = estado.motor.lock() {
        motor.definir_operador(&sessao.operador.nome);
    }
    let info = sessao_info(&sessao);
    if let Ok(mut atual) = estado.sessao.lock() {
        *atual = Some(sessao);
    }
    Ok(info)
}

/// Encerra a sessão: o log volta a "sem operador".
fn encerrar_sessao(estado: &EstadoApp) {
    if let Ok(mut atual) = estado.sessao.lock() {
        *atual = None;
    }
    if let Ok(mut motor) = estado.motor.lock() {
        motor.definir_operador("");
    }
}

/// Exige uma sessão com permissão para a ação — é o portão dos
/// comandos de escrita do Gestor e do motor. Sem sessão, ou com
/// sessão sem a permissão, devolve erro explicativo (a UI mostra-o
/// em vez de deixar o operador pensar que guardou).
/// M1: com `trocar_senha = true` (ex.: primeiro login do Admin com
/// a senha temporária), TODAS as ações são recusadas — só a troca
/// da própria senha (que não passa por aqui) e sair são permitidas.
fn exigir_permissao(
    estado: &EstadoApp,
    acao: Permissao,
    descricao: &str,
) -> Result<Sessao, String> {
    let sessao = estado
        .sessao
        .lock()
        .map_err(|e| format!("Sessão bloqueada: {e}"))?;
    match sessao.as_ref() {
        None => Err(format!(
            "É preciso iniciar sessão para {descricao}. Sem sessão, o Gestor é só de consulta."
        )),
        Some(s) if s.operador.trocar_senha => Err(format!(
            "O operador \"{}\" tem de trocar a senha temporária antes de operar — \
             troque a senha no painel de login. Nenhuma outra ação é permitida.",
            s.operador.nome
        )),
        Some(s) if pode(s, acao) => Ok(s.clone()),
        Some(s) => Err(format!(
            "O operador \"{}\" ({}) não tem permissão para {descricao}. Só um administrador pode.",
            s.operador.nome,
            s.operador.nivel.como_texto()
        )),
    }
}

/// Inicia a sessão do operador (comando mínimo para a tela de
/// login): autentica no banco local (`operadores.db`) e define o
/// operador do log — o log de execução deixa de dizer "sem
/// operador" e passa a registar quem operou. Devolve nome, nível e
/// `trocar_senha` (senha temporária do Admin inicial ou reposta:
/// a UI deve forçar a troca antes de deixar operar).
/// A senha nunca é guardada nem devolvida.
#[tauri::command]
fn iniciar_sessao_operador(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    nome: String,
    senha: String,
) -> Result<SessaoInfo, String> {
    let banco = BancoOperadores::abrir(&caminho_banco_operadores(&app)?)?;
    iniciar_sessao_com_banco(&estado, &banco, &nome, &senha)
}

/// Encerra a sessão do operador (logout): o log volta a
/// "sem operador" e o Gestor volta a ser só de consulta.
#[tauri::command]
fn encerrar_sessao_operador(estado: State<EstadoApp>) -> Result<(), String> {
    encerrar_sessao(&estado);
    Ok(())
}

/// Sessão actual, se houver (para a UI mostrar quem está a operar).
#[tauri::command]
fn sessao_operador(estado: State<EstadoApp>) -> Result<Option<SessaoInfo>, String> {
    let sessao = estado
        .sessao
        .lock()
        .map_err(|e| format!("Sessão bloqueada: {e}"))?;
    Ok(sessao.as_ref().map(sessao_info))
}

/// Operadores do banco local, sem o hash da senha (para a tela de
/// login listar quem pode iniciar sessão). Só o nome, o nível, se
/// está activo e se tem de trocar a senha.
#[tauri::command]
fn listar_operadores(
    app: tauri::AppHandle,
) -> Result<Vec<radio_core::operadores::Operador>, String> {
    let banco = BancoOperadores::abrir(&caminho_banco_operadores(&app)?)?;
    let operadores = banco.listar_operadores()?;
    Ok(operadores.iter().map(|o| o.sem_hash()).collect())
}

/// Altera a senha do próprio operador (precisa da senha actual; a
/// troca limpa o sinalizador `trocar_senha`). É o comando que a
/// tela de login usa para a troca forçada da senha temporária.
/// M1: só com sessão e só a própria senha — e a sessão é
/// reconstruída com o operador recarregado do banco, para o
/// sinalizador `trocar_senha` não ficar preso a `true` no backend
/// depois da troca (a UI já o limpava localmente, mas a sessão do
/// backend continuava bloqueada até ao próximo login).
#[tauri::command]
fn alterar_senha_operador(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    nome: String,
    senha_atual: String,
    senha_nova: String,
) -> Result<(), String> {
    let banco = BancoOperadores::abrir(&caminho_banco_operadores(&app)?)?;
    alterar_senha_operador_com_banco(&estado, &banco, &nome, &senha_atual, &senha_nova)
}

fn alterar_senha_operador_com_banco(
    estado: &EstadoApp,
    banco: &BancoOperadores,
    nome: &str,
    senha_atual: &str,
    senha_nova: &str,
) -> Result<(), String> {
    let sessao_atual = estado
        .sessao
        .lock()
        .map_err(|e| format!("Sessão bloqueada: {e}"))?
        .clone()
        .ok_or_else(|| "Sem sessão: inicie sessão para trocar a senha.".to_string())?;
    if sessao_atual.operador.nome != nome {
        return Err("Só pode alterar a sua própria senha.".to_string());
    }
    banco.alterar_senha(nome, senha_atual, senha_nova)?;
    let operador = banco
        .buscar(nome)?
        .ok_or_else(|| format!("Operador não encontrado: \"{nome}\""))?;
    let nova_sessao = Sessao {
        operador,
        inicio: sessao_atual.inicio,
    };
    if let Ok(mut atual) = estado.sessao.lock() {
        *atual = Some(nova_sessao);
    }
    Ok(())
}

// ─── Gestão de operadores (só Admin — 0.4, AU-C3) ─────────────────────
// Criar, desativar/reativar e repor a senha vivem no Gestor e só
// abrem com sessão Admin (permissão `GerirOperadores`, tabela §2
// nº 1). A senha reposta é temporária: o operador tem de trocá-la
// no próximo login, antes de operar (`trocar_senha = true`).

/// Nível vindo da UI ("admin" | "operador" | "visitante").
fn nivel_da_ui(nivel: &str) -> Result<NivelOperador, String> {
    NivelOperador::de_texto(&nivel.to_lowercase()).ok_or_else(|| {
        format!("Nível desconhecido: \"{nivel}\" (use admin, operador ou visitante)")
    })
}

/// Cria um operador com um banco já aberto. Devolve o operador
/// criado, sem o hash da senha.
fn criar_operador_com_banco(
    estado: &EstadoApp,
    banco: &BancoOperadores,
    nome: &str,
    senha: &str,
    nivel: &str,
) -> Result<radio_core::operadores::Operador, String> {
    exigir_permissao(estado, Permissao::GerirOperadores, "criar operadores")?;
    let nivel = nivel_da_ui(nivel)?;
    Ok(banco.criar_operador(nome, senha, nivel)?.sem_hash())
}

/// Repõe a senha de um operador (sem exigir a senha actual) com um
/// banco já aberto. A senha reposta é temporária.
fn repor_senha_com_banco(
    estado: &EstadoApp,
    banco: &BancoOperadores,
    nome: &str,
    nova_senha: &str,
) -> Result<(), String> {
    let sessao = exigir_permissao(
        estado,
        Permissao::GerirOperadores,
        "repor a senha de um operador",
    )?;
    banco.repor_senha(&sessao, nome, nova_senha)
}

/// Ativa ou desativa um operador com um banco já aberto.
fn definir_ativo_operador_com_banco(
    estado: &EstadoApp,
    banco: &BancoOperadores,
    nome: &str,
    ativo: bool,
) -> Result<(), String> {
    exigir_permissao(
        estado,
        Permissao::GerirOperadores,
        if ativo {
            "reativar operadores"
        } else {
            "desativar operadores"
        },
    )?;
    if ativo {
        banco.ativar(nome)
    } else {
        banco.desativar(nome)
    }
}

/// Cria um operador (nome, nível, senha inicial). Só com sessão
/// Admin. O hash da senha nunca sai do backend.
#[tauri::command]
fn criar_operador(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    nome: String,
    senha: String,
    nivel: String,
) -> Result<radio_core::operadores::Operador, String> {
    let banco = BancoOperadores::abrir(&caminho_banco_operadores(&app)?)?;
    criar_operador_com_banco(&estado, &banco, &nome, &senha, &nivel)
}

/// Repõe a senha de um operador (só Admin): a senha nova é
/// temporária e o operador é obrigado a trocá-la no próximo login.
#[tauri::command]
fn repor_senha_operador(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    nome: String,
    nova_senha: String,
) -> Result<(), String> {
    let banco = BancoOperadores::abrir(&caminho_banco_operadores(&app)?)?;
    repor_senha_com_banco(&estado, &banco, &nome, &nova_senha)
}

/// Desativa um operador (só Admin): deixa de conseguir autenticar.
/// Recusa desativar o último administrador ativo. Se o operador
/// desativado for o da sessão actual, a sessão termina aqui.
#[tauri::command]
fn desativar_operador(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    nome: String,
) -> Result<(), String> {
    let banco = BancoOperadores::abrir(&caminho_banco_operadores(&app)?)?;
    definir_ativo_operador_com_banco(&estado, &banco, &nome, false)?;
    let nome_sessao = estado
        .sessao
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|sessao| sessao.operador.nome.clone()));
    if nome_sessao.as_deref() == Some(nome.as_str()) {
        encerrar_sessao(&estado);
    }
    Ok(())
}

/// Reativa um operador desativado (só Admin).
#[tauri::command]
fn ativar_operador(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    nome: String,
) -> Result<(), String> {
    let banco = BancoOperadores::abrir(&caminho_banco_operadores(&app)?)?;
    definir_ativo_operador_com_banco(&estado, &banco, &nome, true)
}

// ─── Comandos Tauri: motor ─────────────────────────────────────────────

/// Carrega o mapa do dia (`.txt`) na pasta base da rádio.
///
/// `pasta_base` é a pasta da rádio (ex.: `~/Radio/`), com as
/// subpastas `Musicas/Vinhetas/Comerciais/…` e o `codigos.json`
/// (quando existe; sem ele, usam-se os códigos padrão VH/VHC/HC).
/// Devolve o estado do motor e os avisos do parser (não-fatais).
///
/// O caminho do mapa vem sempre do seletor de ficheiros da UI
/// (AU-C1): nunca há um mapa de exemplo fixo. O mapa e a pasta base
/// ficam guardados nas preferências, para o arranque seguinte
/// sugerir o mapa do dia.
#[tauri::command]
fn motor_carregar_mapa(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    caminho_mapa: String,
    pasta_base: String,
    automatico: Option<bool>,
) -> Result<(EstadoMotor, Vec<String>), String> {
    motor_carregar_mapa_interno(&estado, Some(&app), caminho_mapa, pasta_base, automatico)
}

/// Corpo de `motor_carregar_mapa` sem o invólucro Tauri (para os
/// testes): `app` é `None` nos testes (sem preferências guardadas).
fn motor_carregar_mapa_interno(
    estado: &EstadoApp,
    app: Option<&tauri::AppHandle>,
    caminho_mapa: String,
    pasta_base: String,
    automatico: Option<bool>,
) -> Result<(EstadoMotor, Vec<String>), String> {
    // A1: carregar o mapa do dia precisa de sessão com CarregarMapaDia
    // (nº 10) — excepto as cargas automáticas do sistema (arranque e
    // virar do dia), que não são acções de um operador.
    if !automatico.unwrap_or(false) {
        exigir_permissao(&estado, Permissao::CarregarMapaDia, "carregar o mapa do dia")?;
    }
    let caminho = PathBuf::from(&caminho_mapa);
    let base = PathBuf::from(&pasta_base);
    let conteudo = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("Não foi possível ler o mapa \"{caminho_mapa}\": {e}"))?;

    // Pastas, registro de códigos e cadastros — partilhado com
    // `preparar_base`, para os Spaces não dependerem do mapa.
    let preparada = preparar_base_interno(&estado, &base)?;
    let BasePreparada {
        pastas,
        emergencia,
        registro,
        registros,
        ..
    } = preparada;

    let ficheiros = FsFileStore;
    // Cadastro de ficheiros (`registos.json`): tipo, código único e
    // validade. Sem ele, o resolvedor comporta-se como antes.
    let agora = agora_epoch();
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, semente_do_mapa(&caminho));
    resolver.com_registros(&registros, agora);
    // NF-A2 (3ª bateria): a sequência continua de onde parou na carga
    // anterior — sem isto, o caminho principal (mapa do dia, arranque,
    // virar do dia) recomeçava os blocos sequenciais todos os dias.
    semear_sequencial(&mut resolver, &base);

    // Agenda operacional do dia (0.6 — AU-C5/AU-C6): define-se
    // ANTES de carregar o mapa, para os itens herdarem o bloco e a
    // hora prevista (é isso que o FIXO/DESCARTE usam depois). A
    // agenda vem da grade do dia (`Grades/`); sem grade, deriva-se
    // do próprio mapa.
    let hoje = agendador::data_corrente_emissora();
    let (ano, mes, dia, dia_semana, _, _) = mapa_dia::data_hora_emissora(agora);
    let mut avisos: Vec<String> = Vec::new();
    let mut blocos_grade: Option<Vec<GradeBlock>> = None;
    // A1: os itens fixos da grade chegam ao ar com hora_fixa.
    let mut itens_fixos_grade: Vec<MapEntry> = Vec::new();
    if let Some(caminho_grade) = agendador::sugerir_grade_do_dia(&base, ano, mes, dia, dia_semana) {
        match agendador::agenda_da_grade(&caminho_grade, &registro, &hoje) {
            Ok((agenda, blocos, itens_fixos, avisos_grade)) => {
                avisos.extend(avisos_grade);
                if let Ok(mut motor) = estado.motor.lock() {
                    motor.definir_agenda(agenda);
                }
                avisos.push(format!(
                    "Agenda do dia: grade do dia ({} bloco(s){}).",
                    blocos.len(),
                    if itens_fixos.is_empty() {
                        String::new()
                    } else {
                        format!(", {} {}", itens_fixos.len(), if itens_fixos.len() == 1 { "item fixo" } else { "itens fixos" })
                    }
                ));
                blocos_grade = Some(blocos);
                itens_fixos_grade = itens_fixos;
            }
            Err(e) => avisos.push(format!("Aviso: {e} A usar a agenda do mapa.")),
        }
    }
    if blocos_grade.is_none() {
        let agenda = agendador::agenda_do_mapa(&conteudo, &registro, &hoje);
        let blocos = agenda.blocks.len();
        if let Ok(mut motor) = estado.motor.lock() {
            motor.definir_agenda(agenda);
        }
        avisos.push(format!("Agenda do dia: mapa do dia ({blocos} bloco(s))."));
    }
    if let Ok(mut semente) = estado.semente_mapa.lock() {
        *semente = semente_do_mapa(&caminho);
    }

    let mut avisos_parser = {
        let mut motor = estado
            .motor
            .lock()
            .map_err(|e| format!("Motor bloqueado: {e}"))?;
        motor.definir_emergencia(emergencia.clone());
        let erros = motor.carregar_mapa(&conteudo, &registro, &mut resolver);
        erros
            .iter()
            .map(|e| format!("Aviso (linha {}): {}", e.line, e.message))
            .collect::<Vec<String>>()
    };
    avisos.append(&mut avisos_parser);
    // NF-DOC-1: o aviso de itens saltados por hora passada (§7.3 do
    // manual) é calculado pelo motor — mostrá-lo aqui, para o manual
    // ficar verdadeiro.
    if let Ok(motor) = estado.motor.lock() {
        if let Some(aviso) = motor.aviso_mapa_carregado() {
            avisos.push(aviso.to_string());
        }
    }
    // Grade do dia (0.6 — AU-C6): carrega-se DEPOIS do mapa — a
    // fila é FIFO e a música fica depois dos itens do mapa — e é
    // este carregamento que regista os blocos no motor, sem o qual
    // `repor_grade` não teria nada a repor. Quando a fila fica
    // curta, a reposição periódica (`motor_verificar_agendador`)
    // continua a enchê-la a partir do minuto corrente.
    // NF-C1: o motor intercala mapa e grade por hora — os itens com
    // hora marcada esperam pela sua hora e a música da grade
    // preenche a espera; a ordem na fila já não é a ordem no ar.
    // A1: os itens fixos da grade vão ao ar com hora_fixa.
    if let Some(blocos) = &blocos_grade {
        let adicionados = {
            let mut motor = estado
                .motor
                .lock()
                .map_err(|e| format!("Motor bloqueado: {e}"))?;
            motor.carregar_grade_com_itens(blocos, &itens_fixos_grade, &mut resolver)
        };
        if adicionados > 0 {
            avisos.push(format!(
                "Grade do dia: {adicionados} item(ns) enfileirado(s) a seguir ao mapa."
            ));
        }
    }
    // NF-A2 (3ª bateria): guardar os contadores sequenciais avançados
    // nesta carga — o mesmo padrão de `motor_carregar_grade`.
    guardar_sequencial(&resolver, &base);
    // M38: fila de emergência ligada mas vazia — avisar ao carregar
    // o mapa, em vez de deixar o silêncio ser silêncio.
    if emergencia.is_empty() {
        avisos.push(
            "Aviso: a pasta Emergência está vazia — em caso de silêncio no ar não há áudio de emergência para tocar."
                .to_string(),
        );
    }

    // Guardar o mapa e a pasta base nas preferências (o arranque
    // seguinte sugere o mapa do dia a partir daqui). Se falhar, o
    // mapa já está carregado — não vale a pena falhar o comando.
    if let Some(app) = app {
        let _ = guardar_preferencias_arquivo(
            app,
            &Preferencias {
                ultimo_mapa: Some(caminho_mapa.clone()),
                pasta_base: Some(pasta_base.clone()),
            },
        );
    }
    // A3: as entradas do mapa carregado (saltos por hora passada,
    // avisos) vão logo para o CSV diário.
    descarregar_log_diario(&estado);
    Ok((estado.estado_motor()?, avisos))
}

// ─── Comandos Tauri: mapa do dia e seletores (AU-C1, AU-A3) ───────────
// Todos os caminhos que o operador escolhe passam pelo seletor
// nativo do sistema (`tauri-plugin-dialog`): nada de caminhos
// digitados à mão, que era o modo de falha mais provável (AU-A3).
// O mapa do dia nunca é fixo: ao arranque sugere-se o arquivo do
// dia pela ordem data completa → dia do mês → dia da semana →
// genérico, e o operador pode sempre escolher outro ficheiro.

/// Abre o seletor nativo de ficheiros para o mapa do dia (`.txt`).
/// Começa na pasta do último mapa (ou em `<pasta base>/Mapas/`).
/// Devolve o caminho escolhido, ou `None` se o operador cancelar.
#[tauri::command]
async fn escolher_mapa(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let preferencias = ler_preferencias_arquivo(&app);
    let mut dialogo = app
        .dialog()
        .file()
        .add_filter("Mapa do dia (.txt)", &["txt"]);
    let diretorio = preferencias
        .ultimo_mapa
        .as_deref()
        .and_then(|m| Path::new(m).parent().map(|p| p.to_path_buf()))
        .or_else(|| {
            preferencias
                .pasta_base
                .as_deref()
                .map(|b| PathBuf::from(b).join("Mapas"))
        });
    if let Some(dir) = diretorio {
        dialogo = dialogo.set_directory(dir);
    }
    Ok(dialogo
        .blocking_pick_file()
        .and_then(|p| p.as_path().map(|c| c.to_string_lossy().into_owned())))
}

/// Abre o seletor nativo de pastas (pasta base, caminho do Gestor,
/// pasta de gravação do mix, pasta do render offline…).
/// Devolve o caminho escolhido, ou `None` se o operador cancelar.
#[tauri::command]
async fn escolher_pasta(app: tauri::AppHandle) -> Result<Option<String>, String> {
    Ok(app
        .dialog()
        .file()
        .blocking_pick_folder()
        .and_then(|p| p.as_path().map(|c| c.to_string_lossy().into_owned())))
}

/// Sugere o mapa do dia para a pasta base, pela ordem de busca
/// (ver `mapa_dia.rs`): procura em `<pasta base>/Mapas/` e depois
/// na própria pasta base. Devolve `None` se não houver nenhum.
/// A data é sempre a corrente na emissora (-03:00): às 23:00 locais
/// ainda é hoje, nunca o dia seguinte.
#[tauri::command]
fn sugerir_mapa_do_dia(pasta_base: String) -> Result<Option<String>, String> {
    Ok(sugerir_mapa_do_dia_interno(&PathBuf::from(&pasta_base)))
}

/// Estado do agendador para a UI (lido a ~1 Hz, junto com o estado
/// do motor — ver `motor_verificar_agendador`).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstadoAgendador {
    /// Estado do motor (No Ar, próximo, fila, avisos da agenda).
    pub estado: EstadoMotor,
    /// Nº de itens repostos da grade nesta chamada (0 = nada a repor).
    pub repostos: usize,
    /// `true` quando a agenda é de outro dia e o bloco noturno já
    /// terminou: a UI deve carregar o mapa do dia seguinte
    /// (`mapa_sugerido`).
    pub trocar_dia: bool,
    /// Mapa do dia sugerido quando `trocar_dia` é verdadeiro.
    pub mapa_sugerido: Option<String>,
}

/// Avalia o relógio operacional (0.6 — AU-C5/AU-C6) e repõe a grade.
///
/// A UI chama este comando ~1×/s (no mesmo temporizador que lê o
/// estado do motor): o motor avalia os blocos FIXO/DESCARTE à hora,
/// dispara sozinho no próximo bloco quando está parado e regista
/// atrasos de blocos normais. A reposição da grade
/// (`repor_grade`) corre no máximo 1×/30 s e só com a fila curta —
/// é ela que alimenta a fila com a música da grade do dia.
///
/// Quando a agenda é de outro dia e o bloco noturno já terminou,
/// `trocar_dia` vem a `true` com o mapa do dia seguinte em
/// `mapa_sugerido`: a UI carrega-o (a madrugada pertence ao dia
/// anterior — enquanto o bloco noturno estiver no ar, não há troca).
#[tauri::command]
fn motor_verificar_agendador(estado: State<EstadoApp>) -> Result<EstadoAgendador, String> {
    let (agenda_data, em_noturno) = {
        let mut motor = estado
            .motor
            .lock()
            .map_err(|e| format!("Motor bloqueado: {e}"))?;
        motor.verificar_agendador();
        (
            motor.agenda().map(|a| a.date.clone()),
            motor.em_bloco_noturno(),
        )
    };
    let hoje = agendador::data_corrente_emissora();
    let trocar_dia = agendador::precisa_trocar_dia(agenda_data.as_deref(), em_noturno, &hoje);
    let mapa_sugerido = if trocar_dia {
        estado
            .pasta_base
            .lock()
            .ok()
            .and_then(|b| b.clone())
            .and_then(|base| sugerir_mapa_do_dia_interno(&base))
    } else {
        None
    };
    let repostos = repor_grade_se_devido(&estado)?;
    // A3: o agendador corre ~1×/s — flush do log diário em disco.
    descarregar_log_diario(&estado);
    Ok(EstadoAgendador {
        estado: estado.estado_motor()?,
        repostos,
        trocar_dia,
        mapa_sugerido,
    })
}

/// Carrega uma grade musical (`.txt` com linhas `BLOCO …`) no motor
/// (0.6 — AU-C6): define a agenda operacional do dia a partir da
/// grade e enche a fila com a música dos blocos. É o carregamento
/// explícito (por caminho) da grade — para os dias só de grade (sem
/// mapa comercial) ou para recarregar a grade sem recarregar o mapa.
/// Com mapa, a grade do dia já é carregada por `motor_carregar_mapa`
/// (a seguir ao mapa, porque a fila é FIFO). Devolve (estado,
/// avisos, nº de itens enfileirados).
#[tauri::command]
fn motor_carregar_grade(
    estado: State<EstadoApp>,
    caminho_grade: String,
    pasta_base: String,
    automatico: Option<bool>,
) -> Result<(EstadoMotor, Vec<String>, usize), String> {
    // A1: como `motor_carregar_mapa` — a carga automática do sistema
    // (arranque/virar do dia) não precisa de sessão de operador.
    if !automatico.unwrap_or(false) {
        exigir_permissao(&estado, Permissao::CarregarMapaDia, "carregar a grade do dia")?;
    }
    let base = PathBuf::from(&pasta_base);
    let preparada = preparar_base_interno(&estado, &base)?;
    let BasePreparada {
        pastas,
        registro,
        registros,
        ..
    } = preparada;
    let hoje = agendador::data_corrente_emissora();
    let (agenda, blocos, itens_fixos, mut avisos) =
        agendador::agenda_da_grade(Path::new(&caminho_grade), &registro, &hoje)?;
    avisos.push(format!(
        "Agenda do dia: grade ({} bloco(s){}).",
        blocos.len(),
        if itens_fixos.is_empty() {
            String::new()
        } else {
            format!(", {} {}", itens_fixos.len(), if itens_fixos.len() == 1 { "item fixo" } else { "itens fixos" })
        }
    ));
    let ficheiros = FsFileStore;
    let mut resolver = Resolver::novo(
        &pastas,
        &registro,
        &ficheiros,
        semente_do_mapa(Path::new(&caminho_grade)),
    );
    resolver.com_registros(&registros, agora_epoch());
    // NF-A2: a sequência continua de onde parou na carga anterior.
    semear_sequencial(&mut resolver, &base);
    let adicionados = {
        let mut motor = estado
            .motor
            .lock()
            .map_err(|e| format!("Motor bloqueado: {e}"))?;
        motor.definir_agenda(agenda);
        // A1: os itens fixos da grade vão ao ar com hora_fixa.
        motor.carregar_grade_com_itens(&blocos, &itens_fixos, &mut resolver)
    };
    guardar_sequencial(&resolver, &base);
    if let Ok(mut semente) = estado.semente_mapa.lock() {
        *semente = semente_do_mapa(Path::new(&caminho_grade));
    }
    Ok((estado.estado_motor()?, avisos, adicionados))
}

/// Pasta base da rádio por omissão (`~/Radio` ou `%USERPROFILE%\Radio`).
#[tauri::command]
fn pasta_base_por_omissao() -> String {
    pasta_base_por_omissao_interno()
        .to_string_lossy()
        .into_owned()
}

/// Prepara a pasta base no estado partilhado (pastas, códigos,
/// cadastros) sem carregar nenhum mapa — é o arranque dos Spaces
/// (AU-M13). Devolve as pastas registadas e o estado da emergência.
#[tauri::command]
fn preparar_base(
    estado: State<EstadoApp>,
    pasta_base: String,
    automatico: Option<bool>,
) -> Result<PreparacaoBase, String> {
    // A1: preparar a base precisa de sessão com CarregarMapaDia
    // (nº 10) — excepto no arranque automático (o ar toca sozinho
    // sem operador; os Spaces ficam prontos sem mapa).
    if !automatico.unwrap_or(false) {
        exigir_permissao(&estado, Permissao::CarregarMapaDia, "preparar a pasta base")?;
    }
    let base = PathBuf::from(&pasta_base);
    let preparada = preparar_base_interno(&estado, &base)?;
    Ok(PreparacaoBase {
        pastas: preparada.pastas_registadas,
        emergencia_vazia: preparada.emergencia.is_empty(),
        emergencia_total: preparada.emergencia.len(),
        pasta_base,
    })
}

/// Preferências guardadas (último mapa e pasta base).
#[tauri::command]
fn ler_preferencias(app: tauri::AppHandle) -> Result<Preferencias, String> {
    Ok(ler_preferencias_arquivo(&app))
}

/// Guarda as preferências (último mapa e pasta base).
/// A1: precisa de sessão com CarregarMapaDia (nº 10) — é a acção do
/// operador que escolhe a pasta base.
#[tauri::command]
fn guardar_preferencias(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    preferencias: Preferencias,
) -> Result<(), String> {
    exigir_permissao(
        &estado,
        Permissao::CarregarMapaDia,
        "guardar as preferências",
    )?;
    guardar_preferencias_arquivo(&app, &preferencias)
}

/// Estado atual do motor (No Ar, próximo, fila, silêncio, log).
#[tauri::command]
fn motor_estado(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    // A3: o estado é lido ~1×/s pela UI — é o flush regular do log
    // diário em disco (best-effort, nunca quebra o playout).
    descarregar_log_diario(&estado);
    estado.estado_motor()
}

/// Log de execução em CSV (fonte da verdade do Record It!).
#[tauri::command]
fn motor_log_csv(estado: State<EstadoApp>) -> Result<String, String> {
    descarregar_log_diario(&estado);
    estado
        .motor
        .lock()
        .map(|m| m.log_csv())
        .map_err(|e| format!("Motor bloqueado: {e}"))
}

#[tauri::command]
fn motor_tocar(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    // A1: tocar/pausar/retomar/parar/pular precisam de sessão com
    // AvancarAudio (nº 14) — a tabela não tem acção dedicada
    // "tocar/parar": avançar o ar é a acção mais próxima.
    exigir_permissao(&estado, Permissao::AvancarAudio, "tocar")?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.tocar();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_pausar(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    exigir_permissao(&estado, Permissao::AvancarAudio, "pausar")?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.pausar();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_retomar(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    exigir_permissao(&estado, Permissao::AvancarAudio, "retomar")?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.retomar();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_parar(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    exigir_permissao(&estado, Permissao::AvancarAudio, "parar")?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.parar();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_pular(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    exigir_permissao(&estado, Permissao::AvancarAudio, "pular para o próximo áudio")?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.pular();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_limpar_fila(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    exigir_permissao(
        &estado,
        Permissao::RemoverInsercoesFila,
        "limpar a fila",
    )?;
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
    // A1: adicionar à fila precisa de sessão com AdicionarInsercoesFila (nº 11).
    exigir_permissao(
        &estado,
        Permissao::AdicionarInsercoesFila,
        "adicionar inserções à fila",
    )?;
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
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    codigo: String,
    volume: Option<f64>,
    repetir: Option<bool>,
) -> Result<EstadoMotor, String> {
    // A1: disparar a botoneira precisa de sessão com DispararSpaces (nº 17).
    exigir_permissao(&estado, Permissao::DispararSpaces, "disparar os Spaces")?;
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
                return Err(
                    "ainda sem pasta base — aguarde o arranque ou carregue o mapa do dia"
                        .to_string(),
                );
            }
        }
    };
    let ficheiros = FsFileStore;
    // AU-A10: rodízio real — a semente é o contador persistente do
    // código (antes era sempre 0, e o sorteio caía sempre no
    // primeiro ficheiro). O contador só avança com disparo bem
    // sucedido, mais abaixo.
    let caminho_rodizio = caminho_rodizio(&app).ok();
    let semente = caminho_rodizio
        .as_ref()
        .map(|c| rodizio::ler_contador(c, &codigo))
        .unwrap_or(0);
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, semente);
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
    // Disparo bem sucedido: avançar o contador do rodízio deste código.
    if let Some(caminho_rodizio) = &caminho_rodizio {
        rodizio::avancar_contador(caminho_rodizio, &codigo);
    }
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
    // A1: mover/reordenar precisa de sessão com ReordenarInsercoesFila (nº 13).
    exigir_permissao(
        &estado,
        Permissao::ReordenarInsercoesFila,
        "mover inserções na fila",
    )?;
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
    // A1: volume/loop de itens da fila usam ReordenarInsercoesFila
    // (nº 13) — a tabela não tem acção dedicada "ajustar item na fila".
    exigir_permissao(
        &estado,
        Permissao::ReordenarInsercoesFila,
        "definir o volume do item no ar",
    )?;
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
    exigir_permissao(
        &estado,
        Permissao::ReordenarInsercoesFila,
        "definir o volume de um item da fila",
    )?;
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
    exigir_permissao(
        &estado,
        Permissao::ReordenarInsercoesFila,
        "definir o loop do item no ar",
    )?;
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
    exigir_permissao(
        &estado,
        Permissao::ReordenarInsercoesFila,
        "definir o loop de um item da fila",
    )?;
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
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    codigo: String,
    volume: f64,
    repetir: bool,
) -> Result<EstadoMotor, String> {
    // A1: tocar áudio das pastas precisa de sessão com
    // TocarAudioDasPastas (nº 20).
    exigir_permissao(
        &estado,
        Permissao::TocarAudioDasPastas,
        "tocar áudio das pastas",
    )?;
    let pasta = {
        let rp = estado
            .registro_pastas
            .lock()
            .map_err(|e| format!("Pastas bloqueadas: {e}"))?;
        rp.as_ref()
            .and_then(|lista| lista.iter().find(|p| p.codigo == codigo).cloned())
            .ok_or_else(|| {
                format!(
                    "Pasta \"{codigo}\" sem registo no Gestor — a app ainda não preparou a pasta base ou a pasta não existe no Gestor"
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
        // AU-A10: rodízio real com contador persistente por pasta
        // (antes era o nanossegundo atual, que podia repetir).
        let indice = caminho_rodizio(&app)
            .ok()
            .and_then(|c| rodizio::indice_e_avancar(&c, &pasta.codigo, ficheiros.len()))
            .unwrap_or(0);
        ficheiros.remove(indice)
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
/// Só com sessão Admin (permissão `GerirPastas`, tabela §2 nº 3).
#[tauri::command]
fn guardar_pastas(
    estado: State<EstadoApp>,
    pasta_base: String,
    pastas: Vec<PastaRegistada>,
) -> Result<(), String> {
    exigir_permissao(
        &estado,
        Permissao::GerirPastas,
        "criar, editar ou remover pastas no Gestor",
    )?;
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
/// Registar um ficheiro novo é permitido ao Operador (permissão
/// `RegistrarArquivos`, tabela §2 nº 5); editar um registo existente
/// só ao Admin (`EditarRegistrosArquivos`, nº 6).
#[tauri::command]
fn guardar_registo_ficheiro(
    estado: State<EstadoApp>,
    pasta_base: String,
    registo: FicheiroRegistado,
) -> Result<Vec<FicheiroRegistado>, String> {
    let base = PathBuf::from(&pasta_base);
    let caminho_registo = base.join(NOME_FICHEIRO_REGISTO);
    let mut registro = RegistroFicheiros::carregar_de_ficheiro(&caminho_registo)?;
    if registro
        .procurar_por_caminho(Path::new(&registo.ficheiro))
        .is_some()
    {
        exigir_permissao(
            &estado,
            Permissao::EditarRegistrosArquivos,
            "editar o registo de um ficheiro",
        )?;
    } else {
        exigir_permissao(&estado, Permissao::RegistrarArquivos, "registar ficheiros")?;
    }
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
/// Só com sessão Admin (permissão `EditarRegistrosArquivos`, nº 6).
#[tauri::command]
fn remover_registo_ficheiro(
    estado: State<EstadoApp>,
    pasta_base: String,
    ficheiro: String,
) -> Result<Vec<FicheiroRegistado>, String> {
    exigir_permissao(
        &estado,
        Permissao::EditarRegistrosArquivos,
        "remover o registo de um ficheiro",
    )?;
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

/// Importa os sidecars `<ficheiro>.registro.json` de um diretório
/// para o registro central. Devolve quantos ficheiros foram
/// importados ou actualizados. Um sidecar já importado (mesmo
/// caminho) não conta outra vez — a verificação é idempotente.
fn importar_sidecars_de_dir(dir: &Path, registro: &mut RegistroFicheiros) -> usize {
    let mut importados = 0usize;
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return 0;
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
    importados
}

/// Importa os sidecars `<ficheiro>.registro.json` das pastas da
/// rádio para o registro central (migração do formato antigo, que
/// só tinha sidecars). Devolve quantos ficheiros foram importados
/// ou actualizados.
/// Só com sessão Admin (permissão `EditarRegistrosArquivos`, nº 6).
#[tauri::command]
fn importar_sidecars(estado: State<EstadoApp>, pasta_base: String) -> Result<usize, String> {
    exigir_permissao(
        &estado,
        Permissao::EditarRegistrosArquivos,
        "importar sidecars para o registo central",
    )?;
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
        importados += importar_sidecars_de_dir(&base.join(pasta), &mut registro);
    }
    registro.guardar_em_ficheiro(&caminho_registo)?;
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro;
    }
    Ok(importados)
}

/// Verifica a pasta Entrada e o registo central (AU-A11): é a
/// vigilância que faz a "auto-indexação" prometida pelo Registrar.
///
/// Chamada de sistema, não acção de um operador (B2): a UI chama-a
/// de 15 em 15 s, como `motor_verificar_agendador` — por isso NÃO
/// tem portão de permissão (um Visitante não a pode usar para
/// escrever nada: só re-lê o registo e importa sidecars novos para
/// o registo em memória; a escrita no disco só acontece quando há
/// sidecars novos). Não confundir com os comandos do motor, que
/// exigem sessão com permissão (A1).
///
/// De 15 em 15 s (a UI chama este comando) compara os mtimes de
/// `registos.json` e da pasta `Entrada` com os da última
/// verificação; se nada mudou, devolve 0 sem tocar no disco. Se
/// mudou, re-lê o registo central (o Registrar pode tê-lo escrito
/// noutro PC da rede) e importa os sidecars novos da Entrada para
/// o registo em memória — o spot registado na redação aparece no
/// PC do ar sem ser preciso carregar o mapa nem clicar em
/// "Importar sidecars". Devolve quantos ficheiros foram indexados.
#[tauri::command]
fn verificar_entrada(estado: State<EstadoApp>, pasta_base: String) -> Result<usize, String> {
    let base = PathBuf::from(&pasta_base);
    let caminho_registo = base.join(NOME_FICHEIRO_REGISTO);
    let entrada = base.join("Entrada");
    let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let atuais = (mtime(&caminho_registo), mtime(&entrada));
    if let Ok(ultima) = estado.entrada_ultima.lock() {
        if *ultima == Some(atuais) {
            return Ok(0);
        }
    }
    let mut registro =
        RegistroFicheiros::carregar_de_ficheiro(&caminho_registo).unwrap_or_else(|_| {
            estado
                .registro_ficheiros
                .lock()
                .map(|rf| rf.clone())
                .unwrap_or_default()
        });
    let importados = importar_sidecars_de_dir(&entrada, &mut registro);
    if importados > 0 {
        registro.guardar_em_ficheiro(&caminho_registo)?;
    }
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro;
    }
    if let Ok(mut ultima) = estado.entrada_ultima.lock() {
        *ultima = Some(atuais);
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
fn guardar_config_layout(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    conteudo: String,
) -> Result<(), String> {
    // A1: mudar o layout precisa de sessão com TravarLayout (nº 25).
    exigir_permissao(&estado, Permissao::TravarLayout, "mudar o layout")?;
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
    // A1: arrancar/parar a saída de áudio usa AvancarAudio (nº 14),
    // como tocar/parar — é o mesmo "avançar o ar".
    exigir_permissao(&estado, Permissao::AvancarAudio, "iniciar o áudio")?;
    let mut audio = estado
        .audio
        .lock()
        .map_err(|e| format!("Áudio bloqueado: {e}"))?;
    audio.iniciar(Arc::clone(&estado.motor))
}

/// Para a saída de áudio (o motor, a fila e o log ficam intactos).
#[tauri::command]
fn motor_parar_audio(estado: State<EstadoApp>) -> Result<String, String> {
    exigir_permissao(&estado, Permissao::AvancarAudio, "parar o áudio")?;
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
    // A1: gravar o mix precisa de sessão com ControlarGravacao (nº 26).
    exigir_permissao(&estado, Permissao::ControlarGravacao, "gravar o mix")?;
    let mut audio = estado
        .audio
        .lock()
        .map_err(|e| format!("Áudio bloqueado: {e}"))?;
    audio.gravar_mix(ligar, PathBuf::from(pasta), corte_ms)
}

/// Erro persistente da gravação do mix (AU-A4), se houver: quando a
/// escrita falha (disco cheio, …), o erro fica guardado até o
/// operador o dispensar — a UI mostra-o num banner vermelho.
#[tauri::command]
fn motor_erro_gravacao(estado: State<EstadoApp>) -> Result<Option<String>, String> {
    let audio = estado
        .audio
        .lock()
        .map_err(|e| format!("Áudio bloqueado: {e}"))?;
    Ok(audio.erro_gravacao())
}

/// Limpa o erro persistente da gravação (o operador dispensou o banner).
#[tauri::command]
fn motor_limpar_erro_gravacao(estado: State<EstadoApp>) -> Result<(), String> {
    // B1: dispensar o erro da gravação é uma acção sobre a gravação —
    // exige ControlarGravacao (nº 26), como gravar o mix.
    exigir_permissao(&estado, Permissao::ControlarGravacao, "limpar o erro da gravação")?;
    let audio = estado
        .audio
        .lock()
        .map_err(|e| format!("Áudio bloqueado: {e}"))?;
    audio.limpar_erro_gravacao();
    Ok(())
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
    // Médio (3ª bateria): sem portão, este comando escrevia um WAV
    // numa pasta arbitrária, avançava a fila e registava execuções.
    // Exige AvancarAudio (nº 14), como tocar/parar — é o mesmo
    // "avançar o ar".
    exigir_permissao(&estado, Permissao::AvancarAudio, "renderizar offline")?;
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
/// A1: precisa de sessão com AdicionarInsercoesFila (nº 11).
/// M2: o operador NÃO vem do chamador — é o nome da sessão (ou
/// "sem operador" sem sessão, que aqui nunca acontece porque o
/// portão exige sessão); um parâmetro `operador` vindo da UI seria
/// um nome arbitrário no log de auditoria.
#[tauri::command]
fn registrar_execucao(
    estado: State<EstadoApp>,
    descricao: String,
    origem: String,
) -> Result<String, String> {
    registrar_execucao_interno(&estado, &descricao, &origem)
}

fn registrar_execucao_interno(
    estado: &EstadoApp,
    descricao: &str,
    origem: &str,
) -> Result<String, String> {
    let sessao = exigir_permissao(
        estado,
        Permissao::AdicionarInsercoesFila,
        "registar uma execução manual",
    )?;
    let operador = sessao.operador.nome.clone();
    let agora = radio_core::iso8601_de_epoch(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        -180,
    );
    let entrada = entrada_manual(descricao, &agora, origem_para_origin(origem), &operador);
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.registar_entrada(entrada);
    drop(motor);
    // A3: a execução manual também vai logo para o CSV diário.
    descarregar_log_diario(estado);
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
        .plugin(tauri_plugin_dialog::init())
        .manage(EstadoApp::novo())
        .invoke_handler(tauri::generate_handler![
            motor_carregar_mapa,
            motor_carregar_grade,
            motor_verificar_agendador,
            iniciar_sessao_operador,
            encerrar_sessao_operador,
            sessao_operador,
            listar_operadores,
            alterar_senha_operador,
            criar_operador,
            repor_senha_operador,
            desativar_operador,
            ativar_operador,
            escolher_mapa,
            escolher_pasta,
            sugerir_mapa_do_dia,
            pasta_base_por_omissao,
            preparar_base,
            ler_preferencias,
            guardar_preferencias,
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
            verificar_entrada,
            listar_icones,
            ler_config_layout,
            guardar_config_layout,
            motor_iniciar_audio,
            motor_parar_audio,
            motor_dispositivos,
            motor_gravar_mix,
            motor_erro_gravacao,
            motor_limpar_erro_gravacao,
            motor_renderizar_offline,
            carregar_mapa,
            registrar_execucao,
            versao_core
        ])
        .run(tauri::generate_context!())
        .expect("erro ao correr a aplicação Play It!");
}

#[cfg(test)]
mod tests {
    use super::*;
    use radio_core::operadores::{NivelOperador, Operador};

    fn operador_teste(nome: &str, nivel: NivelOperador) -> Operador {
        Operador {
            id: 1,
            nome: nome.to_string(),
            nivel,
            hash_senha: String::new(),
            ativo: true,
            trocar_senha: false,
        }
    }

    fn estado_com_sessao(nivel: Option<NivelOperador>) -> EstadoApp {
        let estado = EstadoApp::novo();
        if let Some(nivel) = nivel {
            let sessao = Sessao::nova(operador_teste("operador-teste", nivel));
            *estado.sessao.lock().unwrap() = Some(sessao);
        }
        estado
    }

    #[test]
    fn sem_sessao_o_gestor_e_so_de_consulta() {
        let estado = estado_com_sessao(None);
        let erro = exigir_permissao(&estado, Permissao::GerirPastas, "gerir pastas")
            .expect_err("sem sessão devia recusar");
        assert!(
            erro.contains("iniciar sessão"),
            "o erro devia pedir login: {erro}"
        );
        // Sem sessão, o log diz "sem operador".
        assert_eq!(estado.motor.lock().unwrap().operador(), "sem operador");
    }

    #[test]
    fn operador_regista_ficheiros_mas_nao_gere_pastas_nem_edita_registos() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        // Tabela §2 nº 5 (registar ficheiros): permitido ao Operador.
        assert!(
            exigir_permissao(&estado, Permissao::RegistrarArquivos, "registar ficheiros").is_ok()
        );
        // Nº 3 (gerir pastas) e nº 6 (editar registos): só Admin.
        assert!(exigir_permissao(&estado, Permissao::GerirPastas, "gerir pastas").is_err());
        assert!(exigir_permissao(
            &estado,
            Permissao::EditarRegistrosArquivos,
            "editar registos"
        )
        .is_err());
    }

    #[test]
    fn admin_pode_gerir_pastas_e_registos() {
        let estado = estado_com_sessao(Some(NivelOperador::Admin));
        assert!(exigir_permissao(&estado, Permissao::GerirPastas, "gerir pastas").is_ok());
        assert!(exigir_permissao(
            &estado,
            Permissao::EditarRegistrosArquivos,
            "editar registos"
        )
        .is_ok());
    }

    #[test]
    fn visitante_nao_escreve_no_gestor() {
        let estado = estado_com_sessao(Some(NivelOperador::Visitante));
        assert!(exigir_permissao(&estado, Permissao::GerirPastas, "gerir pastas").is_err());
        assert!(
            exigir_permissao(&estado, Permissao::RegistrarArquivos, "registar ficheiros").is_err()
        );
    }

    #[test]
    fn iniciar_sessao_define_o_operador_do_log_e_encerrar_repoe() {
        // Banco em memória: cria o Admin inicial (admin/admin123,
        // com troca obrigatória de senha).
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let estado = EstadoApp::novo();
        let info = iniciar_sessao_com_banco(&estado, &banco, "admin", "admin123")
            .expect("o Admin inicial devia autenticar");
        assert_eq!(info.nome, "admin");
        assert_eq!(info.nivel, "admin");
        assert!(info.trocar_senha, "a senha inicial é temporária");
        assert_eq!(estado.motor.lock().unwrap().operador(), "admin");
        // Senha errada não abre sessão nem muda o operador do log.
        assert!(iniciar_sessao_com_banco(&estado, &banco, "admin", "errada").is_err());
        assert_eq!(estado.motor.lock().unwrap().operador(), "admin");
        // Encerrar repõe "sem operador".
        encerrar_sessao(&estado);
        assert_eq!(estado.motor.lock().unwrap().operador(), "sem operador");
        assert!(estado.sessao.lock().unwrap().is_none());
    }

    #[test]
    fn admin_cria_operador_e_novo_operador_autentica() {
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let estado = estado_com_sessao(Some(NivelOperador::Admin));
        let criado = criar_operador_com_banco(&estado, &banco, "locutor", "senha1", "operador")
            .expect("o Admin devia criar o operador");
        assert_eq!(criado.nome, "locutor");
        assert_eq!(criado.nivel, NivelOperador::Operador);
        assert!(criado.ativo);
        assert!(!criado.trocar_senha);
        // O hash nunca sai do backend.
        assert!(criado.hash_senha.is_empty(), "sem_hash devia apagar o hash");
        let sessao = banco
            .autenticar("locutor", "senha1")
            .expect("o operador criado devia autenticar");
        assert_eq!(sessao.operador.nivel, NivelOperador::Operador);
    }

    #[test]
    fn sem_sessao_e_operador_nao_criam_operadores() {
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let sem_sessao = estado_com_sessao(None);
        let erro = criar_operador_com_banco(&sem_sessao, &banco, "x", "senha1", "operador")
            .expect_err("sem sessão devia recusar");
        assert!(erro.contains("iniciar sessão"), "o erro devia pedir login: {erro}");
        let operador = estado_com_sessao(Some(NivelOperador::Operador));
        let erro = criar_operador_com_banco(&operador, &banco, "x", "senha1", "operador")
            .expect_err("um Operador não devia criar operadores");
        assert!(erro.contains("permissão"), "o erro devia falar de permissão: {erro}");
        // Nada foi criado.
        assert_eq!(banco.listar_operadores().unwrap().len(), 1);
    }

    #[test]
    fn criar_operador_recusa_nome_repetido_senha_curta_e_nivel_invalido() {
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let estado = estado_com_sessao(Some(NivelOperador::Admin));
        criar_operador_com_banco(&estado, &banco, "locutor", "senha1", "operador")
            .expect("primeira criação");
        let erro = criar_operador_com_banco(&estado, &banco, "locutor", "outra1", "operador")
            .expect_err("nome repetido devia recusar");
        assert!(erro.contains("Já existe"), "{erro}");
        let erro = criar_operador_com_banco(&estado, &banco, "novo", "abc", "operador")
            .expect_err("senha com menos de 4 caracteres devia recusar");
        assert!(erro.contains("mínimo 4"), "{erro}");
        let erro = criar_operador_com_banco(&estado, &banco, "novo", "senha1", "chefe")
            .expect_err("nível desconhecido devia recusar");
        assert!(erro.contains("Nível desconhecido"), "{erro}");
    }

    #[test]
    fn admin_repoe_senha_e_operador_troca_no_proximo_login() {
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let estado = estado_com_sessao(Some(NivelOperador::Admin));
        criar_operador_com_banco(&estado, &banco, "locutor", "senha1", "operador")
            .expect("criar o operador");
        repor_senha_com_banco(&estado, &banco, "locutor", "nova99")
            .expect("o Admin devia repor a senha");
        // A senha antiga já não entra; a reposta entra como temporária.
        assert!(banco.autenticar("locutor", "senha1").is_err());
        let sessao = banco
            .autenticar("locutor", "nova99")
            .expect("a senha reposta devia autenticar");
        assert!(sessao.operador.trocar_senha, "a senha reposta é temporária");
        // A troca limpa o sinalizador.
        banco
            .alterar_senha("locutor", "nova99", "definitiva")
            .expect("trocar a senha temporária");
        let sessao = banco
            .autenticar("locutor", "definitiva")
            .expect("a senha definitiva devia autenticar");
        assert!(!sessao.operador.trocar_senha);
    }

    #[test]
    fn repor_senha_recusada_a_quem_nao_e_admin() {
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let admin = estado_com_sessao(Some(NivelOperador::Admin));
        criar_operador_com_banco(&admin, &banco, "locutor", "senha1", "operador")
            .expect("criar o operador");
        let operador = estado_com_sessao(Some(NivelOperador::Operador));
        let erro = repor_senha_com_banco(&operador, &banco, "locutor", "nova99")
            .expect_err("um Operador não devia repor senhas");
        assert!(erro.contains("permissão"), "{erro}");
        assert!(banco.autenticar("locutor", "senha1").is_ok());
    }

    #[test]
    fn admin_desativa_e_reativa_operador() {
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let estado = estado_com_sessao(Some(NivelOperador::Admin));
        criar_operador_com_banco(&estado, &banco, "locutor", "senha1", "visitante")
            .expect("criar o operador");
        definir_ativo_operador_com_banco(&estado, &banco, "locutor", false)
            .expect("o Admin devia desativar");
        let erro = banco
            .autenticar("locutor", "senha1")
            .expect_err("desativado não devia autenticar");
        assert!(erro.contains("desativado"), "{erro}");
        definir_ativo_operador_com_banco(&estado, &banco, "locutor", true)
            .expect("o Admin devia reativar");
        assert!(banco.autenticar("locutor", "senha1").is_ok());
    }

    #[test]
    fn desativar_ultimo_admin_recusado_e_sem_sessao_recusado() {
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let estado = estado_com_sessao(Some(NivelOperador::Admin));
        let erro = definir_ativo_operador_com_banco(&estado, &banco, "admin", false)
            .expect_err("desativar o último admin devia recusar");
        assert!(erro.contains("último administrador"), "{erro}");
        let sem_sessao = estado_com_sessao(None);
        assert!(
            definir_ativo_operador_com_banco(&sem_sessao, &banco, "admin", false).is_err(),
            "sem sessão devia recusar"
        );
    }

    // ── A1: portões do motor ─────────────────────────────────────
    // Os comandos do motor chamam `exigir_permissao` com estas
    // acções; sem sessão ou com sessão Visitante, o backend recusa.
    #[test]
    fn portoes_do_motor_recusam_sem_sessao_e_visitante() {
        let accoes = [
            (Permissao::CarregarMapaDia, "carregar o mapa do dia"),
            (Permissao::AdicionarInsercoesFila, "adicionar à fila"),
            (Permissao::RemoverInsercoesFila, "limpar a fila"),
            (Permissao::ReordenarInsercoesFila, "mover na fila"),
            (Permissao::AvancarAudio, "tocar/pular"),
            (Permissao::DispararSpaces, "disparar os Spaces"),
            (Permissao::TocarAudioDasPastas, "tocar das pastas"),
            (Permissao::TravarLayout, "mudar o layout"),
            (Permissao::ControlarGravacao, "gravar o mix"),
        ];
        let sem_sessao = estado_com_sessao(None);
        let visitante = estado_com_sessao(Some(NivelOperador::Visitante));
        for (acao, descricao) in accoes {
            assert!(
                exigir_permissao(&sem_sessao, acao, descricao).is_err(),
                "sem sessão devia recusar {descricao}"
            );
            assert!(
                exigir_permissao(&visitante, acao, descricao).is_err(),
                "um Visitante devia ser recusado em {descricao}"
            );
        }
        // O Operador pode todas estas acções do ar (tabela §2).
        let operador = estado_com_sessao(Some(NivelOperador::Operador));
        for (acao, descricao) in accoes {
            assert!(
                exigir_permissao(&operador, acao, descricao).is_ok(),
                "um Operador devia poder {descricao}"
            );
        }
    }

    // ── M1: troca de senha obrigatória ───────────────────────────
    fn estado_com_sessao_troca(nivel: NivelOperador) -> EstadoApp {
        let estado = EstadoApp::novo();
        let mut operador = operador_teste("operador-teste", nivel);
        operador.trocar_senha = true;
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador));
        estado
    }

    #[test]
    fn trocar_senha_obrigatoria_bloqueia_tudo_menos_a_troca() {
        let estado = estado_com_sessao_troca(NivelOperador::Operador);
        let erro = exigir_permissao(&estado, Permissao::AvancarAudio, "tocar")
            .expect_err("com senha temporária devia recusar");
        assert!(erro.contains("trocar a senha"), "{erro}");
        assert!(
            exigir_permissao(&estado, Permissao::CarregarMapaDia, "carregar o mapa").is_err(),
            "com senha temporária nem carregar o mapa é permitido"
        );
        // A troca limpa o sinalizador na sessão do backend (M1):
        // sem isto, o operador ficava bloqueado até ao próximo login.
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        criar_operador_com_banco(&estado_com_sessao(Some(NivelOperador::Admin)), &banco, "locutor", "senha1", "operador")
            .expect("criar o operador");
        repor_senha_com_banco(&estado_com_sessao(Some(NivelOperador::Admin)), &banco, "locutor", "temp99")
            .expect("repor a senha");
        let estado_locutor = EstadoApp::novo();
        iniciar_sessao_com_banco(&estado_locutor, &banco, "locutor", "temp99")
            .expect("login com a senha temporária");
        assert!(
            exigir_permissao(&estado_locutor, Permissao::AvancarAudio, "tocar").is_err(),
            "antes da troca, tudo bloqueado"
        );
        alterar_senha_operador_com_banco(&estado_locutor, &banco, "locutor", "temp99", "definitiva")
            .expect("a troca da própria senha");
        assert!(
            !estado_locutor.sessao.lock().unwrap().as_ref().unwrap().operador.trocar_senha,
            "a sessão reconstruída já não tem trocar_senha"
        );
        assert!(
            exigir_permissao(&estado_locutor, Permissao::AvancarAudio, "tocar").is_ok(),
            "depois da troca, o operador opera"
        );
    }

    // ── M2: operador da sessão ───────────────────────────────────
    #[test]
    fn registrar_execucao_usa_o_operador_da_sessao() {
        let estado = EstadoApp::novo();
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "locutor",
            NivelOperador::Operador,
        )));
        registrar_execucao_interno(&estado, "Vinheta X", "programado")
            .expect("o Operador devia registar");
        let log = estado.motor.lock().unwrap().log().clone();
        let ultima = log.entries.last().expect("devia haver uma entrada");
        assert_eq!(ultima.operator, "locutor");
        assert_eq!(ultima.title_snapshot, "Vinheta X");
        // Sem sessão, o comando é recusado (não há nome a inventar).
        let sem_sessao = EstadoApp::novo();
        assert!(registrar_execucao_interno(&sem_sessao, "Vinheta Y", "programado").is_err());
    }

    // ── A3: log diário em disco ──────────────────────────────────
    #[test]
    fn log_diario_sobrevive_a_reinicio_sem_duplicar() {
        use radio_core::QueueOrigin;
        let base = std::env::temp_dir()
            .join(format!("playit-log-diario-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("criar pasta de teste");
        let caminho = base.join("Logs").join("log-2026-12-08.csv");
        // Primeira sessão: 2 entradas, flush, CSV com 3 linhas.
        let estado = EstadoApp::novo();
        *estado.pasta_base.lock().unwrap() = Some(base.clone());
        {
            let mut motor = estado.motor.lock().unwrap();
            motor.registar_entrada(entrada_manual(
                "0001-negativa",
                "2026-12-08T06:00:00-03:00",
                QueueOrigin::Programado,
                "locutor",
            ));
            motor.registar_entrada(entrada_manual(
                "0055 - Cliente X",
                "2026-12-08T06:05:00-03:00",
                QueueOrigin::Programado,
                "locutor",
            ));
        }
        descarregar_log_diario(&estado);
        let texto = std::fs::read_to_string(&caminho).expect("o CSV do dia devia existir");
        assert_eq!(texto.lines().count(), 3, "cabeçalho + 2 entradas:\n{texto}");
        assert!(texto.contains("0001-negativa"));
        // Segundo flush sem entradas novas: nada muda.
        descarregar_log_diario(&estado);
        assert_eq!(std::fs::read_to_string(&caminho).unwrap().lines().count(), 3);
        // Reinício REAL a meio do dia (A3, 3ª bateria): motor recriado
        // — `EstadoApp::novo()`, log em memória VAZIO e contador a
        // zero — com o CSV pré-existente no disco. O teste antigo só
        // repunha os contadores no mesmo motor (o log em memória
        // continuava com as 2 entradas) e não apanhou o bug: o salto
        // antigo descartava a entrada nova.
        let estado2 = EstadoApp::novo();
        *estado2.pasta_base.lock().unwrap() = Some(base.clone());
        descarregar_log_diario(&estado2);
        assert_eq!(
            std::fs::read_to_string(&caminho).unwrap().lines().count(),
            3,
            "reinício sem entradas novas não escreve nada"
        );
        // Uma entrada nova depois do reinício: só ela é anexada, sem
        // duplicar as antigas.
        {
            let mut motor = estado2.motor.lock().unwrap();
            motor.registar_entrada(entrada_manual(
                "0002-positiva",
                "2026-12-08T06:10:00-03:00",
                QueueOrigin::Programado,
                "locutor",
            ));
        }
        descarregar_log_diario(&estado2);
        let texto = std::fs::read_to_string(&caminho).unwrap();
        assert_eq!(texto.lines().count(), 4, "cabeçalho + 3 entradas:\n{texto}");
        assert!(texto.contains("0002-positiva"));
        assert_eq!(texto.matches("0001-negativa").count(), 1, "sem duplicar");
        assert_eq!(texto.matches("0055 - Cliente X").count(), 1, "sem duplicar");
        let _ = std::fs::remove_dir_all(&base);
    }

    // ── NF-A2 (3ª bateria): o mapa do dia semeia/guarda a sequência ─
    #[test]
    fn carregar_mapa_continua_a_grade_sequencial_entre_cargas() {
        // Base real em disco: 4 músicas (cópias do WAV de teste, 2 s)
        // e uma grade sequencial de 10 min (10 itens por carga).
        let base = std::env::temp_dir()
            .join(format!("playit-mapa-sequencial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musicas = base.join("Musicas");
        std::fs::create_dir_all(&musicas).expect("criar Musicas");
        let origem = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        for nome in ["a", "b", "c", "d"] {
            std::fs::copy(&origem, musicas.join(format!("{nome}.wav")))
                .expect("copiar música de teste");
        }
        let grades = base.join("Grades");
        std::fs::create_dir_all(&grades).expect("criar Grades");
        std::fs::write(
            grades.join("grade.txt"),
            "BLOCO 06:00-06:10 | PASTA=Musicas | REGRA=sequencial\n",
        )
        .expect("escrever grade");
        let mapas = base.join("Mapas");
        std::fs::create_dir_all(&mapas).expect("criar Mapas");
        let caminho_mapa = mapas.join("mapa.txt");
        std::fs::write(&caminho_mapa, "06:00 VH\n").expect("escrever mapa");
        let base_txt = base.to_string_lossy().into_owned();
        let mapa_txt = caminho_mapa.to_string_lossy().into_owned();

        let estado = EstadoApp::novo();
        // 1ª carga (resolver novo, semeado do ficheiro — vazio):
        // começa no primeiro ficheiro.
        let (motor1, _) = motor_carregar_mapa_interno(
            &estado,
            None,
            mapa_txt.clone(),
            base_txt.clone(),
            Some(true),
        )
        .expect("1ª carga do mapa");
        let _ = motor1;
        let titulos1: Vec<String> = estado
            .motor
            .lock()
            .unwrap()
            .estado()
            .fila
            .iter()
            .map(|i| i.titulo.clone())
            .collect();
        assert!(!titulos1.is_empty(), "a grade devia encher a fila");
        assert_eq!(titulos1[0], "a", "a 1ª carga começa no 1º ficheiro");
        let n1 = titulos1.len();
        // O ficheiro persistente guarda o contador avançado.
        assert!(
            base.join("playit-sequencial.json").is_file(),
            "guardar_sequencial devia escrever o ficheiro"
        );
        // 2ª carga (resolver NOVO, como no arranque/virar do dia):
        // continua de onde a 1ª parou, não recomeça.
        let _ = motor_carregar_mapa_interno(
            &estado,
            None,
            mapa_txt,
            base_txt,
            Some(true),
        )
        .expect("2ª carga do mapa");
        let titulos: Vec<String> = estado
            .motor
            .lock()
            .unwrap()
            .estado()
            .fila
            .iter()
            .map(|i| i.titulo.clone())
            .collect();
        assert!(titulos.len() > n1, "a 2ª carga acrescenta itens");
        let ciclo = ["a", "b", "c", "d"];
        let esperado = ciclo[n1 % 4];
        assert_eq!(
            titulos[n1], esperado,
            "a 2ª carga continua (índice {n1} % 4), não recomeça"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
