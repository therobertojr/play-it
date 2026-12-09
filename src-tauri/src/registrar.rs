// Play It! — Registrar (menu de contexto "Registrar no Play It!").
//
// O Registrar, corrido uma vez com --install, escreve no registo do
// Windows um verbo de contexto; depois, botão direito num áudio →
// "Registrar" → o spot fica registado para o PC do ar.
//
// O mesmo binário do Play It! faz esse papel:
//   play-it --install                regista o verbo (uma vez)
//   play-it --uninstall              remove o verbo
//   play-it --register <ficheiro>    regista um áudio (o clique no menu)
//
// O verbo registado no menu de contexto é `--register` (canónico).
// O binário também aceita `register` sem os traços, que era o verbo
// antigo registado pelo instalador — ver `main.rs`.
//
// Implementação só com `std` (sem crate de registo): no Windows chama
// o `reg.exe` do sistema; no Linux escreve os ficheiros de integração
// do gestor de ficheiros. Ver docs/REGISTRAR.md para o fluxo completo
// (cópia para \\PC-DO-AR\Radio\Entrada\, auto-indexação, fila local).
//
// O registo calcula o SHA-256 do ficheiro copiado (hash de auditoria)
// e escreve um sidecar `<ficheiro>.registro.json` com o SHA-256, o
// MD5 (compatibilidade), a duração medida e o instante do registo —
// é esse sidecar que o Play It! lê para indexar o ficheiro e atribuir
// o código numérico, sem precisar de o decodificar outra vez.

use std::path::{Path, PathBuf};

use super::EstadoApp;
use radio_core::operadores::Permissao;
use tauri_plugin_dialog::DialogExt;

/// No Windows, os processos filhos não abrem janela de consola
/// (`CREATE_NO_WINDOW`, 0x08000000): sem isto, cada `ffmpeg` e cada
/// `reg.exe` lançado mostrava uma janela de CMD — o `reg query` do
/// `garantir_instalado` corre em todos os arranques (itens 5 e 8 do
/// feedback v0.1.0). Noutros sistemas operativos não faz nada, para
/// o mesmo código compilar no Linux (o CI corre nos dois).
#[cfg(target_os = "windows")]
fn sem_janela(comando: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    comando.creation_flags(0x08000000)
}

#[cfg(not(target_os = "windows"))]
fn sem_janela(comando: &mut std::process::Command) -> &mut std::process::Command {
    comando
}

/// Extensões de áudio que ganham o verbo "Registrar no Play It!".
/// (Só no Windows — no Linux o registo é um script do Nautilus /
/// ServiceMenu do Dolphin, sem lista de extensões no código.)
#[cfg(target_os = "windows")]
const EXTENSOES: [&str; 6] = ["mp3", "wav", "ogg", "opus", "m4a", "flac"];

/// Pasta de entrada do PC do ar. Por defeito, `~/Radio/Entrada/` (o PC
/// do ar vigia-a e auto-indexa). Numa rede, apontar para a partilha SMB
/// com a variável de ambiente `PLAYIT_ENTRADA`
/// (ex.: `\\PC-DO-AR\Radio\Entrada\` no Windows).
fn pasta_entrada() -> PathBuf {
    if let Ok(pasta) = std::env::var("PLAYIT_ENTRADA") {
        if !pasta.trim().is_empty() {
            return PathBuf::from(pasta);
        }
    }
    let base = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("Radio").join("Entrada")
}

/// Caminho do executável atual (para escrever no comando do verbo).
fn exe_atual() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "play-it".to_string())
}

/// Comando do verbo "Registrar no Play It!" para um executável e
/// um alvo (`"%1"` no Windows, `"$@"` no script Nautilus, `"%F"` no
/// ServiceMenu Dolphin). O verbo canónico é `--register`.
fn comando_registar(exe: &str, alvo: &str) -> String {
    format!("\"{exe}\" --register {alvo}")
}

/// Regista o verbo no menu de contexto (uma vez).
pub fn instalar() {
    #[cfg(target_os = "windows")]
    instalar_windows();
    #[cfg(target_os = "linux")]
    instalar_linux();
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    println!("Registrar: sistema operativo sem integração de menu de contexto suportada.");
}

/// Garante o registo do menu "Registrar no Play It!" no arranque da
/// app (NF-A1): se as entradas já existirem para este utilizador e
/// apontarem para este executável, não faz nada; senão, regista-as
/// (o mesmo que `play-it --install`). É este o mecanismo que faz o
/// `.deb`/`.msi` individual "instalar" o menu sem passo manual: o
/// `postinst` corre como root e escreveria na `$HOME` do root, não
/// na do operador — por isso o registo acontece aqui, no arranque,
/// já na sessão do operador. Também repara o menu se o executável
/// mudar de sítio (reinstalação noutra pasta). Nunca falha o
/// arranque: um erro aqui é só um aviso em log; o menu pode sempre
/// ser registado à mão com `play-it --install`.
pub fn garantir_instalado() {
    if instalado() {
        return;
    }
    instalar();
    if !instalado() {
        eprintln!(
            "Registrar: aviso: não foi possível registar o menu de contexto automaticamente; corre `play-it --install` uma vez como operador."
        );
    }
}

/// Verdadeiro quando o menu já está registado para este utilizador e
/// aponta para este executável. Noutros sistemas operativos, não há
/// nada a registar — devolve sempre `true`.
fn instalado() -> bool {
    #[cfg(target_os = "windows")]
    return instalado_windows();
    #[cfg(target_os = "linux")]
    return instalado_linux();
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    return true;
}

/// Remove o verbo do menu de contexto.
pub fn desinstalar() {
    #[cfg(target_os = "windows")]
    desinstalar_windows();
    #[cfg(target_os = "linux")]
    desinstalar_linux();
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    println!("Registrar: sistema operativo sem integração de menu de contexto suportada.");
}

/// Opções do registo de um ficheiro (flags do `--register`).
///
/// Tudo opcional: sem `--tipo`, o tipo é inferido da pasta de
/// origem do ficheiro; sem `--codigo`, os comerciais recebem o
/// próximo código numérico livre e os outros tipos ficam sem código
/// (resolvem-se pela pasta, por sorteio); sem validade, o ficheiro
/// veicula desde o registo e só para quando o código sai do
/// mapa/grade. Ver `docs/REGISTRAR.md`.
#[derive(Debug, Clone, Default)]
pub struct OpcoesRegisto {
    /// Tipo do ficheiro: `comercial` | `vinheta` | `locucao` |
    /// `musica` | `trilha` | `texto`.
    pub tipo: Option<String>,
    /// Código único do ficheiro (ex.: `"55"`, `"VH1"`).
    pub codigo: Option<String>,
    /// Início da validade (ISO 8601, ex.: `"2026-12-01T00:00:00-03:00"`).
    pub valido_de: Option<String>,
    /// Fim da validade (ISO 8601, ex.: `"2026-12-31T23:59:00-03:00"`).
    pub valido_ate: Option<String>,
}

