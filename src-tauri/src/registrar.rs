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

/// Regista um ficheiro com tipo, código e validade explícitos
/// (ver [`OpcoesRegisto`]). Erros de registo terminam o processo
/// com mensagem clara — é o comportamento do utilitário de CLI.
pub fn registar_ficheiro_com_opcoes(caminho: &str, opcoes: OpcoesRegisto) {
    if caminho.trim().is_empty() {
        eprintln!("Uso: play-it --register <ficheiro>");
        std::process::exit(2);
    }
    let origem = Path::new(caminho);
    if !origem.is_file() {
        eprintln!("Registrar: ficheiro não encontrado: {caminho}");
        std::process::exit(1);
    }
    let entrada = pasta_entrada();
    if let Err(e) = std::fs::create_dir_all(&entrada) {
        eprintln!(
            "Registrar: não foi possível criar a pasta de entrada {}: {e}",
            entrada.display()
        );
        std::process::exit(1);
    }
    let nome = origem
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    // SHA-256 da origem, para detetar duplicados antes de copiar.
    let (sha256_origem, _) = match radio_core::track::hash_file(origem) {
        Ok(par) => par,
        Err(e) => {
            eprintln!("Registrar: não foi possível ler {caminho}: {e}");
            std::process::exit(1);
        }
    };
    let mut destino = entrada.join(&nome);
    let mut sufixo = 2u32;
    while destino.exists() {
        match radio_core::track::hash_file(&destino) {
            Ok((sha_existente, _)) if sha_existente == sha256_origem => {
                println!("Registrar: \"{nome}\" já estava registado (mesmo SHA-256).");
                println!("Registrar: nada foi copiado outra vez.");
                return;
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
    match std::fs::copy(origem, &destino) {
        Ok(_) => {}
        Err(e) => {
            eprintln!("Registrar: falha ao copiar para {}: {e}", entrada.display());
            std::process::exit(1);
        }
    }
    let nome_destino = destino
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or(nome);
    let (sha256, md5) = match radio_core::track::hash_file(&destino) {
        Ok(par) => par,
        Err(e) => {
            eprintln!(
                "Registrar: não foi possível calcular o hash de {}: {e}",
                destino.display()
            );
            std::process::exit(1);
        }
    };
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
                eprintln!("Registrar: tipo desconhecido {t:?} — use comercial, vinheta, locucao, musica, trilha ou texto.");
                std::process::exit(1);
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
    let parse_validade = |rotulo: &str, valor: &Option<String>| -> Option<u64> {
        valor.as_deref().map(|iso| match radio_core::epoch_de_iso8601(iso, -180) {
            Some(epoch) => epoch,
            None => {
                eprintln!("Registrar: {rotulo} inválido {iso:?} — use ISO 8601, ex.: \"2026-12-31T23:59:00-03:00\".");
                std::process::exit(1);
            }
        })
    };
    let valido_de = parse_validade("valido-de", &opcoes.valido_de);
    let valido_ate = parse_validade("valido-ate", &opcoes.valido_ate);

    // Registro central (`registos.json` na pasta base da rádio,
    // que é a pasta-mãe da pasta de entrada): carrega o existente,
    // atribui o código e grava. O código é único por ficheiro (só
    // os comerciais partilham código, para o rodízio).
    let base_radio = entrada
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| entrada.clone());
    let caminho_registo = base_radio.join(radio_core::NOME_FICHEIRO_REGISTO);
    let mut registro_central =
        radio_core::RegistroFicheiros::carregar_de_ficheiro(&caminho_registo).unwrap_or_else(|e| {
            eprintln!("Registrar: {e}");
            std::process::exit(1);
        });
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
    let registo = match radio_core::FicheiroRegistado::novo(
        &destino_texto,
        tipo,
        codigo.as_deref(),
        Some(sha256.clone()),
        Some(md5.clone()),
        duracao_ms,
        agora_epoch,
        valido_de,
        valido_ate,
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Registrar: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = registro_central.adicionar(registo.clone()) {
        eprintln!("Registrar: {e}");
        std::process::exit(1);
    }
    if let Err(e) = registro_central.guardar_em_ficheiro(&caminho_registo) {
        eprintln!("Registrar: {e}");
        std::process::exit(1);
    }

    let sidecar = destino.with_extension(format!(
        "{}.registro.json",
        destino
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let json = format!(
        "{{\n  \"ficheiro\": {},\n  \"origem\": {},\n  \"sha256\": \"{sha256}\",\n  \"md5\": \"{md5}\",\n  \"duracao_ms\": {},\n  \"tamanho_bytes\": {tamanho_bytes},\n  \"registado_em\": \"{registado_em}\",\n  \"codigo\": {},\n  \"tipo\": \"{}\",\n  \"valido_de\": {},\n  \"valido_ate\": {}\n}}",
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
        match valido_de {
            Some(epoch) => json_texto(&radio_core::iso8601_de_epoch(epoch, -180)),
            None => "null".to_string(),
        },
        match valido_ate {
            Some(epoch) => json_texto(&radio_core::iso8601_de_epoch(epoch, -180)),
            None => "null".to_string(),
        },
    );
    if let Err(e) = std::fs::write(&sidecar, json) {
        eprintln!(
            "Registrar: não foi possível escrever {}: {e}",
            sidecar.display()
        );
        std::process::exit(1);
    }
    println!(
        "Registrar: \"{nome_destino}\" copiado para {}.",
        entrada.display()
    );
    println!("Registrar: SHA-256: {sha256}");
    println!("Registrar: tipo: {}", tipo.rotulo());
    match &registo.codigo {
        Some(c) => println!("Registrar: código: {c}"),
        None => println!("Registrar: sem código (resolve-se pela pasta, por sorteio)."),
    }
    println!("Registrar: validade: {}", registo.descricao_validade());
    match duracao_ms {
        Some(ms) => println!("Registrar: duração: {} ms", ms),
        None => println!(
            "Registrar: duração por medir (nem a Symphonia nem o ffmpeg conseguiram medir — o Play It! mede ao indexar)."
        ),
    }
    println!("Registrar: sidecar: {}", sidecar.display());
    println!("Registrar: registo central: {}", caminho_registo.display());
    println!("Registrar: o Play It! (PC do ar) verifica esta pasta periodicamente");
    println!("Registrar: e indexa o ficheiro sozinho — não é preciso carregar o mapa.");
    println!("Registrar: se o PC do ar estiver desligado, o ficheiro fica nesta pasta");
    println!("Registrar: (fila local) e é indexado quando a rede voltar.");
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
fn duracao_com_ffmpeg(caminho: &Path) -> Option<u64> {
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
    let saida = std::process::Command::new(ffmpeg)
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
    let estado = std::process::Command::new("reg")
        .args(["add", chave, "/ve", "/d", valor, "/f"])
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
    let comando = comando_registar(&exe, "\"%1\"");
    let chave = format!(r"{}\command", chave_windows(EXTENSOES[0]));
    match std::process::Command::new("reg")
        .args(["query", &chave, "/ve"])
        .output()
    {
        Ok(saida) if saida.status.success() => {
            String::from_utf8_lossy(&saida.stdout).contains(&comando)
        }
        _ => false,
    }
}

#[cfg(target_os = "windows")]
fn desinstalar_windows() {
    for ext in EXTENSOES {
        let chave =
            format!(r"HKCU\Software\Classes\SystemFileAssociations\.{ext}\shell\RegistrarPlayIt");
        let _ = std::process::Command::new("reg")
            .args(["delete", &chave, "/f"])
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
        let dir =
            std::env::temp_dir().join(format!("playit-teste-registrar-ffmpeg-{}", std::process::id()));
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
}
