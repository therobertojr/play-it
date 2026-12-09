// Gestão de operadores (0.4 — AU-C3) — só Admin, dentro do Gestor.
//
// Criar operador (nome, nível, senha inicial), desativar/reativar e
// repor a senha. A senha reposta é temporária: o operador é obrigado
// a trocá-la no próximo login, antes de operar. O backend recusa
// tudo isto sem sessão Admin (permissão `GerirOperadores`, tabela
// §2 nº 1) — os erros chegam aqui e mostram-se tal como vêm.

import { useCallback, useEffect, useState } from "react";
import {
  ativarOperador,
  criarOperador,
  desativarOperador,
  listarOperadores,
  reporSenhaOperador,
  type Operador,
} from "../lib/api";
import { rotuloNivel } from "./Login";

const NIVEIS: Array<{ id: string; rotulo: string }> = [
  { id: "operador", rotulo: "Operador — opera o ar e regista" },
  { id: "visitante", rotulo: "Visitante — só leitura" },
  { id: "admin", rotulo: "Administrador — pode tudo" },
];

export default function GestaoOperadores() {
  const [operadores, setOperadores] = useState<Operador[]>([]);
  const [erro, setErro] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  const [nome, setNome] = useState("");
  const [nivel, setNivel] = useState("operador");
  const [senha, setSenha] = useState("");
  const [senhaConfirmacao, setSenhaConfirmacao] = useState("");
  const [aCriar, setACriar] = useState(false);
  /** Nome do operador cuja senha está a ser reposta (form inline). */
  const [reporNome, setReporNome] = useState<string | null>(null);
  const [senhaReposta, setSenhaReposta] = useState("");
  const [senhaRepostaConfirmacao, setSenhaRepostaConfirmacao] = useState("");

  const carregar = useCallback(async () => {
    try {
      setOperadores(await listarOperadores());
    } catch (e) {
      setErro(`Não foi possível listar os operadores: ${String(e)}`);
    }
  }, []);

  useEffect(() => {
    void carregar();
  }, [carregar]);

  async function criar() {
    setErro(null);
    setInfo(null);
    if (nome.trim() === "") {
      setErro("Escreva o nome do operador.");
      return;
    }
    if (senha.length < 4) {
      setErro("A senha inicial tem de ter no mínimo 4 caracteres.");
      return;
    }
    if (senha !== senhaConfirmacao) {
      setErro("A confirmação não coincide com a senha inicial.");
      return;
    }
    setACriar(true);
    try {
      await criarOperador(nome.trim(), senha, nivel);
      setInfo(`Operador "${nome.trim()}" criado (${rotuloNivel(nivel)}).`);
      setNome("");
      setSenha("");
      setSenhaConfirmacao("");
      await carregar();
    } catch (e) {
      setErro(String(e));
    } finally {
      setACriar(false);
    }
  }

  async function aoDesativar(o: Operador) {
    setErro(null);
    setInfo(null);
    if (
      !window.confirm(
        `Desativar o operador "${o.nome}"?\n\nDeixa de conseguir iniciar sessão. Pode reativar-se depois.`,
      )
    ) {
      return;
    }
    try {
      await desativarOperador(o.nome);
      setInfo(`Operador "${o.nome}" desativado.`);
      await carregar();
    } catch (e) {
      setErro(String(e));
    }
  }

  async function aoReativar(o: Operador) {
    setErro(null);
    setInfo(null);
    try {
      await ativarOperador(o.nome);
      setInfo(`Operador "${o.nome}" reativado.`);
      await carregar();
    } catch (e) {
      setErro(String(e));
    }
  }

  async function aoReporSenha(o: Operador) {
    setErro(null);
    setInfo(null);
    if (senhaReposta.length < 4) {
      setErro("A senha nova tem de ter no mínimo 4 caracteres.");
      return;
    }
    if (senhaReposta !== senhaRepostaConfirmacao) {
      setErro("A confirmação não coincide com a senha nova.");
      return;
    }
    try {
      await reporSenhaOperador(o.nome, senhaReposta);
      setInfo(
        `Senha de "${o.nome}" reposta — é temporária: o operador tem de trocá-la no próximo login, antes de operar.`,
      );
      setReporNome(null);
      setSenhaReposta("");
      setSenhaRepostaConfirmacao("");
      await carregar();
    } catch (e) {
      setErro(String(e));
    }
  }

  return (
    <div>
      <h3 style={{ marginTop: 20 }}>Operadores</h3>
      <p className="gestor-dica">
        Só o administrador gere operadores. Cada operador tem nome, nível e
        senha (guardada só como hash). Desativar impede o login; repor a
        senha define uma senha temporária que o operador é obrigado a trocar
        no próximo login. Não é possível desativar o último administrador
        ativo.
      </p>
      {erro && <p className="aviso">{erro}</p>}
      {info && (
        <p
          className="aviso"
          role="status"
          style={{
            background: "color-mix(in srgb, var(--verde) 12%, transparent)",
            borderColor: "var(--verde)",
          }}
        >
          {info}
        </p>
      )}

      <ul className="lista">
        {operadores.map((o) => (
          <li key={o.nome} className="pasta-item">
            <span>
              <b>{o.nome}</b>{" "}
              <small>
                ({rotuloNivel(o.nivel)}
                {!o.ativo ? " · desativado" : ""}
                {o.trocarSenha ? " · senha temporária" : ""})
              </small>
            </span>
            <span className="gestor-acoes">
              {reporNome === o.nome ? (
                <>
                  <input
                    type="password"
                    value={senhaReposta}
                    onChange={(e) => setSenhaReposta(e.target.value)}
                    placeholder="Senha nova (mín. 4)"
                    autoComplete="new-password"
                    style={{ width: 130 }}
                  />
                  <input
                    type="password"
                    value={senhaRepostaConfirmacao}
                    onChange={(e) => setSenhaRepostaConfirmacao(e.target.value)}
                    placeholder="Confirmar"
                    autoComplete="new-password"
                    style={{ width: 110 }}
                  />
                  <button
                    type="button"
                    className="botao-mini"
                    onClick={() => void aoReporSenha(o)}
                  >
                    Repor
                  </button>
                  <button
                    type="button"
                    className="botao-mini"
                    onClick={() => {
                      setReporNome(null);
                      setSenhaReposta("");
                      setSenhaRepostaConfirmacao("");
                    }}
                  >
                    Cancelar
                  </button>
                </>
              ) : (
                <>
                  <button
                    type="button"
                    className="botao-mini"
                    title="Define uma senha temporária — o operador troca-a no próximo login"
                    onClick={() => {
                      setReporNome(o.nome);
                      setErro(null);
                      setInfo(null);
                    }}
                  >
                    Repor senha
                  </button>
                  {o.ativo ? (
                    <button
                      type="button"
                      className="botao-mini"
                      onClick={() => void aoDesativar(o)}
                    >
                      Desativar
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="botao-mini"
                      onClick={() => void aoReativar(o)}
                    >
                      Reativar
                    </button>
                  )}
                </>
              )}
            </span>
          </li>
        ))}
        {operadores.length === 0 && (
          <li>
            <span>Nenhum operador listado.</span>
          </li>
        )}
      </ul>

      <fieldset className="gestor-form" style={{ marginTop: 12 }}>
        <h3>Criar operador</h3>
        <div className="gestor-linha">
          <label>
            Nome
            <input
              value={nome}
              onChange={(e) => setNome(e.target.value)}
              placeholder="Ex.: locutor-manha"
              maxLength={64}
            />
          </label>
          <label>
            Nível
            <select value={nivel} onChange={(e) => setNivel(e.target.value)}>
              {NIVEIS.map((n) => (
                <option key={n.id} value={n.id}>
                  {n.rotulo}
                </option>
              ))}
            </select>
          </label>
        </div>
        <div className="gestor-linha">
          <label>
            Senha inicial (mínimo 4 caracteres)
            <input
              type="password"
              value={senha}
              onChange={(e) => setSenha(e.target.value)}
              autoComplete="new-password"
            />
          </label>
          <label>
            Confirmar a senha inicial
            <input
              type="password"
              value={senhaConfirmacao}
              onChange={(e) => setSenhaConfirmacao(e.target.value)}
              autoComplete="new-password"
            />
          </label>
        </div>
        <div className="acoes">
          <button
            type="button"
            className="botao botao-primario"
            onClick={criar}
            disabled={aCriar}
          >
            {aCriar ? "A criar…" : "Criar operador"}
          </button>
        </div>
      </fieldset>
    </div>
  );
}
