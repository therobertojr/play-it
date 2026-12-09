// Testes de integração da LIGAÇÃO do agendador na app (0.6 — AU-C5/AU-C6/D2).
//
// O motor em si já é testado no radio-core; aqui prova-se a ligação
// na app: agenda definida antes do mapa, `verificar_agendador` a
// correr, `repor_grade` a repor a música quando a fila esvazia e o
// bloco noturno a travar a troca de dia — tudo com áudio real dos
// fixtures e relógio controlável (o padrão do teste `motor_real`).

use play_it::agendador::precisa_trocar_dia;
use play_it::audio::DecodificadorComFallback;
use radio_core::{
    parse_grade_blocks, Clock, EngineConfig, FsFileStore, Pastas, PlayoutEngine, RegistroCodigos,
    Resolver, Schedule,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Relógio controlável: a hora de parede é a que o teste definir.
#[derive(Clone)]
struct RelogioControlavel {
    iso: Arc<Mutex<String>>,
}

impl RelogioControlavel {
    fn novo(iso: &str) -> Self {
        Self {
            iso: Arc::new(Mutex::new(iso.to_string())),
        }
    }

    fn definir(&self, iso: &str) {
        *self.iso.lock().unwrap() = iso.to_string();
    }
}

impl Clock for RelogioControlavel {
    fn monotonic_millis(&self) -> u64 {
        0
    }

    fn wall_clock_iso8601(&self) -> String {
        self.iso.lock().unwrap().clone()
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
}

fn motor_com_grade(relogio: RelogioControlavel) -> PlayoutEngine {
    PlayoutEngine::novo(
        EngineConfig::default(),
        Box::new(DecodificadorComFallback),
        Box::new(relogio),
    )
}

#[test]
fn agenda_antes_do_mapa_e_repor_grade_quando_a_fila_esvazia() {
    let base = fixtures().join("radio");
    let mapa =
        std::fs::read_to_string(base.join("Mapas/2026-12-08-seg.txt")).expect("mapa de exemplo");
    let registro = RegistroCodigos::carregar_de_ficheiro(base.join("codigos.json"))
        .expect("codigos.json de exemplo");
    let pastas = Pastas::nova(base.clone());
    let ficheiros = FsFileStore;
    let mut resolver = Resolver::novo(&pastas, &registro, &ficheiros, 20261208);
    let relogio = RelogioControlavel::novo("2026-12-08T05:59:00-03:00");
    let mut motor = motor_com_grade(relogio.clone());
    // Grade com dois blocos: o primeiro (06:00–10:00) esgota o teto
    // de 240 itens do carregamento — é o que deixa o segundo bloco
    // por cobrir e dá trabalho à reposição. A música de exemplo dura
    // ~2 s (1 min de agenda por item).
    let (blocos, erros) = parse_grade_blocks(
        "BLOCO 06:00-10:00 | PASTA=Musicas | REGRA=sorteio\nBLOCO 10:00-12:00 | PASTA=Musicas | REGRA=sorteio\n",
    );
    assert!(
        erros.is_empty(),
        "a grade de teste não devia ter erros: {erros:?}"
    );
    // A agenda define-se ANTES de carregar o mapa.
    let agenda = Schedule::a_partir_da_grade("2026-12-08", &blocos);
    motor.definir_agenda(agenda);
    motor.definir_emergencia(resolver.ficheiros_emergencia());
    let erros_mapa = motor.carregar_mapa(&mapa, &registro, &mut resolver);
    assert!(
        erros_mapa.is_empty(),
        "o mapa não devia ter erros: {erros_mapa:?}"
    );
    assert_eq!(motor.tamanho_fila(), 33, "33 itens do mapa");
    assert_eq!(
        motor.agenda().map(|a| a.date.as_str()),
        Some("2026-12-08"),
        "a agenda do dia tem de estar definida"
    );
    // O agendador avaliado às 05:59 não faz nada (nenhum bloco a começar).
    motor.verificar_agendador();
    assert_eq!(motor.tamanho_fila(), 33);
    // A grade carrega-se a seguir ao mapa (a fila é FIFO) e regista
    // os blocos no motor: 240 itens do primeiro bloco (teto).
    let adicionados = motor.carregar_grade(&blocos, &mut resolver);
    assert_eq!(adicionados, 240, "o primeiro bloco esgota o teto de 240");
    assert_eq!(motor.tamanho_fila(), 33 + 240);
    // A fila esvazia (o dia avança) e chega a hora do segundo bloco:
    // a reposição volta a enchê-la a partir do minuto corrente.
    motor.limpar_fila();
    relogio.definir("2026-12-08T10:30:00-03:00");
    motor.verificar_agendador();
    let repostos = motor.repor_grade(&mut resolver);
    assert!(
        repostos > 0,
        "a reposição devia encher o bloco das 10:00–12:00"
    );
    assert_eq!(repostos, 12, "a reposição enche no máximo 12 itens");
    let estado = motor.estado();
    assert!(
        estado.fila.iter().all(|i| i.tipo == "musica"),
        "a reposição só repõe música da grade"
    );
}

#[test]
fn bloco_noturno_trava_a_troca_de_dia_ate_as_06h() {
    let relogio = RelogioControlavel::novo("2026-12-08T23:00:00-03:00");
    let mut motor = motor_com_grade(relogio.clone());
    let (blocos, erros) = parse_grade_blocks("BLOCO 22:00-06:00 | PASTA=Musicas | REGRA=sorteio\n");
    assert!(erros.is_empty());
    motor.definir_agenda(Schedule::a_partir_da_grade("2026-12-08", &blocos));
    // 23:00 do dia da agenda: dentro do bloco noturno.
    assert!(motor.em_bloco_noturno(), "23:00 é bloco noturno");
    assert!(
        !precisa_trocar_dia(Some("2026-12-08"), motor.em_bloco_noturno(), "2026-12-09"),
        "ainda é o dia da agenda — não há troca"
    );
    // 01:00 do dia seguinte: a madrugada pertence ao dia anterior.
    relogio.definir("2026-12-09T01:00:00-03:00");
    assert!(motor.em_bloco_noturno(), "01:00 ainda é bloco noturno");
    assert!(
        !precisa_trocar_dia(Some("2026-12-08"), motor.em_bloco_noturno(), "2026-12-09"),
        "a troca de dia espera pelo fim do bloco noturno"
    );
    // 07:00 do dia seguinte: o bloco noturno terminou — pode trocar.
    relogio.definir("2026-12-09T07:00:00-03:00");
    assert!(!motor.em_bloco_noturno(), "07:00 já não é bloco noturno");
    assert!(
        precisa_trocar_dia(Some("2026-12-08"), motor.em_bloco_noturno(), "2026-12-09"),
        "com o bloco noturno terminado, o dia seguinte pode entrar"
    );
}
