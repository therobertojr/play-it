//! Ligação do agendador por relógio à app (0.6 — AU-C5, AU-C6, D2).
//!
//! O motor (`radio-core`) já sabe avaliar o relógio
//! ([`PlayoutEngine::verificar_agendador`]) e repor a grade quando a
//! fila esvazia ([`PlayoutEngine::repor_grade`]) — mas só o faz quando
//! a aplicação chama. Este módulo é a parte pura dessa ligação (sem
//! Tauri, testável sem janela):
//!
//! - **Agenda do dia:** antes de carregar o mapa, a app define a
//!   agenda operacional com
//!   [`PlayoutEngine::definir_agenda`]. A agenda vem da **grade do
//!   dia** (`Grades/` ou `Grades/Grade-Semanal/`, na mesma ordem de
//!   busca do mapa: data completa → dia do mês → dia da semana →
//!   genérico); sem grade, deriva-se do **próprio mapa** (cada
//!   entrada abre um bloco normal até à entrada seguinte). Sem
//!   agenda definida, o motor toca a fila por ordem, como antes.
//! - **Grade como enchimento:** a grade musical carrega-se depois
//!   do mapa (a fila é FIFO: os itens do mapa tocam primeiro e a
//!   música segue-os) e é esse carregamento que regista os blocos
//!   no motor — sem ele, [`PlayoutEngine::repor_grade`] não teria
//!   nada a repor. Quando a fila fica curta, a reposição periódica
//!   (ver [`repor_grade_devido`]) continua a enchê-la a partir do
//!   minuto corrente. NF-C1: o motor intercala mapa e grade por
//!   hora — os itens com hora marcada esperam pela sua hora e a
//!   música da grade preenche a espera.
//! - **Itens fixos da grade (A1):** as linhas `HH:MM item, ...` da
//!   grade chegam ao ar com `hora_fixa` (ver
//!   [`agenda_da_grade`]) — o motor espera pela hora de cada um,
//!   como faz com os itens do mapa.
//! - **Virar do dia:** a app só troca para a agenda do dia seguinte
//!   depois de o bloco noturno terminar — ver
//!   [`precisa_trocar_dia`] e [`PlayoutEngine::em_bloco_noturno`].
//!   A madrugada (00:00–06:00) pertence ao dia anterior.
//!
//! [`PlayoutEngine::verificar_agendador`]: radio_core::PlayoutEngine::verificar_agendador
//! [`PlayoutEngine::repor_grade`]: radio_core::PlayoutEngine::repor_grade
//! [`PlayoutEngine::definir_agenda`]: radio_core::PlayoutEngine::definir_agenda
//! [`PlayoutEngine::em_bloco_noturno`]: radio_core::PlayoutEngine::em_bloco_noturno

use radio_core::{Block, BlockMode, GradeBlock, MapEntry, RegistroCodigos, Schedule};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::mapa_dia;

/// Intervalo mínimo entre tentativas de repor a grade (s).
/// `repor_grade` só actua com a fila curta; tentar de 30 em 30 s
/// chega para encher o bloco em curso sem decodificar em ciclo.
pub const INTERVALO_REPOSICAO_SEGUNDOS: u64 = 30;

/// A fila está curta para a grade a repor (o motor só repõe com
/// menos de 4 itens na fila — ver `PlayoutEngine::repor_grade`).
pub const LIMITE_FILA_PARA_REPOR: usize = 4;

/// Data corrente da emissora (`AAAA-MM-DD`), no fuso da emissora
/// (-03:00). É a data do mapa/grade do dia — nunca o dia seguinte:
/// às 23:00 locais ainda é hoje (ver o teste em `mapa_dia.rs`).
pub fn data_corrente_emissora() -> String {
    let agora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (ano, mes, dia, _, _, _) = mapa_dia::data_hora_emissora(agora);
    format!("{ano:04}-{mes:02}-{dia:02}")
}

