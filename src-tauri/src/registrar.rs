// Play It! — Registrar (equivalente ao Ligacao.exe do Playlist Digital).
//
// Guia §11.4: o `Ligacao.exe`, corrido uma vez, escreve no registo do
// Windows um verbo de contexto; depois, botão direito num áudio →
// "Registrar" → o spot fica registado para o PC do ar.
//
// O mesmo binário do Play It! faz esse papel:
//   play-it --install                regista o verbo (uma vez)
//   play-it --uninstall              remove o verbo
//   play-it --register <ficheiro>    regista um áudio (o clique no menu)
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

/// Regista o verbo no menu de contexto (uma vez).
pub fn instalar() {
    #[cfg(target_os = "windows")]
    instalar_windows();
    #[cfg(target_os = "linux")]
    instalar_linux();
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    println!("Registrar: sistema operativo sem integração de menu de contexto suportada.");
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

/// Regista um ficheiro de áudio para o PC do ar (o clique no menu).
///
/// 1. Copia o ficheiro para a pasta de entrada (`~/Radio/Entrada/`
///    ou `PLAYIT_ENTRADA`). Se já existir um ficheiro com o mesmo
///    nome e o mesmo SHA-256, não copia outra vez (já registado); se
///    o conteúdo for diferente, guarda como `<nome>-2.<ext>`.
/// 2. Calcula o SHA-256 (auditoria) e o MD5 (compatibilidade).
/// 3. Mede a duração (Symphonia; Opus/WMA ficam sem duração aqui —
///    o Play It! mede-as com o ffmpeg ao indexar).
/// 4. Escreve o sidecar `<ficheiro>.registro.json` com tudo isto e
///    o instante do registo — é o que o Play It! lê para atribuir o
///    código numérico, sem decodificar outra vez.
pub fn registar_ficheiro(caminho: &str) {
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
        .map(|audio| audio.duracao_ms());
    let tamanho_bytes = std::fs::metadata(&destino).map(|m| m.len()).unwrap_or(0);
    let registado_em = radio_core::iso8601_de_epoch(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        -180,
    );
    let sidecar = destino.with_extension(format!(
        "{}.registro.json",
        destino
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let json = format!(
        "{{\n  \"ficheiro\": {},\n  \"origem\": {},\n  \"sha256\": \"{sha256}\",\n  \"md5\": \"{md5}\",\n  \"duracao_ms\": {},\n  \"tamanho_bytes\": {tamanho_bytes},\n  \"registado_em\": \"{registado_em}\",\n  \"codigo\": null\n}}",
        json_texto(&nome_destino),
        json_texto(caminho),
        match duracao_ms {
            Some(ms) => ms.to_string(),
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
    match duracao_ms {
        Some(ms) => println!("Registrar: duração: {} ms", ms),
        None => println!(
            "Registrar: duração por medir (formato sem decode Symphonia — o Play It! mede ao indexar)."
        ),
    }
    println!("Registrar: sidecar: {}", sidecar.display());
    println!("Registrar: o Play It! (PC do ar) vigia esta pasta e auto-indexa o ficheiro,");
    println!("Registrar: atribuindo o próximo código numérico. Ver docs/REGISTRAR.md.");
    println!("Registrar: se o PC do ar estiver desligado, o ficheiro fica nesta pasta");
    println!("Registrar: (fila local) e é indexado quando a rede voltar.");
}

/// Escapa uma string para JSON (aspas e barras invertidas).
fn json_texto(valor: &str) -> String {
    let escapado = valor.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escapado}\"")
}

// ─── Windows ────────────────────────────────────────────────────────────
// Verbo estático por utilizador (HKCU, sem admin), como o Ligacao.exe:
//   HKCU\Software\Classes\SystemFileAssociations\.mp3\shell\RegistrarPlayIt
//     (valor por defeito) = "Registrar no Play It!"
//     \command\(valor por defeito) = "\"<exe>\" register "%1""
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

#[cfg(target_os = "windows")]
fn instalar_windows() {
    let exe = exe_atual();
    let comando = format!("\"{exe}\" register \"%1\"");
    let mut ok = true;
    for ext in EXTENSOES {
        let base =
            format!(r"HKCU\Software\Classes\SystemFileAssociations\.{ext}\shell\RegistrarPlayIt");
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

#[cfg(target_os = "linux")]
fn instalar_linux() {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let exe = exe_atual();

    // Nautilus (GNOME/Files)
    let dir_scripts = PathBuf::from(&home).join(".local/share/nautilus/scripts");
    let _ = std::fs::create_dir_all(&dir_scripts);
    let script = format!("#!/bin/sh\n# Registrar no Play It!\n\"{exe}\" register \"$@\"\n");
    let caminho_script = dir_scripts.join("Registrar no Play It!");
    let mut ok = true;
    match std::fs::write(&caminho_script, script) {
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
    let dir_menu = PathBuf::from(&home).join(".local/share/kservices5/ServiceMenus");
    let _ = std::fs::create_dir_all(&dir_menu);
    let desktop = format!(
        "[Desktop Entry]\nType=Service\nMimeType=audio/mpeg;audio/x-wav;audio/ogg;audio/opus;audio/mp4;audio/flac;\nActions=registrarPlayIt\n\n[Desktop Action registrarPlayIt]\nName=Registrar no Play It!\nIcon=audio-x-generic\nExec=\"{exe}\" register %F\n"
    );
    if std::fs::write(dir_menu.join("registrar-playit.desktop"), desktop).is_err() {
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
