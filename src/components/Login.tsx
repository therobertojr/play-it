// Tela de login do Play It! (0.4 — AU-C3, AU-A1).
//
// Ao abrir, a app arranca em modo "sem operador": ninguém está
// identificado, o log regista "sem operador" e tudo é só leitura.
// O operador é escolhido numa lista e digita a senha (obrigatória:
// todos os operadores têm senha com hash no banco local); sem login,
// nada de escrita. A sessão NÃO é guardada entre arranques — a cada
// arranque é preciso iniciar sessão outra vez (nada de "lembrar
// admin" em localStorage — era o AU-A1).
//
// Senha temporária (`trocarSenha = true`, ex.: primeiro login do
// Admin `admin`): a troca é obrigatória antes de deixar operar — a
// tela não deixa entrar sem trocar a senha.
//
// Quem não quer operar pode "Continuar sem operador (só leitura)":
// vê os painéis, mas não toca no ar nem edita nada.

import { useEffect, useState } from "react";
import {
  alterarSenhaOperador,
  estaNoTauri,
  iniciarSessaoOperador,
  listarOperadores,
  type Operador,
  type SessaoInfo,
} from "../lib/api";

interface Propriedades {
  /** Sessão aberta (depois da troca de senha, se for obrigatória). */
  aoEntrar: (sessao: SessaoInfo) => void;
  /** Continuar em modo "sem operador" (só leitura). */
  aoContinuarSemOperador: () => void;
}

export function rotuloNivel(nivel: string): string {
  switch (nivel) {
    case "admin":
      return "Administrador";
    case "operador":
      return "Operador";
    case "visitante":
      return "Visitante";
    default:
      return nivel;
  }
}