/// Regista um ficheiro de áudio para o PC do ar (o clique no menu).
///
/// 1. Copia o ficheiro para a pasta de entrada (`~/Radio/Entrada/`
///    ou `PLAYIT_ENTRADA`). Se já existir um ficheiro com o mesmo
///    nome e o mesmo SHA-256, não copia outra vez (já registado); se
///    o conteúdo for diferente, guarda como `<nome>-2.<ext>`.
/// 2. Calcula o SHA-256 (auditoria) e o MD5 (compatibilidade).
/// 3. Mede a duração (Symphonia primeiro; para Opus/WMA, que a
///    Symphonia não cobre bem, o fallback é o `ffmpeg -i` — o
///    mesmo fallback do playout em `audio.rs`).
/// 4. Escreve o sidecar `<ficheiro>.registro.json` com tudo isto, o
///    tipo, o código e a validade, e actualiza o registro central
///    `registos.json` na pasta base da rádio — é o que o Play It!
///    lê para atribuir o código e verificar a validade, sem precisar
///    de decodificar o ficheiro outra vez.
/// 5. O código é único por ficheiro (só os comerciais partilham
///    código, para o rodízio de spots do mesmo cliente); um código
///    já usado por outro ficheiro é recusado com erro claro.
pub fn registar_ficheiro(caminho: &str) {
    registar_ficheiro_com_opcoes(caminho, OpcoesRegisto::default());
}

/// Resultado do registo de um ficheiro — o que o diálogo do
/// Registrar (P0-7) mostra no fim (código atribuído, validade, onde
/// ficou a cópia) e o que a CLI imprime (ver
/// [`registar_ficheiro_com_opcoes`]).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoRegisto {
    /// Nome do ficheiro copiado para a Entrada (pode ganhar `-2`
    /// quando já lá está outro com o mesmo nome e conteúdo diferente).
    pub ficheiro: String,
    /// Caminho completo da cópia na Entrada.
    pub caminho_destino: String,
    /// Pasta de Entrada para onde o ficheiro foi copiado.
    pub pasta_entrada: String,
    /// Código atribuído (`None` = sem código — resolve-se pela pasta,
    /// por sorteio).
    pub codigo: Option<String>,
    /// Rótulo do tipo ("Comercial", "Vinheta", "Locução", …).
    pub tipo: String,
    /// Descrição da validade ("Sem validade — …" / "Válido de … até …").
    pub validade: String,
    /// Duração medida em ms (`None` = por medir).
    pub duracao_ms: Option<u64>,
    /// SHA-256 da cópia (hash de auditoria).
    pub sha256: String,
    /// Caminho do sidecar `<ficheiro>.registro.json`.
    pub sidecar: String,
    /// Caminho do registro central (`registos.json`).
    pub registo_central: String,
    /// `true` quando o ficheiro já estava registado (mesmo SHA-256):
    /// nada foi copiado outra vez.
    pub ja_registado: bool,
}

/// Caminho do sidecar `<ficheiro>.registro.json` de um ficheiro
/// copiado para a Entrada.
fn caminho_sidecar(destino: &Path) -> PathBuf {
    destino.with_extension(format!(
        "{}.registro.json",
        destino
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default()
    ))
}

/// Resultado para um ficheiro que já estava registado (mesmo
/// SHA-256): nada foi copiado outra vez. O código, o tipo, a
/// validade e a duração vêm do registo central, quando lá estão.
fn resultado_ja_registado(origem: &Path, destino: &Path, entrada: &Path) -> ResultadoRegisto {
    let base_radio = entrada
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| entrada.to_path_buf());
    let caminho_registo = base_radio.join(radio_core::NOME_FICHEIRO_REGISTO);
    let existente = radio_core::RegistroFicheiros::carregar_de_ficheiro(&caminho_registo)
        .ok()
        .and_then(|r| r.procurar_por_caminho(destino).cloned());
    let (tipo, codigo, validade, duracao_ms) = match &existente {
        Some(f) => (
            f.tipo.rotulo().to_string(),
            f.codigo.clone(),
            f.descricao_validade(),
            f.duracao_ms,
        ),
        None => {
            let pasta_origem = origem
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (
                radio_core::TipoFicheiro::inferir_da_pasta(&pasta_origem)
                    .rotulo()
                    .to_string(),
                None,
                "Sem validade — veicula desde o registo".to_string(),
                None,
            )
        }
    };
    let sha256 = radio_core::track::hash_file(destino)
        .map(|(sha, _)| sha)
        .unwrap_or_default();
    ResultadoRegisto {
        ficheiro: destino
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        caminho_destino: destino.to_string_lossy().into_owned(),
        pasta_entrada: entrada.to_string_lossy().into_owned(),
        codigo,
        tipo,
        validade,
        duracao_ms,
        sha256,
        sidecar: caminho_sidecar(destino).to_string_lossy().into_owned(),
        registo_central: caminho_registo.to_string_lossy().into_owned(),
        ja_registado: true,
    }
}

