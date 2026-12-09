// Testes de integração do Play It! com áudio REAL (ficheiros de
// teste em fixtures/): WAV + MP3 (Symphonia) e Opus (fallback ffmpeg).
//
// Estes testes não precisam de placa de som: o motor renderiza para
// WAV com `renderizar_offline` e o resultado é verificado no disco
// (duração, conteúdo não-silencioso, log de execução).

use play_it::audio::{renderizar_offline, DecodificadorComFallback};
use radio_core::Decodificador;
use radio_core::{
    EngineConfig, FsFileStore, Pastas, PlayoutEngine, RegistroCodigos, Resolver,
};
use std::path::PathBuf;

/// Relógio fixo para os testes: o mapa de exemplo é das 06:00 às
/// 08:00 de 2026-12-08, por isso o "agora" do teste é 06:00 do mesmo
/// dia — nenhum item é saltado como "hora passada" (AU-C5/D2: o
/// motor salta os itens anteriores à hora atual ao carregar o mapa)
/// e o primeiro item (06:00) já está devido (NF-C1: itens com hora
/// fixa esperam pela sua hora; às 05:59 nada estaria no ar).
struct RelogioFixo;

impl radio_core::Clock for RelogioFixo {
    fn monotonic_millis(&self) -> u64 {
        0
    }

    fn wall_clock_iso8601(&self) -> String {
        "2026-12-08T06:00:00-03:00".to_string()
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
}

fn motor_com_mapa() -> (PlayoutEngine, String) {
    let base = fixtures().join("radio");
    let mapa =
        std::fs::read_to_string(base.join("Mapas/2026-12-08-seg.txt")).expect("mapa de exemplo");
    let registro = RegistroCodigos::carregar_de_ficheiro(base.join("codigos.json"))
        .expect("codigos.json de exemplo");
    let pastas = Pastas::nova(base.clone());
    let ficheiros = FsFileStore;
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, 20261208);
    let mut motor = PlayoutEngine::novo(
        EngineConfig::default(),
        Box::new(DecodificadorComFallback),
        Box::new(RelogioFixo),
    );
    motor.definir_emergencia(resolver.ficheiros_emergencia());
    let erros = motor.carregar_mapa(&mapa, &registro, &mut resolver);
    assert!(
        erros.is_empty(),
        "o mapa de exemplo não devia ter avisos do parser: {erros:?}"
    );
    motor.tocar();
    (motor, mapa)
}

#[test]
fn motor_toca_o_mapa_de_exemplo_com_audio_real() {
    let (mut motor, _) = motor_com_mapa();
    // O mapa 06:00–08:00 tem 33 itens; todos os ficheiros existem
    // nas pastas de demonstração (comerciais 0023..0062, VH, VHC,
    // HC 0600/0615/0630/0800).
    motor.precarregar_proximo();
    let estado = motor.estado();
    // estado().fila exclui o item atual E o próximo pré-carregado:
    // 33 itens = 1 atual + 1 pré-carregado + 31 na fila.
    assert!(estado.atual.is_some(), "o motor devia ter um item no ar");
    assert!(
        estado.proximo.is_some(),
        "o próximo devia estar pré-carregado"
    );
    assert_eq!(estado.fila.len(), 31, "31 itens restantes na fila");
    assert!(
        estado.proximo.is_some(),
        "o próximo devia estar pré-carregado"
    );

    let saida = std::env::temp_dir().join("play_it_teste_render");
    let _ = std::fs::remove_dir_all(&saida);
    let (caminho, sha256, duracao_ms) =
        renderizar_offline(&mut motor, 10, &saida).expect("render offline");
    assert!(caminho.exists(), "o WAV renderizado devia existir");
    assert_eq!(duracao_ms, 10_000);
    assert_eq!(sha256.len(), 64, "SHA-256 do render");
    // O WAV tem de ter conteúdo (não é só silêncio): ler o PCM e
    // medir o pico. O mapa começa com VH (vinheta 880 Hz) + spots.
    let bytes = std::fs::read(&caminho).expect("ler o WAV");
    let pcm = &bytes[44..];
    let mut pico = 0i16;
    for par in pcm.as_chunks::<2>().0 {
        let amostra = i16::from_le_bytes(*par);
        pico = pico.max(amostra.abs());
    }
    assert!(
        pico > 1000,
        "o render devia ter áudio audível (pico {pico})"
    );
    // O log regista o que foi ao ar.
    let log = motor.log_csv();
    assert!(log.contains("vinheta"), "o log devia ter a vinheta: {log}");
    let _ = std::fs::remove_dir_all(&saida);
}

#[test]
fn decodificador_mp3_via_symphonia_e_opus_via_ffmpeg() {
    let dec = DecodificadorComFallback;
    let mp3 = fixtures().join("radio/Vinhetas/Verao/passagem1.mp3");
    let audio_mp3 = dec.decodificar(&mp3).expect("MP3 via Symphonia");
    assert_eq!(audio_mp3.sample_rate, 44100);
    assert_eq!(audio_mp3.channels, 2);
    assert!(
        audio_mp3.duracao_ms() > 1500,
        "o MP3 de 2 s devia durar ~2000 ms"
    );

    // Áudio do WhatsApp (iPhone): .m4a/AAC via Symphonia.
    let m4a = fixtures().join("audio/whatsapp-iphone-teste.m4a");
    let audio_m4a = dec.decodificar(&m4a).expect("M4A/AAC via Symphonia");
    assert!(audio_m4a.duracao_ms() > 1500);

    let opus = fixtures().join("audio/whatsapp-teste.opus");
    let audio_opus = dec
        .decodificar(&opus)
        .expect("Opus via fallback ffmpeg (áudio do WhatsApp)");
    assert_eq!(audio_opus.sample_rate, 44100);
    assert!(audio_opus.duracao_ms() > 1500);
}

#[test]
fn registrar_copia_ficheiro_e_escreve_sidecar_com_sha256() {
    let tmp = std::env::temp_dir().join("play_it_teste_registrar");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("criar pasta de teste");
    std::env::set_var("PLAYIT_ENTRADA", tmp.join("Entrada"));
    let origem = fixtures().join("audio/spot-0055-teste.wav");
    play_it::registrar::registar_ficheiro(origem.to_str().unwrap());
    let destino = tmp.join("Entrada/spot-0055-teste.wav");
    assert!(destino.exists(), "o ficheiro devia estar na entrada");
    let sidecar = tmp.join("Entrada/spot-0055-teste.wav.registro.json");
    assert!(sidecar.exists(), "o sidecar .registro.json devia existir");
    let json = std::fs::read_to_string(&sidecar).expect("ler o sidecar");
    let (sha256, _) = radio_core::track::hash_file(&destino).expect("hash do destino");
    assert!(
        json.contains(&sha256),
        "o sidecar devia ter o SHA-256 do ficheiro"
    );
    assert!(
        json.contains("\"duracao_ms\": 2000"),
        "duração 2000 ms: {json}"
    );
    assert!(
        json.contains("\"codigo\": null"),
        "código por atribuir: {json}"
    );
    // Registar outra vez o mesmo ficheiro: não copia outra vez.
    play_it::registrar::registar_ficheiro(origem.to_str().unwrap());
    let _ = std::fs::remove_dir_all(&tmp);
}