export default function Login({ aoEntrar, aoContinuarSemOperador }: Propriedades) {
  const [operadores, setOperadores] = useState<Operador[] | null>(null);
  const [erroCarregar, setErroCarregar] = useState<string | null>(null);
  const [selecionado, setSelecionado] = useState("");
  const [senha, setSenha] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const [aEntrar, setAEntrar] = useState(false);
  /** Sessão com senha temporária, à espera da troca obrigatória. */
  const [trocaPendente, setTrocaPendente] = useState<SessaoInfo | null>(null);
  const [senhaNova, setSenhaNova] = useState("");
  const [senhaNovaConfirmacao, setSenhaNovaConfirmacao] = useState("");
  const [erroTroca, setErroTroca] = useState<string | null>(null);
  const [aTrocar, setATrocar] = useState(false);

  useEffect(() => {
    if (!estaNoTauri()) {
      setErroCarregar(
        "Sem backend Tauri — a lista de operadores só aparece dentro da app.",
      );
      return;
    }
    listarOperadores()
      .then((lista) => {
        setOperadores(lista);
        const primeiroAtivo = lista.find((o) => o.ativo);
        if (primeiroAtivo) setSelecionado(primeiroAtivo.nome);
      })
      .catch((e) => {
        setErroCarregar(`Não foi possível listar os operadores: ${String(e)}`);
      });
  }, []);

  const operadorSelecionado = operadores?.find((o) => o.nome === selecionado) ?? null;

  async function entrar() {
    if (!selecionado) {
      setErro("Escolha um operador na lista.");
      return;
    }
    if (senha.trim() === "") {
      setErro("Digite a senha do operador.");
      return;
    }
    setErro(null);
    setAEntrar(true);
    try {
      const sessao = await iniciarSessaoOperador(selecionado, senha);
      if (sessao.trocarSenha) {
        // Senha temporária: a troca é obrigatória antes de operar.
        setTrocaPendente(sessao);
      } else {
        aoEntrar(sessao);
      }
    } catch (e) {
      setErro(String(e));
    } finally {
      setAEntrar(false);
    }
  }

  async function trocarSenhaObrigatoria() {
    if (!trocaPendente) return;
    if (senhaNova.length < 4) {
      setErroTroca("A senha nova tem de ter no mínimo 4 caracteres.");
      return;
    }
    if (senhaNova !== senhaNovaConfirmacao) {
      setErroTroca("A confirmação não coincide com a senha nova.");
      return;
    }
    if (senhaNova === senha) {
      setErroTroca("A senha nova tem de ser diferente da senha temporária.");
      return;
    }
    setErroTroca(null);
    setATrocar(true);
    try {
      await alterarSenhaOperador(trocaPendente.nome, senha, senhaNova);
      aoEntrar({ ...trocaPendente, trocarSenha: false });
    } catch (e) {
      setErroTroca(String(e));
    } finally {
      setATrocar(false);
    }
  }

  // ── Troca forçada da senha temporária ──────────────────────────────
  if (trocaPendente) {
    return (
      <section className="painel login" aria-label="Trocar a senha temporária">
        <h2>Trocar a senha temporária</h2>
        <p className="gestor-dica">
          O operador <b>{trocaPendente.nome}</b> ({rotuloNivel(trocaPendente.nivel)})
          está com uma senha temporária. Por segurança, é preciso definir uma
          senha nova antes de operar o ar.
        </p>
        <div className="gestor-form">
          <label>
            Senha nova (mínimo 4 caracteres)
            <input
              type="password"
              value={senhaNova}
              onChange={(e) => setSenhaNova(e.target.value)}
              autoComplete="new-password"
              autoFocus
            />
          </label>
          <label>
            Confirmar a senha nova
            <input
              type="password"
              value={senhaNovaConfirmacao}
              onChange={(e) => setSenhaNovaConfirmacao(e.target.value)}
              autoComplete="new-password"
            />
          </label>
        </div>
        {erroTroca && <p className="aviso">{erroTroca}</p>}
        <div className="acoes">
          <button
            type="button"
            className="botao botao-primario"
            onClick={trocarSenhaObrigatoria}
            disabled={aTrocar}
          >
            {aTrocar ? "A trocar…" : "Definir a senha nova e entrar"}
          </button>
          <button
            type="button"
            className="botao"
            onClick={() => {
              setTrocaPendente(null);
              setSenhaNova("");
              setSenhaNovaConfirmacao("");
              setErroTroca(null);
            }}
          >
            Voltar
          </button>
        </div>
      </section>
    );
  }

  // ── Escolha do operador + senha ────────────────────────────────────
  return (
    <section className="painel login" aria-label="Iniciar sessão">
      <h2>Play It! — Iniciar sessão</h2>
      <p className="gestor-dica">
        A app arranca em modo “sem operador”: o ar toca sozinho e o log
        regista “sem operador”. Para operar o ar, registar ficheiros ou gerir
        pastas e operadores, escolha o seu nome e digite a senha. A sessão
        termina ao fechar o programa — a cada arranque é preciso iniciar
        sessão outra vez.
      </p>

      {erroCarregar && <p className="aviso">{erroCarregar}</p>}

      <div className="gestor-form">
        <label>
          Operador
          <select
            value={selecionado}
            onChange={(e) => {
              setSelecionado(e.target.value);
              setErro(null);
            }}
            disabled={operadores === null}
          >
            {operadores === null && <option value="">A carregar…</option>}
            {operadores?.map((o) => (
              <option key={o.nome} value={o.nome} disabled={!o.ativo}>
                {o.nome} — {rotuloNivel(o.nivel)}
                {!o.ativo ? " (desativado)" : ""}
                {o.trocarSenha ? " — senha temporária" : ""}
              </option>
            ))}
          </select>
        </label>
        <label>
          Senha
          <input
            type="password"
            value={senha}
            onChange={(e) => setSenha(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void entrar();
            }}
            autoComplete="current-password"
            placeholder="Senha do operador (obrigatória)"
          />
        </label>
      </div>

      {operadorSelecionado?.trocarSenha && (
        <p className="aviso">
          Este operador está com uma senha temporária — depois de entrar vai
          ser preciso definir uma senha nova antes de operar.
        </p>
      )}

      {erro && <p className="aviso">{erro}</p>}

      <div className="acoes">
        <button
          type="button"
          className="botao botao-primario"
          onClick={entrar}
          disabled={aEntrar || operadores === null}
        >
          {aEntrar ? "A entrar…" : "Entrar"}
        </button>
        <button
          type="button"
          className="botao"
          onClick={aoContinuarSemOperador}
          title="Ver os painéis sem operar o ar: nada de escrita, o log regista “sem operador”"
        >
          Continuar sem operador (só leitura)
        </button>
      </div>
    </section>
  );
}