/// Regista um ficheiro com tipo, código e validade explícitos, sem
/// sair do processo: devolve o resultado ou o erro. É o núcleo
/// partilhado pela CLI ([`registar_ficheiro_com_opcoes`], que
/// imprime o resultado e sai com erro) e pelo diálogo do Registrar
/// (P0-7, comando `registar_ficheiro_dialogo`).
///
/// `entrada` é a pasta de Entrada para onde o ficheiro é copiado; o
/// registro central (`registos.json`) fica na pasta-mãe dela.
pub fn registar_ficheiro_resultado(
    caminho: &str,
    opcoes: OpcoesRegisto,
    entrada: &Path,
) -> Result<ResultadoRegisto, String> {
    if caminho.trim().is_empty() {
        return Err("caminho do ficheiro vazio".to_string());
    }
    let origem = Path::new(caminho);
    if !origem.is_file() {
        return Err(format!("ficheiro não encontrado: {caminho}"));
    }
    std::fs::create_dir_all(entrada).map_err(|e| {
        format!(
            "não foi possível criar a pasta de entrada {}: {e}",
            entrada.display()
        )
    })?;
    let nome = origem
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    // SHA-256 da origem, para detetar duplicados antes de copiar.
    let (sha256_origem, _) = radio_core::track::hash_file(origem)
        .map_err(|e| format!("não foi possível ler {caminho}: {e}"))?;
    let mut destino = entrada.join(&nome);
    let mut sufixo = 2u32;
    while destino.exists() {
        match radio_core::track::hash_file(&destino) {
            Ok((sha_existente, _)) if sha_existente == sha256_origem => {
                return Ok(resultado_ja_registado(origem, &destino, entrada));
            }
            _ => {}
        }
        let haste = Path::new(&nome)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| nome.clone());
        let ext = Path::new(&nome)
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        destino = entrada.join(format!("{haste}-{sufixo}{ext}"));
        sufixo += 1;
    }
    std::fs::copy(origem, &destino)
        .map_err(|e| format!("falha ao copiar para {}: {e}", entrada.display()))?;
    let nome_destino = destino
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or(nome);
    let (sha256, md5) = radio_core::track::hash_file(&destino).map_err(|e| {
        format!(
            "não foi possível calcular o hash de {}: {e}",
            destino.display()
        )
    })?;
    let duracao_ms = radio_core::decode::decode_file(&destino)
        .ok()
        .map(|audio| audio.duracao_ms())
        .or_else(|| duracao_com_ffmpeg(&destino));
    let tamanho_bytes = std::fs::metadata(&destino).map(|m| m.len()).unwrap_or(0);
    let agora_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let registado_em = radio_core::iso8601_de_epoch(agora_epoch, -180);

    // Tipo: explícito na linha de comando, ou inferido da pasta de
    // origem do ficheiro (ex.: `Comerciais/` → comercial).
    let tipo = match opcoes.tipo.as_deref() {
        Some(t) => match radio_core::TipoFicheiro::a_partir_de_id(t) {
            Some(tipo) => tipo,
            None => {
                return Err(format!(
                    "tipo desconhecido {t:?} — use comercial, vinheta, locucao, musica, trilha ou texto."
                ));
            }
        },
        None => {
            let pasta_origem = origem
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            radio_core::TipoFicheiro::inferir_da_pasta(&pasta_origem)
        }
    };

    // Validade: datas ISO 8601 opcionais; sem fuso, lêem-se como
    // hora da emissora (-03:00).
    let parse_validade = |rotulo: &str, valor: &Option<String>| -> Result<Option<u64>, String> {
        match valor.as_deref() {
            Some(iso) => match radio_core::epoch_de_iso8601(iso, -180) {
                Some(epoch) => Ok(Some(epoch)),
                None => Err(format!(
                    "{rotulo} inválido {iso:?} — use ISO 8601, ex.: \"2026-12-31T23:59:00-03:00\"."
                )),
            },
            None => Ok(None),
        }
    };
    let valido_de = parse_validade("valido-de", &opcoes.valido_de)?;
    let valido_ate = parse_validade("valido-ate", &opcoes.valido_ate)?;

    // Registro central (`registos.json` na pasta base da rádio,
    // que é a pasta-mãe da pasta de entrada): carrega o existente,
    // atribui o código e grava. O código é único por ficheiro (só
    // os comerciais partilham código, para o rodízio).
    let base_radio = entrada
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| entrada.to_path_buf());
    let caminho_registo = base_radio.join(radio_core::NOME_FICHEIRO_REGISTO);
    let mut registro_central =
        radio_core::RegistroFicheiros::carregar_de_ficheiro(&caminho_registo)?;
    let codigo = match opcoes.codigo.as_deref() {
        Some(c) if !c.trim().is_empty() => Some(c.trim().to_string()),
        _ => {
            if tipo == radio_core::TipoFicheiro::Comercial {
                Some(registro_central.proximo_codigo_numerico())
            } else {
                None
            }
        }
    };
    let destino_texto = destino.to_string_lossy().into_owned();
    // Etiquetas ID3 no momento do registo (H12, metade artista):
    // best-effort — ficheiro sem ID3 (ou formato sem etiquetas, ex.:
    // Opus/WMA) dá etiquetas vazias e o registo segue igual; nunca
    // se fabrica um artista a partir do nome do ficheiro.
    let etiquetas = radio_core::ler_etiquetas(&destino);
    let registo = radio_core::FicheiroRegistado::novo(
        &destino_texto,
        tipo,
        codigo.as_deref(),
        Some(sha256.clone()),
        Some(md5.clone()),
        duracao_ms,
        agora_epoch,
        valido_de,
        valido_ate,
    )?
    .com_etiquetas(&etiquetas);
    registro_central.adicionar(registo.clone())?;
    registro_central.guardar_em_ficheiro(&caminho_registo)?;

    let sidecar = caminho_sidecar(&destino);
    let json = format!(
        "{{\n  \"ficheiro\": {},\n  \"origem\": {},\n  \"sha256\": \"{sha256}\",\n  \"md5\": \"{md5}\",\n  \"duracao_ms\": {},\n  \"tamanho_bytes\": {tamanho_bytes},\n  \"registado_em\": \"{registado_em}\",\n  \"codigo\": {},\n  \"tipo\": \"{}\",\n  \"titulo\": {},\n  \"artista\": {},\n  \"valido_de\": {},\n  \"valido_ate\": {}\n}}",
        json_texto(&nome_destino),
        json_texto(caminho),
        match duracao_ms {
            Some(ms) => ms.to_string(),
            None => "null".to_string(),
        },
        match &registo.codigo {
            Some(c) => json_texto(c),
            None => "null".to_string(),
        },
        tipo.id(),
        match &registo.titulo {
            Some(t) => json_texto(t),
            None => "null".to_string(),
        },
        match &registo.artista {
            Some(a) => json_texto(a),
            None => "null".to_string(),
        },
        match valido_de {
            Some(epoch) => json_texto(&radio_core::iso8601_de_epoch(epoch, -180)),
            None => "null".to_string(),
        },
        match valido_ate {
            Some(epoch) => json_texto(&radio_core::iso8601_de_epoch(epoch, -180)),
            None => "null".to_string(),
        },
    );
    std::fs::write(&sidecar, json)
        .map_err(|e| format!("não foi possível escrever {}: {e}", sidecar.display()))?;
    Ok(ResultadoRegisto {
        ficheiro: nome_destino,
        caminho_destino: destino_texto,
        pasta_entrada: entrada.to_string_lossy().into_owned(),
        codigo: registo.codigo.clone(),
        tipo: tipo.rotulo().to_string(),
        validade: registo.descricao_validade(),
        duracao_ms,
        sha256,
        sidecar: sidecar.to_string_lossy().into_owned(),
        registo_central: caminho_registo.to_string_lossy().into_owned(),
        ja_registado: false,
    })
}

/// Regista um ficheiro com tipo, código e validade explícitos
/// (ver [`OpcoesRegisto`]). Erros de registo terminam o processo
/// com mensagem clara — é o comportamento do utilitário de CLI.
/// A saída é a mesma de antes da refatoração (P0-7): o núcleo é
/// [`registar_ficheiro_resultado`], aqui só se imprime e se sai.
pub fn registar_ficheiro_com_opcoes(caminho: &str, opcoes: OpcoesRegisto) {
    if caminho.trim().is_empty() {
        eprintln!("Uso: play-it --register <ficheiro>");
        std::process::exit(2);
    }
    let entrada = pasta_entrada();
    match registar_ficheiro_resultado(caminho, opcoes, &entrada) {
        Ok(resultado) => {
            if resultado.ja_registado {
                println!(
                    "Registrar: \"{}\" já estava registado (mesmo SHA-256).",
                    resultado.ficheiro
                );
                println!("Registrar: nada foi copiado outra vez.");
                return;
            }
            println!(
                "Registrar: \"{}\" copiado para {}.",
                resultado.ficheiro, resultado.pasta_entrada
            );
            println!("Registrar: SHA-256: {}", resultado.sha256);
            println!("Registrar: tipo: {}", resultado.tipo);
            match &resultado.codigo {
                Some(c) => println!("Registrar: código: {c}"),
                None => println!("Registrar: sem código (resolve-se pela pasta, por sorteio)."),
            }
            println!("Registrar: validade: {}", resultado.validade);
            match resultado.duracao_ms {
                Some(ms) => println!("Registrar: duração: {ms} ms"),
                None => println!(
                    "Registrar: duração por medir (nem a Symphonia nem o ffmpeg conseguiram medir — o Play It! mede ao indexar)."
                ),
            }
            println!("Registrar: sidecar: {}", resultado.sidecar);
            println!("Registrar: registo central: {}", resultado.registo_central);
            println!("Registrar: o Play It! (PC do ar) verifica esta pasta periodicamente");
            println!("Registrar: e indexa o ficheiro sozinho — não é preciso carregar o mapa.");
            println!("Registrar: se o PC do ar estiver desligado, o ficheiro fica nesta pasta");
            println!("Registrar: (fila local) e é indexado quando a rede voltar.");
        }
        Err(e) => {
            eprintln!("Registrar: {e}");
            std::process::exit(1);
        }
    }
}