/// Sugere a grade do dia para a pasta base, pela mesma ordem de
/// busca do mapa do dia (data completa → dia do mês → dia da semana
/// → genérico): procura em `<pasta base>/Grades/` e depois em
/// `<pasta base>/Grades/Grade-Semanal/` (a grade semanal por dia da
/// semana: `seg.txt` … `dom.txt`). Devolve `None` sem grade do dia.
pub fn sugerir_grade_do_dia(
    pasta_base: &Path,
    ano: i32,
    mes: u32,
    dia: u32,
    dia_semana: &str,
) -> Option<PathBuf> {
    for dir in [
        pasta_base.join("Grades"),
        pasta_base.join("Grades").join("Grade-Semanal"),
    ] {
        if let Some(caminho) =
            mapa_dia::sugerir_arquivo(&dir, ano, mes, dia, dia_semana, "grade.txt")
        {
            return Some(caminho);
        }
    }
    None
}

/// Resultado de [`agenda_da_grade`]: agenda operacional, blocos da
/// grade, itens fixos da grade e avisos do parser (não-fatais).
pub type AgendaDaGrade = (Schedule, Vec<GradeBlock>, Vec<MapEntry>, Vec<String>);

/// Lê uma grade (`.txt` com linhas `BLOCO …` e itens fixos
/// `HH:MM item, ...`) e constrói a agenda operacional do dia a
/// partir dela ([`Schedule::a_partir_da_grade`]). Devolve a agenda,
/// os blocos, os itens fixos e os avisos do parser (não-fatais).
/// Erro quando o ficheiro não se lê ou não tem nenhum bloco válido
/// nem item fixo — nesse caso a app cai para a agenda derivada do
/// mapa (ver [`agenda_do_mapa`]). Uma grade só com itens fixos é
/// válida: sem blocos, a agenda fica vazia mas os itens vão ao ar
/// com `hora_fixa` (A1).
///
/// N2 (3ª bateria): a grade lê-se com o registro de códigos da pasta
/// base (`parse_grade_com_registro`) — com `parse_grade` (registro
/// padrão), um item fixo com código personalizado registado era
/// descartado em silêncio e nunca ia ao ar.
pub fn agenda_da_grade(
    caminho: &Path,
    registro: &RegistroCodigos,
    data: &str,
) -> Result<AgendaDaGrade, String> {
    let conteudo = std::fs::read_to_string(caminho).map_err(|e| {
        format!(
            "Não foi possível ler a grade \"{}\": {e}",
            caminho.display()
        )
    })?;
    let (grade, erros) = radio_core::parse_grade_com_registro(&conteudo, registro);
    let avisos: Vec<String> = erros
        .iter()
        .map(|e| format!("Aviso na grade (linha {}): {}", e.line, e.message))
        .collect();
    if grade.blocos.is_empty() && grade.itens_fixos.is_empty() {
        return Err(format!(
            "A grade \"{}\" não tem nenhum bloco válido nem item fixo.",
            caminho.display()
        ));
    }
    let agenda = Schedule::a_partir_da_grade(data, &grade.blocos);
    Ok((agenda, grade.blocos, grade.itens_fixos, avisos))
}

