// Play It! — camada Tauri (comandos finos).
//
// REGRA DO GUIA (§3.2): esta camada NÃO tem lógica de rádio.
// Cada comando só valida a entrada, chama o radio-core e devolve o
// resultado à UI. O motor de áudio vive em audio.rs (esqueleto, Prompt 2)
// e a lógica de fila/mapa/log vive no crate `radio_core`.
//
// ─── CONTRATO COM O radio-core (ler antes de mexer) ─────────────────────
// O core está a ser construído em paralelo
// (https://github.com/therobertojr/radio-core, branch main) com ESTES
// nomes — usados exatamente como no contrato:
//
//   radio_core::map_parser::{parse_map, MapFile, MapItemKind}
//   radio_core::queue::{PlayQueue, QueueItem, QueueItemKind, QueueOrigin}
//   radio_core::play_log::{PlayLog, PlayLogEntry}
//   radio_core::track::{Track, CuePoints}
//   radio_core::schedule::{Block, BlockMode}
//
// ASSUNÇÕES feitas neste scaffold (a confirmar com o primeiro `cargo check`
// assim que o core publicar o primeiro commit — ver docs/ARQUITETURA.md):
//   A1. `parse_map(&str) -> Result<MapFile, E>` onde `E: std::fmt::Display`.
//   A2. `MapFile`, `QueueItem` e `PlayLogEntry` implementam `Debug`.
//   A3. `PlayQueue::new() -> PlayQueue`, com `adicionar(item)`,
//       `pular() -> Option<QueueItem>`, `limpar()` e `itens() -> &[QueueItem]`.
//   A4. `QueueItem::novo(kind: QueueItemKind, origem: QueueOrigin, rotulo: String)`.
//   A5. Variantes de `QueueItemKind`: Musica, Comercial, Vinheta,
//       VinhetaHora, HoraCerta, Texto, Trilha.
//   A6. Variantes de `QueueOrigin`: Programado, Manual, Botoneira.
//   A7. `PlayLog::new() -> PlayLog`, com `registar(entrada: PlayLogEntry)`.
//   A8. `PlayLogEntry::novo(descricao: String, origem: QueueOrigin,
//       operador: String, foi_ao_ar: bool)`.
// Se alguma assunção estiver errada, o compilador aponta o sítio exato:
// corrigir SÓ a função marcada com TODO(CONTRATO) — não inventar outra API.
//
// NOTA DE DESIGN: `obter_fila` / `carregar_mapa` devolvem `Vec<String>`
// (strings legíveis) em vez de serializarem os tipos do core. Isto é
// deliberado no scaffold: evita exigir `Serialize` aos tipos do core
// antes de a API dele congelar. Quando o core congelar, trocar a
// formatação `Debug` por `serde` — ver TODO(CONTRATO) em cada comando.

use std::sync::Mutex;

use radio_core::map_parser::{parse_map, MapFile, MapItemKind};
use radio_core::play_log::{PlayLog, PlayLogEntry};
use radio_core::queue::{PlayQueue, QueueItem, QueueItemKind, QueueOrigin};
use radio_core::schedule::{Block, BlockMode};
use radio_core::track::{CuePoints, Track};
use tauri::State;

pub mod audio;
pub mod registrar;

/// Estado partilhado da app: a fila e o log vivem no radio-core,
/// guardados atrás de um Mutex (um único caminho canónico por ação,
/// guia §3.2, regra 3). O log é só em memória neste scaffold; a
/// persistência em SQLite (`radio.db`, guia §7) chega com o Record It!.
pub struct EstadoApp {
    fila: Mutex<PlayQueue>,
    log: Mutex<PlayLog>,
}

impl EstadoApp {
    fn novo() -> Self {
        Self {
            fila: Mutex::new(PlayQueue::new()),
            log: Mutex::new(PlayLog::new()),
        }
    }
}

/// Formata um item do core como string legível para a UI.
/// TODO(CONTRATO): trocar `Debug` por serialização estruturada
/// (ex.: `serde_json`) quando o core congelar os tipos.
fn item_legivel<T: std::fmt::Debug>(item: &T) -> String {
    format!("{item:?}")
}

/// Converte o `tipo` vindo da UI ("musica" | "comercial" | ...) no
/// `QueueItemKind` do core.
/// TODO(CONTRATO): confirmar os nomes das variantes com o core (A5).
fn tipo_para_kind(tipo: &str) -> Result<QueueItemKind, String> {
    match tipo.to_lowercase().as_str() {
        "musica" | "música" => Ok(QueueItemKind::Musica),
        "comercial" | "spot" => Ok(QueueItemKind::Comercial),
        "vinheta" => Ok(QueueItemKind::Vinheta),
        "vinheta_hora" | "vhc" => Ok(QueueItemKind::VinhetaHora),
        "hora_certa" | "hc" => Ok(QueueItemKind::HoraCerta),
        "texto" | "texto_ao_vivo" => Ok(QueueItemKind::Texto),
        "trilha" => Ok(QueueItemKind::Trilha),
        outro => Err(format!("Tipo de item desconhecido: \"{outro}\"")),
    }
}

/// Converte a `origem` vinda da UI no `QueueOrigin` do core.
/// TODO(CONTRATO): confirmar os nomes das variantes com o core (A6).
fn origem_para_origin(origem: &str) -> QueueOrigin {
    match origem.to_lowercase().as_str() {
        "botoneira" => QueueOrigin::Botoneira,
        "manual" => QueueOrigin::Manual,
        _ => QueueOrigin::Programado,
    }
}

// ─── Comandos Tauri ─────────────────────────────────────────────────────