// ─── Diálogo do Registrar (P0-7) ─────────────────────────────────────
// O diálogo interactivo vive na UI (`DialogoRegistar.tsx`); estes
// comandos são a ponte fina para ele. A lógica de registo é a mesma
// da CLI ([`registar_ficheiro_resultado`]) — o diálogo não duplica
// nada, só pede tipo/código/validade e mostra o resultado.
//
// Os comandos têm de ser registados no `invoke_handler` de `lib.rs`
// — ver o relatório do P0-7 para as linhas exactas. O `registrar.rs`
// não mexe no `lib.rs`: outro trabalhador está a registar comandos
// lá em paralelo.

/// Pasta base do diálogo do Registrar: a indicada pela UI, a pasta
/// base já preparada no estado, ou `~/Radio` por omissão.
fn base_do_dialogo(estado: &EstadoApp, pasta_base: Option<String>) -> PathBuf {
    if let Some(base) = pasta_base {
        if !base.trim().is_empty() {
            return PathBuf::from(base);
        }
    }
    if let Ok(base) = estado.pasta_base.lock() {
        if let Some(b) = base.as_ref() {
            return b.clone();
        }
    }
    super::pasta_base_por_omissao_interno()
}

/// Seletor nativo de ficheiros de áudio para o diálogo do Registrar:
/// o operador escolhe o ficheiro a registar. Devolve o caminho
/// escolhido, ou `None` se o operador cancelar.
#[tauri::command]
pub fn escolher_ficheiro_registar(app: tauri::AppHandle) -> Result<Option<String>, String> {
    Ok(app
        .dialog()
        .file()
        .add_filter(
            "Áudio",
            &[
                "mp3", "wav", "ogg", "opus", "m4a", "flac", "wma", "aac", "mp4",
            ],
        )
        .blocking_pick_file()
        .and_then(|p| p.as_path().map(|c| c.to_string_lossy().into_owned())))
}

/// Próximo código numérico livre para comerciais (`registos.json` da
/// pasta base): o diálogo pré-preenche-o no campo Código (editável).
/// Sem registo central, o próximo é "1".
#[tauri::command]
pub fn proximo_codigo_registar(
    estado: tauri::State<EstadoApp>,
    pasta_base: Option<String>,
) -> Result<String, String> {
    let base = base_do_dialogo(&estado, pasta_base);
    let registro = radio_core::RegistroFicheiros::carregar_de_ficheiro(
        base.join(radio_core::NOME_FICHEIRO_REGISTO),
    )
    .unwrap_or_else(|_| radio_core::RegistroFicheiros::novo());
    Ok(registro.proximo_codigo_numerico())
}

/// Regista um ficheiro a partir do diálogo do Registrar (P0-7):
/// tipo, código e validade vindos da UI. A cópia vai para
/// `<pasta base>/Entrada/` e o registo central é o da pasta base —
/// a mesma Entrada que o Play It! vigia (`verificar_entrada`) — para
/// o ficheiro ficar indexado sem ser preciso carregar o mapa. Só com
/// sessão e permissão `RegistrarArquivos` (nº 5: Admin e Operador).
/// Devolve o resultado com o código atribuído; um código em uso ou
/// uma validade inválida devolvem erro (a UI mostra-o).
#[tauri::command]
pub fn registar_ficheiro_dialogo(
    estado: tauri::State<EstadoApp>,
    caminho: String,
    tipo: Option<String>,
    codigo: Option<String>,
    valido_de: Option<String>,
    valido_ate: Option<String>,
    pasta_base: Option<String>,
) -> Result<ResultadoRegisto, String> {
    super::exigir_permissao(&estado, Permissao::RegistrarArquivos, "registar ficheiros")?;
    let base = base_do_dialogo(&estado, pasta_base);
    let entrada = base.join("Entrada");
    let resultado = registar_ficheiro_resultado(
        &caminho,
        OpcoesRegisto {
            tipo,
            codigo,
            valido_de,
            valido_ate,
        },
        &entrada,
    )?;
    // O cadastro em memória passa a incluir o ficheiro novo, para o
    // resolvedor o ver sem ser preciso recarregar o mapa.
    if let Ok(registro) = radio_core::RegistroFicheiros::carregar_de_ficheiro(
        base.join(radio_core::NOME_FICHEIRO_REGISTO),
    ) {
        // H12: o registo mudou — actualizar o motor para o log trazer
        // o SHA-256 do ficheiro quando tocou.
        super::ligar_registro_ao_motor(&estado, &registro);
        if let Ok(mut rf) = estado.registro_ficheiros.lock() {
            *rf = registro;
        }
    }
    Ok(resultado)
}

/// Duração (ms) medida com o `ffmpeg -i` (só lê os metadados, não
/// decodifica): fallback para `.opus`/WMA, que a Symphonia não
/// cobre bem — é o mesmo fallback do playout (`audio.rs`), trazido
/// para o Registrar (AU-M37). Devolve `None` sem ffmpeg em lado
/// nenhum ou sem duração legível na saída.
///
/// O binário é o descoberto por [`radio_core::ffmpeg::descobrir_ffmpeg`]
/// (NF-A2): primeiro o ffmpeg embutido no pacote (ao lado do
/// executável, `bin/` ou sidecar Tauri); o do `PATH` é só o último
/// recurso, com aviso em log. Num PC de redação sem ffmpeg no PATH,
/// o áudio Opus/WMA passa a ter duração na mesma, porque o Registrar
/// é o próprio binário play-it e o sidecar está ao lado dele.
///
/// Também é o caminho barato da listagem de ficheiros das Pastas
/// (P0-1): medir a duração sem decodificar o ficheiro inteiro.
/// A Symphonia só dá a duração depois de decodificar tudo
/// (`decode_file`), o que é lento para listar uma pasta — por isso
/// a listagem usa primeiro a duração já medida no registo
/// (`registos.json`) e só depois este `ffmpeg -i` (metadados).
pub(crate) fn duracao_com_ffmpeg(caminho: &Path) -> Option<u64> {
    let ffmpeg = radio_core::ffmpeg::descobrir_ffmpeg()?;
    let embutido = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.to_path_buf()))
        .and_then(|dir| radio_core::ffmpeg::descobrir_ffmpeg_em(None, Some(&dir), &[]));
    if embutido.is_none() {
        eprintln!(
            "Registrar: aviso: ffmpeg embutido não encontrado; a usar o ffmpeg do PATH ({})",
            ffmpeg.display()
        );
    }
    duracao_com_ffmpeg_com(caminho, &ffmpeg)
}

/// A medição de [`duracao_com_ffmpeg`], com o binário injectado (para
/// os testes não dependerem do ambiente da máquina).
fn duracao_com_ffmpeg_com(caminho: &Path, ffmpeg: &Path) -> Option<u64> {
    let mut comando = std::process::Command::new(ffmpeg);
    sem_janela(&mut comando);
    let saida = comando
        .arg("-nostdin")
        .arg("-i")
        .arg(caminho)
        .output()
        .ok()?;
    // O `ffmpeg -i` escreve a informação do ficheiro no stderr
    // (e sai com erro porque não há ficheiro de saída — é normal).
    let texto = String::from_utf8_lossy(&saida.stderr);
    duracao_de_saida_ffmpeg(&texto)
}