/// Agenda operacional derivada do próprio mapa (quando não há grade
/// do dia): cada entrada do mapa abre um bloco até à entrada
/// seguinte; o último bloco vai até às 24:00. O modo de cada bloco
/// vem do marcador do mapa (`HH:MM FIXO` / `DESCARTE` / `LOCKED`,
/// A2 — ver `MapFile.modos`); sem marcador, o bloco é `Normal`.
/// Sem grade não há `FIXO`/`DESCARTE` por escrever — mas já dão ao
/// motor a cobertura por bloco (atrasos, disparo automático, `bloco
/// actual` na UI) e aos itens o `block_id`.
pub fn agenda_do_mapa(texto: &str, registro: &RegistroCodigos, data: &str) -> Schedule {
    let (mapa, _) = radio_core::parse_map_com_registro(texto, registro);
    let mut blocks: Vec<Block> = Vec::new();
    let entradas = &mapa.entries;
    for (i, entrada) in entradas.iter().enumerate() {
        let inicio = entrada.time_minutes as u32;
        let fim = entradas
            .get(i + 1)
            .map(|seguinte| seguinte.time_minutes as u32)
            .unwrap_or(1440);
        if fim <= inicio {
            continue;
        }
        // A2: o marcador do mapa com o mesmo início dá o modo do
        // bloco; sem marcador, Normal.
        let modo = mapa
            .modos
            .iter()
            .find(|m| m.time_minutes as u32 == inicio)
            .map(|m| m.modo)
            .unwrap_or(BlockMode::Normal);
        blocks.push(Block {
            id: format!("mapa-{:02}:{:02}", entrada.hour, entrada.minute),
            name: format!("{:02}:{:02}", entrada.hour, entrada.minute),
            start_minutes: inicio as u16,
            end_minutes: fim as u16,
            mode: modo,
        });
    }
    Schedule {
        date: data.to_string(),
        blocks,
    }
}

/// `true` quando está na hora de trocar para a agenda do dia
/// seguinte: já há uma agenda carregada, a data dela não é a de
/// hoje e o bloco noturno já terminou. Enquanto o bloco noturno
/// estiver no ar, a madrugada pertence ao dia anterior e a troca
/// espera — ver o documento de decisões de execução (D2).
pub fn precisa_trocar_dia(agenda_data: Option<&str>, em_bloco_noturno: bool, hoje: &str) -> bool {
    match agenda_data {
        None => false,
        Some(data) => data != hoje && !em_bloco_noturno,
    }
}

