// Testes de integração do Registrar com tipo, código e validade.
//
// Um único teste (os cenários correm em sequência no mesmo teste
// porque partilham a variável de ambiente `PLAYIT_ENTRADA`, que é
// global ao processo). Usa um WAV real de `fixtures/audio/` e uma
// pasta-base temporária; não precisa de placa de som nem de janela
// (o registo só copia o ficheiro, decodifica a duração e escreve o
// sidecar + o cadastro central).
//
// A rejeição de código duplicado não é testada aqui: o Registrar
// termina o processo com `process::exit` nesse caso, o que mataria
// o executor de testes. Essa regra está coberta pelos testes do
// radio-core (`RegistroFicheiros::adicionar`).

use play_it::registrar::{registar_ficheiro, registar_ficheiro_com_opcoes, OpcoesRegisto};
use radio_core::RegistroFicheiros;
use std::path::PathBuf;

fn audio_fixture(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
        .join("audio")
        .join(nome)
}

#[test]
fn registar_com_tipo_codigo_e_validade() {
    let raiz = std::env::temp_dir().join("play-it-registrar-teste");
    let _ = std::fs::remove_dir_all(&raiz);
    let entrada = raiz.join("Entrada");
    std::fs::create_dir_all(&entrada).expect("criar Entrada");
    // SAFETY: teste único neste ficheiro; nenhuma outra thread toca
    // nesta variável durante a execução.
    unsafe {
        std::env::set_var("PLAYIT_ENTRADA", &entrada);
    }

    // 1. Comercial com código e validade explícitos.
    let origem = audio_fixture("spot-0055-teste.wav");
    registar_ficheiro_com_opcoes(
        origem.to_str().expect("caminho UTF-8"),
        OpcoesRegisto {
            tipo: Some("comercial".to_string()),
            codigo: Some("9001".to_string()),
            valido_de: Some("2026-12-01T00:00:00".to_string()),
            valido_ate: Some("2026-12-31T23:59:59".to_string()),
        },
    );
    let copia = entrada.join("spot-0055-teste.wav");
    assert!(copia.exists(), "ficheiro copiado para a Entrada");
    let sidecar =
        std::fs::read_to_string(copia.with_extension("wav.registro.json")).expect("sidecar existe");
    assert!(sidecar.contains("\"comercial\""), "sidecar guarda o tipo");
    assert!(sidecar.contains("\"9001\""), "sidecar guarda o código");
    assert!(
        sidecar.contains("2026-12-01") && sidecar.contains("2026-12-31"),
        "sidecar guarda a validade"
    );
    let central = RegistroFicheiros::carregar_de_ficheiro(raiz.join("registos.json"))
        .expect("registos.json legível");
    let achado = central.por_codigo("9001");
    assert_eq!(achado.len(), 1);
    assert_eq!(achado[0].nome, "spot-0055-teste.wav");
    assert!(achado[0].valido_de.is_some() && achado[0].valido_ate.is_some());

    // 2. Comercial sem código recebe o próximo código numérico livre.
    let origem2 = audio_fixture("musica-teste.wav");
    registar_ficheiro_com_opcoes(
        origem2.to_str().expect("caminho UTF-8"),
        OpcoesRegisto {
            tipo: Some("comercial".to_string()),
            codigo: None,
            valido_de: None,
            valido_ate: None,
        },
    );
    let central = RegistroFicheiros::carregar_de_ficheiro(raiz.join("registos.json"))
        .expect("registos.json legível");
    assert_eq!(
        central.por_codigo("0001").len(),
        1,
        "primeiro código livre da faixa 0001–9999"
    );

    // 3. Registo simples: tipo inferido da pasta de origem (a pasta
    // `audio/` não é uma pasta de categoria, logo cai em `musica`)
    // e sem validade.
    let origem3 = audio_fixture("silencio-teste.wav");
    registar_ficheiro(origem3.to_str().expect("caminho UTF-8"));
    let central = RegistroFicheiros::carregar_de_ficheiro(raiz.join("registos.json"))
        .expect("registos.json legível");
    let musica = central
        .procurar_por_caminho(&entrada.join("silencio-teste.wav"))
        .expect("silencio-teste.wav registado");
    assert_eq!(musica.tipo.id(), "musica");
    assert!(musica.codigo.is_none());
    assert!(musica.valido_de.is_none() && musica.valido_ate.is_none());

    let _ = std::fs::remove_dir_all(&raiz);
}