/// Extrai `Duration: HH:MM:SS.cc` da saída do `ffmpeg -i`.
/// `N/A` (ficheiro sem duração legível) devolve `None`.
fn duracao_de_saida_ffmpeg(texto: &str) -> Option<u64> {
    for linha in texto.lines() {
        let Some(inicio) = linha.find("Duration:") else {
            continue;
        };
        let resto = linha[inicio + "Duration:".len()..].trim();
        let duracao = resto.split([' ', ',']).next().unwrap_or("");
        if duracao == "N/A" {
            return None;
        }
        let partes: Vec<&str> = duracao.split(':').collect();
        if partes.len() != 3 {
            continue;
        }
        let horas: u64 = partes[0].parse().ok()?;
        let minutos: u64 = partes[1].parse().ok()?;
        let segundos: f64 = partes[2].parse().ok()?;
        let ms = ((horas * 3600 + minutos * 60) as f64 + segundos) * 1000.0;
        return Some(ms.round() as u64);
    }
    None
}

/// Escapa uma string para JSON (aspas e barras invertidas).
fn json_texto(valor: &str) -> String {
    let escapado = valor.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escapado}\"")
}

// ─── Windows ────────────────────────────────────────────────────────────
// Verbo estático por utilizador (HKCU, sem admin):
//   HKCU\Software\Classes\SystemFileAssociations\.mp3\shell\RegistrarPlayIt
//     (valor por defeito) = "Registrar no Play It!"
//     \command\(valor por defeito) = "\"<exe>\" --register "%1""
//
// Ressalva Windows 11 (guia §11.4): verbos clássicos aparecem no menu
// clássico ("Mostrar mais opções"), não no menu compacto moderno. Para
// o menu compacto seria precisa uma extensão moderna (IExplorerCommand /
// app empacotada) — fora do MVP.

#[cfg(target_os = "windows")]
fn reg_add(chave: &str, valor: &str) -> std::io::Result<()> {
    let mut comando = std::process::Command::new("reg");
    sem_janela(&mut comando);
    let estado = comando
        .args(["add", chave, "/ve", "/d", valor, "/f"])
        .stdin(std::process::Stdio::null())
        .status()?;
    if estado.success() {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("reg add falhou para {chave}"),
        ))
    }
}

/// Chave de registo do verbo para uma extensão (Windows).
#[cfg(target_os = "windows")]
fn chave_windows(ext: &str) -> String {
    format!(r"HKCU\Software\Classes\SystemFileAssociations\.{ext}\shell\RegistrarPlayIt")
}

#[cfg(target_os = "windows")]
fn instalar_windows() {
    let exe = exe_atual();
    let comando = comando_registar(&exe, "\"%1\"");
    let mut ok = true;
    for ext in EXTENSOES {
        let base = chave_windows(ext);
        if reg_add(&base, "Registrar no Play It!").is_err()
            || reg_add(&format!("{base}\\command"), &comando).is_err()
        {
            eprintln!("Registrar: falha ao registar a extensão .{ext}");
            ok = false;
        }
    }
    if ok {
        println!("Registrar instalado: botão direito num áudio → \"Registrar no Play It!\".");
        println!("(Windows 11: aparece em \"Mostrar mais opções\" — ver docs/REGISTRAR.md.)");
    }
}

/// Verdadeiro quando o verbo já está registado e aponta para este
/// executável (basta conferir uma extensão: as seis são escritas
/// juntas pelo `instalar_windows`).
#[cfg(target_os = "windows")]
fn instalado_windows() -> bool {
    let exe = exe_atual();
    let esperado = comando_registar(&exe, "\"%1\"");
    let chave = format!(r"{}\command", chave_windows(EXTENSOES[0]));
    let mut comando = std::process::Command::new("reg");
    sem_janela(&mut comando);
    match comando.args(["query", &chave, "/ve"]).output() {
        Ok(saida) if saida.status.success() => {
            String::from_utf8_lossy(&saida.stdout).contains(esperado.as_str())
        }
        _ => false,
    }
}

#[cfg(target_os = "windows")]
fn desinstalar_windows() {
    for ext in EXTENSOES {
        let chave =
            format!(r"HKCU\Software\Classes\SystemFileAssociations\.{ext}\shell\RegistrarPlayIt");
        let mut comando = std::process::Command::new("reg");
        sem_janela(&mut comando);
        let _ = comando
            .args(["delete", &chave, "/f"])
            .stdin(std::process::Stdio::null())
            .status();
    }
    println!("Registrar desinstalado.");
}

// ─── Linux ──────────────────────────────────────────────────────────────
// Não há registo: o equivalente é um script Nautilus
// (~/.local/share/nautilus/scripts/) e um ServiceMenu Dolphin (KDE).
// O instalador cria os dois; o gestor de ficheiros usa o que existir.

/// Conteúdo do script Nautilus para um executável.
#[cfg(target_os = "linux")]
fn conteudo_script_nautilus(exe: &str) -> String {
    format!(
        "#!/bin/sh\n# Registrar no Play It!\n{}\n",
        comando_registar(exe, "\"$@\"")
    )
}

/// Conteúdo do ServiceMenu Dolphin para um executável.
#[cfg(target_os = "linux")]
fn conteudo_desktop_dolphin(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Service\nMimeType=audio/mpeg;audio/x-wav;audio/ogg;audio/opus;audio/mp4;audio/flac;\nActions=registrarPlayIt\n\n[Desktop Action registrarPlayIt]\nName=Registrar no Play It!\nIcon=audio-x-generic\nExec={}\n",
        comando_registar(exe, "%F")
    )
}

/// Caminhos das duas entradas do Linux para uma `$HOME`.
#[cfg(target_os = "linux")]
fn caminhos_linux(home: &Path) -> (PathBuf, PathBuf) {
    (
        home.join(".local/share/nautilus/scripts/Registrar no Play It!"),
        home.join(".local/share/kservices5/ServiceMenus/registrar-playit.desktop"),
    )
}

#[cfg(target_os = "linux")]
fn instalar_linux() {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    instalar_linux_em(Path::new(&home));
}

/// A instalação de [`instalar_linux`], com a `$HOME` injectada (para
/// os testes não dependerem da `$HOME` da máquina).
#[cfg(target_os = "linux")]
fn instalar_linux_em(home: &Path) {
    let exe = exe_atual();
    let (caminho_script, caminho_desktop) = caminhos_linux(home);

    // Nautilus (GNOME/Files)
    if let Some(dir_scripts) = caminho_script.parent() {
        let _ = std::fs::create_dir_all(dir_scripts);
    }
    let mut ok = true;
    match std::fs::write(&caminho_script, conteudo_script_nautilus(&exe)) {
        Ok(()) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(
                    &caminho_script,
                    std::fs::Permissions::from_mode(0o755),
                );
            }
        }
        Err(e) => {
            eprintln!("Registrar: falha ao criar o script Nautilus: {e}");
            ok = false;
        }
    }

    // Dolphin (KDE) — ServiceMenu
    if let Some(dir_menu) = caminho_desktop.parent() {
        let _ = std::fs::create_dir_all(dir_menu);
    }
    if std::fs::write(&caminho_desktop, conteudo_desktop_dolphin(&exe)).is_err() {
        eprintln!("Registrar: falha ao criar o ServiceMenu Dolphin.");
        ok = false;
    }

    if ok {
        println!("Registrar instalado (Linux):");
        println!("  Nautilus: {}", caminho_script.display());
        println!("  Dolphin:  ~/.local/share/kservices5/ServiceMenus/registrar-playit.desktop");
        println!("Botão direito num áudio → \"Registrar no Play It!\".");
    }
}

