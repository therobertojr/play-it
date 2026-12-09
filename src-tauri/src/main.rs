// Play It! — ponto de entrada do binário.
//
// Sem argumentos, abre a janela Tauri normal (o playout) — e regista
// primeiro o menu de contexto "Registrar no Play It!" se ainda não
// estiver registado para este utilizador (NF-A1).
// Com argumentos, comporta-se como o utilitário Registrar
// (regista o menu de contexto do Windows) — ver
// docs/REGISTRAR.md e src/registrar.rs:
//
//   play-it --install                regista "Registrar no Play It!" no menu de contexto
//   play-it --uninstall              remove o registo
//   play-it --register <ficheiro> [--tipo T] [--codigo C]
//              [--valido-de ISO] [--valido-ate ISO]
//              regista um áudio para o PC do ar (tipo, código único
//              e validade opcional — ver docs/REGISTRAR.md)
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
        Some("--register") | Some("register") => {
            // `register` (sem os traços) é o verbo antigo que o menu
            // de contexto registava; continua a ser aceite por
            // compatibilidade, mas o canónico é `--register`.
            let mut caminho = String::new();
            let mut opcoes = play_it::registrar::OpcoesRegisto::default();
            let mut resto = args.iter().skip(2);
            while let Some(arg) = resto.next() {
                match arg.as_str() {
                    "--tipo" => opcoes.tipo = resto.next().cloned(),
                    "--codigo" => opcoes.codigo = resto.next().cloned(),
                    "--valido-de" => opcoes.valido_de = resto.next().cloned(),
                    "--valido-ate" => opcoes.valido_ate = resto.next().cloned(),
                    outro if outro.starts_with("--tipo=") => {
                        opcoes.tipo = Some(outro.trim_start_matches("--tipo=").to_string())
                    }
                    outro if outro.starts_with("--codigo=") => {
                        opcoes.codigo = Some(outro.trim_start_matches("--codigo=").to_string())
                    }
                    outro if outro.starts_with("--valido-de=") => {
                        opcoes.valido_de =
                            Some(outro.trim_start_matches("--valido-de=").to_string())
                    }
                    outro if outro.starts_with("--valido-ate=") => {
                        opcoes.valido_ate =
                            Some(outro.trim_start_matches("--valido-ate=").to_string())
                    }
                    outro if outro.starts_with('-') => {
                        eprintln!("Registrar: opção desconhecida: {outro}");
                        std::process::exit(2);
                    }
                    ficheiro => {
                        if caminho.is_empty() {
                            caminho = ficheiro.to_string();
                        }
                    }
                }
            }
            play_it::registrar::registar_ficheiro_com_opcoes(&caminho, opcoes);
        }
        Some("--help") | Some("-h") => {
            println!("Play It! — Automação de rádio 24/7");
            println!();
            println!("Uso:");
            println!("  play-it                          abre o Play It! (playout)");
            println!("  play-it --install                regista o menu de contexto \"Registrar no Play It!\"");
            println!("  play-it --uninstall              remove o menu de contexto");
            println!("  play-it --register <ficheiro> [--tipo T] [--codigo C] [--valido-de ISO] [--valido-ate ISO]");
            println!(
                "      regista um áudio para o PC do ar (tipo, código único, validade opcional)"
            );
            println!("      tipos: comercial, vinheta, locucao, musica, trilha, texto");
            println!("      ex.: play-it --register spot.mp3 --tipo comercial --codigo 55 --valido-ate 2026-12-31T23:59:00-03:00");
            println!("  play-it --version                mostra a versão");
        }
        _ => {
            // NF-A1: regista o menu "Registrar no Play It!" no primeiro
            // arranque (e repara-o se o executável mudou de sítio);
            // nunca bloqueia o arranque.
            play_it::registrar::garantir_instalado();
            play_it::run();
        }
    }
}
