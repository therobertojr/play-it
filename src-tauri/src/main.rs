// Play It! — ponto de entrada do binário.
//
// Sem argumentos, abre a janela Tauri normal (o playout).
// Com argumentos, comporta-se como o utilitário Registrar
// (equivalente ao Ligacao.exe do Playlist Digital) — ver
// docs/REGISTRAR.md e src/registrar.rs:
//
//   play-it --install                regista "Registrar no Play It!" no menu de contexto
//   play-it --uninstall              remove o registo
//   play-it --register <ficheiro>    regista um áudio para o PC do ar
//   play-it --version                mostra a versão
//
// A prevenção de arranque duplo (single instance) é feita pelo Tauri;
// o Registrar corre como processo curto e sai logo a seguir.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();

    match args.get(1).map(String::as_str) {
        Some("--version") | Some("-V") => {
            println!("Play It! {}", env!("CARGO_PKG_VERSION"));
        }
        Some("--install") => play_it::registrar::instalar(),
        Some("--uninstall") => play_it::registrar::desinstalar(),
        Some("--register") => {
            let caminho = args.get(2).cloned().unwrap_or_default();
            play_it::registrar::registar_ficheiro(&caminho);
        }
        Some("--help") | Some("-h") => {
            println!("Play It! — Automação de rádio 24/7");
            println!();
            println!("Uso:");
            println!("  play-it                          abre o Play It! (playout)");
            println!("  play-it --install                regista o menu de contexto \"Registrar no Play It!\"");
            println!("  play-it --uninstall              remove o menu de contexto");
            println!("  play-it --register <ficheiro>    regista um áudio para o PC do ar");
            println!("  play-it --version                mostra a versão");
        }
        _ => {
            play_it::run();
        }
    }
}
