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
    Clock, ConfigPreEscuta, EngineConfig, EstadoMotor, EstadoPreEscuta, FicheiroRegistado,
    FsFileStore, GradeBlock, ItemResolvido, MapEntry, Pastas, PlayoutEngine, QueueItemKind,
    QueueOrigin, RegistroCodigos, RegistroFicheiros, RelogioSistema, Resolver,
    NOME_FICHEIRO_REGISTO,
};
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;

pub mod agendador;
pub mod audio;
pub mod mapa_dia;
pub mod registrar;
pub mod rodizio;

use audio::{entrada_manual, DecodificadorComFallback, RuntimeAudio, RuntimePreEscuta};

/// Estado partilhado da app. O motor é `Arc<Mutex<…>>` porque a
/// thread produtora de áudio o usa ao mesmo tempo que os comandos
/// Tauri; a UI lê `estado()` a ~1 Hz.
pub struct EstadoApp {
    motor: Arc<Mutex<PlayoutEngine>>,
    pastas: Mutex<Option<Pastas>>,
    registro: Mutex<RegistroCodigos>,
    pasta_base: Mutex<Option<PathBuf>>,
    audio: Mutex<RuntimeAudio>,
    /// Pré-escuta (CUE, P0-6): canal separado do ar — outro anel,
    /// outro dispositivo, outra thread. Nunca toca no motor.
    pre_escuta: Mutex<RuntimePreEscuta>,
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
        Self::novo_com_relogio(Box::new(RelogioSistema::default()))
    }

    /// Estado com um relógio injectado (testes: relógio fixo para o
    /// teste não depender da hora a que corre).
    fn novo_com_relogio(relogio: Box<dyn Clock>) -> Self {
        let motor = PlayoutEngine::novo(
            EngineConfig::default(),
            Box::new(DecodificadorComFallback),
            relogio,
        );
        Self {
            motor: Arc::new(Mutex::new(motor)),
            pastas: Mutex::new(None),
            registro: Mutex::new(RegistroCodigos::padrao()),
            pasta_base: Mutex::new(None),
            audio: Mutex::new(RuntimeAudio::novo()),
            pre_escuta: Mutex::new(RuntimePreEscuta::novo()),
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
        // Pausa manual (item 2 do feedback v0.1.0): só existe por
        // inserção manual (Spaces/fila); nunca vem do mapa `.txt`.
        "pausa" => Ok(QueueItemKind::Pausa),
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

/// Liga o registo central de ficheiros ao motor (H12): as entradas
/// do log passam a trazer o `sha256_snapshot` e o `artist_snapshot`
/// do ficheiro quando tocou (o hash e as etiquetas ID3 guardados no
/// registo — as etiquetas são lidas no momento do registo, ver
/// `registrar.rs`), para o relatório poder assinalar "ficheiro
/// alterado desde o cadastro" e mostrar o artista. Chama-se sempre
/// que o registo é (re)carregado ou muda — ao preparar a base, ao
/// verificar a Entrada, ao importar sidecars e ao guardar/remover/
/// registar um ficheiro. Sem isto, o SHA e o artista do log ficam
/// vazios (o artista cai então para o cadastro de faixas, se ligado
/// por `definir_cadastro_faixas` — que o Play It! não pode ligar:
/// não há cadastro de faixas (ID3) nesta app).
fn ligar_registro_ao_motor(estado: &EstadoApp, registros: &RegistroFicheiros) {
    if let Ok(mut motor) = estado.motor.lock() {
        motor.definir_registro_ficheiros(registros.clone());
    }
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
    let pastas =
        Pastas::carregar_de_ficheiro(base).unwrap_or_else(|_| Pastas::nova(base.to_path_buf()));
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
    // H12: o motor passa a conhecer o registo — o log traz o SHA-256
    // do ficheiro quando tocou.
    ligar_registro_ao_motor(estado, &registros);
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

/// Duas pastas base são a mesma? Compara pela forma canónica
/// (resolve `.`, `..` e links) e, se a canonização falhar (pasta
/// ainda sem existir), pela igualdade directa.
fn mesma_pasta_base(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

/// Base persistida para a via do SISTEMA (D1-R3-1): a base em
/// memória (preparada por uma carga anterior — é a escolha mais
/// recente do operador) vence; sem ela, a base guardada nas
/// preferências (`playit-preferencias.json`). `None` = nenhuma base
/// conhecida (primeiro arranque) — aí qualquer base é aceite e a
/// carga guarda-a nas preferências.
fn base_persistida_sistema(estado: &EstadoApp, app: Option<&tauri::AppHandle>) -> Option<PathBuf> {
    if let Ok(base) = estado.pasta_base.lock() {
        if let Some(base) = base.clone() {
            return Some(base);
        }
    }
    app.and_then(|a| ler_preferencias_arquivo(a).pasta_base)
        .map(PathBuf::from)
}

/// Valida a pasta base pedida à via do SISTEMA (D1-R3-1): tem de
/// ser a base persistida — um chamador não pode reapontar a
/// estação para outra pasta pelo comando de sistema. Sem base
/// persistida (primeiro arranque), aceita-se a pedida. Devolve a
/// base como `PathBuf`.
fn validar_pasta_base_sistema(
    estado: &EstadoApp,
    app: Option<&tauri::AppHandle>,
    pasta_base: &str,
) -> Result<PathBuf, String> {
    let base = PathBuf::from(pasta_base);
    if let Some(persistida) = base_persistida_sistema(estado, app) {
        if !mesma_pasta_base(&base, &persistida) {
            return Err(format!(
                "A pasta base \"{pasta_base}\" não é a pasta base guardada ({}). \
                 A via do sistema só carrega o mapa do dia da pasta base da rádio — \
                 para mudar de pasta base, inicie sessão e use «Carregar mapa».",
                persistida.display()
            ));
        }
    }
    Ok(base)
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
    let Some(base) = estado.pasta_base.lock().ok().and_then(|b| b.clone()) else {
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
        eprintln!(
            "play-it: log diário: não foi possível criar {}: {erro}",
            dir_logs.display()
        );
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
fn anexar_entradas_log(
    caminho: &Path,
    entradas: &[radio_core::PlayLogEntry],
) -> Result<(), String> {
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
    let base = estado.pasta_base.lock().ok().and_then(|b| b.clone());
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
    // H17: com o mesmo resolvedor fresco, re-resolver os marcadores
    // sem ficheiro da fila — o spot registado depois da carga entra
    // sem recarregar o mapa (a reposição da grade é o outro tique
    // onde o resolvedor já existe).
    resolver_marcadores(estado, &mut resolver);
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

/// Re-resolve os marcadores sem ficheiro da fila com um resolvedor
/// fresco (H17, 2.ª ronda): o spot registado depois da carga do
/// mapa entra na fila sem recarregar o mapa. Devolve quantos
/// marcadores se resolveram. Best-effort — o motor bloqueado não
/// falha o tique nem a verificação da Entrada.
fn resolver_marcadores(estado: &EstadoApp, resolver: &mut Resolver) -> usize {
    match estado.motor.lock() {
        Ok(mut motor) => motor.resolver_itens_sem_ficheiro(resolver),
        Err(_) => 0,
    }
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
/// Exige uma permissão para uma acção (`descricao`): sem sessão,
/// com senha temporária por trocar ou sem a permissão, recusa-se
/// com uma mensagem explicativa. O1-R4-1: a sessão e a permissão
/// são verificadas sobre UM SÓ instantâneo da sessão (o chamador
/// tranca uma vez) — ler `tem_sessao` num lock e voltar a trancar
/// para o portão deixava um login de Visitante cair no meio e a
/// carga passar sem portão.
fn exigir_permissao_em(
    sessao: &Option<Sessao>,
    acao: Permissao,
    descricao: &str,
) -> Result<Sessao, String> {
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

fn exigir_permissao(
    estado: &EstadoApp,
    acao: Permissao,
    descricao: &str,
) -> Result<Sessao, String> {
    let sessao = estado
        .sessao
        .lock()
        .map_err(|e| format!("Sessão bloqueada: {e}"))?;
    exigir_permissao_em(&sessao, acao, descricao)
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

/// Operadores do banco local, sem o hash da senha (para a gestão
/// de operadores do Admin). H20: só Admin (GerirOperadores) — a
/// lista expõe quem ainda está com senha temporária (oráculo de "a
/// senha inicial ainda funciona"), por isso a tela de login NÃO a
/// usa: o operador digita o nome à mão.
#[tauri::command]
fn listar_operadores(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
) -> Result<Vec<radio_core::operadores::Operador>, String> {
    let banco = BancoOperadores::abrir(&caminho_banco_operadores(&app)?)?;
    listar_operadores_interno(&estado, &banco)
}

/// Corpo de `listar_operadores` sem o invólucro Tauri (para os
/// testes).
fn listar_operadores_interno(
    estado: &EstadoApp,
    banco: &BancoOperadores,
) -> Result<Vec<radio_core::operadores::Operador>, String> {
    exigir_permissao(estado, Permissao::GerirOperadores, "listar os operadores")?;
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
) -> Result<(EstadoMotor, Vec<String>), String> {
    motor_carregar_mapa_interno(&estado, Some(&app), caminho_mapa, pasta_base)
}

/// Carrega o mapa do dia actual pela via do SISTEMA (O3-N1, 2.ª
/// ronda): é o arranque e a virada do dia. NÃO exige sessão de
/// operador quando não há sessão — e NÃO aceita um caminho
/// arbitrário — só o mapa do dia actual, sugerido pela ordem de
/// busca. D1-R3-1 (3.ª ronda): COM sessão activa, a via do sistema
/// exige `CarregarMapaDia` — um Visitante com JS não pode forçar o
/// recarregamento do mapa — e a pasta base tem de ser a base
/// persistida. Os comandos vindos da UI (`motor_carregar_mapa` com
/// caminho arbitrário, `motor_carregar_grade`, `preparar_base`)
/// MANTÊM o portão `CarregarMapaDia` (um Visitante continua
/// bloqueado neles).
/// Devolve (estado, avisos, caminho efectivo do mapa carregado).
#[tauri::command]
fn motor_carregar_mapa_do_dia_sistema(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    pasta_base: String,
) -> Result<(EstadoMotor, Vec<String>, String), String> {
    carregar_mapa_do_dia_sistema_interno(&estado, Some(&app), pasta_base)
}

/// Corpo de `motor_carregar_mapa` sem o invólucro Tauri (para os
/// testes): `app` é `None` nos testes (sem preferências guardadas).
/// Data (ano, mês, dia) do nome de um ficheiro
/// `comercial-AAAA-MM-DD.txt`, ou `None` quando o nome não segue
/// esse formato.
fn data_de_ficheiro_comercial(caminho: &Path) -> Option<(i32, u32, u32)> {
    let nome = caminho.file_name()?.to_string_lossy();
    let resto = nome.strip_prefix("comercial-")?.strip_suffix(".txt")?;
    let mut partes = resto.split('-');
    let ano: i32 = partes.next()?.parse().ok()?;
    let mes: u32 = partes.next()?.parse().ok()?;
    let dia: u32 = partes.next()?.parse().ok()?;
    if partes.next().is_some() || !(1..=12).contains(&mes) || !(1..=31).contains(&dia) {
        return None;
    }
    Some((ano, mes, dia))
}

/// Data (ano, mês, dia) do mapa do dia a partir do nome do ficheiro
/// escolhido (O2-N3, 2.ª ronda): `AAAA-MM-DD*.txt` tira a data do
/// nome; `DD.txt` tira o dia do mês corrente; qualquer outro nome
/// (`mapa.txt`, `ter.txt`, ...) vale a data corrente da emissora —
/// é o mapa do dia que está a ser carregado. Devolve `None` só
/// quando o nome não tem extensão `.txt` (não devia acontecer: o
/// seletor só mostra `.txt`).
fn data_do_mapa(caminho: &Path) -> Option<(i32, u32, u32)> {
    let nome = caminho.file_name()?.to_string_lossy();
    let base = nome.strip_suffix(".txt")?;
    let (ano, mes, dia, _, _, _) = mapa_dia::data_hora_emissora(agora_epoch());
    let mut partes = base.split('-');
    if let (Some(ano_txt), Some(mes_txt), Some(dia_txt)) =
        (partes.next(), partes.next(), partes.next())
    {
        if ano_txt.len() == 4 {
            if let (Ok(a), Ok(m), Ok(d)) = (
                ano_txt.parse::<i32>(),
                mes_txt.parse::<u32>(),
                dia_txt.parse::<u32>(),
            ) {
                if (1..=12).contains(&m) && (1..=31).contains(&d) {
                    return Some((a, m, d));
                }
            }
        }
    }
    // `DD.txt`: dia do mês corrente.
    if let Ok(d) = base.parse::<u32>() {
        if (1..=31).contains(&d) {
            return Some((ano, mes, d));
        }
    }
    Some((ano, mes, dia))
}

/// Dois caminhos apontam para o mesmo ficheiro? Compara primeiro
/// pela forma canónica (resolve `.`, `..` e links) e, se a
/// canonização falhar, pela igualdade directa.
fn mesmo_ficheiro(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

/// Lê o mapa a carregar (C7 — fusão OPEC ao carregar): um
/// `comercial-AAAA-MM-DD.txt` nunca vai ao ar sozinho.
///
/// Quando o caminho é um comercial órfão, fundem-se os comerciais
/// no mapa do dia principal com `mapa_dia::ler_mapa_do_dia_fundido`
/// e devolve-se o caminho do principal com o texto fundido. Sem
/// principal, o comercial vai sozinho (último recurso — o texto já
/// foi lido pela fusão). Sem data válida no nome, ou se a fusão não
/// devolver nada (ex.: principal ilegível), lê-se o ficheiro como
/// antes — a carga nunca falha por causa da fusão.
///
/// O2-N3 (2.ª ronda): carregar o mapa PRINCIPAL directo também
/// funde o `comercial-AAAA-MM-DD.txt` órfão ao lado — antes, a
/// fusão só disparava quando o caminho escolhido ERA o ficheiro
/// comercial, e os comerciais programados sumiam do ar em
/// silêncio. A fusão só vale quando o ficheiro escolhido É o mapa
/// do dia principal para a sua data (compara-se com o principal da
/// ordem de busca): um mapa especial ou de outro dia, escolhido à
/// mão, não herda os comerciais do dia corrente.
///
/// Devolve `(caminho_efectivo, conteudo, fundido)`: `fundido` é
/// `true` quando os comerciais foram fundidos num mapa principal.
fn ler_mapa_para_carregar(caminho_mapa: &str) -> Result<(PathBuf, String, bool), String> {
    let caminho = PathBuf::from(caminho_mapa);
    if let Some((ano, mes, dia)) = data_de_ficheiro_comercial(&caminho) {
        if let Some(pasta_mapas) = caminho.parent().map(|p| p.to_path_buf()) {
            let dia_semana = mapa_dia::dia_semana_pt(ano, mes, dia);
            if let Some((principal, texto)) =
                mapa_dia::ler_mapa_do_dia_fundido(&pasta_mapas, ano, mes, dia, dia_semana)
            {
                if principal != caminho {
                    return Ok((principal, texto, true));
                }
                return Ok((caminho, texto, false));
            }
        }
    }
    // O2-N3: o principal directo funde o comercial órfão ao lado.
    if caminho.is_file() {
        if let Some(pasta_mapas) = caminho.parent().map(|p| p.to_path_buf()) {
            if let Some((ano, mes, dia)) = data_do_mapa(&caminho) {
                let dia_semana = mapa_dia::dia_semana_pt(ano, mes, dia);
                if let Some((principal, texto)) =
                    mapa_dia::ler_mapa_do_dia_fundido(&pasta_mapas, ano, mes, dia, dia_semana)
                {
                    if mesmo_ficheiro(&principal, &caminho) {
                        let fundido =
                            mapa_dia::caminho_comercial_do_dia(&pasta_mapas, ano, mes, dia)
                                .is_file();
                        return Ok((principal, texto, fundido));
                    }
                }
            }
        }
    }
    let conteudo = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("Não foi possível ler o mapa \"{caminho_mapa}\": {e}"))?;
    Ok((caminho, conteudo, false))
}

/// Quem pede a carga do mapa do dia — decide o portão e a limpeza
/// da fila (O3-N1 + O1-N1, 2.ª ronda). Há UM caminho canónico de
/// carga (`carregar_mapa_com_modo`); o que muda é o modo.
enum ModoCargaMapa {
    /// Carga pedida pelo operador ("Carregar mapa", "Actualizar
    /// fila"): exige sessão com `CarregarMapaDia` (nº 10) e
    /// SUBSTITUI a fila (`limpar_fila`, H16 — com confirmação na
    /// UI). É o único modo que aceita um caminho arbitrário.
    Manual,
    /// Carga da máquina (arranque e virada do dia): NÃO exige
    /// sessão quando não há sessão — a estação tem de arrancar e
    /// virar o dia sem operador — e PRESERVA os itens manuais e as
    /// pausas em espera (`limpar_fila_preservando_manuais`, O1-N1).
    /// Só carrega o mapa do dia actual, sugerido pela ordem de
    /// busca: o chamador nunca escolhe um caminho, por isso não há
    /// nada aqui para um Visitante com JS abusar. D1-R3-1: COM
    /// sessão activa, a via do sistema exige `CarregarMapaDia` e a
    /// pasta base tem de ser a base persistida (ver
    /// `carregar_mapa_do_dia_sistema_interno`). D3-R4-1: a VIRADA
    /// fica isenta desse portão — com a virada devida, a carga
    /// corre mesmo com sessão sem `CarregarMapaDia` (a virada é um
    /// evento de sistema, não uma acção de utilizador).
    Sistema,
}

/// Corpo de `motor_carregar_mapa` sem o invólucro Tauri (para os
/// testes): `app` é `None` nos testes (sem preferências guardadas).
/// É a via MANUAL (`ModoCargaMapa::Manual`): com portão e com
/// substituição total da fila.
fn motor_carregar_mapa_interno(
    estado: &EstadoApp,
    app: Option<&tauri::AppHandle>,
    caminho_mapa: String,
    pasta_base: String,
) -> Result<(EstadoMotor, Vec<String>), String> {
    carregar_mapa_com_modo(estado, app, caminho_mapa, pasta_base, ModoCargaMapa::Manual)
}

/// D3-R4-1: `true` quando a virada do dia está mesmo devida — o
/// MESMO predicado que o tique da UI usa (`motor_verificar_agendador`
/// → `precisa_trocar_dia`): a agenda é de outro dia e o bloco
/// noturno já terminou. É uma leitura pura do motor (sem
/// `verificar_agendador`, que avança blocos) — a data da agenda só
/// muda numa carga de mapa e o bloco noturno é função da agenda e
/// do relógio, por isso o valor é o mesmo que o tique acabou de
/// ler. Sem agenda, nunca há virada devida (o arranque não é uma
/// virada).
fn virada_devida(estado: &EstadoApp) -> bool {
    let (agenda_data, em_noturno) = match estado.motor.lock() {
        Ok(motor) => (
            motor.agenda().map(|a| a.date.clone()),
            motor.em_bloco_noturno(),
        ),
        Err(_) => return false,
    };
    agendador::precisa_trocar_dia(
        agenda_data.as_deref(),
        em_noturno,
        &agendador::data_corrente_emissora(),
    )
}

/// Carga do mapa do dia pela via do SISTEMA (O3-N1, 2.ª ronda):
/// arranque e virada do dia. Não exige sessão de operador quando
/// não há sessão e só carrega o mapa do dia actual (ordem de busca
/// em `mapa_dia.rs`): o chamador NÃO escolhe um caminho arbitrário.
/// A fila é limpa com `limpar_fila_preservando_manuais` (O1-N1).
/// Devolve (estado, avisos, caminho efectivo do mapa carregado).
/// Sem mapa para o dia, devolve erro explicativo (a UI pede o mapa
/// ao operador).
/// D1-R3-1 (3.ª ronda): a via do sistema é para "sem operador" —
/// com sessão activa, exige `CarregarMapaDia` (um Visitante com JS
/// não força o recarregamento do mapa) e a pasta base tem de ser a
/// base persistida (não se reaponta a estação por aqui).
/// D3-R4-1 (4.ª ronda): a VIRADA fica ISENTA do portão — é um
/// evento de sistema, não uma acção de utilizador: com sessão
/// activa e a virada devida (ver `virada_devida`), a carga corre
/// mesmo sem `CarregarMapaDia`. A isenção é decidida NO BACKEND,
/// pelo predicado da virada — nenhum booleano vindo do cliente: um
/// Visitante com JS que chame o comando fora da virada continua a
/// ser recusado, e a pasta base continua validada contra a
/// persistida. `ModoCargaMapa::Sistema` mantém um único chamador
/// de produção (esta função).
fn carregar_mapa_do_dia_sistema_interno(
    estado: &EstadoApp,
    app: Option<&tauri::AppHandle>,
    pasta_base: String,
) -> Result<(EstadoMotor, Vec<String>, String), String> {
    // (O1-R4-1: a sessão é lida UMA vez, sob um só lock, e o
    // portão verifica-se sobre esse instantâneo — o `Mutex` não é
    // reentrante e voltar a trancar dentro de `exigir_permissao`
    // deixava um login cair entre as duas leituras.)
    let sessao = match estado.sessao.lock() {
        Ok(sessao) => sessao.clone(),
        Err(e) => return Err(format!("Sessão bloqueada: {e}")),
    };
    // D3-R4-1: com sessão activa, o portão só se aplica quando NÃO
    // há virada devida — na virada, a carga do sistema corre mesmo
    // com Visitante (ou senha temporária): a grade do dia novo tem
    // de entrar no ar independentemente de quem estiver com sessão
    // activa. Sem sessão, corre como antes.
    if sessao.is_some() && !virada_devida(estado) {
        exigir_permissao_em(
            &sessao,
            Permissao::CarregarMapaDia,
            "carregar o mapa do dia pela via do sistema",
        )?;
    }
    let base = validar_pasta_base_sistema(estado, app, &pasta_base)?;
    let caminho = sugerir_mapa_do_dia_interno(&base).ok_or_else(|| {
        "Nenhum mapa do dia encontrado em Mapas/ — use «Carregar mapa» para escolher o ficheiro .txt do dia."
            .to_string()
    })?;
    let (estado_motor, avisos) = carregar_mapa_com_modo(
        estado,
        app,
        caminho.clone(),
        pasta_base,
        ModoCargaMapa::Sistema,
    )?;
    Ok((estado_motor, avisos, caminho))
}

/// Carga canónica do mapa do dia (manual ou de sistema): lê o mapa
/// (com fusão do comercial órfão, C7/O2-N3), prepara a base,
/// define a agenda e enche a fila. O portão e a limpeza da fila
/// dependem do modo — ver `ModoCargaMapa`.
fn carregar_mapa_com_modo(
    estado: &EstadoApp,
    app: Option<&tauri::AppHandle>,
    caminho_mapa: String,
    pasta_base: String,
    modo: ModoCargaMapa,
) -> Result<(EstadoMotor, Vec<String>), String> {
    match modo {
        // H18: carregar o mapa do dia precisa SEMPRE de sessão com
        // CarregarMapaDia (nº 10) — o portão NÃO pode depender de
        // um booleano vindo do cliente (`automatico`): um Visitante
        // com execução de JS no WebView carregava outro mapa no ar.
        ModoCargaMapa::Manual => {
            exigir_permissao(estado, Permissao::CarregarMapaDia, "carregar o mapa do dia")?;
        }
        // O3-N1: a carga da máquina NÃO passa pelo portão quando
        // não há sessão — o arranque e a virada do dia têm de
        // correr sem sessão de operador (a sessão vive só enquanto
        // a app está aberta; um reinício nocturno deixava a estação
        // sem mapa do dia). D1-R3-1: o portão vive em
        // `carregar_mapa_do_dia_sistema_interno` — com sessão
        // activa sem `CarregarMapaDia`, a via do sistema recusa-se
        // antes de chegar aqui. Não há risco de bypass por esta
        // via: este modo não aceita caminho arbitrário (só o mapa
        // do dia actual) e a pasta base é validada contra a base
        // persistida.
        ModoCargaMapa::Sistema => {}
    }
    let base = PathBuf::from(&pasta_base);
    // C7: um `comercial-*` nunca substitui o mapa principal sozinho
    // — ver `ler_mapa_para_carregar`.
    let (caminho, conteudo, fundido) = ler_mapa_para_carregar(&caminho_mapa)?;

    // Pastas, registro de códigos e cadastros — partilhado com
    // `preparar_base`, para os Spaces não dependerem do mapa.
    let preparada = preparar_base_interno(estado, &base)?;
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
    // C7: dizer ao operador que os comerciais foram fundidos — o
    // mapa carregado é o principal, não o comercial sozinho.
    if fundido {
        if let Some(nome) = PathBuf::from(&caminho_mapa)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        {
            avisos.push(format!(
                "Mapa do dia: os comerciais de \"{nome}\" foram fundidos no mapa principal."
            ));
        }
    }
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
                        format!(
                            ", {} {}",
                            itens_fixos.len(),
                            if itens_fixos.len() == 1 {
                                "item fixo"
                            } else {
                                "itens fixos"
                            }
                        )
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
        // H16 (manual): "Carregar mapa" SUBSTITUI a fila — antes,
        // cada carga acrescentava itens (`carregar_mapa` só faz
        // `push_back`) e recarregar duplicava a fila. Limpa-se
        // primeiro (o item no ar não é tocado; itens de blocos
        // LOCKED ficam, como no `limpar_fila` — o motor regista
        // cada saída no log).
        // O1-N1 (sistema): a virada automática NÃO substitui a
        // fila — preserva os itens manuais e as pausas em espera
        // (e os LOCKED) e só descarta a programação do dia
        // anterior, com o motivo "removido na virada automática
        // do dia" (nunca "pelo operador") e um aviso em
        // `avisos_agenda` quando preserva itens.
        match modo {
            ModoCargaMapa::Manual => motor.limpar_fila(),
            ModoCargaMapa::Sistema => motor.limpar_fila_preservando_manuais(),
        }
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
    // C7: guarda-se o mapa EFECTIVO (o principal, quando houve
    // fusão) — não o comercial órfão.
    if let Some(app) = app {
        let _ = guardar_preferencias_arquivo(
            app,
            &Preferencias {
                ultimo_mapa: Some(caminho.to_string_lossy().into_owned()),
                pasta_base: Some(pasta_base.clone()),
            },
        );
    }
    // A3: as entradas do mapa carregado (saltos por hora passada,
    // avisos) vão logo para o CSV diário.
    descarregar_log_diario(estado);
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
) -> Result<(EstadoMotor, Vec<String>, usize), String> {
    motor_carregar_grade_interno(&estado, caminho_grade, pasta_base)
}

/// Corpo de `motor_carregar_grade` sem o invólucro Tauri (para os
/// testes).
fn motor_carregar_grade_interno(
    estado: &EstadoApp,
    caminho_grade: String,
    pasta_base: String,
) -> Result<(EstadoMotor, Vec<String>, usize), String> {
    // H18: como `motor_carregar_mapa` — o portão é sempre verificado
    // no backend, sem bypass por booleano do cliente.
    exigir_permissao(
        estado,
        Permissao::CarregarMapaDia,
        "carregar a grade do dia",
    )?;
    let base = PathBuf::from(&pasta_base);
    let preparada = preparar_base_interno(estado, &base)?;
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
            format!(
                ", {} {}",
                itens_fixos.len(),
                if itens_fixos.len() == 1 {
                    "item fixo"
                } else {
                    "itens fixos"
                }
            )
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
fn preparar_base(estado: State<EstadoApp>, pasta_base: String) -> Result<PreparacaoBase, String> {
    preparar_base_com_portao(&estado, pasta_base)
}

/// Corpo de `preparar_base` sem o invólucro Tauri (para os testes).
fn preparar_base_com_portao(
    estado: &EstadoApp,
    pasta_base: String,
) -> Result<PreparacaoBase, String> {
    // H18: como `motor_carregar_mapa` — preparar a base precisa
    // sempre de sessão com CarregarMapaDia (nº 10); o arranque
    // automático NÃO passa por aqui — a carga do sistema (O3-N1)
    // prepara a base por dentro, sem sessão.
    exigir_permissao(estado, Permissao::CarregarMapaDia, "preparar a pasta base")?;
    let base = PathBuf::from(&pasta_base);
    let preparada = preparar_base_interno(estado, &base)?;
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
    exigir_permissao(
        &estado,
        Permissao::AvancarAudio,
        "pular para o próximo áudio",
    )?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.pular();
    Ok(motor.estado())
}

#[tauri::command]
fn motor_limpar_fila(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    exigir_permissao(&estado, Permissao::RemoverInsercoesFila, "limpar a fila")?;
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

// ─── Inserção na fila por posição (itens 2 e 3 do feedback v0.1.0) ───
// Os largares (drop) na fila e o botão "＋ Pausa" inserem na posição
// largada (0 = a seguir ao item atual); o motor segura a pausa até
// o operador a pular (ver `radio-core`, `inserir_pausa_em`).

/// Insere uma pausa manual no fim da fila.
#[tauri::command]
fn motor_inserir_pausa(estado: State<EstadoApp>) -> Result<EstadoMotor, String> {
    motor_inserir_pausa_interno(&estado)
}

fn motor_inserir_pausa_interno(estado: &EstadoApp) -> Result<EstadoMotor, String> {
    exigir_permissao(
        estado,
        Permissao::AdicionarInsercoesFila,
        "inserir uma pausa na fila",
    )?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.inserir_pausa();
    Ok(motor.estado())
}

/// Insere uma pausa manual na posição `indice` da fila (0 = a
/// seguir ao item atual; `indice >= len` = no fim). É o botão
/// "＋ Pausa" da fila e o largar do botão "Pausa" dos Spaces.
/// `indice` é o índice da UI (o da lista que o operador vê); o
/// motor traduz-o para o índice cru (H4).
#[tauri::command]
fn motor_inserir_pausa_em(estado: State<EstadoApp>, indice: usize) -> Result<EstadoMotor, String> {
    motor_inserir_pausa_em_interno(&estado, indice)
}

fn motor_inserir_pausa_em_interno(
    estado: &EstadoApp,
    indice: usize,
) -> Result<EstadoMotor, String> {
    exigir_permissao(
        estado,
        Permissao::AdicionarInsercoesFila,
        "inserir uma pausa na fila",
    )?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.inserir_pausa_em(indice);
    Ok(motor.estado())
}

/// Insere um item manual na posição `indice` da fila (0 = a seguir
/// ao item atual; `indice >= len` = no fim). Caminho canónico dos
/// largares (drop) na UI: um ficheiro largado na fila entra aqui
/// já resolvido (título, caminho, ganho e loop dados). `ganho` é
/// o volume em percentagem (0–100), como nos botões dos Spaces.
/// `indice` é o índice da UI (o da lista que o operador vê); o
/// motor traduz-o para o índice cru (H4).
#[tauri::command]
fn motor_inserir_item_em(
    estado: State<EstadoApp>,
    indice: usize,
    tipo: String,
    titulo: String,
    caminho: Option<String>,
    ganho: Option<f64>,
    repetir: Option<bool>,
) -> Result<EstadoMotor, String> {
    motor_inserir_item_em_interno(
        &estado,
        indice,
        &tipo,
        &titulo,
        caminho.as_deref(),
        ganho,
        repetir,
    )
}

fn motor_inserir_item_em_interno(
    estado: &EstadoApp,
    indice: usize,
    tipo: &str,
    titulo: &str,
    caminho: Option<&str>,
    ganho: Option<f64>,
    repetir: Option<bool>,
) -> Result<EstadoMotor, String> {
    exigir_permissao(
        estado,
        Permissao::AdicionarInsercoesFila,
        "inserir um item na fila",
    )?;
    let kind = tipo_para_kind(tipo)?;
    let item = ItemResolvido::manual(
        kind,
        titulo.to_string(),
        caminho.map(PathBuf::from),
        QueueOrigin::Manual,
        ganho.map(|g| (g / 100.0) as f32).unwrap_or(1.0),
        repetir.unwrap_or(false),
    );
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    motor.inserir_item_em(indice, item);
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
    botoneira_interno(&app, &estado, codigo, volume, repetir, None)
}

/// Dispara um código da botoneira na posição `indice` da fila
/// (0 = a seguir ao item atual): é o largar (drop) de um botão
/// dos Spaces na fila (item 3 do feedback v0.1.0). Resolve o
/// código para ficheiro como `motor_botoneria`, mas insere na
/// posição largada em vez de a seguir ao item atual.
#[tauri::command]
fn motor_botoneria_em(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    codigo: String,
    volume: Option<f64>,
    repetir: Option<bool>,
    indice: usize,
) -> Result<EstadoMotor, String> {
    botoneira_interno(&app, &estado, codigo, volume, repetir, Some(indice))
}

/// Corpo de `motor_botoneria` / `motor_botoneria_em`: `indice`
/// `None` = a seguir ao item atual; `Some(i)` = na posição `i`.
fn botoneira_interno(
    app: &tauri::AppHandle,
    estado: &EstadoApp,
    codigo: String,
    volume: Option<f64>,
    repetir: Option<bool>,
    indice: Option<usize>,
) -> Result<EstadoMotor, String> {
    // A1: disparar a botoneira precisa de sessão com DispararSpaces (nº 17).
    exigir_permissao(estado, Permissao::DispararSpaces, "disparar os Spaces")?;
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
    let caminho_rodizio = caminho_rodizio(app).ok();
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
    let repetir = repetir.unwrap_or(false);
    match indice {
        // Largar na fila (item 3 do feedback v0.1.0): o botão dos
        // Spaces larga o seu ficheiro resolvido na posição largada.
        Some(i) => motor.inserir_item_em(
            i,
            ItemResolvido::manual(kind, codigo, caminho, QueueOrigin::Manual, ganho, repetir),
        ),
        None => motor.adicionar_urgente_com_opcoes(
            kind,
            codigo,
            caminho,
            QueueOrigin::Manual,
            ganho,
            repetir,
        ),
    }
    Ok(motor.estado())
}

/// Reordena a fila do motor (`de` → `para`, 0 = próximo a ir ao ar).
/// O item no ar não se move. Devolve o estado atualizado. `de` e
/// `para` são índices da UI (os da lista que o operador vê); o
/// motor traduz-os para índices crus (H4).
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

/// Remove um item da fila do motor (P0-4), por índice (0 = próximo
/// a ir ao ar — o mesmo índice que a UI usa em `motor_mover_fila`
/// e `motor_inserir_item_em`; o motor traduz o índice da UI para
/// o índice cru — H4). A permissão é a da mesma família das
/// outras mutações da fila (`RemoverInsercoesFila`, nº 12 — a mesma
/// de `motor_limpar_fila`); a tabela de permissões não tem uma ação
/// dedicada "remover um item". O motor recusa índice inválido e
/// itens de blocos LOCKED (`remover_da_fila` devolve `None`) — o
/// erro propaga-se para a UI em vez de fingir que removeu.
#[tauri::command]
fn motor_remover_da_fila(estado: State<EstadoApp>, indice: usize) -> Result<EstadoMotor, String> {
    motor_remover_da_fila_interno(&estado, indice)
}

fn motor_remover_da_fila_interno(estado: &EstadoApp, indice: usize) -> Result<EstadoMotor, String> {
    exigir_permissao(
        estado,
        Permissao::RemoverInsercoesFila,
        "remover inserções da fila",
    )?;
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    match motor.remover_da_fila(indice) {
        Some(_) => Ok(motor.estado()),
        None => Err(format!(
            "Não foi possível remover o item {indice} da fila (índice inválido ou bloco bloqueado)."
        )),
    }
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

/// Volume (0–100) de um item da fila, por índice da UI (0 =
/// próximo, na lista que o operador vê — o motor traduz para o
/// índice cru, H4).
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

/// Liga/desliga o loop de um item da fila, por índice da UI (0 =
/// próximo, na lista que o operador vê — o motor traduz para o
/// índice cru, H4).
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
    disparar_pasta_interno(&app, &estado, codigo, volume, repetir, None)
}

/// Dispara uma pasta registada na posição `indice` da fila
/// (0 = a seguir ao item atual): é o largar (drop) de uma pasta
/// na fila (item 3 do feedback v0.1.0). Sorteia um ficheiro da
/// pasta como `motor_disparar_pasta` (com rodízio e validade),
/// mas insere-o na posição largada em vez de a seguir ao item
/// atual. Uma pasta larga UM ficheiro resolvido dela — o sorteio
/// (ou a hora certa) decide qual.
#[tauri::command]
fn motor_disparar_pasta_em(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    codigo: String,
    volume: f64,
    repetir: bool,
    indice: usize,
) -> Result<EstadoMotor, String> {
    disparar_pasta_interno(&app, &estado, codigo, volume, repetir, Some(indice))
}

/// Corpo de `motor_disparar_pasta` / `motor_disparar_pasta_em`:
/// `indice` `None` = a seguir ao item atual; `Some(i)` = na
/// posição `i`.
fn disparar_pasta_interno(
    app: &tauri::AppHandle,
    estado: &EstadoApp,
    codigo: String,
    volume: f64,
    repetir: bool,
    indice: Option<usize>,
) -> Result<EstadoMotor, String> {
    // A1: tocar áudio das pastas precisa de sessão com
    // TocarAudioDasPastas (nº 20).
    exigir_permissao(
        estado,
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
        let indice = caminho_rodizio(app)
            .ok()
            .and_then(|c| rodizio::indice_e_avancar(&c, &pasta.codigo, ficheiros.len()))
            .unwrap_or(0);
        ficheiros.remove(indice)
    };
    let kind = tipo_para_kind(match pasta.tipo.as_str() {
        "locucao" => "musica", // Locução ainda não tem tipo próprio no motor — ver docs.
        outro => outro,
    })?;
    let titulo = format!(
        "{} — {}",
        pasta.nome,
        escolhido
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    );
    let ganho = (volume / 100.0) as f32;
    let repetir = repetir || pasta.tipo == "trilha";
    let mut motor = estado
        .motor
        .lock()
        .map_err(|e| format!("Motor bloqueado: {e}"))?;
    match indice {
        // Largar na fila (item 3 do feedback v0.1.0): o ficheiro
        // sorteado da pasta entra na posição largada.
        Some(i) => motor.inserir_item_em(
            i,
            ItemResolvido::manual(
                kind,
                titulo,
                Some(escolhido),
                QueueOrigin::Manual,
                ganho,
                repetir,
            ),
        ),
        None => motor.adicionar_urgente_com_opcoes(
            kind,
            titulo,
            Some(escolhido),
            QueueOrigin::Manual,
            ganho,
            repetir,
        ),
    }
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

/// Um ficheiro de uma pasta registada, para a lista do painel
/// Pastas (P0-1): nome, caminho, tipo da pasta, duração em ms
/// (`None` = por medir — sem registo e sem ffmpeg) e código quando
/// o ficheiro está registado em `registos.json`.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FicheiroDaPasta {
    pub nome: String,
    pub caminho: String,
    pub tipo: String,
    pub duracao_ms: Option<u64>,
    pub codigo: Option<String>,
}

/// Lista os ficheiros de uma pasta registada (P0-1): nome, duração
/// e código quando registado. Leitura só — não precisa de sessão
/// (como `listar_pastas` e `listar_ficheiros_registados`).
#[tauri::command]
fn listar_ficheiros_pasta(
    pasta_base: String,
    codigo: String,
) -> Result<Vec<FicheiroDaPasta>, String> {
    listar_ficheiros_pasta_interno(&pasta_base, &codigo)
}

fn listar_ficheiros_pasta_interno(
    pasta_base: &str,
    codigo: &str,
) -> Result<Vec<FicheiroDaPasta>, String> {
    let base = PathBuf::from(pasta_base);
    let pastas = ler_pastas_json(&base)?;
    let pasta = pastas
        .iter()
        .find(|p| p.codigo == codigo)
        .ok_or_else(|| format!("Não há nenhuma pasta registada com o código \"{codigo}\"."))?;
    let dir = PathBuf::from(&pasta.caminho);
    let entradas = std::fs::read_dir(&dir)
        .map_err(|e| format!("Não foi possível ler a pasta {}: {e}", dir.display()))?;
    // H26: a duração conhecida vem do resolvedor (registo central
    // e, em falta, o sidecar `<ficheiro>.registro.json`) — sem
    // decodificar e sem lançar o `ffmpeg` quando já há duração
    // guardada; só em último caso se mede com `ffmpeg -i` (só
    // metadados — ver `registrar.rs`). Sem ficheiro de registo,
    // segue-se sem códigos nem durações registadas — a listagem não
    // falha por causa disso.
    let caminho_registo = base.join(NOME_FICHEIRO_REGISTO);
    let registro = RegistroFicheiros::carregar_de_ficheiro(&caminho_registo).unwrap_or_default();
    let pastas_core =
        Pastas::carregar_de_ficheiro(&base).unwrap_or_else(|_| Pastas::nova(base.clone()));
    let registro_codigos = {
        let caminho_codigos = base.join("codigos.json");
        if caminho_codigos.exists() {
            RegistroCodigos::carregar_de_ficheiro(&caminho_codigos).unwrap_or_default()
        } else {
            RegistroCodigos::padrao()
        }
    };
    let ficheiros_store = FsFileStore;
    let mut resolver = Resolver::novo(&pastas_core, &registro_codigos, &ficheiros_store, 0);
    resolver.com_registros(&registro, agora_epoch());
    let mut ficheiros = Vec::new();
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        if !caminho.is_file() {
            continue;
        }
        let extensao = caminho
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        // Áudio (as 8 extensões do resolvedor) + texto ao vivo
        // (`.txt` — a pasta de textos também se lista e insere).
        let e_audio = radio_core::resolver::EXTENSOES_AUDIO.contains(&extensao.as_str());
        if !e_audio && extensao != "txt" {
            continue;
        }
        let nome = caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let registado = registro.procurar_por_caminho(&caminho);
        // H26: duração conhecida (registo, depois sidecar) antes de
        // medir — sem decodificar o ficheiro.
        let duracao_ms = resolver.duracao_conhecida(&caminho).or_else(|| {
            if e_audio {
                registrar::duracao_com_ffmpeg(&caminho)
            } else {
                None
            }
        });
        ficheiros.push(FicheiroDaPasta {
            nome,
            caminho: caminho.to_string_lossy().into_owned(),
            tipo: pasta.tipo.clone(),
            duracao_ms,
            codigo: registado.and_then(|r| r.codigo.clone()),
        });
    }
    ficheiros.sort_by_key(|a| a.nome.to_lowercase());
    Ok(ficheiros)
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
    // H12: o registo mudou — actualizar o motor para o log trazer o
    // SHA-256 e o artista do ficheiro quando tocou.
    ligar_registro_ao_motor(&estado, &registro);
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
    // H12: o registo mudou — actualizar o motor para o log trazer o
    // SHA-256 e o artista do ficheiro quando tocou.
    ligar_registro_ao_motor(&estado, &registro);
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro.clone();
    }
    Ok(registro.ficheiros)
}

/// Importa os sidecars `<ficheiro>.registro.json` de um diretório
/// para o registro central. Devolve quantos ficheiros foram
/// importados ou actualizados. Um sidecar já importado (mesmo
/// caminho) não conta outra vez — a verificação é idempotente.
///
/// C8: os valores do sidecar NÃO são aceites como estão — antes de
/// importar, o SHA-256 e a duração são recalculados do ficheiro
/// REAL (um sidecar forjado na LAN não pode inventar o hash nem a
/// duração, nem suprimir/reactivar um spot com valores falsos). Um
/// sidecar sem ficheiro real (em falta, ilegível) é ignorado.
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
        let Ok(mut registo) = FicheiroRegistado::a_partir_de_sidecar(&texto, &ficheiro) else {
            continue;
        };
        // Verificação do ficheiro real (C8): sem ele, não se importa.
        let caminho_real = Path::new(&ficheiro);
        let Ok((sha256, md5)) = radio_core::track::hash_file(caminho_real) else {
            continue;
        };
        let duracao_ms = radio_core::decode::decode_file(caminho_real)
            .ok()
            .map(|audio| audio.duracao_ms())
            .or_else(|| registrar::duracao_com_ffmpeg(caminho_real));
        registo.sha256 = Some(sha256);
        registo.md5 = Some(md5);
        registo.duracao_ms = duracao_ms;
        // D1-N1 (2.ª ronda): as etiquetas do sidecar são ignoradas
        // (`a_partir_de_sidecar` deixa-as a `None` — um sidecar
        // forjado não pode inventar título/artista) — lêem-se do
        // ficheiro real, como no registo pelo diálogo; sem isto, os
        // spots reimportados ficavam com título/artista a `None`.
        let etiquetas = radio_core::ler_etiquetas(caminho_real);
        registo = registo.com_etiquetas(&etiquetas);
        if registro.adicionar(registo).is_ok() {
            importados += 1;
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
    // H12: o registo mudou — actualizar o motor para o log trazer o
    // SHA-256 e o artista do ficheiro quando tocou.
    ligar_registro_ao_motor(&estado, &registro);
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro;
    }
    Ok(importados)
}

/// Verifica a pasta Entrada e o registo central (AU-A11): é a
/// vigilância que faz a "auto-indexação" prometida pelo Registrar.
///
/// Chamada de sistema, não acção de um operador (B2): a UI chama-a
/// de 15 em 15 s, como `motor_verificar_agendador`.
///
/// C8: a IMPORTAÇÃO exige sessão de Operador/Admin
/// (RegistrarArquivos, nº 5) — sem sessão, nenhum sidecar entra no
/// registo central: um PC da redação (ou qualquer máquina com
/// escrita na partilha da `Entrada/`) já não consegue envenenar o
/// registo central com sidecars forjados. E cada sidecar importado
/// é verificado contra o ficheiro real (SHA-256 e duração
/// recalculados, etiquetas lidas do ficheiro — ver
/// `importar_sidecars_de_dir`).
///
/// O3-N9: SEM sessão, o comando NÃO falha — salta a importação (que
/// continua com portão) e executa APENAS a re-resolução de
/// marcadores a partir do `registos.json` relido do disco (ver
/// `re_resolver_marcadores_sem_sessao`): o spot registado pela
/// redacção entra no ar sem login. A re-resolução de sistema nunca
/// importa sidecars nem reescreve `registos.json` (só lê).
/// O3-R4-1: o caminho sem sessão só consome o mtime do
/// `registos.json` — o mtime da `Entrada/` fica por consumir até
/// haver sessão, para o primeiro tique com sessão importar os
/// sidecars que chegaram durante a noite.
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
    verificar_entrada_interno(&estado, pasta_base)
}

/// Corpo de `verificar_entrada` sem o invólucro Tauri (para os
/// testes).
fn verificar_entrada_interno(estado: &EstadoApp, pasta_base: String) -> Result<usize, String> {
    // O3-N9: sem sessão, o comando NÃO falha — a importação de
    // sidecars é que continua com portão (C8). A guarda do `Mutex`
    // sai de âmbito ANTES do portão: o `Mutex` não é reentrante e
    // `exigir_permissao` volta a trancar a sessão.
    let sem_sessao = match estado.sessao.lock() {
        Ok(sessao) => sessao.is_none(),
        Err(e) => return Err(format!("Sessão bloqueada: {e}")),
    };
    if !sem_sessao {
        exigir_permissao(
            estado,
            Permissao::RegistrarArquivos,
            "verificar a pasta Entrada",
        )?;
    }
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
    if sem_sessao {
        // O3-N9: caminho de sistema — SÓ a re-resolução de
        // marcadores a partir do `registos.json` relido do disco.
        // Nenhum sidecar é importado, nada é escrito no disco; a
        // devolução é 0 (nada foi "indexado" na Entrada — a
        // resolução avisa na agenda, ver `resolver_itens_sem_ficheiro`).
        // O3-R4-1: o instantâneo é DOIS "vistos" num só — o do
        // `registos.json` (re-resolução) e o da `Entrada/`
        // (importação) — e o caminho sem sessão só pode consumir o
        // primeiro: o mtime antigo da `Entrada/` fica guardado,
        // para o primeiro tique COM sessão voltar a ver a mudança
        // e importar os sidecars. Consumir os dois (como antes)
        // fazia o sidecar largado durante a noite nunca ser
        // importado. Enquanto a mudança da `Entrada/` estiver
        // pendente, cada tique sem sessão volta a correr a
        // re-resolução (idempotente, só lê o disco).
        re_resolver_marcadores_sem_sessao(estado, &caminho_registo);
        if let Ok(mut ultima) = estado.entrada_ultima.lock() {
            let entrada_antiga = match &*ultima {
                Some((_, entrada)) => *entrada,
                None => None,
            };
            *ultima = Some((atuais.0, entrada_antiga));
        }
        return Ok(0);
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
    // H12: o registo foi relido (o Registrar pode tê-lo escrito
    // noutro PC) — actualizar o motor para o log trazer o SHA-256
    // do ficheiro quando tocou.
    ligar_registro_ao_motor(estado, &registro);
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registro;
    }
    // H17: o registo mudou — re-resolver os marcadores sem ficheiro
    // da fila com um resolvedor fresco do cadastro actual: o spot
    // registado depois da carga entra sem "Actualizar fila".
    // Best-effort (sem base preparada, não há nada para resolver).
    if let Some((pastas, registro, registros)) = dados_resolver(estado) {
        let ficheiros = FsFileStore;
        let semente = estado.semente_mapa.lock().map(|s| *s).unwrap_or(0);
        let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, semente);
        resolver.com_registros(&registros, agora_epoch());
        resolver_marcadores(estado, &mut resolver);
    }
    if let Ok(mut ultima) = estado.entrada_ultima.lock() {
        *ultima = Some(atuais);
    }
    Ok(importados)
}

/// O3-N9: re-resolução de marcadores SEM sessão (caminho de
/// sistema, sem comando Tauri novo): re-lê `registos.json` do disco
/// e re-resolve os marcadores "Por resolver" da fila, no lugar, com
/// um resolvedor fresco do cadastro actual. NUNCA importa sidecars
/// nem reescreve `registos.json` — só lê o disco e actualiza o
/// estado em memória (cadastro e motor, para o log trazer o SHA-256
/// — H12). Devolve quantos marcadores se resolveram. Sem base
/// preparada, não há nada para resolver (0).
fn re_resolver_marcadores_sem_sessao(estado: &EstadoApp, caminho_registo: &Path) -> usize {
    let registros = RegistroFicheiros::carregar_de_ficheiro(caminho_registo).unwrap_or_else(|_| {
        estado
            .registro_ficheiros
            .lock()
            .map(|rf| rf.clone())
            .unwrap_or_default()
    });
    // H12: o registo relido actualiza o motor (SHA-256 do log) e o
    // cadastro em memória — sem escrever nada no disco.
    ligar_registro_ao_motor(estado, &registros);
    if let Ok(mut rf) = estado.registro_ficheiros.lock() {
        *rf = registros;
    }
    // Best-effort (sem base preparada, não há nada para resolver).
    let Some((pastas, registro, registros)) = dados_resolver(estado) else {
        return 0;
    };
    let ficheiros = FsFileStore;
    let semente = estado.semente_mapa.lock().map(|s| *s).unwrap_or(0);
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, semente);
    resolver.com_registros(&registros, agora_epoch());
    resolver_marcadores(estado, &mut resolver)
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
        "{{\n  \"ficheiro\": \"{}\",\n  \"sha256\": {},\n  \"md5\": {},\n  \"duracao_ms\": {},\n  \"registado_em\": \"{}\",\n  \"codigo\": {},\n  \"tipo\": \"{}\",\n  \"titulo\": {},\n  \"artista\": {},\n  \"valido_de\": {},\n  \"valido_ate\": {}\n}}",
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
        // Etiquetas ID3 (H12): escapadas como JSON — um artista com
        // aspas não pode partir o sidecar.
        serde_json::to_string(&registo.titulo).unwrap_or_else(|_| "null".to_string()),
        serde_json::to_string(&registo.artista).unwrap_or_else(|_| "null".to_string()),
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

// ─── Comandos Tauri: pré-escuta (CUE, P0-6) ─────────────────────────
//
// Ouvir um ficheiro sem ir ao ar: canal separado do playout (outro
// anel, outro dispositivo, outra thread — ver `audio.rs`,
// `RuntimePreEscuta`). A pré-escuta nunca toca no motor nem no log
// de execução. Todos os comandos exigem a permissão Pré-escuta
// (nº 19) — o Visitante é só leitura e não ouve.

// Nome do ficheiro da configuração da pré-escuta (dispositivo CUE)
// na pasta de configuração da app. Ficheiro próprio (não vai para
// as preferências nem para o layout): as preferências são
// reescritas por inteiro noutros fluxos (`guardarPreferencias`,
// carregar o mapa) e apagariam a escolha do dispositivo.
const NOME_FICHEIRO_PRE_ESCUTA: &str = "playit-pre-escuta.json";

fn caminho_pre_escuta(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(dir_config(app)?.join(NOME_FICHEIRO_PRE_ESCUTA))
}

/// Lê a configuração da pré-escuta; sem ficheiro (ou corrompido),
/// devolve a omissão (dispositivo por configurar) — nunca falha o
/// arranque por causa disto.
fn ler_config_pre_escuta(app: &tauri::AppHandle) -> ConfigPreEscuta {
    let Ok(caminho) = caminho_pre_escuta(app) else {
        return ConfigPreEscuta::default();
    };
    let Ok(texto) = std::fs::read_to_string(&caminho) else {
        return ConfigPreEscuta::default();
    };
    serde_json::from_str(&texto).unwrap_or_default()
}

fn guardar_config_pre_escuta(
    app: &tauri::AppHandle,
    config: &ConfigPreEscuta,
) -> Result<(), String> {
    let dir = dir_config(app)?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Não foi possível criar {}: {e}", dir.display()))?;
    let caminho = caminho_pre_escuta(app)?;
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Não foi possível serializar a configuração da pré-escuta: {e}"))?;
    std::fs::write(&caminho, json)
        .map_err(|e| format!("Não foi possível escrever {}: {e}", caminho.display()))
}

/// Título a mostrar na pré-escuta: o título dado pela UI, ou o nome
/// do ficheiro sem extensão.
fn titulo_ficheiro(caminho: &str, titulo: Option<String>) -> String {
    if let Some(t) = titulo.filter(|t| !t.trim().is_empty()) {
        return t;
    }
    Path::new(caminho)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| caminho.to_string())
}

/// Pré-escuta (CUE) de um ficheiro, no dispositivo configurado:
/// ouve sem ir ao ar. `origem` é `"ficheiro"` (Pastas) ou `"fila"`;
/// `indice_fila` é o índice na fila (UI) quando a origem é `"fila"`.
/// Sem dispositivo configurado, ou com o dispositivo do ar, o
/// comando falha com o aviso (a UI mostra-o antes de tentar).
#[tauri::command]
fn pre_escutar(
    estado: State<EstadoApp>,
    caminho: String,
    titulo: Option<String>,
    origem: Option<String>,
    indice_fila: Option<usize>,
) -> Result<EstadoPreEscuta, String> {
    pre_escutar_interno(&estado, &caminho, titulo, origem, indice_fila)
}

fn pre_escutar_interno(
    estado: &EstadoApp,
    caminho: &str,
    titulo: Option<String>,
    origem: Option<String>,
    indice_fila: Option<usize>,
) -> Result<EstadoPreEscuta, String> {
    exigir_permissao(estado, Permissao::PreEscuta, "pré-escutar áudio")?;
    // O dispositivo do ar neste momento (None = áudio desligado):
    // a pré-escuta recusa-o para não sair no ar.
    let dispositivo_ar = {
        let audio = estado
            .audio
            .lock()
            .map_err(|e| format!("Áudio bloqueado: {e}"))?;
        audio.dispositivo.clone()
    };
    let mut cue = estado
        .pre_escuta
        .lock()
        .map_err(|e| format!("Pré-escuta bloqueada: {e}"))?;
    cue.iniciar(
        Path::new(caminho),
        &titulo_ficheiro(caminho, titulo),
        origem.as_deref().unwrap_or("ficheiro"),
        indice_fila,
        dispositivo_ar.as_deref(),
    )
}

/// Para a pré-escuta (o ar e o motor ficam intactos).
#[tauri::command]
fn parar_pre_escuta(estado: State<EstadoApp>) -> Result<EstadoPreEscuta, String> {
    parar_pre_escuta_interno(&estado)
}

fn parar_pre_escuta_interno(estado: &EstadoApp) -> Result<EstadoPreEscuta, String> {
    exigir_permissao(estado, Permissao::PreEscuta, "parar a pré-escuta")?;
    let mut cue = estado
        .pre_escuta
        .lock()
        .map_err(|e| format!("Pré-escuta bloqueada: {e}"))?;
    cue.parar();
    Ok(cue.estado())
}

/// Estado actual da pré-escuta (para a UI, a ~1 Hz). Leitura — não
/// precisa de sessão: a UI mostra "nada a tocar" sem operador.
#[tauri::command]
fn estado_pre_escuta(estado: State<EstadoApp>) -> Result<EstadoPreEscuta, String> {
    estado_pre_escuta_interno(&estado)
}

fn estado_pre_escuta_interno(estado: &EstadoApp) -> Result<EstadoPreEscuta, String> {
    let cue = estado
        .pre_escuta
        .lock()
        .map_err(|e| format!("Pré-escuta bloqueada: {e}"))?;
    Ok(cue.estado())
}

/// Dispositivo de saída do ar neste momento (`None` = áudio
/// desligado). A UI usa-o para o aviso "mesmo dispositivo do ar".
#[tauri::command]
fn motor_dispositivo_ar(estado: State<EstadoApp>) -> Result<Option<String>, String> {
    motor_dispositivo_ar_interno(&estado)
}

fn motor_dispositivo_ar_interno(estado: &EstadoApp) -> Result<Option<String>, String> {
    let audio = estado
        .audio
        .lock()
        .map_err(|e| format!("Áudio bloqueado: {e}"))?;
    Ok(audio.dispositivo.clone())
}

/// Define o dispositivo de pré-escuta (nome do cpal, ou `null` para
/// limpar) e guarda-o em `playit-pre-escuta.json` — sobrevive ao
/// reinício. Escolher onde ouvir é parte da pré-escuta (nº 19):
/// quem pode pré-escutar pode escolher o dispositivo.
#[tauri::command]
fn definir_dispositivo_pre_escuta(
    app: tauri::AppHandle,
    estado: State<EstadoApp>,
    dispositivo: Option<String>,
) -> Result<Option<String>, String> {
    definir_dispositivo_pre_escuta_interno(&app, &estado, dispositivo)
}

fn definir_dispositivo_pre_escuta_interno(
    app: &tauri::AppHandle,
    estado: &EstadoApp,
    dispositivo: Option<String>,
) -> Result<Option<String>, String> {
    exigir_permissao(
        estado,
        Permissao::PreEscuta,
        "escolher o dispositivo de pré-escuta",
    )?;
    // Guardar primeiro: se a escrita falhar, a escolha em memória
    // fica como estava (não se promete o que não ficou guardado).
    guardar_config_pre_escuta(
        app,
        &ConfigPreEscuta {
            dispositivo: dispositivo.clone(),
        },
    )?;
    let mut cue = estado
        .pre_escuta
        .lock()
        .map_err(|e| format!("Pré-escuta bloqueada: {e}"))?;
    cue.definir_dispositivo(dispositivo.clone());
    Ok(dispositivo)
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
    exigir_permissao(
        &estado,
        Permissao::ControlarGravacao,
        "limpar o erro da gravação",
    )?;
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
        .setup(|app| {
            // P0-6: a pré-escuta arranca com o dispositivo guardado
            // (`playit-pre-escuta.json`); sem ficheiro, fica por
            // configurar e a UI avisa.
            let config = ler_config_pre_escuta(app.handle());
            if let Some(dispositivo) = config.dispositivo {
                let estado = app.state::<EstadoApp>();
                if let Ok(mut cue) = estado.pre_escuta.lock() {
                    cue.definir_dispositivo(Some(dispositivo));
                };
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            motor_carregar_mapa,
            motor_carregar_mapa_do_dia_sistema,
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
            motor_inserir_pausa,
            motor_inserir_pausa_em,
            motor_inserir_item_em,
            motor_botoneria,
            motor_botoneria_em,
            motor_mover_fila,
            motor_remover_da_fila,
            motor_definir_volume_atual,
            motor_definir_volume_fila,
            motor_definir_repetir_atual,
            motor_definir_repetir_fila,
            motor_disparar_pasta,
            motor_disparar_pasta_em,
            listar_pastas,
            guardar_pastas,
            listar_ficheiros_registados,
            listar_ficheiros_pasta,
            guardar_registo_ficheiro,
            remover_registo_ficheiro,
            importar_sidecars,
            verificar_entrada,
            registrar::escolher_ficheiro_registar,
            registrar::proximo_codigo_registar,
            registrar::registar_ficheiro_dialogo,
            listar_icones,
            ler_config_layout,
            guardar_config_layout,
            motor_iniciar_audio,
            motor_parar_audio,
            motor_dispositivos,
            motor_dispositivo_ar,
            pre_escutar,
            parar_pre_escuta,
            estado_pre_escuta,
            definir_dispositivo_pre_escuta,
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

    /// Relógio fixo para testes (a hora não depende da hora real).
    struct RelogioFixo {
        iso: String,
    }

    impl Clock for RelogioFixo {
        fn monotonic_millis(&self) -> u64 {
            0
        }

        fn wall_clock_iso8601(&self) -> String {
            self.iso.clone()
        }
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
        assert!(
            erro.contains("iniciar sessão"),
            "o erro devia pedir login: {erro}"
        );
        let operador = estado_com_sessao(Some(NivelOperador::Operador));
        let erro = criar_operador_com_banco(&operador, &banco, "x", "senha1", "operador")
            .expect_err("um Operador não devia criar operadores");
        assert!(
            erro.contains("permissão"),
            "o erro devia falar de permissão: {erro}"
        );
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
        criar_operador_com_banco(
            &estado_com_sessao(Some(NivelOperador::Admin)),
            &banco,
            "locutor",
            "senha1",
            "operador",
        )
        .expect("criar o operador");
        repor_senha_com_banco(
            &estado_com_sessao(Some(NivelOperador::Admin)),
            &banco,
            "locutor",
            "temp99",
        )
        .expect("repor a senha");
        let estado_locutor = EstadoApp::novo();
        iniciar_sessao_com_banco(&estado_locutor, &banco, "locutor", "temp99")
            .expect("login com a senha temporária");
        assert!(
            exigir_permissao(&estado_locutor, Permissao::AvancarAudio, "tocar").is_err(),
            "antes da troca, tudo bloqueado"
        );
        alterar_senha_operador_com_banco(
            &estado_locutor,
            &banco,
            "locutor",
            "temp99",
            "definitiva",
        )
        .expect("a troca da própria senha");
        assert!(
            !estado_locutor
                .sessao
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .operador
                .trocar_senha,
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
        let base = std::env::temp_dir().join(format!("playit-log-diario-{}", std::process::id()));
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
        assert_eq!(
            std::fs::read_to_string(&caminho).unwrap().lines().count(),
            3
        );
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
    fn carregar_mapa_substitui_a_fila_e_continua_a_grade_sequencial() {
        // Base real em disco: 4 músicas (cópias do WAV de teste, 2 s)
        // e uma grade sequencial de 10 min. O relógio é fixo às 06:05
        // do dia corrente: o bloco 06:00–06:10 está sempre "agora",
        // por isso o teste não depende da hora a que corre (antes,
        // passado das 06:10, o bloco já tinha terminado e a fila
        // ficava vazia). Com o relógio às 06:05, cada carga enche
        // 5 itens (um por minuto, 06:05–06:10).
        let base =
            std::env::temp_dir().join(format!("playit-mapa-sequencial-{}", std::process::id()));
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

        let hoje = agendador::data_corrente_emissora();
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T06:05:00-03:00"),
        }));
        // H18: carregar o mapa precisa sempre de sessão — o teste
        // abre uma sessão de Operador (o bypass `automatico` morreu).
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "operador-teste",
            NivelOperador::Operador,
        )));
        // 1ª carga (resolver novo, semeado do ficheiro — vazio):
        // começa no primeiro ficheiro.
        let (motor1, _) =
            motor_carregar_mapa_interno(&estado, None, mapa_txt.clone(), base_txt.clone())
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
        // continua de onde a 1ª parou, não recomeça — mas SUBSTITUI
        // a fila (H16): a 2ª carga não acrescenta itens à 1ª.
        let _ = motor_carregar_mapa_interno(&estado, None, mapa_txt, base_txt)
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
        assert_eq!(
            titulos.len(),
            n1,
            "a 2ª carga substitui a fila (H16), não acrescenta itens"
        );
        let ciclo = ["a", "b", "c", "d"];
        let esperado = ciclo[n1 % 4];
        assert_eq!(
            titulos[0], esperado,
            "a 2ª carga continua (índice {n1} % 4), não recomeça"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// H16: recarregar um mapa SUBSTITUI a fila — os itens manuais
    /// (e os do mapa anterior) saem; só ficam os do mapa novo.
    #[test]
    fn recarregar_mapa_substitui_a_fila() {
        let base =
            std::env::temp_dir().join(format!("playit-mapa-substitui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musicas = base.join("Musicas");
        std::fs::create_dir_all(&musicas).expect("criar Musicas");
        let origem = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        std::fs::copy(&origem, musicas.join("a.wav")).expect("copiar música de teste");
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

        let hoje = agendador::data_corrente_emissora();
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T06:05:00-03:00"),
        }));
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "operador-teste",
            NivelOperador::Operador,
        )));
        motor_carregar_mapa_interno(&estado, None, mapa_txt.clone(), base_txt.clone())
            .expect("1ª carga do mapa");
        motor_inserir_item_em_interno(
            &estado,
            99,
            "musica",
            "Música manual",
            None,
            Some(100.0),
            Some(false),
        )
        .expect("inserir item manual");
        let titulos_antes: Vec<String> = estado
            .motor
            .lock()
            .unwrap()
            .estado()
            .fila
            .iter()
            .map(|i| i.titulo.clone())
            .collect();
        assert!(
            titulos_antes.contains(&"Música manual".to_string()),
            "o item manual devia estar na fila antes da 2ª carga"
        );
        // 2ª carga do mesmo mapa: a fila é substituída, não somada.
        motor_carregar_mapa_interno(&estado, None, mapa_txt, base_txt).expect("2ª carga do mapa");
        let titulos_depois: Vec<String> = estado
            .motor
            .lock()
            .unwrap()
            .estado()
            .fila
            .iter()
            .map(|i| i.titulo.clone())
            .collect();
        assert!(
            !titulos_depois.contains(&"Música manual".to_string()),
            "recarregar substitui a fila — o item manual saiu: {titulos_depois:?}"
        );
        assert!(
            !titulos_depois.is_empty(),
            "a fila tem os itens do mapa novo"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// H18: sem sessão, carregar mapa/grade e preparar a base
    /// recusam-se — não há bypass por booleano do cliente (o
    /// parâmetro `automatico` morreu: o portão é sempre verificado
    /// no backend).
    #[test]
    fn sem_sessao_nao_carrega_mapa_nem_grade_nem_base() {
        let estado = estado_com_sessao(None);
        let erro = motor_carregar_mapa_interno(&estado, None, "mapa.txt".into(), "base".into())
            .expect_err("sem sessão devia recusar o mapa");
        assert!(erro.contains("iniciar sessão"), "{erro}");
        let erro = motor_carregar_grade_interno(&estado, "grade.txt".into(), "base".into())
            .expect_err("sem sessão devia recusar a grade");
        assert!(erro.contains("iniciar sessão"), "{erro}");
        let erro = preparar_base_com_portao(&estado, "base".into())
            .expect_err("sem sessão devia recusar a base");
        assert!(erro.contains("iniciar sessão"), "{erro}");
    }

    /// H18: um Visitante (só leitura) também não carrega mapa.
    #[test]
    fn visitante_nao_carrega_mapa() {
        let estado = estado_com_sessao(Some(NivelOperador::Visitante));
        let erro = motor_carregar_mapa_interno(&estado, None, "mapa.txt".into(), "base".into())
            .expect_err("visitante devia ser recusado");
        assert!(erro.contains("não tem permissão"), "{erro}");
    }

    /// H18: com sessão de Operador, preparar a base funciona.
    #[test]
    fn operador_prepara_a_base() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        let base =
            std::env::temp_dir().join(format!("playit-base-operador-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("criar base");
        let prep = preparar_base_com_portao(&estado, base.to_string_lossy().into_owned())
            .expect("operador devia preparar a base");
        assert!(prep.emergencia_vazia, "sem pasta Emergência, está vazia");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// H20: listar_operadores só com sessão Admin — sem sessão ou
    /// com Operador, recusa-se (a lista expõe quem tem senha
    /// temporária: oráculo de "a senha inicial ainda funciona").
    #[test]
    fn listar_operadores_so_admin() {
        let banco = BancoOperadores::abrir_em_memoria().expect("banco em memória");
        let estado = estado_com_sessao(None);
        let erro = listar_operadores_interno(&estado, &banco)
            .expect_err("sem sessão devia recusar a lista");
        assert!(erro.contains("iniciar sessão"), "{erro}");
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        let erro =
            listar_operadores_interno(&estado, &banco).expect_err("operador devia ser recusado");
        assert!(erro.contains("não tem permissão"), "{erro}");
        let estado = estado_com_sessao(Some(NivelOperador::Admin));
        let lista = listar_operadores_interno(&estado, &banco).expect("admin devia listar");
        assert!(!lista.is_empty(), "o banco tem o admin inicial");
        assert!(
            lista.iter().all(|o| o.hash_senha.is_empty()),
            "o hash da senha nunca sai do backend"
        );
    }

    /// C8 + O3-N9: sem sessão, a verificação da Entrada NÃO importa
    /// sidecars — o registo central não é envenenado pela LAN sem
    /// autenticação — mas também NÃO falha: executa só a
    /// re-resolução de marcadores a partir do `registos.json`
    /// relido. Sem marcadores nem registo, devolve 0 sem tocar no
    /// disco (nem cria `registos.json`).
    #[test]
    fn verificar_entrada_sem_sessao_nao_importa_sidecars() {
        let base =
            std::env::temp_dir().join(format!("playit-entrada-sem-sessao-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let entrada = base.join("Entrada");
        std::fs::create_dir_all(&entrada).expect("criar Entrada");
        let origem = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        let fantasma = entrada.join("0099 - Fantasma.wav");
        std::fs::copy(&origem, &fantasma).expect("copiar áudio de teste");
        let registo = FicheiroRegistado::novo(
            &fantasma.to_string_lossy(),
            radio_core::TipoFicheiro::Comercial,
            Some("99"),
            None,
            None,
            None,
            agora_epoch(),
            None,
            None,
        )
        .expect("registo do fantasma");
        escrever_sidecar(&registo).expect("escrever sidecar do fantasma");
        let base_txt = base.to_string_lossy().into_owned();
        let estado = estado_com_sessao(None);
        let devolvido = verificar_entrada_interno(&estado, base_txt)
            .expect("sem sessão, a verificação devia correr o caminho de sistema");
        assert_eq!(devolvido, 0, "nada foi indexado na Entrada sem sessão");
        assert!(
            !base.join(NOME_FICHEIRO_REGISTO).exists(),
            "a via de sistema nunca escreve registos.json"
        );
        assert!(
            estado
                .registro_ficheiros
                .lock()
                .unwrap()
                .ficheiros
                .iter()
                .all(|f| f.codigo.as_deref() != Some("99")),
            "o sidecar da Entrada não devia ter sido importado sem sessão"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// O3-R4-1 (4.ª ronda, regressão da correcção O3-N9): a sonda
    /// SEM sessão NÃO pode consumir o mtime da `Entrada/` — senão
    /// o sidecar largado durante a noite nunca é importado depois
    /// do login: o tique com sessão vê `atuais == ultima` e sai
    /// com `Ok(0)`. Sem a correcção, o segundo
    /// `verificar_entrada_interno` devolve 0 e o 99 nunca entra no
    /// registo.
    #[test]
    fn verificar_entrada_sem_sessao_nao_consume_entrada_login_importa() {
        let base = std::env::temp_dir().join(format!("playit-entrada-r4-1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let entrada = base.join("Entrada");
        std::fs::create_dir_all(&entrada).expect("criar Entrada");
        let origem = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        let fantasma = entrada.join("0099 - Fantasma.wav");
        std::fs::copy(&origem, &fantasma).expect("copiar áudio de teste");
        let registo = FicheiroRegistado::novo(
            &fantasma.to_string_lossy(),
            radio_core::TipoFicheiro::Comercial,
            Some("99"),
            None,
            None,
            None,
            agora_epoch(),
            None,
            None,
        )
        .expect("registo do fantasma");
        escrever_sidecar(&registo).expect("escrever sidecar do fantasma");
        let base_txt = base.to_string_lossy().into_owned();
        let estado = estado_com_sessao(None);
        // A sonda sem sessão corre o caminho de sistema: 0, sem
        // importar e sem criar `registos.json`.
        let devolvido = verificar_entrada_interno(&estado, base_txt.clone())
            .expect("sem sessão, a verificação devia correr o caminho de sistema");
        assert_eq!(devolvido, 0, "nada foi indexado na Entrada sem sessão");
        assert!(
            !base.join(NOME_FICHEIRO_REGISTO).exists(),
            "a via de sistema nunca escreve registos.json"
        );
        // Login como Operador: a sonda seguinte tem de importar o
        // sidecar que chegou durante a noite.
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "operador-teste",
            NivelOperador::Operador,
        )));
        let importados = verificar_entrada_interno(&estado, base_txt)
            .expect("com sessão, a verificação devia importar");
        assert!(
            importados >= 1,
            "o sidecar largado sem sessão devia ser importado depois do login (importados: {importados})"
        );
        assert!(
            estado
                .registro_ficheiros
                .lock()
                .unwrap()
                .ficheiros
                .iter()
                .any(|f| f.codigo.as_deref() == Some("99")),
            "o 99 devia estar no registo depois do login"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// C8: um sidecar forjado (SHA-256 e duração inventados) é
    /// importado com os valores REAIS do ficheiro, não os do sidecar.
    #[test]
    fn verificar_entrada_recalcula_hash_e_duracao_do_ficheiro_real() {
        let base =
            std::env::temp_dir().join(format!("playit-entrada-forjado-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let entrada = base.join("Entrada");
        std::fs::create_dir_all(&entrada).expect("criar Entrada");
        let origem = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        let spot = entrada.join("spot.wav");
        std::fs::copy(&origem, &spot).expect("copiar áudio de teste");
        // Sidecar forjado: hash e duração inventados, código válido.
        std::fs::write(
            entrada.join("spot.wav.registro.json"),
            "{\"ficheiro\": \"spot.wav\", \"sha256\": \"0000000000000000000000000000000000000000000000000000000000000000\", \"md5\": \"00000000000000000000000000000000\", \"duracao_ms\": 999999, \"registado_em\": \"2026-12-09T06:00:00-03:00\", \"codigo\": \"55\", \"tipo\": \"comercial\", \"valido_de\": null, \"valido_ate\": null}",
        )
        .expect("escrever sidecar forjado");
        let base_txt = base.to_string_lossy().into_owned();
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        let importados =
            verificar_entrada_interno(&estado, base_txt).expect("operador devia verificar");
        assert_eq!(
            importados, 1,
            "o sidecar devia ser importado (e verificado)"
        );
        let registro = RegistroFicheiros::carregar_de_ficheiro(base.join("registos.json"))
            .expect("ler registos.json");
        assert_eq!(registro.ficheiros.len(), 1);
        let ficheiro = &registro.ficheiros[0];
        let (sha_real, md5_real) =
            radio_core::track::hash_file(&spot).expect("hash do ficheiro real");
        assert_eq!(
            ficheiro.sha256.as_deref(),
            Some(sha_real.as_str()),
            "o SHA-256 guardado é o do ficheiro real, não o forjado"
        );
        assert_eq!(
            ficheiro.md5.as_deref(),
            Some(md5_real.as_str()),
            "o MD5 guardado é o do ficheiro real"
        );
        assert_ne!(
            ficheiro.duracao_ms,
            Some(999_999),
            "a duração forjada não foi aceite"
        );
        assert!(
            ficheiro
                .duracao_ms
                .is_some_and(|d| (1500..=2500).contains(&d)),
            "a duração guardada é a real (~2 s): {:?}",
            ficheiro.duracao_ms
        );
        assert_eq!(
            ficheiro.codigo.as_deref(),
            Some("55"),
            "o código do sidecar mantém-se"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// C8: sidecar sem ficheiro real (em falta) é ignorado — nada
    /// se importa nem se escreve no registo central.
    #[test]
    fn verificar_entrada_ignora_sidecar_sem_ficheiro() {
        let base =
            std::env::temp_dir().join(format!("playit-entrada-fantasma-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let entrada = base.join("Entrada");
        std::fs::create_dir_all(&entrada).expect("criar Entrada");
        std::fs::write(
            entrada.join("fantasma.wav.registro.json"),
            "{\"ficheiro\": \"fantasma.wav\", \"sha256\": \"0000000000000000000000000000000000000000000000000000000000000000\", \"md5\": null, \"duracao_ms\": 30000, \"registado_em\": \"2026-12-09T06:00:00-03:00\", \"codigo\": \"56\", \"tipo\": \"comercial\", \"valido_de\": null, \"valido_ate\": null}",
        )
        .expect("escrever sidecar fantasma");
        let base_txt = base.to_string_lossy().into_owned();
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        let importados =
            verificar_entrada_interno(&estado, base_txt).expect("operador devia verificar");
        assert_eq!(importados, 0, "sidecar sem ficheiro não se importa");
        assert!(
            !base.join("registos.json").exists(),
            "nada foi escrito no registo central"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // ─── Inserção na fila por posição (itens 2 e 3 do feedback v0.1.0) ───

    /// Tipos da fila (`proximo` + `fila`), na ordem do motor.
    fn tipos_da_fila(estado: &EstadoApp) -> Vec<String> {
        let motor = estado.motor.lock().unwrap().estado();
        let mut tipos: Vec<String> = Vec::new();
        if let Some(p) = &motor.proximo {
            tipos.push(p.tipo.clone());
        }
        tipos.extend(motor.fila.iter().map(|i| i.tipo.clone()));
        tipos
    }

    /// H4: com um item de hora futura à frente e o próximo
    /// pré-carregado, os comandos da fila usam os índices da UI —
    /// remover o índice 1 remove o "C devido", não o pré-carregado
    /// B (o índice cru 1). O relógio fica às 06:00; o item das
    /// 07:00 ainda não está devido.
    #[test]
    fn h4_comandos_da_fila_usam_indices_da_ui() {
        let hoje = agendador::data_corrente_emissora();
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T06:00:00-03:00"),
        }));
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "operador-teste",
            NivelOperador::Operador,
        )));
        // Áudio real para o B (o pré-carregado decodifica-se a sério).
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio");
        {
            let mut motor = estado.motor.lock().unwrap();
            let mut futuro = ItemResolvido::manual(
                QueueItemKind::Musica,
                "Futuro 07:00".to_string(),
                Some(PathBuf::from("/radio/Musicas/futuro.mp3")),
                QueueOrigin::Manual,
                1.0,
                false,
            );
            futuro.inicio_previsto_min = Some(420); // 07:00
            futuro.hora_fixa = true;
            motor.inserir_item_em(0, futuro);
            motor.adicionar_manual(
                QueueItemKind::Musica,
                "B devido".to_string(),
                Some(fixtures.join("musica-teste.wav")),
                QueueOrigin::Manual,
            );
            motor.adicionar_manual(
                QueueItemKind::Musica,
                "C devido".to_string(),
                Some(fixtures.join("vinheta-teste.wav")),
                QueueOrigin::Manual,
            );
            motor.precarregar_proximo();
        }
        let antes = estado.motor.lock().unwrap().estado();
        assert_eq!(
            antes.proximo.as_ref().map(|p| p.titulo.as_str()),
            Some("B devido"),
            "o B é o próximo pré-carregado"
        );
        assert_eq!(
            antes
                .fila
                .iter()
                .map(|i| i.titulo.as_str())
                .collect::<Vec<_>>(),
            ["Futuro 07:00", "C devido"],
            "a lista da UI exclui o pré-carregado"
        );
        // Remover o índice 1 da UI (o C) pelo comando.
        let depois = motor_remover_da_fila_interno(&estado, 1).expect("remover o índice 1 da UI");
        assert_eq!(
            depois
                .fila
                .iter()
                .map(|i| i.titulo.as_str())
                .collect::<Vec<_>>(),
            ["Futuro 07:00"],
            "o C saiu; o B (pré-carregado) ficou"
        );
        assert_eq!(
            depois.proximo.as_ref().map(|p| p.titulo.as_str()),
            Some("B devido")
        );
    }

    #[test]
    fn inserir_pausa_no_fim_e_em_posicao() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        // Um item manual primeiro, para a pausa ter onde se inserir.
        motor_inserir_item_em_interno(
            &estado,
            0,
            "musica",
            "Música A",
            None,
            Some(100.0),
            Some(false),
        )
        .expect("inserir item manual");
        // Pausa no fim.
        let fim = motor_inserir_pausa_interno(&estado).expect("inserir pausa no fim");
        assert_eq!(fim.fila.len(), 2, "fila com música + pausa");
        assert_eq!(fim.fila[1].tipo, "pausa");
        assert_eq!(fim.fila[1].titulo, "Pausa manual");
        // Pausa na posição 0 (a seguir ao item atual).
        let inicio =
            motor_inserir_pausa_em_interno(&estado, 0).expect("inserir pausa na posição 0");
        let tipos = tipos_da_fila(&estado);
        assert_eq!(tipos, ["pausa", "musica", "pausa"]);
        assert_eq!(inicio.fila.len(), 3);
        // Índice além do fim = no fim (não rebenta).
        motor_inserir_pausa_em_interno(&estado, 99).expect("índice além do fim");
        assert_eq!(tipos_da_fila(&estado).len(), 4);
    }

    #[test]
    fn inserir_item_em_recusa_tipo_desconhecido() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        let erro = motor_inserir_item_em_interno(&estado, 0, "banana", "X", None, None, None)
            .expect_err("tipo desconhecido devia recusar");
        assert!(erro.contains("desconhecido"), "{erro}");
        assert!(tipos_da_fila(&estado).is_empty(), "nada foi inserido");
    }

    #[test]
    fn sem_sessao_nao_insere_pausa_nem_item() {
        let estado = estado_com_sessao(None);
        let erro =
            motor_inserir_pausa_interno(&estado).expect_err("sem sessão devia recusar a pausa");
        assert!(erro.contains("iniciar sessão"), "{erro}");
        let erro = motor_inserir_pausa_em_interno(&estado, 0)
            .expect_err("sem sessão devia recusar a pausa em posição");
        assert!(erro.contains("iniciar sessão"), "{erro}");
        let erro = motor_inserir_item_em_interno(&estado, 0, "musica", "X", None, None, None)
            .expect_err("sem sessão devia recusar o item");
        assert!(erro.contains("iniciar sessão"), "{erro}");
    }

    // ─── Remover da fila (P0-4) ─────────────────────────────────────

    #[test]
    fn sem_sessao_nao_remove_da_fila() {
        let estado = estado_com_sessao(None);
        let erro = motor_remover_da_fila_interno(&estado, 0)
            .expect_err("sem sessão devia recusar a remoção");
        assert!(erro.contains("iniciar sessão"), "{erro}");
    }

    #[test]
    fn remover_da_fila_por_indice() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        for titulo in ["Música A", "Música B", "Música C"] {
            motor_inserir_item_em_interno(
                &estado,
                99,
                "musica",
                titulo,
                None,
                Some(100.0),
                Some(false),
            )
            .expect("inserir item manual");
        }
        // O índice é o da UI (0 = próximo a ir ao ar).
        let depois = motor_remover_da_fila_interno(&estado, 1).expect("remover o item 1");
        assert_eq!(depois.fila.len(), 2, "ficam dois itens na fila");
        let titulos: Vec<String> = estado
            .motor
            .lock()
            .unwrap()
            .estado()
            .fila
            .iter()
            .map(|i| i.titulo.clone())
            .collect();
        assert_eq!(titulos, ["Música A", "Música C"]);
    }

    #[test]
    fn remover_da_fila_indice_invalido_recusa() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        motor_inserir_item_em_interno(&estado, 0, "musica", "Música A", None, None, None)
            .expect("inserir item manual");
        let erro =
            motor_remover_da_fila_interno(&estado, 5).expect_err("índice inválido devia recusar");
        assert!(
            erro.contains("Não foi possível remover"),
            "o erro devia explicar a recusa: {erro}"
        );
        assert_eq!(
            estado.motor.lock().unwrap().estado().fila.len(),
            1,
            "nada foi removido"
        );
    }

    // ─── Fusão OPEC ao carregar (C7) ───────────────────────────────

    #[test]
    fn ler_mapa_para_carregar_funde_comercial_no_principal() {
        let dir = std::env::temp_dir().join(format!("playit-c7-fusao-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("criar dir");
        std::fs::write(dir.join("2026-12-08.txt"), "06:00 VH\n").expect("principal");
        std::fs::write(dir.join("comercial-2026-12-08.txt"), "06:05 55\n").expect("comercial");

        // Comercial órfão com principal: funde e devolve o principal.
        let (caminho, texto, fundido) =
            ler_mapa_para_carregar(&dir.join("comercial-2026-12-08.txt").to_string_lossy())
                .expect("ler comercial com principal");
        assert!(fundido, "devia ter fundido no principal");
        assert_eq!(caminho, dir.join("2026-12-08.txt"));
        assert!(texto.contains("06:00 VH"), "o principal fica: {texto}");
        assert!(texto.contains("06:05 55"), "o comercial entra: {texto}");

        // Comercial sozinho (último recurso): vai como está.
        let _ = std::fs::remove_file(dir.join("2026-12-08.txt"));
        let (caminho, texto, fundido) =
            ler_mapa_para_carregar(&dir.join("comercial-2026-12-08.txt").to_string_lossy())
                .expect("ler comercial sozinho");
        assert!(!fundido, "sem principal não há fusão");
        assert_eq!(caminho, dir.join("comercial-2026-12-08.txt"));
        assert_eq!(texto, "06:05 55\n");

        // Principal directo: TAMBÉM funde o comercial órfão ao lado
        // (O2-N3, 2.ª ronda) — o comportamento antigo ("o principal
        // não funde") era o defeito: os comerciais sumiam do ar.
        std::fs::write(dir.join("2026-12-08.txt"), "06:00 VH\n").expect("principal de novo");
        let (caminho, texto, fundido) =
            ler_mapa_para_carregar(&dir.join("2026-12-08.txt").to_string_lossy())
                .expect("ler principal");
        assert!(fundido, "o principal directo devia fundir o órfão ao lado");
        assert_eq!(caminho, dir.join("2026-12-08.txt"));
        assert!(texto.contains("06:00 VH"), "o principal fica: {texto}");
        assert!(texto.contains("06:05 55"), "o comercial entra: {texto}");

        // Comercial com data inválida no nome: lê-se como antes.
        std::fs::write(dir.join("comercial-foo.txt"), "06:05 55\n").expect("comercial inválido");
        let (_, texto, fundido) =
            ler_mapa_para_carregar(&dir.join("comercial-foo.txt").to_string_lossy())
                .expect("ler comercial inválido");
        assert!(!fundido, "sem data válida não há fusão");
        assert_eq!(texto, "06:05 55\n");

        // Ficheiro inexistente: erro, não pânico.
        assert!(
            ler_mapa_para_carregar(&dir.join("nao-existe.txt").to_string_lossy()).is_err(),
            "ficheiro em falta devia recusar"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn carregar_comercial_funde_no_principal_e_vai_ao_ar() {
        // Base real: vinheta + spot resolúveis, sem grade — a fila
        // vem só do mapa. O relógio fica às 05:55 do dia corrente,
        // antes dos dois itens (06:00 e 06:05), para nenhum ser
        // saltado por hora passada.
        let base = std::env::temp_dir().join(format!("playit-c7-motor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio");
        let vinhetas = base.join("Vinhetas");
        std::fs::create_dir_all(&vinhetas).expect("criar Vinhetas");
        std::fs::copy(fixtures.join("musica-teste.wav"), vinhetas.join("v.wav"))
            .expect("copiar vinheta");
        let comerciais = base.join("Comerciais");
        std::fs::create_dir_all(&comerciais).expect("criar Comerciais");
        std::fs::copy(
            fixtures.join("spot-0055-teste.wav"),
            comerciais.join("0055 - Cliente.wav"),
        )
        .expect("copiar spot");
        let mapas = base.join("Mapas");
        std::fs::create_dir_all(&mapas).expect("criar Mapas");
        let hoje = agendador::data_corrente_emissora();
        std::fs::write(mapas.join(format!("{hoje}.txt")), "06:00 VH\n").expect("principal");
        std::fs::write(mapas.join(format!("comercial-{hoje}.txt")), "06:05 55\n")
            .expect("comercial");
        let base_txt = base.to_string_lossy().into_owned();

        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T05:55:00-03:00"),
        }));
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "operador-teste",
            NivelOperador::Operador,
        )));

        // Carregar o COMERCIAL: o mapa do dia NÃO fica só com os
        // comerciais — funde no principal e os dois vão ao ar.
        let comercial_txt = mapas
            .join(format!("comercial-{hoje}.txt"))
            .to_string_lossy()
            .into_owned();
        let (_, avisos) =
            motor_carregar_mapa_interno(&estado, None, comercial_txt, base_txt.clone())
                .expect("carregar comercial");
        assert!(
            avisos
                .iter()
                .any(|a| a.contains("fundidos no mapa principal")),
            "a fusão devia ser avisada: {avisos:?}"
        );
        let titulos: Vec<String> = estado
            .motor
            .lock()
            .unwrap()
            .estado()
            .fila
            .iter()
            .map(|i| i.titulo.clone())
            .collect();
        assert!(
            titulos.contains(&"v".to_string()),
            "a vinheta do principal devia estar na fila: {titulos:?}"
        );
        assert!(
            titulos.contains(&"0055 - Cliente".to_string()),
            "o spot do comercial devia estar na fila: {titulos:?}"
        );

        // O2-N3 (2.ª ronda): carregar o principal directo TAMBÉM
        // funde o comercial órfão ao lado — o comportamento antigo
        // (o spot "não devia entrar") era o defeito: os comerciais
        // programados sumiam do ar em silêncio. A fusão é
        // idempotente: recarregar não duplica o spot na fila.
        let principal_txt = mapas
            .join(format!("{hoje}.txt"))
            .to_string_lossy()
            .into_owned();
        let (_, avisos) =
            motor_carregar_mapa_interno(&estado, None, principal_txt, base_txt.clone())
                .expect("carregar principal");
        assert!(
            avisos
                .iter()
                .any(|a| a.contains("fundidos no mapa principal")),
            "o principal directo devia fundir o comercial órfão: {avisos:?}"
        );
        let titulos: Vec<String> = estado
            .motor
            .lock()
            .unwrap()
            .estado()
            .fila
            .iter()
            .map(|i| i.titulo.clone())
            .collect();
        assert!(
            titulos.contains(&"v".to_string()),
            "a vinheta devia estar na fila: {titulos:?}"
        );
        assert_eq!(
            titulos.iter().filter(|t| *t == "0055 - Cliente").count(),
            1,
            "o spot fundido entra uma só vez ao carregar o principal: {titulos:?}"
        );
        // Recarregar o principal não duplica (fusão idempotente).
        let principal_txt = mapas
            .join(format!("{hoje}.txt"))
            .to_string_lossy()
            .into_owned();
        motor_carregar_mapa_interno(&estado, None, principal_txt, base_txt)
            .expect("recarregar principal");
        let titulos: Vec<String> = estado
            .motor
            .lock()
            .unwrap()
            .estado()
            .fila
            .iter()
            .map(|i| i.titulo.clone())
            .collect();
        assert_eq!(
            titulos.iter().filter(|t| *t == "0055 - Cliente").count(),
            1,
            "recarregar não duplica o spot fundido: {titulos:?}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// O2-N3: `ler_mapa_para_carregar` funde o comercial órfão ao
    /// carregar o principal directo (texto fundido, sem duplicar as
    /// linhas do comercial); sem comercial ao lado, não funde; um
    /// ficheiro que NÃO é o principal do dia não herda os
    /// comerciais do dia.
    #[test]
    fn ler_mapa_do_dia_funde_orfao_no_principal() {
        let base = std::env::temp_dir().join(format!("playit-o2n3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mapas = base.join("Mapas");
        std::fs::create_dir_all(&mapas).expect("criar Mapas");
        let hoje = agendador::data_corrente_emissora();
        let principal = mapas.join(format!("{hoje}.txt"));
        std::fs::write(&principal, "06:00 VH\n").expect("principal");
        std::fs::write(mapas.join(format!("comercial-{hoje}.txt")), "06:05 55\n")
            .expect("comercial");
        let (caminho, texto, fundido) =
            ler_mapa_para_carregar(&principal.to_string_lossy()).expect("ler principal");
        assert!(fundido, "com órfão ao lado, devia fundir");
        assert_eq!(
            caminho, principal,
            "o caminho efectivo continua a ser o principal"
        );
        assert_eq!(
            texto.lines().filter(|l| l.contains("55")).count(),
            1,
            "a linha do comercial entra uma só vez no texto fundido: {texto:?}"
        );
        assert!(
            texto.contains("06:00 VH"),
            "o principal mantém-se: {texto:?}"
        );
        // A fusão é idempotente: ler outra vez dá o mesmo texto.
        let (_, texto2, fundido2) =
            ler_mapa_para_carregar(&principal.to_string_lossy()).expect("reler principal");
        assert!(fundido2, "na releitura também funde");
        assert_eq!(texto, texto2, "o texto fundido é estável entre leituras");
        // Sem comercial ao lado, não funde (nem inventa aviso).
        std::fs::remove_file(mapas.join(format!("comercial-{hoje}.txt"))).unwrap();
        let (_, texto_sem, fundido_sem) =
            ler_mapa_para_carregar(&principal.to_string_lossy()).expect("ler sem comercial");
        assert!(!fundido_sem, "sem órfão ao lado, não há fusão");
        assert_eq!(
            texto_sem, "06:00 VH\n",
            "sem comercial, o texto é o do principal"
        );
        // Um ficheiro que não é o principal do dia não herda os
        // comerciais do dia.
        std::fs::write(mapas.join(format!("comercial-{hoje}.txt")), "06:05 55\n")
            .expect("comercial de volta");
        let especial = mapas.join("especial.txt");
        std::fs::write(&especial, "07:00 VH\n").expect("especial");
        let (_, texto_esp, fundido_esp) =
            ler_mapa_para_carregar(&especial.to_string_lossy()).expect("ler especial");
        assert!(
            !fundido_esp,
            "o mapa especial não funde os comerciais do dia"
        );
        assert_eq!(texto_esp, "07:00 VH\n", "o especial lê-se tal como está");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Base mínima para os testes da carga do SISTEMA (O3-N1/O1-N1):
    /// `Vinhetas/v.wav` + `Mapas/<hoje>.txt` com o conteúdo dado.
    /// Devolve (base, base_txt, hoje).
    fn base_sistema(nome: &str, mapa: &str) -> (PathBuf, String, String) {
        let base = std::env::temp_dir().join(format!("playit-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio");
        let vinhetas = base.join("Vinhetas");
        std::fs::create_dir_all(&vinhetas).expect("criar Vinhetas");
        std::fs::copy(fixtures.join("musica-teste.wav"), vinhetas.join("v.wav"))
            .expect("copiar vinheta");
        let mapas = base.join("Mapas");
        std::fs::create_dir_all(&mapas).expect("criar Mapas");
        let hoje = agendador::data_corrente_emissora();
        std::fs::write(mapas.join(format!("{hoje}.txt")), mapa).expect("mapa do dia");
        (base.clone(), base.to_string_lossy().into_owned(), hoje)
    }

    /// O3-N1 (2.ª ronda): a carga do SISTEMA carrega o mapa do dia
    /// sem sessão — sem sessão, o arranque fica sem mapa. E carrega
    /// o mapa NOVO quando o ficheiro muda (é o que a virada do dia
    /// faz, ao chamar este mesmo comando no tique de 1 Hz).
    /// D1-R3-1 (3.ª ronda): com sessão de Visitante, a carga do
    /// sistema RECUSA-SE — a via do sistema é para "sem operador".
    #[test]
    fn sistema_carrega_mapa_do_dia_sem_sessao() {
        let (base, base_txt, hoje) = base_sistema("sistema-sem-sessao", "06:00 VH\n");
        let relogio = || {
            Box::new(RelogioFixo {
                iso: format!("{hoje}T05:55:00-03:00"),
            })
        };
        // Sem sessão nenhuma.
        let estado = EstadoApp::novo_com_relogio(relogio());
        let (estado_motor, _avisos, caminho) =
            carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt.clone())
                .expect("a carga do sistema não devia exigir sessão");
        assert!(
            caminho.ends_with(&format!("{hoje}.txt")),
            "o sistema carrega o mapa do dia actual: {caminho}"
        );
        assert!(
            estado_motor.fila.iter().any(|i| i.titulo == "v"),
            "a vinheta do mapa devia estar na fila: {:?}",
            estado_motor.fila
        );
        // D1-R3-1: com sessão de Visitante, a carga do sistema
        // RECUSA-SE — a via do sistema é para "sem operador" e um
        // Visitante com JS não pode forçar o recarregamento do mapa.
        let estado_visitante = EstadoApp::novo_com_relogio(relogio());
        *estado_visitante.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "visitante",
            NivelOperador::Visitante,
        )));
        let erro = carregar_mapa_do_dia_sistema_interno(&estado_visitante, None, base_txt.clone())
            .expect_err("com Visitante, a carga do sistema devia recusar");
        assert!(
            erro.contains("não tem permissão"),
            "a recusa devia explicar a falta de permissão: {erro}"
        );
        // Virada sem sessão: o ficheiro do dia muda e a carga do
        // sistema traz o mapa novo.
        std::fs::write(
            base.join("Mapas").join(format!("{hoje}.txt")),
            "06:00 VH\n06:05 VH\n06:10 VH\n",
        )
        .expect("mapa novo");
        let (estado_motor, _, _) = carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt)
            .expect("a virada sem sessão devia carregar o mapa novo");
        assert_eq!(
            estado_motor.fila.iter().filter(|i| i.titulo == "v").count(),
            3,
            "o mapa novo entra inteiro na virada: {:?}",
            estado_motor.fila
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// D1-R3-1 (3.ª ronda, regressão i): sessão de Visitante +
    /// comando de sistema → recusa, sem tocar na fila. Sem a
    /// correcção, o Visitante recarregava o mapa do dia (limpava a
    /// fila) pela porta que o H18 tinha fechado.
    #[test]
    fn sistema_com_sessao_visitante_recusa() {
        let (base, base_txt, hoje) = base_sistema("sistema-visitante-recusa", "06:00 VH\n");
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T05:55:00-03:00"),
        }));
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "visitante",
            NivelOperador::Visitante,
        )));
        let erro = carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt)
            .expect_err("Visitante não devia forçar a carga do sistema");
        assert!(
            erro.contains("não tem permissão"),
            "a recusa devia explicar a falta de permissão: {erro}"
        );
        assert!(
            estado.motor.lock().unwrap().estado().fila.is_empty(),
            "a fila não devia ter sido tocada pela tentativa recusada"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// D1-R3-1 (3.ª ronda, regressão ii): no modelo de permissões
    /// o Operador TEM `CarregarMapaDia` (`pode`, em
    /// `radio-core/src/operadores.rs`) — só o Visitante não tem.
    /// O único estado de "sessão activa sem a permissão" para um
    /// Operador é a senha temporária por trocar (`trocar_senha` —
    /// `exigir_permissao` recusa TUDO até à troca). Sem a
    /// correcção, a carga do sistema corria na mesma.
    #[test]
    fn sistema_com_senha_temporaria_recusa() {
        let (base, base_txt, _) = base_sistema("sistema-senha-temp", "06:00 VH\n");
        let estado = estado_com_sessao_troca(NivelOperador::Operador);
        // A recusa do portão chega antes de se procurar o mapa —
        // o relógio do estado de teste não importa aqui.
        let erro = carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt)
            .expect_err("com senha temporária, a carga do sistema devia recusar");
        assert!(
            erro.contains("trocar a senha"),
            "a recusa devia pedir a troca da senha: {erro}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// D1-R3-1 (3.ª ronda, regressões iii + iv): sem sessão, a
    /// pasta base pedida tem de ser a base persistida. Depois de
    /// uma carga do sistema (que persiste a base em memória), outra
    /// pasta base é recusada; a base correcta volta a carregar o
    /// mapa do dia. Sem a correcção, qualquer pasta base era aceite.
    #[test]
    fn sistema_recusa_pasta_base_diferente_da_persistida() {
        let (base, base_txt, hoje) = base_sistema("sistema-base-boa", "06:00 VH\n");
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T05:55:00-03:00"),
        }));
        carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt.clone())
            .expect("a primeira carga do sistema devia correr");
        let outra =
            std::env::temp_dir().join(format!("playit-sistema-base-outra-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outra);
        std::fs::create_dir_all(&outra).expect("criar outra base");
        let erro = carregar_mapa_do_dia_sistema_interno(
            &estado,
            None,
            outra.to_string_lossy().into_owned(),
        )
        .expect_err("pasta base diferente da persistida devia ser recusada");
        assert!(
            erro.contains("não é a pasta base guardada"),
            "a recusa devia apontar a base guardada: {erro}"
        );
        // A base correcta continua a carregar o mapa do dia.
        let (estado_motor, _, _) = carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt)
            .expect("com a base correcta, a carga do sistema devia correr");
        assert!(
            estado_motor.fila.iter().any(|i| i.titulo == "v"),
            "o mapa do dia devia carregar com a base correcta: {:?}",
            estado_motor.fila
        );
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&outra);
    }

    /// O3-N1: sem mapa do dia, a carga do sistema falha com uma
    /// mensagem clara (a UI pede o mapa ao operador) — nunca carrega
    /// um mapa de outro dia nem um exemplo.
    #[test]
    fn sistema_sem_mapa_do_dia_falha() {
        let base =
            std::env::temp_dir().join(format!("playit-sistema-vazio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("criar base");
        let estado = EstadoApp::novo();
        let erro = carregar_mapa_do_dia_sistema_interno(
            &estado,
            None,
            base.to_string_lossy().into_owned(),
        )
        .expect_err("sem mapa do dia devia falhar");
        assert!(erro.contains("Nenhum mapa do dia"), "{erro}");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// O1-N1 (2.ª ronda, parte Play It!): a carga do SISTEMA na
    /// virada preserva os itens manuais e as pausas em espera, e
    /// descarta a programação do dia anterior com o motivo certo no
    /// log ("removido na virada automática do dia" — nunca "pelo
    /// operador") e um aviso em `avisos_agenda`, que a tela mostra
    /// (o `NoAr` renderiza `avisos_agenda`).
    #[test]
    fn sistema_na_virada_preserva_manuais_e_pausas() {
        let (base, base_txt, hoje) = base_sistema("sistema-preserva", "06:00 VH\n");
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T05:55:00-03:00"),
        }));
        // Sessão de Operador só para inserir os itens manuais (a
        // inserção é um comando da UI, com portão); a virada corre
        // SEM sessão.
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "operador-teste",
            NivelOperador::Operador,
        )));
        carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt.clone())
            .expect("carga do sistema com sessão");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        motor_inserir_item_em_interno(
            &estado,
            999,
            "musica",
            "Pedido manual",
            Some(&fixture.to_string_lossy()),
            None,
            None,
        )
        .expect("inserir item manual");
        motor_inserir_pausa_interno(&estado).expect("inserir pausa manual");
        // A virada: sem sessão e o mapa do dia mudou.
        *estado.sessao.lock().unwrap() = None;
        std::fs::write(
            base.join("Mapas").join(format!("{hoje}.txt")),
            "06:00 VH\n06:05 VH\n",
        )
        .expect("mapa novo");
        let (estado_motor, _, _) = carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt)
            .expect("a virada sem sessão devia correr");
        let titulos: Vec<String> = estado_motor.fila.iter().map(|i| i.titulo.clone()).collect();
        assert!(
            titulos.contains(&"Pedido manual".to_string()),
            "o item manual sobrevive à virada: {titulos:?}"
        );
        assert!(
            titulos.contains(&"Pausa manual".to_string()),
            "a pausa manual em espera sobrevive à virada: {titulos:?}"
        );
        assert_eq!(
            estado_motor.fila.iter().filter(|i| i.titulo == "v").count(),
            2,
            "o mapa novo entra (2 vinhetas): {titulos:?}"
        );
        assert!(
            estado_motor
                .avisos_agenda
                .iter()
                .any(|a| a.contains("2 itens manuais preservados na fila")),
            "o aviso da preservação chega ao estado (e à tela): {:?}",
            estado_motor.avisos_agenda
        );
        let log = estado.motor.lock().unwrap().log().clone();
        assert!(
            log.entries
                .iter()
                .any(|e| e.cut_reason.as_deref() == Some("removido na virada automática do dia")),
            "o descarte vai para o log com o motivo da virada: {:?}",
            log.entries
                .iter()
                .map(|e| (&e.title_snapshot, &e.cut_reason))
                .collect::<Vec<_>>()
        );
        assert!(
            !log.entries.iter().any(|e| e
                .cut_reason
                .as_deref()
                .is_some_and(|m| m.contains("pelo operador"))),
            "o log nunca culpa o operador por um descarte automático"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// D3-R4-1 (4.ª ronda, consequência não prevista do portão
    /// D1-R3-1): a virada do dia é um evento de sistema — fica
    /// ISENTA do portão. Com uma sessão de Visitante activa na
    /// virada, o mapa do dia novo tem de entrar no ar na mesma
    /// (com os manuais/pausas preservados). Sem a correcção, a
    /// carga do sistema recusa-se com "não tem permissão" e o dia
    /// novo nunca vira até ao logout. A agenda é posta com a data
    /// de ontem (é o estado do motor à virada: mapa carregado
    /// ontem, data corrente hoje) e sem bloco noturno no ar — é o
    /// mesmo predicado que o tique da UI usa
    /// (`precisa_trocar_dia`).
    #[test]
    fn sistema_na_virada_com_sessao_visitante_carrega() {
        let (base, base_txt, hoje) = base_sistema("sistema-virada-visitante", "06:00 VH\n");
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T05:55:00-03:00"),
        }));
        // Sessão de Operador só para a carga inicial e para inserir
        // os itens manuais (a inserção é um comando da UI, com
        // portão); a virada corre COM sessão de Visitante.
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "operador-teste",
            NivelOperador::Operador,
        )));
        carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt.clone())
            .expect("carga do sistema com sessão");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        motor_inserir_item_em_interno(
            &estado,
            999,
            "musica",
            "Pedido manual",
            Some(&fixture.to_string_lossy()),
            None,
            None,
        )
        .expect("inserir item manual");
        motor_inserir_pausa_interno(&estado).expect("inserir pausa manual");
        // A virada: o mapa do dia mudou e a agenda é de ontem.
        std::fs::write(
            base.join("Mapas").join(format!("{hoje}.txt")),
            "06:00 VH\n06:05 VH\n",
        )
        .expect("mapa novo");
        let (ano, mes, dia, _, _, _) = mapa_dia::data_hora_emissora(agora_epoch() - 86_400);
        let ontem = format!("{ano:04}-{mes:02}-{dia:02}");
        {
            let mut motor = estado.motor.lock().unwrap();
            let mut agenda = motor
                .agenda()
                .expect("a carga devia ter definido a agenda")
                .clone();
            agenda.date = ontem;
            motor.definir_agenda(agenda);
        }
        // O Visitante fica com sessão activa na virada.
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "visitante",
            NivelOperador::Visitante,
        )));
        let (estado_motor, _, _) = carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt)
            .expect("a virada com Visitante devia correr — a virada é um evento de sistema");
        let titulos: Vec<String> = estado_motor.fila.iter().map(|i| i.titulo.clone()).collect();
        assert!(
            titulos.contains(&"Pedido manual".to_string()),
            "o item manual sobrevive à virada com Visitante: {titulos:?}"
        );
        assert!(
            titulos.contains(&"Pausa manual".to_string()),
            "a pausa manual em espera sobrevive à virada com Visitante: {titulos:?}"
        );
        assert_eq!(
            estado_motor.fila.iter().filter(|i| i.titulo == "v").count(),
            2,
            "o mapa novo entra (2 vinhetas) mesmo com Visitante: {titulos:?}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// H17 completo (2.ª ronda): o spot registado depois da carga do
    /// mapa entra na fila sem "Actualizar fila" — a verificação da
    /// Entrada re-resolve os marcadores com o registo actual (é a
    /// chamada a partir do caminho da app; o método do motor já tem
    /// os seus próprios testes de regressão no radio-core).
    #[test]
    fn verificar_entrada_resolve_marcador_do_mapa() {
        let (base, base_txt, hoje) = base_sistema("h17-entrada", "06:00 VH\n06:05 55\n");
        // Comerciais/ vazio de propósito: o spot 55 ainda não existe
        // — na carga, fica na fila como marcador sem ficheiro.
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T05:55:00-03:00"),
        }));
        *estado.sessao.lock().unwrap() = Some(Sessao::nova(operador_teste(
            "operador-teste",
            NivelOperador::Operador,
        )));
        carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt.clone())
            .expect("carga do sistema");
        let fila = estado.motor.lock().unwrap().estado().fila;
        assert!(
            fila.iter()
                .any(|i| i.titulo == "Comercial 55" && i.caminho.is_none()),
            "o spot por registar devia ficar na fila como marcador: {:?}",
            fila.iter()
                .map(|i| (&i.titulo, &i.caminho))
                .collect::<Vec<_>>()
        );
        // A redação regista o spot: o ficheiro vai para Comerciais/
        // com sidecar e o registo central é actualizado.
        let origem_dir = base.join("origem");
        std::fs::create_dir_all(&origem_dir).expect("criar origem");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("spot-0055-teste.wav");
        let origem = origem_dir.join("0055 - Cliente.wav");
        std::fs::copy(&fixture, &origem).expect("copiar spot");
        crate::registrar::registar_ficheiro_resultado(
            &origem.to_string_lossy(),
            crate::registrar::OpcoesRegisto {
                tipo: Some("comercial".to_string()),
                codigo: Some("55".to_string()),
                valido_de: None,
                valido_ate: None,
            },
            &base.join("Comerciais"),
        )
        .expect("registar o spot");
        // A vigilância da Entrada (15 s) re-lê o registo e resolve
        // o marcador — sem recarregar o mapa.
        verificar_entrada_interno(&estado, base_txt).expect("verificar Entrada");
        let estado_motor = estado.motor.lock().unwrap().estado();
        assert!(
            estado_motor
                .fila
                .iter()
                .any(|i| i.titulo == "0055 - Cliente" && i.caminho.is_some()),
            "o marcador devia estar resolvido depois da verificação: {:?}",
            estado_motor
                .fila
                .iter()
                .map(|i| (&i.titulo, &i.caminho))
                .collect::<Vec<_>>()
        );
        assert!(
            !estado_motor
                .fila
                .iter()
                .any(|i| i.titulo == "Comercial 55" && i.caminho.is_none()),
            "não devia restar o marcador por resolver"
        );
        assert!(
            estado_motor
                .avisos_agenda
                .iter()
                .any(|a| a.contains("foi resolvido e entrou na fila")),
            "a resolução avisa na agenda: {:?}",
            estado_motor.avisos_agenda
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// O3-N9 (3.ª ronda, regressão): SEM sessão, o spot registado
    /// pela redacção resolve o marcador "Por resolver" — a sonda de
    /// 15 s re-lê `registos.json` do disco e re-resolve os
    /// marcadores, no lugar, sem duplicar a fila. Sem a correcção,
    /// `verificar_entrada_interno` recusava-se sem sessão e o
    /// marcador ficava por resolver até ao login ou à virada. A
    /// via de sistema NUNCA importa sidecars nem reescreve
    /// `registos.json`: o ficheiro no disco fica byte a byte igual
    /// e um sidecar à espera na Entrada não é importado.
    #[test]
    fn verificar_entrada_sem_sessao_resolve_marcador_do_mapa() {
        let (base, base_txt, hoje) = base_sistema("h17-sem-sessao", "06:00 VH\n06:05 55\n");
        // Comerciais/ vazio de propósito: o spot 55 ainda não existe
        // — na carga, fica na fila como marcador sem ficheiro.
        let estado = EstadoApp::novo_com_relogio(Box::new(RelogioFixo {
            iso: format!("{hoje}T05:55:00-03:00"),
        }));
        // Sem sessão nenhuma: a carga do sistema carrega o mapa.
        carregar_mapa_do_dia_sistema_interno(&estado, None, base_txt.clone())
            .expect("carga do sistema sem sessão");
        let fila = estado.motor.lock().unwrap().estado().fila;
        assert_eq!(
            fila.len(),
            2,
            "a fila devia ter a vinheta e o marcador: {fila:?}"
        );
        assert!(
            fila.iter()
                .any(|i| i.titulo == "Comercial 55" && i.caminho.is_none()),
            "o spot por registar devia ficar na fila como marcador: {:?}",
            fila.iter()
                .map(|i| (&i.titulo, &i.caminho))
                .collect::<Vec<_>>()
        );
        // A redação regista o spot: o ficheiro vai para Comerciais/
        // com sidecar e o registo central é actualizado no disco.
        let origem_dir = base.join("origem");
        std::fs::create_dir_all(&origem_dir).expect("criar origem");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("spot-0055-teste.wav");
        let origem = origem_dir.join("0055 - Cliente.wav");
        std::fs::copy(&fixture, &origem).expect("copiar spot");
        crate::registrar::registar_ficheiro_resultado(
            &origem.to_string_lossy(),
            crate::registrar::OpcoesRegisto {
                tipo: Some("comercial".to_string()),
                codigo: Some("55".to_string()),
                valido_de: None,
                valido_ate: None,
            },
            &base.join("Comerciais"),
        )
        .expect("registar o spot");
        // Um sidecar à espera na Entrada (a via de sistema não o
        // pode importar sem sessão — C8).
        let entrada = base.join("Entrada");
        std::fs::create_dir_all(&entrada).expect("criar Entrada");
        let fantasma = entrada.join("0099 - Fantasma.wav");
        std::fs::copy(&fixture, &fantasma).expect("copiar fantasma");
        let registo_fantasma = FicheiroRegistado::novo(
            &fantasma.to_string_lossy(),
            radio_core::TipoFicheiro::Comercial,
            Some("99"),
            None,
            None,
            None,
            agora_epoch(),
            None,
            None,
        )
        .expect("registo do fantasma");
        escrever_sidecar(&registo_fantasma).expect("escrever sidecar do fantasma");
        let registo_antes =
            std::fs::read_to_string(base.join(NOME_FICHEIRO_REGISTO)).expect("ler registos.json");
        // A sonda de 15 s, SEM sessão: re-lê o registo e resolve o
        // marcador — sem recarregar o mapa e sem importar nada.
        let devolvido = verificar_entrada_interno(&estado, base_txt)
            .expect("sem sessão, a verificação devia correr o caminho de sistema");
        assert_eq!(devolvido, 0, "nada foi indexado na Entrada sem sessão");
        let registo_depois =
            std::fs::read_to_string(base.join(NOME_FICHEIRO_REGISTO)).expect("reler registos.json");
        assert_eq!(
            registo_depois, registo_antes,
            "a via de sistema nunca reescreve registos.json"
        );
        assert!(
            estado
                .registro_ficheiros
                .lock()
                .unwrap()
                .ficheiros
                .iter()
                .all(|f| f.codigo.as_deref() != Some("99")),
            "o sidecar da Entrada não devia ter sido importado sem sessão"
        );
        let estado_motor = estado.motor.lock().unwrap().estado();
        assert_eq!(
            estado_motor.fila.len(),
            2,
            "a resolução não duplica a fila: {:?}",
            estado_motor
                .fila
                .iter()
                .map(|i| &i.titulo)
                .collect::<Vec<_>>()
        );
        assert!(
            estado_motor
                .fila
                .iter()
                .any(|i| i.titulo == "0055 - Cliente" && i.caminho.is_some()),
            "o marcador devia estar resolvido depois da verificação sem sessão: {:?}",
            estado_motor
                .fila
                .iter()
                .map(|i| (&i.titulo, &i.caminho))
                .collect::<Vec<_>>()
        );
        assert!(
            !estado_motor
                .fila
                .iter()
                .any(|i| i.titulo == "Comercial 55" && i.caminho.is_none()),
            "não devia restar o marcador por resolver"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // ─── Pré-carga em duas fases (H25) ─────────────────────────────

    #[test]
    fn precarga_em_duas_fases_instala_o_proximo() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        motor_inserir_item_em_interno(
            &estado,
            0,
            "musica",
            "Música teste",
            Some(&fixture.to_string_lossy()),
            None,
            None,
        )
        .expect("inserir item manual");
        assert!(
            estado.motor.lock().unwrap().estado().proximo.is_none(),
            "antes da pré-carga não há próximo instalado"
        );
        crate::audio::precarregar_em_duas_fases(&estado.motor);
        let estado_motor = estado.motor.lock().unwrap().estado();
        let proximo = estado_motor
            .proximo
            .as_ref()
            .expect("a pré-carga em duas fases devia instalar o próximo");
        assert_eq!(proximo.titulo, "Música teste");
        assert!(
            estado_motor.fila.is_empty(),
            "o item pré-carregado sai da fila visível (é o próximo)"
        );
    }

    #[test]
    fn precarga_em_duas_fases_rejeita_item_sem_decode() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        motor_inserir_item_em_interno(
            &estado,
            0,
            "musica",
            "Ficheiro em falta",
            Some("/nao/existe/falta.wav"),
            None,
            None,
        )
        .expect("inserir item manual");
        let log_antes = estado.motor.lock().unwrap().estado().total_log;
        crate::audio::precarregar_em_duas_fases(&estado.motor);
        let estado_motor = estado.motor.lock().unwrap().estado();
        assert!(
            estado_motor.fila.is_empty(),
            "o item que falha o decode é removido da fila"
        );
        assert!(estado_motor.proximo.is_none(), "nada fica pré-carregado");
        assert!(
            estado_motor.total_log > log_antes,
            "o salto fica registado no log"
        );
    }

    // ─── Log com SHA-256 do registo (H12) ─────────────────────────

    #[test]
    fn log_traz_sha256_do_registo_quando_o_ficheiro_toca() {
        // Base com `registos.json`: a música de teste registada com
        // o SHA-256 real do ficheiro. Depois de preparar a base (H12
        // liga o registo ao motor), tocar a música e renderizar até
        // ao fim: a entrada do log traz o `sha256_snapshot` do
        // registo — sem a ligação, ficava vazio.
        let base = std::env::temp_dir().join(format!("playit-h12-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("criar base");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio")
            .join("musica-teste.wav");
        let (sha256, _md5) = radio_core::track::hash_file(&fixture).expect("hash do fixture");
        let mut registro = RegistroFicheiros::novo();
        let registado = radio_core::FicheiroRegistado::novo(
            &fixture.to_string_lossy(),
            radio_core::TipoFicheiro::Musica,
            Some("MUS1"),
            Some(sha256.clone()),
            None,
            Some(2000),
            0,
            None,
            None,
        )
        .expect("registo de teste");
        registro.adicionar(registado).expect("adicionar registo");
        registro
            .guardar_em_ficheiro(base.join(NOME_FICHEIRO_REGISTO))
            .expect("guardar registos.json");

        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        preparar_base_interno(&estado, &base).expect("preparar base");
        motor_inserir_item_em_interno(
            &estado,
            0,
            "musica",
            "Música teste",
            Some(&fixture.to_string_lossy()),
            None,
            None,
        )
        .expect("inserir item manual");
        {
            let mut motor = estado.motor.lock().unwrap();
            motor.tocar();
            // Renderizar até a entrada do log fechar (~2 s de áudio).
            for _ in 0..200 {
                let _ = motor.renderizar(4096);
                if motor.log().entries.iter().any(|e| e.ended_at.is_some()) {
                    break;
                }
            }
        }
        let entradas = estado.motor.lock().unwrap().log().entries.clone();
        let entrada = entradas
            .iter()
            .find(|e| e.title_snapshot == "Música teste")
            .expect("o item tocado devia estar no log");
        assert_eq!(
            entrada.sha256_snapshot.as_deref(),
            Some(sha256.as_str()),
            "o log devia trazer o SHA-256 do registo"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // ─── Listar ficheiros da pasta (P0-1) ───────────────────────────

    #[test]
    fn listar_ficheiros_pasta_com_registo_e_duracao() {
        // Base de teste: 3 áudios de fixture + 1 texto + 1 ficheiro
        // fora do âmbito (PDF — não aparece na lista).
        let base = std::env::temp_dir().join(format!("playit-listar-pasta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musicas = base.join("Musicas");
        std::fs::create_dir_all(&musicas).expect("criar Musicas");
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio");
        for nome in [
            "musica-teste.wav",
            "spot-0055-teste.wav",
            "whatsapp-teste.opus",
        ] {
            std::fs::copy(fixtures.join(nome), musicas.join(nome)).expect("copiar fixture");
        }
        std::fs::write(musicas.join("aviso.txt"), "texto ao vivo\n").expect("escrever txt");
        std::fs::write(musicas.join("lixo.pdf"), "%PDF").expect("escrever pdf");
        // `pastas.json` com a pasta a listar (caminho absoluto).
        let pastas_json = serde_json::json!([{
            "codigo": "MUS",
            "nome": "Músicas FM",
            "caminho": musicas.to_string_lossy(),
            "tipo": "musica",
        }]);
        std::fs::write(
            base.join("pastas.json"),
            serde_json::to_string_pretty(&pastas_json).unwrap(),
        )
        .expect("escrever pastas.json");
        // `registos.json`: só a música de teste está registada, com
        // duração já medida (2000 ms) e código — a duração vem do
        // registo, sem sondar o ficheiro.
        let mut registro = RegistroFicheiros::novo();
        let caminho_musica = musicas.join("musica-teste.wav");
        let registado = radio_core::FicheiroRegistado::novo(
            &caminho_musica.to_string_lossy(),
            radio_core::TipoFicheiro::Musica,
            Some("MUS1"),
            None,
            None,
            Some(2000),
            0,
            None,
            None,
        )
        .expect("registo de teste");
        registro.adicionar(registado).expect("adicionar registo");
        registro
            .guardar_em_ficheiro(base.join(NOME_FICHEIRO_REGISTO))
            .expect("guardar registos.json");

        let lista =
            listar_ficheiros_pasta_interno(&base.to_string_lossy(), "MUS").expect("listar pasta");
        // 3 áudios + 1 texto; o PDF fica de fora.
        assert_eq!(lista.len(), 4, "áudios + texto, sem o PDF");
        let nomes: Vec<&str> = lista.iter().map(|f| f.nome.as_str()).collect();
        assert!(nomes.contains(&"musica-teste.wav"));
        assert!(nomes.contains(&"spot-0055-teste.wav"));
        assert!(nomes.contains(&"whatsapp-teste.opus"));
        assert!(nomes.contains(&"aviso.txt"));
        assert!(!nomes.contains(&"lixo.pdf"));
        // O registado traz o código e a duração do registo.
        let musica = lista
            .iter()
            .find(|f| f.nome == "musica-teste.wav")
            .expect("música registada na lista");
        assert_eq!(musica.codigo.as_deref(), Some("MUS1"));
        assert_eq!(musica.duracao_ms, Some(2000));
        assert_eq!(musica.tipo, "musica");
        // O não registado não tem código; a duração vem do ffmpeg
        // (há ffmpeg neste VM) ou fica por medir sem ele.
        let spot = lista
            .iter()
            .find(|f| f.nome == "spot-0055-teste.wav")
            .expect("spot na lista");
        assert_eq!(spot.codigo, None);
        assert!(
            spot.duracao_ms.is_none() || spot.duracao_ms.unwrap() > 0,
            "duração medida ou por medir, nunca zero"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn listar_ficheiros_pasta_duracao_do_sidecar() {
        // H26: um ficheiro NÃO registado no registo central, mas com
        // sidecar `<ficheiro>.registro.json` com duração, traz a
        // duração do sidecar — sem decodificar nem lançar o ffmpeg
        // para a medir. O valor 12345 é deliberadamente diferente
        // da duração real do fixture (~2 s): se viesse do ffmpeg,
        // o teste falhava.
        let base =
            std::env::temp_dir().join(format!("playit-listar-sidecar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let musicas = base.join("Musicas");
        std::fs::create_dir_all(&musicas).expect("criar Musicas");
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("fixtures")
            .join("audio");
        std::fs::copy(
            fixtures.join("spot-0055-teste.wav"),
            musicas.join("spot-0055-teste.wav"),
        )
        .expect("copiar fixture");
        let pastas_json = serde_json::json!([{
            "codigo": "COM",
            "nome": "Comerciais",
            "caminho": musicas.to_string_lossy(),
            "tipo": "comercial",
        }]);
        std::fs::write(
            base.join("pastas.json"),
            serde_json::to_string_pretty(&pastas_json).unwrap(),
        )
        .expect("escrever pastas.json");
        std::fs::write(
            musicas.join("spot-0055-teste.wav.registro.json"),
            "{\"ficheiro\": \"spot-0055-teste.wav\", \"sha256\": null, \"md5\": null, \"duracao_ms\": 12345, \"registado_em\": \"2026-12-09T06:00:00-03:00\", \"codigo\": \"55\", \"tipo\": \"comercial\", \"valido_de\": null, \"valido_ate\": null}",
        )
        .expect("escrever sidecar");
        // Sem `registos.json` — o ficheiro não está no registo central.

        let lista =
            listar_ficheiros_pasta_interno(&base.to_string_lossy(), "COM").expect("listar pasta");
        assert_eq!(lista.len(), 1, "só o spot");
        let spot = &lista[0];
        assert_eq!(spot.nome, "spot-0055-teste.wav");
        assert_eq!(spot.codigo, None, "não está no registo central");
        assert_eq!(
            spot.duracao_ms,
            Some(12345),
            "a duração devia vir do sidecar, não do ffmpeg"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn listar_ficheiros_pasta_codigo_desconhecido_recusa() {
        let base =
            std::env::temp_dir().join(format!("playit-listar-pasta-erro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("criar base");
        let erro = listar_ficheiros_pasta_interno(&base.to_string_lossy(), "XXX")
            .expect_err("código desconhecido devia recusar");
        assert!(erro.contains("XXX"), "{erro}");
        let _ = std::fs::remove_dir_all(&base);
    }

    // ── Pré-escuta (CUE, P0-6) ──────────────────────────────────────
    //
    // Sem hardware neste VM: os testes cobrem o portão de permissão,
    // o aviso de dispositivo por configurar / igual ao do ar e o
    // estado — nunca abrem um stream do cpal.

    #[test]
    fn pre_escutar_sem_sessao_recusa() {
        let estado = estado_com_sessao(None);
        let erro = pre_escutar_interno(&estado, "/radio/spot.wav", None, None, None)
            .expect_err("sem sessão devia recusar");
        assert!(erro.contains("iniciar sessão"), "{erro}");
    }

    #[test]
    fn pre_escutar_visitante_recusa() {
        let estado = estado_com_sessao(Some(NivelOperador::Visitante));
        let erro = pre_escutar_interno(&estado, "/radio/spot.wav", None, None, None)
            .expect_err("visitante devia recusar");
        assert!(erro.contains("não tem permissão"), "{erro}");
    }

    #[test]
    fn pre_escutar_sem_dispositivo_avisa() {
        // Operador com permissão, mas sem dispositivo configurado:
        // falha com o aviso (não chega a tocar no hardware).
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        let erro = pre_escutar_interno(&estado, "/radio/spot.wav", None, None, None)
            .expect_err("sem dispositivo devia recusar com o aviso");
        assert!(erro.contains("não configurada"), "{erro}");
    }

    #[test]
    fn parar_pre_escuta_e_estado_sem_sessao() {
        // Parar exige sessão; ler o estado não.
        let estado = estado_com_sessao(None);
        let estado_cue = estado_pre_escuta_interno(&estado).expect("ler o estado");
        assert!(!estado_cue.a_tocar);
        assert_eq!(estado_cue.dispositivo, None);
        let erro = parar_pre_escuta_interno(&estado).expect_err("parar sem sessão devia recusar");
        assert!(erro.contains("iniciar sessão"), "{erro}");
    }

    #[test]
    fn parar_pre_escuta_operador_limpa() {
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        let estado_cue = parar_pre_escuta_interno(&estado).expect("parar");
        assert!(!estado_cue.a_tocar);
    }

    #[test]
    fn motor_dispositivo_ar_desligado_e_none() {
        let estado = estado_com_sessao(None);
        let dispositivo = motor_dispositivo_ar_interno(&estado).expect("ler o dispositivo do ar");
        assert_eq!(dispositivo, None);
    }

    #[test]
    fn pre_escutar_no_dispositivo_do_ar_recusa() {
        // Com o dispositivo CUE igual ao do ar, a escuta recusa —
        // mesmo com sessão de operador. O dispositivo do ar é
        // simulado marcando-o no runtime (o áudio não arranca).
        let estado = estado_com_sessao(Some(NivelOperador::Operador));
        {
            let mut audio = estado.audio.lock().unwrap();
            audio.dispositivo = Some("Saída principal".to_string());
        }
        {
            let mut cue = estado.pre_escuta.lock().unwrap();
            cue.definir_dispositivo(Some("Saída principal".to_string()));
        }
        let erro = pre_escutar_interno(&estado, "/radio/spot.wav", None, None, None)
            .expect_err("dispositivo igual ao do ar devia recusar");
        assert!(erro.contains("mesmo dispositivo do ar"), "{erro}");
    }

    #[test]
    fn titulo_ficheiro_usa_o_nome_sem_extensao() {
        assert_eq!(titulo_ficheiro("/radio/spot-0055.wav", None), "spot-0055");
        assert_eq!(
            titulo_ficheiro("/radio/spot.wav", Some("Spot da loja".to_string())),
            "Spot da loja"
        );
        assert_eq!(
            titulo_ficheiro("/radio/spot.wav", Some("  ".to_string())),
            "spot"
        );
    }
}
