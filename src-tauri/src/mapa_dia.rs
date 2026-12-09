//! Sugestão do mapa do dia (AU-C1).
//!
//! Ordem de busca do arquivo do dia — a mesma da automação de
//! referência (análise M27):
//! data completa → dia do mês → dia da semana → genérico.
//!
//! A busca corre na pasta `Mapas/` da pasta base e, em falta dela,
//! na própria pasta base. Os nomes procurados são:
//!   1. `AAAA-MM-DD-<dia>.txt` (ex.: `2026-12-08-ter.txt`)
//!   2. `AAAA-MM-DD.txt`
//!   3. `DD.txt` (dia do mês, ex.: `08.txt`)
//!   4. `<dia>.txt` (dia da semana, ex.: `ter.txt`)
//!   5. `mapa.txt` (genérico)
//! E ainda, entre 1 e 2, qualquer `AAAA-MM-DD-*.txt` (tolerância a
//! ficheiros com o dia da semana errado no nome, como o mapa de
//! exemplo `2026-12-08-seg.txt` — 08/12/2026 foi uma terça-feira).

use std::path::{Path, PathBuf};

/// Nomes dos dias da semana em pt-BR, domingo (0) a sábado (6).
pub const DIAS_SEMANA_PT: [&str; 7] = ["dom", "seg", "ter", "qua", "qui", "sex", "sab"];

/// Data civil (ano, mês, dia) a partir de dias desde a época Unix
/// (01/01/1970). Algoritmo de Howard Hinnant (domínio público).
pub fn civil_de_dias(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let ano = if mes <= 2 { y + 1 } else { y } as i32;
    (ano, mes, dia)
}

/// Dias desde a época Unix a partir de uma data civil.
pub fn dias_de_civil(ano: i32, mes: u32, dia: u32) -> i64 {
    let ano_ajustado = if mes <= 2 { ano - 1 } else { ano } as i64;
    let era = ano_ajustado.div_euclid(400);
    let yoe = ano_ajustado.rem_euclid(400) as u64;
    let mp = if mes > 2 { mes - 3 } else { mes + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + dia as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Dia da semana em pt-BR para uma data civil.
pub fn dia_semana_pt(ano: i32, mes: u32, dia: u32) -> &'static str {
    let dias = dias_de_civil(ano, mes, dia);
    // 01/01/1970 foi uma quinta-feira (índice 4).
    DIAS_SEMANA_PT[(dias + 4).rem_euclid(7) as usize]
}

/// Data e hora da emissora (-03:00) a partir do instante Unix (s).
/// Devolve (ano, mês, dia, dia da semana, hora, minuto).
pub fn data_hora_emissora(agora_epoch: u64) -> (i32, u32, u32, &'static str, u32, u32) {
    let local = agora_epoch as i64 - 180 * 60;
    let dias = local.div_euclid(86_400);
    let resto = local.rem_euclid(86_400);
    let (ano, mes, dia) = civil_de_dias(dias);
    let dia_semana = DIAS_SEMANA_PT[(dias + 4).rem_euclid(7) as usize];
    (
        ano,
        mes,
        dia,
        dia_semana,
        (resto / 3600) as u32,
        ((resto % 3600) / 60) as u32,
    )
}

/// Nomes de ficheiro candidatos ao mapa do dia, por ordem de busca
/// (sem a tolerância `AAAA-MM-DD-*.txt`, que é tratada à parte).
pub fn candidatos_mapa_do_dia(ano: i32, mes: u32, dia: u32, dia_semana: &str) -> Vec<String> {
    vec![
        format!("{ano:04}-{mes:02}-{dia:02}-{dia_semana}.txt"),
        format!("{ano:04}-{mes:02}-{dia:02}.txt"),
        format!("{dia:02}.txt"),
        format!("{dia_semana}.txt"),
        "mapa.txt".to_string(),
    ]
}

/// Procura o arquivo do dia numa pasta (`Mapas/` ou a pasta base).
/// Devolve o primeiro candidato que existir, por ordem de busca.
/// `generico` é o nome do arquivo genérico (`"mapa.txt"` para o
/// mapa do dia, `"grade.txt"` para a grade do dia).
pub fn sugerir_arquivo(
    pasta: &Path,
    ano: i32,
    mes: u32,
    dia: u32,
    dia_semana: &str,
    generico: &str,
) -> Option<PathBuf> {
    let mut candidatos = candidatos_mapa_do_dia(ano, mes, dia, dia_semana);
    if let Some(ultimo) = candidatos.last_mut() {
        *ultimo = generico.to_string();
    }
    // 1. Data completa com o dia da semana certo.
    let primeiro = pasta.join(&candidatos[0]);
    if primeiro.is_file() {
        return Some(primeiro);
    }
    // 2. Tolerância: qualquer `AAAA-MM-DD-*.txt` (o dia da semana
    // no nome pode estar errado, como no mapa de exemplo).
    let prefixo = format!("{ano:04}-{mes:02}-{dia:02}-");
    if let Ok(entradas) = std::fs::read_dir(pasta) {
        let mut achados: Vec<PathBuf> = entradas
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|c| {
                c.is_file()
                    && c.file_name()
                        .map(|n| {
                            let nome = n.to_string_lossy();
                            nome.starts_with(&prefixo) && nome.ends_with(".txt")
                        })
                        .unwrap_or(false)
            })
            .collect();
        achados.sort();
        if let Some(primeiro) = achados.into_iter().next() {
            return Some(primeiro);
        }
    }
    // 3. Restantes, por ordem: data completa, dia do mês, dia da
    // semana, genérico.
    for nome in &candidatos[1..] {
        let caminho = pasta.join(nome);
        if caminho.is_file() {
            return Some(caminho);
        }
    }
    None
}