/// `true` quando vale a pena tentar repor a grade: a fila está
/// curta (menos de 4 itens) e já passou o intervalo mínimo desde a
/// última tentativa (ou ainda não houve nenhuma).
pub fn repor_grade_devido(
    fila_len: usize,
    ultima_reposicao: Option<Instant>,
    agora: Instant,
) -> bool {
    if fila_len >= LIMITE_FILA_PARA_REPOR {
        return false;
    }
    match ultima_reposicao {
        None => true,
        Some(ultima) => {
            agora.duration_since(ultima) >= Duration::from_secs(INTERVALO_REPOSICAO_SEGUNDOS)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use radio_core::RegistroCodigos;

    fn pasta_teste(nome: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("playit-agendador-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("criar pasta de teste");
        dir
    }

    #[test]
    fn sugerir_grade_prefere_data_e_cai_para_dia_da_semana() {
        let base = pasta_teste("grade");
        let grades = base.join("Grades");
        std::fs::create_dir_all(&grades).unwrap();
        std::fs::write(
            grades.join("2026-12-08.txt"),
            "BLOCO 06:00-09:00 | PASTA=Musicas | REGRA=sorteio\n",
        )
        .unwrap();
        std::fs::write(
            grades.join("ter.txt"),
            "BLOCO 06:00-09:00 | PASTA=Musicas | REGRA=sorteio\n",
        )
        .unwrap();
        assert_eq!(
            sugerir_grade_do_dia(&base, 2026, 12, 8, "ter"),
            Some(grades.join("2026-12-08.txt"))
        );
        std::fs::remove_file(grades.join("2026-12-08.txt")).unwrap();
        assert_eq!(
            sugerir_grade_do_dia(&base, 2026, 12, 8, "ter"),
            Some(grades.join("ter.txt"))
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sugerir_grade_procura_na_grade_semanal() {
        let base = pasta_teste("grade-semanal");
        let semanal = base.join("Grades").join("Grade-Semanal");
        std::fs::create_dir_all(&semanal).unwrap();
        std::fs::write(
            semanal.join("seg.txt"),
            "BLOCO 06:00-09:00 | PASTA=Musicas | REGRA=sorteio\n",
        )
        .unwrap();
        assert_eq!(
            sugerir_grade_do_dia(&base, 2026, 12, 7, "seg"),
            Some(semanal.join("seg.txt"))
        );
        assert_eq!(sugerir_grade_do_dia(&base, 2026, 12, 8, "ter"), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn agenda_da_grade_com_bloco_noturno() {
        let base = pasta_teste("agenda-grade");
        let caminho = base.join("grade.txt");
        std::fs::write(
            &caminho,
            "BLOCO 06:00-09:00 | PASTA=Musicas | REGRA=sorteio\nBLOCO 22:00-06:00 | PASTA=Musicas | REGRA=sequencial\n",
        )
        .unwrap();
        let (agenda, blocos, itens_fixos, avisos) = agenda_da_grade(&caminho, &RegistroCodigos::padrao(), "2026-12-08").expect("agenda");
        assert!(avisos.is_empty());
        assert_eq!(blocos.len(), 2);
        assert!(itens_fixos.is_empty());
        assert_eq!(agenda.date, "2026-12-08");
        assert_eq!(agenda.blocks.len(), 2);
        // O bloco noturno atravessa a meia-noite (fim em minutos de
        // agenda: 06:00 do dia seguinte = 1800).
        let noturno = agenda.bloco_noturno().expect("bloco noturno");
        assert_eq!(noturno.fim_agenda(), 1800);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn agenda_da_grade_com_itens_fixos() {
        // A1: as linhas de itens fixos da grade são devolvidas —
        // o motor carrega-as com hora_fixa.
        let base = pasta_teste("agenda-grade-fixos");
        let caminho = base.join("grade.txt");
        std::fs::write(
            &caminho,
            "BLOCO 06:00-09:00 | PASTA=Musicas | REGRA=sorteio\n06:05 MUS:0001\n06:10 55\n",
        )
        .unwrap();
        let (agenda, blocos, itens_fixos, avisos) =
            agenda_da_grade(&caminho, &RegistroCodigos::padrao(), "2026-12-08").expect("agenda");
        assert!(avisos.is_empty());
        assert_eq!(blocos.len(), 1);
        assert_eq!(itens_fixos.len(), 2);
        assert_eq!(itens_fixos[0].hour, 6);
        assert_eq!(itens_fixos[0].minute, 5);
        assert_eq!(agenda.blocks.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn agenda_da_grade_so_com_itens_fixos_e_valida() {
        // A1: uma grade só com itens fixos (sem BLOCO) é válida —
        // sem blocos, a agenda fica vazia mas os itens vão ao ar.
        let base = pasta_teste("agenda-grade-so-fixos");
        let caminho = base.join("grade.txt");
        std::fs::write(&caminho, "06:05 MUS:0001\n07:00 55\n").unwrap();
        let (agenda, blocos, itens_fixos, avisos) =
            agenda_da_grade(&caminho, &RegistroCodigos::padrao(), "2026-12-08").expect("agenda");
        assert!(avisos.is_empty());
        assert!(blocos.is_empty());
        assert_eq!(itens_fixos.len(), 2);
        assert!(agenda.blocks.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn agenda_do_mapa_com_marcador_fixo() {
        // A2: o marcador `07:00 FIXO` dá o modo ao bloco das 07:00;
        // os outros blocos ficam Normal.
        let registro = RegistroCodigos::padrao();
        let agenda = agenda_do_mapa(
            "06:00 VH\n07:00 FIXO\n07:00 55\n08:00 VH\n",
            &registro,
            "2026-12-08",
        );
        assert_eq!(agenda.blocks.len(), 3);
        assert_eq!(agenda.blocks[0].mode, BlockMode::Normal);
        assert_eq!(agenda.blocks[1].mode, BlockMode::Fixo);
        assert_eq!(agenda.blocks[2].mode, BlockMode::Normal);
    }

    #[test]
    fn agenda_da_grade_sem_blocos_e_erro() {
        let base = pasta_teste("agenda-grade-vazia");
        let caminho = base.join("grade.txt");
        std::fs::write(&caminho, "# só um comentário\n").unwrap();
        assert!(agenda_da_grade(&caminho, &RegistroCodigos::padrao(), "2026-12-08").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// N2 (3ª bateria): um item fixo com código personalizado
    /// registado (VHTV) chega à agenda — com o registro padrão era
    /// descartado em silêncio e nunca ia ao ar.
    #[test]
    fn agenda_da_grade_aceita_codigo_personalizado_registado() {
        use radio_core::codigos::{CodigoPersonalizado, ModoResolucao, TipoCodigo};
        let base = pasta_teste("agenda-grade-codigo");
        let caminho = base.join("grade.txt");
        std::fs::write(
            &caminho,
            "BLOCO 06:00-09:00 | PASTA=Musicas | REGRA=sorteio\n06:05 VHTV, 55\n",
        )
        .unwrap();
        let mut registro = RegistroCodigos::padrao();
        let codigo = CodigoPersonalizado::novo(
            "VHTV",
            "Vinhetas de verão",
            TipoCodigo::PastaSorteio,
            "Vinhetas/Verao",
            None,
            ModoResolucao::SorteioNaPasta,
        )
        .unwrap();
        registro.adicionar(codigo).unwrap();
        let (_agenda, _blocos, itens_fixos, avisos) =
            agenda_da_grade(&caminho, &registro, "2026-12-08").expect("agenda");
        assert!(avisos.is_empty(), "avisos inesperados: {avisos:?}");
        assert_eq!(itens_fixos.len(), 1);
        assert_eq!(itens_fixos[0].items.len(), 2);
        // Sem registro, o mesmo item fixo é descartado (1 aviso).
        let (_agenda, _blocos, itens_fixos, avisos) =
            agenda_da_grade(&caminho, &RegistroCodigos::padrao(), "2026-12-08")
                .expect("agenda");
        assert_eq!(avisos.len(), 1);
        assert_eq!(itens_fixos[0].items.len(), 1, "só o 55 fica");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn agenda_do_mapa_cobre_as_entradas() {
        let registro = RegistroCodigos::padrao();
        let agenda = agenda_do_mapa("06:00 VH\n07:00 55\n08:00 VH\n", &registro, "2026-12-08");
        assert_eq!(agenda.date, "2026-12-08");
        assert_eq!(agenda.blocks.len(), 3);
        assert_eq!(agenda.blocks[0].id, "mapa-06:00");
        assert_eq!(agenda.blocks[0].start_minutes, 360);
        assert_eq!(agenda.blocks[0].end_minutes, 420);
        assert_eq!(agenda.blocks[0].mode, BlockMode::Normal);
        // O último bloco vai até às 24:00.
        assert_eq!(agenda.blocks[2].end_minutes, 1440);
    }

    #[test]
    fn precisa_trocar_dia_espera_pelo_fim_do_bloco_noturno() {
        // Dia seguinte, sem bloco noturno no ar: troca.
        assert!(precisa_trocar_dia(Some("2026-12-08"), false, "2026-12-09"));
        // Dia seguinte, mas o bloco noturno ainda está no ar: espera.
        assert!(!precisa_trocar_dia(Some("2026-12-08"), true, "2026-12-09"));
        // Mesmo dia: não troca; sem agenda: não troca.
        assert!(!precisa_trocar_dia(Some("2026-12-08"), false, "2026-12-08"));
        assert!(!precisa_trocar_dia(None, false, "2026-12-09"));
    }

    #[test]
    fn repor_grade_devido_so_com_fila_curta_e_intervalo() {
        let agora = Instant::now();
        assert!(repor_grade_devido(0, None, agora));
        assert!(repor_grade_devido(3, None, agora));
        assert!(!repor_grade_devido(4, None, agora));
        assert!(!repor_grade_devido(10, None, agora));
        let recente = agora.checked_sub(Duration::from_secs(10));
        assert!(!repor_grade_devido(0, recente, agora));
        let antigo = agora.checked_sub(Duration::from_secs(31));
        assert!(repor_grade_devido(0, antigo, agora));
    }
}