/// Verdadeiro quando as duas entradas do Linux já existem e apontam
/// para este executável (ficheiros com o conteúdo esperado).
#[cfg(target_os = "linux")]
fn instalado_linux() -> bool {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    instalado_linux_em(Path::new(&home), &exe_atual())
}

/// A verificação de [`instalado_linux`], com a `$HOME` e o executável
/// injectados (para os testes não dependerem da máquina).
#[cfg(target_os = "linux")]
fn instalado_linux_em(home: &Path, exe: &str) -> bool {
    let (caminho_script, caminho_desktop) = caminhos_linux(home);
    std::fs::read_to_string(&caminho_script).ok().as_deref()
        == Some(conteudo_script_nautilus(exe).as_str())
        && std::fs::read_to_string(&caminho_desktop).ok().as_deref()
            == Some(conteudo_desktop_dolphin(exe).as_str())
}

#[cfg(target_os = "linux")]
fn desinstalar_linux() {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let _ = std::fs::remove_file(
        PathBuf::from(&home).join(".local/share/nautilus/scripts/Registrar no Play It!"),
    );
    let _ = std::fs::remove_file(
        PathBuf::from(&home).join(".local/share/kservices5/ServiceMenus/registrar-playit.desktop"),
    );
    println!("Registrar desinstalado.");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AU-C2: o verbo registado no menu de contexto tem de ser o
    /// comando que o binário aceita (`--register`, canónico).
    #[test]
    fn comando_registar_usa_flag_canonica() {
        let comando = comando_registar("/usr/bin/play-it", "\"%1\"");
        assert_eq!(comando, "\"/usr/bin/play-it\" --register \"%1\"");
        assert!(comando.contains("--register"));
        // Sem o verbo antigo sem traços (que o binário ignorava e
        // só abria a janela).
        assert!(!comando.contains(" register "));
    }

    #[test]
    fn comando_registar_linux() {
        let script = comando_registar("/usr/bin/play-it", "\"$@\"");
        assert_eq!(script, "\"/usr/bin/play-it\" --register \"$@\"");
        let exec = comando_registar("/usr/bin/play-it", "%F");
        assert_eq!(exec, "\"/usr/bin/play-it\" --register %F");
    }

    /// AU-M37: extração da duração da saída do `ffmpeg -i`.
    #[test]
    fn duracao_ffmpeg_extraida_da_saida() {
        let saida = "Input #0, ogg, from 'audio.opus':\n  Duration: 00:00:07.32, start: 0.000000, bitrate: 24 kb/s\n    Stream #0:0: Audio: opus, 48000 Hz, stereo, fltp\n";
        assert_eq!(duracao_de_saida_ffmpeg(saida), Some(7320));
        let saida_wma = "  Duration: 01:02:03.50, start: 0.000000, bitrate: 128 kb/s\n";
        assert_eq!(duracao_de_saida_ffmpeg(saida_wma), Some(3_723_500));
        assert_eq!(
            duracao_de_saida_ffmpeg("  Duration: N/A, bitrate: N/A\n"),
            None
        );
        assert_eq!(duracao_de_saida_ffmpeg("sem duração aqui\n"), None);
    }

    /// AU-M37: o áudio do WhatsApp (`.opus`) mede a duração com o
    /// fallback ffmpeg. Salta (passa) sem ffmpeg descoberto ou sem o
    /// fixture — o parse puro está coberto no teste acima.
    #[test]
    fn duracao_opus_whatsapp_com_ffmpeg() {
        if radio_core::ffmpeg::descobrir_ffmpeg().is_none() {
            eprintln!("sem ffmpeg descoberto — teste da duração .opus saltado");
            return;
        }
        let caminho = Path::new("../fixtures/audio/whatsapp-teste.opus");
        if !caminho.is_file() {
            eprintln!("fixture .opus em falta — teste saltado");
            return;
        }
        let duracao = duracao_com_ffmpeg(caminho);
        assert!(duracao.is_some(), "o ffmpeg devia medir a duração do .opus");
        assert!(duracao.unwrap() > 0);
    }

    /// NF-A1: o registo no primeiro arranque é idempotente e repara
    /// entradas em falta ou desatualizadas (outro executável).
    #[test]
    #[cfg(target_os = "linux")]
    fn garantir_instalado_linux_idempotente_e_repara() {
        let home = std::env::temp_dir().join(format!(
            "playit-teste-registrar-home-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&home);
        let exe = exe_atual();
        assert!(!instalado_linux_em(&home, &exe));
        instalar_linux_em(&home);
        assert!(instalado_linux_em(&home, &exe));
        // Reinstalar não muda nada.
        instalar_linux_em(&home);
        assert!(instalado_linux_em(&home, &exe));
        // Apagar uma entrada → volta a faltar; reinstalar repara.
        let (script, _) = caminhos_linux(&home);
        std::fs::remove_file(&script).unwrap();
        assert!(!instalado_linux_em(&home, &exe));
        instalar_linux_em(&home);
        assert!(instalado_linux_em(&home, &exe));
        // Conteúdo desatualizado (outro executável) → também repara.
        std::fs::write(&script, conteudo_script_nautilus("/outro/play-it")).unwrap();
        assert!(!instalado_linux_em(&home, &exe));
        instalar_linux_em(&home);
        assert!(instalado_linux_em(&home, &exe));
        // Os conteúdos apontam para este executável, com o verbo canónico.
        assert!(conteudo_script_nautilus(&exe).contains("--register"));
        assert!(conteudo_desktop_dolphin(&exe).contains("--register"));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// NF-A2: o fallback usa o ffmpeg descoberto (embutido primeiro),
    /// não só o do PATH — aqui com um "ffmpeg" falso num diretório
    /// temporário, que escreve uma linha `Duration:` no stderr e sai
    /// com erro, como o `ffmpeg -i` real sem ficheiro de saída.
    ///
    /// O falso é um script na sintaxe do SO: no Windows tem de ser
    /// um `.bat` (o `Command` do Rust executa-o via `cmd.exe`) — um
    /// script `#!/bin/sh` chamado `ffmpeg`, sem extensão `.exe`, nem
    /// arranca no Windows e a medição devolve `None` (CI #18).
    #[test]
    fn duracao_com_ffmpeg_usa_binario_injectado() {
        let dir = std::env::temp_dir().join(format!(
            "playit-teste-registrar-ffmpeg-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        let falso = dir.join("ffmpeg");
        #[cfg(windows)]
        let falso = dir.join("ffmpeg.bat");
        #[cfg(unix)]
        std::fs::write(
            &falso,
            "#!/bin/sh\necho \"  Duration: 00:00:07.32, start: 0.000000, bitrate: 24 kb/s\" >&2\nexit 1\n",
        )
        .unwrap();
        #[cfg(windows)]
        std::fs::write(
            &falso,
            "@echo off\r\necho   Duration: 00:00:07.32, start: 0.000000, bitrate: 24 kb/s >&2\r\nexit /b 1\r\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&falso, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let duracao = duracao_com_ffmpeg_com(Path::new("audio.opus"), &falso);
        assert_eq!(duracao, Some(7320));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ─── Diálogo do Registrar (P0-7) ───────────────────────────────
    // O núcleo partilhado (`registar_ficheiro_resultado`) é testado
    // aqui com pastas temporárias; os comandos Tauri em cima dele
    // são ponte fina (seletor, próximo código, permissão) e a sua
    // validação é a do núcleo. Os ficheiros de origem são texto com
    // extensão `.mp3` — o registo não exige áudio descodificável
    // (a duração fica por medir, como no fluxo real sem ffmpeg).

    /// Pasta base temporária para um teste: `Entrada/` + um ficheiro
    /// de origem. O nome do teste entra no caminho para os testes
    /// correrem em paralelo sem se pisarem.
    fn base_teste_registar(nome: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "playit-teste-registrar-dialogo-{nome}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("Entrada")).unwrap();
        let origem = base.join("spot-teste.mp3");
        std::fs::write(&origem, b"audio falso para teste de registo").unwrap();
        (base, origem)
    }

    fn opcoes(tipo: &str, codigo: &str) -> OpcoesRegisto {
        OpcoesRegisto {
            tipo: Some(tipo.to_string()),
            codigo: if codigo.is_empty() {
                None
            } else {
                Some(codigo.to_string())
            },
            valido_de: None,
            valido_ate: None,
        }
    }

    /// P0-7: o comercial sem código recebe o próximo código livre
    /// ("1" sem registo) e a cópia fica na Entrada com sidecar e
    /// registo central.
    #[test]
    fn dialogo_regista_comercial_com_proximo_codigo() {
        let (base, origem) = base_teste_registar("comercial");
        let entrada = base.join("Entrada");
        let origem_txt = origem.to_string_lossy().into_owned();
        let r = registar_ficheiro_resultado(&origem_txt, opcoes("comercial", ""), &entrada)
            .expect("o registo devia correr");
        assert!(!r.ja_registado);
        assert_eq!(r.codigo.as_deref(), Some("1"));
        assert_eq!(r.tipo, "Comercial");
        assert_eq!(r.ficheiro, "spot-teste.mp3");
        assert!(Path::new(&r.caminho_destino).is_file());
        assert!(Path::new(&r.sidecar).is_file());
        assert!(Path::new(&r.registo_central).is_file());
        assert!(r.validade.contains("Sem validade"));
        // O registo central tem o ficheiro com o código 1.
        let registro = radio_core::RegistroFicheiros::carregar_de_ficheiro(
            base.join(radio_core::NOME_FICHEIRO_REGISTO),
        )
        .unwrap();
        assert_eq!(registro.ficheiros.len(), 1);
        assert_eq!(registro.ficheiros[0].codigo.as_deref(), Some("1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// P0-7: o segundo registo do mesmo ficheiro (mesmo SHA-256)
    /// não copia outra vez e devolve o código já atribuído.
    #[test]
    fn dialogo_mesmo_ficheiro_nao_copia_outra_vez() {
        let (base, origem) = base_teste_registar("duplicado");
        let entrada = base.join("Entrada");
        let origem_txt = origem.to_string_lossy().into_owned();
        let primeiro =
            registar_ficheiro_resultado(&origem_txt, opcoes("comercial", ""), &entrada).unwrap();
        assert_eq!(primeiro.codigo.as_deref(), Some("1"));
        let segundo =
            registar_ficheiro_resultado(&origem_txt, opcoes("comercial", ""), &entrada).unwrap();
        assert!(segundo.ja_registado);
        assert_eq!(segundo.codigo.as_deref(), Some("1"));
        assert_eq!(segundo.caminho_destino, primeiro.caminho_destino);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// P0-7: conteúdo diferente com o mesmo nome ganha o sufixo
    /// `-2` e o próximo código livre ("2", com o "1" ocupado).
    #[test]
    fn dialogo_conteudo_diferente_ganha_sufixo_e_proximo_codigo() {
        let (base, origem) = base_teste_registar("sufixo");
        let entrada = base.join("Entrada");
        let origem_txt = origem.to_string_lossy().into_owned();
        registar_ficheiro_resultado(&origem_txt, opcoes("comercial", ""), &entrada).unwrap();
        std::fs::write(&origem, b"outro audio, mesmo nome").unwrap();
        let r =
            registar_ficheiro_resultado(&origem_txt, opcoes("comercial", ""), &entrada).unwrap();
        assert!(!r.ja_registado);
        assert_eq!(r.ficheiro, "spot-teste-2.mp3");
        assert_eq!(r.codigo.as_deref(), Some("2"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// P0-7: com o código 55 ocupado, o próximo livre é o "1"
    /// (primeiro livre de 1 a 9999, não o maior + 1).
    #[test]
    fn dialogo_proximo_codigo_e_o_primeiro_livre() {
        let (base, origem) = base_teste_registar("proximo");
        let entrada = base.join("Entrada");
        let origem_txt = origem.to_string_lossy().into_owned();
        registar_ficheiro_resultado(&origem_txt, opcoes("comercial", "55"), &entrada).unwrap();
        let origem2 = base.join("spot-teste-2.mp3");
        std::fs::write(&origem2, b"segundo spot").unwrap();
        let r = registar_ficheiro_resultado(
            &origem2.to_string_lossy(),
            opcoes("comercial", ""),
            &entrada,
        )
        .unwrap();
        assert_eq!(r.codigo.as_deref(), Some("1"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// P0-7: um código em uso por outro ficheiro (fora do rodízio
    /// comercial-comercial) é recusado com erro claro.
    #[test]
    fn dialogo_codigo_em_uso_e_recusado() {
        let (base, origem) = base_teste_registar("conflito");
        let entrada = base.join("Entrada");
        let origem_txt = origem.to_string_lossy().into_owned();
        registar_ficheiro_resultado(&origem_txt, opcoes("vinheta", "VH1"), &entrada).unwrap();
        let origem2 = base.join("outra-vinheta.mp3");
        std::fs::write(&origem2, b"outra vinheta").unwrap();
        let erro = registar_ficheiro_resultado(
            &origem2.to_string_lossy(),
            opcoes("vinheta", "VH1"),
            &entrada,
        )
        .expect_err("o código duplicado devia ser recusado");
        assert!(erro.contains("já pertence"), "erro: {erro}");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// P0-7: a validade com o fim antes do início é recusada.
    #[test]
    fn dialogo_validade_invalida_e_recusada() {
        let (base, origem) = base_teste_registar("validade");
        let entrada = base.join("Entrada");
        let origem_txt = origem.to_string_lossy().into_owned();
        let erro = registar_ficheiro_resultado(
            &origem_txt,
            OpcoesRegisto {
                tipo: Some("comercial".to_string()),
                codigo: None,
                valido_de: Some("2026-12-31T23:59:00-03:00".to_string()),
                valido_ate: Some("2026-12-01T00:00:00-03:00".to_string()),
            },
            &entrada,
        )
        .expect_err("a validade invertida devia ser recusada");
        assert!(erro.contains("antes de começar"), "erro: {erro}");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// P0-7: tipo desconhecido e ficheiro em falta são recusados
    /// com erro (não com pânico nem com saída do processo).
    #[test]
    fn dialogo_tipo_desconhecido_e_ficheiro_em_falta_sao_recusados() {
        let (base, origem) = base_teste_registar("erros");
        let entrada = base.join("Entrada");
        let origem_txt = origem.to_string_lossy().into_owned();
        let erro = registar_ficheiro_resultado(&origem_txt, opcoes("banana", ""), &entrada)
            .expect_err("o tipo desconhecido devia ser recusado");
        assert!(erro.contains("tipo desconhecido"), "erro: {erro}");
        let erro = registar_ficheiro_resultado(
            base.join("nao-existe.mp3").to_str().unwrap(),
            opcoes("comercial", ""),
            &entrada,
        )
        .expect_err("o ficheiro em falta devia ser recusado");
        assert!(erro.contains("não encontrado"), "erro: {erro}");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// P0-7: a validade em ISO sem fuso (o formato do
    /// `datetime-local` do diálogo) lê-se como hora da emissora.
    #[test]
    fn dialogo_validade_sem_fuso_le_se_como_hora_da_emissora() {
        let (base, origem) = base_teste_registar("validade-sem-fuso");
        let entrada = base.join("Entrada");
        let origem_txt = origem.to_string_lossy().into_owned();
        let r = registar_ficheiro_resultado(
            &origem_txt,
            OpcoesRegisto {
                tipo: Some("comercial".to_string()),
                codigo: None,
                valido_de: Some("2026-12-01T00:00".to_string()),
                valido_ate: Some("2026-12-31T23:59".to_string()),
            },
            &entrada,
        )
        .expect("a validade sem fuso devia ser aceite");
        assert!(
            r.validade.contains("2026-12-01T00:00:00-03:00"),
            "validade: {}",
            r.validade
        );
        assert!(
            r.validade.contains("2026-12-31T23:59:00-03:00"),
            "validade: {}",
            r.validade
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // ─── Etiquetas ID3 no registo (H12, metade artista) ──────────
    // MP3 mínimo com ID3v2.3 real (o mesmo construtor dos testes do
    // núcleo — duplicado aqui porque os testes do núcleo não são
    // visíveis a partir desta crate): cabeçalho ID3v2.3 + dois
    // quadros MPEG válidos.

    fn quadro_texto_id3(id: &[u8; 4], texto: &[u8]) -> Vec<u8> {
        let mut quadro = Vec::new();
        quadro.extend_from_slice(id);
        let tamanho = (1 + texto.len()) as u32;
        quadro.extend_from_slice(&tamanho.to_be_bytes());
        quadro.extend_from_slice(&[0, 0, 0]);
        quadro.extend_from_slice(texto);
        quadro
    }

    fn mp3_com_id3(titulo: &[u8], artista: &[u8]) -> Vec<u8> {
        let mut etiquetas = Vec::new();
        etiquetas.extend(quadro_texto_id3(b"TIT2", titulo));
        etiquetas.extend(quadro_texto_id3(b"TPE1", artista));
        let mut mp3 = Vec::new();
        mp3.extend_from_slice(b"ID3");
        mp3.extend_from_slice(&[3, 0, 0]);
        let tamanho = etiquetas.len() as u32;
        mp3.extend_from_slice(&[
            ((tamanho >> 21) & 0x7f) as u8,
            ((tamanho >> 14) & 0x7f) as u8,
            ((tamanho >> 7) & 0x7f) as u8,
            (tamanho & 0x7f) as u8,
        ]);
        mp3.extend_from_slice(&etiquetas);
        for _ in 0..2 {
            mp3.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
            mp3.extend(std::iter::repeat_n(0u8, 413));
        }
        mp3
    }

    /// H12: registar um MP3 com ID3 real guarda título e artista no
    /// registo central e no sidecar — é deles que o log tira o
    /// `artist_snapshot` quando o ficheiro toca.
    #[test]
    fn dialogo_regista_mp3_com_id3_guarda_titulo_e_artista() {
        let (base, origem) = base_teste_registar("id3");
        std::fs::write(&origem, mp3_com_id3(b"Spot de Teste", b"Artista de Teste")).unwrap();
        let entrada = base.join("Entrada");
        let r = registar_ficheiro_resultado(
            &origem.to_string_lossy(),
            opcoes("comercial", "55"),
            &entrada,
        )
        .expect("o registo com ID3 devia correr");
        assert_eq!(r.codigo.as_deref(), Some("55"));
        let registro = radio_core::RegistroFicheiros::carregar_de_ficheiro(
            base.join(radio_core::NOME_FICHEIRO_REGISTO),
        )
        .unwrap();
        assert_eq!(registro.ficheiros.len(), 1);
        assert_eq!(
            registro.ficheiros[0].titulo.as_deref(),
            Some("Spot de Teste")
        );
        assert_eq!(
            registro.ficheiros[0].artista.as_deref(),
            Some("Artista de Teste")
        );
        let sidecar = std::fs::read_to_string(&r.sidecar).unwrap();
        assert!(sidecar.contains("Spot de Teste"), "sidecar: {sidecar}");
        assert!(sidecar.contains("Artista de Teste"), "sidecar: {sidecar}");
        // D1-N1 (2.ª ronda): `a_partir_de_sidecar` IGNORA as
        // etiquetas do sidecar (ficam a `None` — um sidecar forjado
        // não pode inventar título/artista). A reimportação
        // preserva-as porque o importador as lê do ficheiro real
        // (`ler_etiquetas` em `importar_sidecars_de_dir`).
        let cru = radio_core::FicheiroRegistado::a_partir_de_sidecar(&sidecar, &r.caminho_destino)
            .unwrap();
        assert_eq!(
            cru.titulo, None,
            "o sidecar, por si só, já não fornece etiquetas"
        );
        assert_eq!(
            cru.artista, None,
            "o sidecar, por si só, já não fornece etiquetas"
        );
        let mut registro = radio_core::RegistroFicheiros::novo();
        let pasta_destino = Path::new(&r.caminho_destino)
            .parent()
            .expect("o destino tem pasta")
            .to_path_buf();
        let importados = crate::importar_sidecars_de_dir(&pasta_destino, &mut registro);
        assert_eq!(importados, 1, "o sidecar devia ser reimportado");
        let reimportado = registro
            .ficheiros
            .iter()
            .find(|f| f.ficheiro == r.caminho_destino)
            .expect("o ficheiro reimportado devia estar no registo");
        assert_eq!(
            reimportado.titulo.as_deref(),
            Some("Spot de Teste"),
            "a reimportação lê o título do ficheiro real"
        );
        assert_eq!(
            reimportado.artista.as_deref(),
            Some("Artista de Teste"),
            "a reimportação lê o artista do ficheiro real"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// H12: registar um ficheiro sem ID3 funciona na mesma, com o
    /// artista vazio — o registo nunca falha por falta de etiquetas.
    #[test]
    fn dialogo_regista_ficheiro_sem_id3_com_artista_vazio() {
        let (base, origem) = base_teste_registar("sem-id3");
        let entrada = base.join("Entrada");
        registar_ficheiro_resultado(&origem.to_string_lossy(), opcoes("comercial", ""), &entrada)
            .expect("o registo sem ID3 devia correr");
        let registro = radio_core::RegistroFicheiros::carregar_de_ficheiro(
            base.join(radio_core::NOME_FICHEIRO_REGISTO),
        )
        .unwrap();
        assert_eq!(registro.ficheiros.len(), 1);
        assert_eq!(registro.ficheiros[0].titulo, None);
        assert_eq!(registro.ficheiros[0].artista, None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