/// Procura o mapa do dia numa pasta (`Mapas/` ou a pasta base).
/// Devolve o primeiro candidato que existir, por ordem de busca.
pub fn sugerir_mapa(
    pasta_mapas: &Path,
    ano: i32,
    mes: u32,
    dia: u32,
    dia_semana: &str,
) -> Option<PathBuf> {
    sugerir_arquivo(pasta_mapas, ano, mes, dia, dia_semana, "mapa.txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_de_dias_epoca_e_2026() {
        assert_eq!(civil_de_dias(0), (1970, 1, 1));
        assert_eq!(civil_de_dias(dias_de_civil(2026, 12, 8)), (2026, 12, 8));
        assert_eq!(dias_de_civil(1970, 1, 1), 0);
        assert_eq!(dias_de_civil(2026, 12, 8), dias_de_civil(2026, 12, 8));
    }

    #[test]
    fn dia_semana_08_12_2026_e_terca() {
        assert_eq!(dia_semana_pt(2026, 12, 8), "ter");
        assert_eq!(dia_semana_pt(1970, 1, 1), "qui");
        assert_eq!(dia_semana_pt(2026, 12, 7), "seg");
    }

    #[test]
    fn data_hora_emissora_e_menos_3() {
        // 2026-12-08 03:00 UTC = 2026-12-08 00:00 na emissora.
        let epoch = dias_de_civil(2026, 12, 8) as u64 * 86_400 + 3 * 3600;
        assert_eq!(data_hora_emissora(epoch), (2026, 12, 8, "ter", 0, 0));
        // 2026-12-08 02:59 UTC ainda é 07/12 23:59 na emissora.
        assert_eq!(data_hora_emissora(epoch - 60), (2026, 12, 7, "seg", 23, 59));
    }

    #[test]
    fn candidatos_pela_ordem_da_referencia() {
        let nomes = candidatos_mapa_do_dia(2026, 12, 8, "ter");
        assert_eq!(
            nomes,
            vec![
                "2026-12-08-ter.txt",
                "2026-12-08.txt",
                "08.txt",
                "ter.txt",
                "mapa.txt",
            ]
        );
    }

    fn pasta_teste(nome: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("playit-mapa-dia-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("criar pasta de teste");
        dir
    }

    #[test]
    fn sugerir_mapa_prefere_data_completa() {
        let dir = pasta_teste("completa");
        std::fs::write(dir.join("ter.txt"), "08:00 VH").unwrap();
        std::fs::write(dir.join("2026-12-08.txt"), "08:00 VH").unwrap();
        assert_eq!(
            sugerir_mapa(&dir, 2026, 12, 8, "ter"),
            Some(dir.join("2026-12-08.txt"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sugerir_mapa_cai_para_dia_da_semana_e_generico() {
        let dir = pasta_teste("semana");
        std::fs::write(dir.join("ter.txt"), "08:00 VH").unwrap();
        assert_eq!(
            sugerir_mapa(&dir, 2026, 12, 8, "ter"),
            Some(dir.join("ter.txt"))
        );
        std::fs::remove_file(dir.join("ter.txt")).unwrap();
        std::fs::write(dir.join("mapa.txt"), "08:00 VH").unwrap();
        assert_eq!(
            sugerir_mapa(&dir, 2026, 12, 8, "ter"),
            Some(dir.join("mapa.txt"))
        );
        assert_eq!(
            sugerir_mapa(&dir, 2026, 12, 9, "qua"),
            Some(dir.join("mapa.txt"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sugerir_mapa_tolera_dia_da_semana_errado_no_nome() {
        let dir = pasta_teste("tolerancia");
        std::fs::write(dir.join("2026-12-08-seg.txt"), "08:00 VH").unwrap();
        assert_eq!(
            sugerir_mapa(&dir, 2026, 12, 8, "ter"),
            Some(dir.join("2026-12-08-seg.txt"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sugestao_as_23h_usa_a_data_corrente_e_nao_o_dia_seguinte() {
        // Às 23:00 na emissora (-03:00) ainda é o dia corrente: a
        // sugestão tem de ser o mapa de hoje, nunca o de amanhã —
        // mesmo que já exista um mapa do dia seguinte na pasta.
        // 2026-12-08 23:00 -03:00 = 2026-12-09 02:00 UTC.
        let epoch = dias_de_civil(2026, 12, 9) as u64 * 86_400 + 2 * 3600;
        let (ano, mes, dia, dia_semana, hora, _) = data_hora_emissora(epoch);
        assert_eq!((ano, mes, dia, dia_semana, hora), (2026, 12, 8, "ter", 23));
        let dir = pasta_teste("23h");
        std::fs::write(dir.join("2026-12-08.txt"), "08:00 VH").unwrap();
        std::fs::write(dir.join("2026-12-09.txt"), "08:00 VH").unwrap();
        assert_eq!(
            sugerir_mapa(&dir, ano, mes, dia, dia_semana),
            Some(dir.join("2026-12-08.txt"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
