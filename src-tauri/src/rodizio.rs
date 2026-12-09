//! Rodízio real dos Spaces (AU-A10).
//!
//! O sorteio do radio-core é `(semente + contador) % n`, com o
//! contador a avançar a cada sorteio **dentro do mesmo `Resolver`**.
//! Antes, cada disparo da botoneira criava um `Resolver` novo com
//! semente 0 e contador 0 — `(0 + 0) % n = 0` sempre, ou seja, o
//! mesmo ficheiro em todos os disparos.
//!
//! Aqui o contador vive num ficheiro (`playit-rodizio.json`, na
//! pasta de configuração da app), um por chave (código da botoneira
//! ou código da pasta), e avança a cada disparo: o rodízio
//! atravessa reinícios do programa e nunca repete o mesmo ficheiro
//! em sequência (enquanto houver mais de um).

use std::collections::HashMap;
use std::path::Path;

/// Nome do ficheiro de contadores na pasta de configuração da app.
pub const NOME_FICHEIRO_RODIZIO: &str = "playit-rodizio.json";

/// Contadores persistentes do rodízio, por chave.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ContadoresRodizio {
    #[serde(default, flatten)]
    pub contadores: HashMap<String, u64>,
}

/// Índice do sorteio para um contador e um nº de ficheiros.
/// `None` sem ficheiros.
pub fn indice_para(contador: u64, n: usize) -> Option<usize> {
    if n == 0 {
        None
    } else {
        Some((contador % n as u64) as usize)
    }
}

fn carregar(caminho: &Path) -> ContadoresRodizio {
    let Ok(texto) = std::fs::read_to_string(caminho) else {
        return ContadoresRodizio::default();
    };
    serde_json::from_str(&texto).unwrap_or_default()
}

fn guardar(caminho: &Path, contadores: &ContadoresRodizio) -> Result<(), String> {
    if let Some(pai) = caminho.parent() {
        std::fs::create_dir_all(pai)
            .map_err(|e| format!("Não foi possível criar {}: {e}", pai.display()))?;
    }
    let json = serde_json::to_string_pretty(contadores)
        .map_err(|e| format!("Não foi possível serializar o rodízio: {e}"))?;
    std::fs::write(caminho, json)
        .map_err(|e| format!("Não foi possível escrever {}: {e}", caminho.display()))
}

/// Contador atual de uma chave (0 sem registo). Não avança nada —
/// é a semente a passar ao `Resolver` na botoneira.
pub fn ler_contador(caminho: &Path, chave: &str) -> u64 {
    carregar(caminho)
        .contadores
        .get(chave)
        .copied()
        .unwrap_or(0)
}

/// Avança o contador de uma chave (depois de um disparo com
/// sucesso) e guarda. Se guardar falhar, o rodízio continua na
/// sessão — só não atravessa o reinício; o erro fica em log (NF-B2),
/// nunca é descartado em silêncio.
pub fn avancar_contador(caminho: &Path, chave: &str) {
    let mut contadores = carregar(caminho);
    let proximo = contadores.contadores.get(chave).copied().unwrap_or(0) + 1;
    contadores.contadores.insert(chave.to_string(), proximo);
    if let Err(erro) = guardar(caminho, &contadores) {
        eprintln!("play-it: rodizio: {erro}");
    }
}

/// Índice do próximo ficheiro de uma chave, avançando o contador
/// logo (para o sorteio manual de pastas, que não passa pelo
/// `Resolver`). `None` sem ficheiros.
pub fn indice_e_avancar(caminho: &Path, chave: &str, n: usize) -> Option<usize> {
    let indice = indice_para(ler_contador(caminho, chave), n)?;
    avancar_contador(caminho, chave);
    Some(indice)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn caminho_teste(nome: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("playit-rodizio-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("criar pasta de teste");
        dir.join(NOME_FICHEIRO_RODIZIO)
    }

    #[test]
    fn indice_para_gira_sem_repetir() {
        assert_eq!(indice_para(0, 3), Some(0));
        assert_eq!(indice_para(1, 3), Some(1));
        assert_eq!(indice_para(2, 3), Some(2));
        assert_eq!(indice_para(3, 3), Some(0));
        assert_eq!(indice_para(0, 1), Some(0));
        assert_eq!(indice_para(0, 0), None);
    }

    #[test]
    fn rodizio_persiste_e_e_por_chave() {
        let caminho = caminho_teste("persiste");
        assert_eq!(ler_contador(&caminho, "VH"), 0);
        assert_eq!(indice_e_avancar(&caminho, "VH", 3), Some(0));
        assert_eq!(indice_e_avancar(&caminho, "VH", 3), Some(1));
        assert_eq!(indice_e_avancar(&caminho, "VH", 3), Some(2));
        assert_eq!(indice_e_avancar(&caminho, "VH", 3), Some(0));
        // Outra chave tem o seu próprio contador.
        assert_eq!(indice_e_avancar(&caminho, "55", 2), Some(0));
        assert_eq!(indice_e_avancar(&caminho, "55", 2), Some(1));
        // Recarregar do ficheiro: os contadores atravessam o reinício.
        assert_eq!(ler_contador(&caminho, "VH"), 4);
        assert_eq!(ler_contador(&caminho, "55"), 2);
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }

    #[test]
    fn ficheiro_corrompido_volta_a_zero() {
        let caminho = caminho_teste("corrompido");
        std::fs::write(&caminho, "{ isto não é json").unwrap();
        assert_eq!(ler_contador(&caminho, "VH"), 0);
        assert_eq!(indice_e_avancar(&caminho, "VH", 2), Some(0));
        let _ = std::fs::remove_dir_all(caminho.parent().unwrap());
    }
}