/// Lê um mapa comercial / grade musical em `.txt` com o parser do
/// radio-core e devolve os itens como strings legíveis.
///
/// O Play It! lê o `.txt` puro, sem precisar do Make It! instalado
/// (guia §5.1, R5): o operador pode montar o mapa no Bloco de Notas.
/// Erros do parser (ex.: código desconhecido com nº da linha) chegam
/// à UI como `Err(String)` — o resto do mapa não é descartado pelo
/// parser, só a leitura deste ficheiro falha e a UI mostra o erro.
#[tauri::command]
fn carregar_mapa(caminho: String) -> Result<Vec<String>, String> {
    let conteudo = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("Não foi possível ler o mapa \"{caminho}\": {e}"))?;
    let mapa: MapFile = parse_map(&conteudo)
        .map_err(|e| format!("Mapa inválido ({caminho}): {e}"))?;
    // TODO(CONTRATO): quando o core congelar os campos de `MapFile`,
    // devolver um item por entrada (hora + código + tipo) em vez da
    // representação Debug do mapa inteiro.
    Ok(vec![format!("Mapa \"{caminho}\" carregado:\n{mapa:#?}")])
}

/// Adiciona um item à fila (origem: programado | manual | botoneira).
#[tauri::command]
fn fila_adicionar(
    estado: State<EstadoApp>,
    rotulo: String,
    tipo: String,
    origem: String,
) -> Result<Vec<String>, String> {
    let kind = tipo_para_kind(&tipo)?;
    let origin = origem_para_origin(&origem);
    // TODO(CONTRATO): confirmar o construtor de `QueueItem` com o core (A4).
    let item = QueueItem::novo(kind, origin, rotulo);
    let mut fila = estado.fila.lock().map_err(|e| format!("Fila bloqueada: {e}"))?;
    fila.adicionar(item);
    Ok(fila.itens().iter().map(item_legivel).collect())
}

/// Pula o item atual da fila e devolve a fila restante.
#[tauri::command]
fn fila_pular(estado: State<EstadoApp>) -> Result<Vec<String>, String> {
    let mut fila = estado.fila.lock().map_err(|e| format!("Fila bloqueada: {e}"))?;
    let pulado = fila.pular();
    let mut resultado: Vec<String> = fila.itens().iter().map(item_legivel).collect();
    if let Some(item) = pulado {
        resultado.insert(0, format!("Pulado: {}", item_legivel(&item)));
    }
    Ok(resultado)
}

/// Limpa a fila toda.
#[tauri::command]
fn fila_limpar(estado: State<EstadoApp>) -> Result<Vec<String>, String> {
    let mut fila = estado.fila.lock().map_err(|e| format!("Fila bloqueada: {e}"))?;
    fila.limpar();
    Ok(Vec::new())
}

/// Devolve a fila atual como strings legíveis.
#[tauri::command]
fn obter_fila(estado: State<EstadoApp>) -> Result<Vec<String>, String> {
    let fila = estado.fila.lock().map_err(|e| format!("Fila bloqueada: {e}"))?;
    Ok(fila.itens().iter().map(item_legivel).collect())
}

/// Regista uma execução no log (ESQUELETO: grava `PlayLogEntry` em
/// memória; a persistência em SQLite e a reconciliação com a gravação
/// chegam com o Record It! — guia §6).
///
/// `foi_ao_ar` é `true` neste comando porque ele só é chamado para
/// itens que efetivamente foram ao ar. Itens pulados / em falta são
/// registados pelo motor com `foi_ao_ar = false` e motivo de corte.
#[tauri::command]
fn registrar_execucao(
    estado: State<EstadoApp>,
    descricao: String,
    origem: String,
    operador: String,
) -> Result<String, String> {
    // TODO(CONTRATO): confirmar o construtor de `PlayLogEntry` e o
    // método de registo de `PlayLog` com o core (A7, A8).
    let entrada = PlayLogEntry::novo(descricao.clone(), origem_para_origin(&origem), operador, true);
    let mut log = estado.log.lock().map_err(|e| format!("Log bloqueado: {e}"))?;
    log.registar(entrada);
    Ok(format!("Execução registada: {descricao}"))
}

/// Versão/origem do radio-core ligado a este build + os tipos do
/// contrato que este scaffold usa (prova de que os nomes estão certos).
#[tauri::command]
fn versao_core() -> String {
    // Usa os restantes tipos do contrato sem inventar métodos sobre
    // eles: `Track`/`CuePoints` (pontos não-destrutivos, guia §2.1) e
    // `Block`/`BlockMode` (relógio operacional FIXO/LOCKED/DESCARTE,
    // guia §4.2) são consumidos pelo motor (Prompt 2), não por esta
    // camada — aqui só se verifica que os nomes existem no core.
    let _ = std::any::type_name::<Track>();
    let _ = std::any::type_name::<CuePoints>();
    let _ = std::any::type_name::<Block>();
    let _ = std::any::type_name::<BlockMode>();
    let _ = std::any::type_name::<MapItemKind>();
    format!(
        "radio-core (git https://github.com/therobertojr/radio-core, branch main) · Play It! {} · tipos do contrato: MapFile, MapItemKind, PlayQueue, QueueItem, QueueItemKind, QueueOrigin, PlayLog, PlayLogEntry, Track, CuePoints, Block, BlockMode",
        env!("CARGO_PKG_VERSION")
    )
}

/// Arranque da aplicação Tauri.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(EstadoApp::novo())
        .invoke_handler(tauri::generate_handler![
            carregar_mapa,
            fila_adicionar,
            fila_pular,
            fila_limpar,
            obter_fila,
            registrar_execucao,
            versao_core
        ])
        .run(tauri::generate_context!())
        .expect("erro ao correr a aplicação Play It!");
}
