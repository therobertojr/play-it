// Diálogo interactivo do Registrar (P0-7).
//
// Abre-se a partir do item "Registar ficheiro…" do menu da barra de
// ferramentas. O operador escolhe o ficheiro (seletor nativo), o
// tipo, o código (pré-preenchido com o próximo livre para comerciais,
// editável) e a validade (opcional, data e hora). No fim mostra o
// código atribuído e deixa claro que o ficheiro foi copiado para a
// pasta de Entrada.
//
// É um diálogo dentro da janela principal (não uma janela Tauri
// separada): a app já usa painéis internos (Gestor, login) e uma
// segunda janela traria gestão de foco/fecho e sincronização de
// estado desproporcionada para um formulário pequeno. A lógica de
// registo vive no backend (`registar_ficheiro_dialogo`, o mesmo
// núcleo da CLI) — aqui só se pede e se mostra.

import { useEffect, useRef, useState } from "react";
import {
  escolherFicheiroRegistar,
  estaNoTauri,
  proximoCodigoRegistar,
  registarFicheiroDialogo,
  type ResultadoRegisto,
} from "../lib/api";
import "./DialogoRegistar.css";

const TIPOS = [
  { id: "comercial", rotulo: "Comercial" },
  { id: "vinheta", rotulo: "Vinheta" },
  { id: "locucao", rotulo: "Locução" },
  { id: "musica", rotulo: "Música" },
  { id: "trilha", rotulo: "Trilha" },
  { id: "texto", rotulo: "Texto" },
];

interface Propriedades {
  pastaBase: string | null;
  aoFechar: () => void;
  aoRegistado: (resultado: ResultadoRegisto) => void;
}

function nomeFicheiro(caminho: string): string {
  const partes = caminho.split(/[\\/]/);
  return partes[partes.length - 1] ?? caminho;
}

function formatarDuracao(ms: number | null): string {
  if (ms === null) return "por medir";
  const totalSegundos = Math.round(ms / 1000);
  const minutos = Math.floor(totalSegundos / 60);
  const segundos = totalSegundos % 60;
  return `${minutos}:${String(segundos).padStart(2, "0")}`;
}

export default function DialogoRegistar(p: Propriedades) {
  const noTauri = estaNoTauri();
  const [ficheiro, setFicheiro] = useState<string | null>(null);
  const [tipo, setTipo] = useState("comercial");
  const [codigo, setCodigo] = useState("");
  /** `true` quando o operador já escreveu no campo Código: a
   * sugestão automática deixa de o sobrescrever. */
  const [codigoEditado, setCodigoEditado] = useState(false);
  const [validoDe, setValidoDe] = useState("");
  const [validoAte, setValidoAte] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const [aRegistar, setARegistar] = useState(false);
  const [resultado, setResultado] = useState<ResultadoRegisto | null>(null);
  /** Geração do formulário: avança em "Registar outro ficheiro"
   * para o próximo código livre ser sugerido outra vez. */
  const [geracao, setGeracao] = useState(0);
  /** `aoFechar` num ref: o efeito do Escape não depende do objecto
   * de propriedades (novo em cada render). */
  const aoFecharRef = useRef(p.aoFechar);
  aoFecharRef.current = p.aoFechar;

  // Ao abrir (e quando o tipo passa a comercial sem o operador ter
  // tocado no código), pré-preencher com o próximo código livre.
  useEffect(() => {
    if (!noTauri || tipo !== "comercial" || codigoEditado) return;
    let cancelado = false;
    void proximoCodigoRegistar(p.pastaBase).then((proximo) => {
      if (!cancelado && proximo !== null) setCodigo(proximo);
    });
    return () => {
      cancelado = true;
    };
  }, [noTauri, tipo, codigoEditado, p.pastaBase, geracao]);

  // Fechar com Escape (só fora do registo em curso).
  useEffect(() => {
    const aoTecla = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !aRegistar) aoFecharRef.current();
    };
    document.addEventListener("keydown", aoTecla);
    return () => document.removeEventListener("keydown", aoTecla);
  }, [aRegistar]);

  async function aoEscolherFicheiro() {
    setErro(null);
    const escolhido = await escolherFicheiroRegistar();
    if (escolhido !== null) setFicheiro(escolhido);
  }

  function aoMudarTipo(novoTipo: string) {
    setTipo(novoTipo);
  }

  function aoMudarCodigo(novoCodigo: string) {
    setCodigo(novoCodigo);
    setCodigoEditado(true);
  }

  async function aoRegistar() {
    if (!ficheiro) {
      setErro("Escolha primeiro o ficheiro a registar.");
      return;
    }
    if (validoDe && validoAte && validoAte <= validoDe) {
      setErro("A validade termina antes de começar: o fim tem de ser depois do início.");
      return;
    }
    setErro(null);
    setARegistar(true);
    try {
      const registado = await registarFicheiroDialogo({
        caminho: ficheiro,
        tipo,
        codigo: codigo.trim() === "" ? null : codigo.trim(),
        validoDe: validoDe === "" ? null : validoDe,
        validoAte: validoAte === "" ? null : validoAte,
        pastaBase: p.pastaBase,
      });
      setResultado(registado);
      p.aoRegistado(registado);
    } catch (e) {
      setErro(String(e));
    } finally {
      setARegistar(false);
    }
  }

  function aoRegistarOutro() {
    setFicheiro(null);
    setCodigo("");
    setCodigoEditado(false);
    setValidoDe("");
    setValidoAte("");
    setErro(null);
    setResultado(null);
    setGeracao((g) => g + 1);
  }

  return (
    <div
      className="dialogo-registar-fundo"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !aRegistar) p.aoFechar();
      }}
    >
      <section
        className="dialogo-registar"
        role="dialog"
        aria-modal="true"
        aria-label="Registar ficheiro"
      >
        <header className="dialogo-registar-cabecalho">
          <h2>Registar ficheiro</h2>
          <button
            className="botao botao-mini"
            type="button"
            onClick={p.aoFechar}
            disabled={aRegistar}
            aria-label="Fechar"
            title="Fechar"
          >
            ✕
          </button>
        </header>

        {resultado === null ? (
          <>
            <p className="dialogo-registar-descricao">
              O ficheiro é copiado para a pasta de Entrada e fica
              registado com tipo, código e validade — pronto para a
              programação automática, sem ser preciso carregar o mapa.
            </p>
            {!noTauri && (
              <p className="dialogo-registar-aviso" role="status">
                O registo de ficheiros só funciona dentro da app Tauri
                (modo de exemplo: sem backend).
              </p>
            )}
            <div className="dialogo-registar-form">
              <label>
                Ficheiro
                <span className="dialogo-registar-ficheiro">
                  <span
                    className="dialogo-registar-ficheiro-nome"
                    title={ficheiro ?? undefined}
                  >
                    {ficheiro === null
                      ? "Nenhum ficheiro escolhido."
                      : nomeFicheiro(ficheiro)}
                  </span>
                  <button
                    className="botao"
                    type="button"
                    onClick={aoEscolherFicheiro}
                    disabled={!noTauri || aRegistar}
                  >
                    Escolher ficheiro…
                  </button>
                </span>
              </label>
              <label>
                Tipo
                <select
                  value={tipo}
                  onChange={(e) => aoMudarTipo(e.target.value)}
                  disabled={aRegistar}
                >
                  {TIPOS.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.rotulo}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Código
                <input
                  type="text"
                  value={codigo}
                  onChange={(e) => aoMudarCodigo(e.target.value)}
                  disabled={aRegistar}
                  placeholder={
                    tipo === "comercial"
                      ? "Próximo livre (editável)"
                      : "Opcional — vazio fica sem código"
                  }
                  title={
                    tipo === "comercial"
                      ? "Pré-preenchido com o próximo código livre para comerciais; pode escrever outro. Vazio, o próximo livre é atribuído sozinho."
                      : "Código único do ficheiro (ex.: VH1). Vazio, o ficheiro fica sem código e resolve-se pela pasta, por sorteio."
                  }
                />
              </label>
              <div className="dialogo-registar-validade">
                <label>
                  Válido de
                  <input
                    type="datetime-local"
                    value={validoDe}
                    onChange={(e) => setValidoDe(e.target.value)}
                    disabled={aRegistar}
                  />
                </label>
                <label>
                  Válido até
                  <input
                    type="datetime-local"
                    value={validoAte}
                    onChange={(e) => setValidoAte(e.target.value)}
                    disabled={aRegistar}
                  />
                </label>
              </div>
              <p className="dialogo-registar-ajuda">
                A validade é opcional: sem datas, o ficheiro veicula
                desde o registo. As horas são as da emissora.
              </p>
            </div>
            {erro !== null && (
              <p className="dialogo-registar-erro" role="alert">
                {erro}
              </p>
            )}
            <footer className="dialogo-registar-acoes">
              <button
                className="botao"
                type="button"
                onClick={p.aoFechar}
                disabled={aRegistar}
              >
                Cancelar
              </button>
              <button
                className="botao botao-primario"
                type="button"
                onClick={aoRegistar}
                disabled={!noTauri || ficheiro === null || aRegistar}
                title={
                  ficheiro === null
                    ? "Escolha primeiro o ficheiro a registar"
                    : undefined
                }
              >
                {aRegistar ? "A registar…" : "Registar"}
              </button>
            </footer>
          </>
        ) : (
          <>
            {resultado.jaRegistado ? (
              <p className="dialogo-registar-confirmacao" role="status">
                Este ficheiro já estava registado — nada foi copiado
                outra vez.
              </p>
            ) : (
              <p className="dialogo-registar-confirmacao" role="status">
                Ficheiro registado.
              </p>
            )}
            <dl className="dialogo-registar-resultado">
              <div>
                <dt>Código atribuído</dt>
                <dd className="dialogo-registar-codigo">
                  {resultado.codigo ?? "— sem código"}
                </dd>
              </div>
              <div>
                <dt>Ficheiro</dt>
                <dd>{resultado.ficheiro}</dd>
              </div>
              <div>
                <dt>Tipo</dt>
                <dd>{resultado.tipo}</dd>
              </div>
              <div>
                <dt>Validade</dt>
                <dd>{resultado.validade}</dd>
              </div>
              <div>
                <dt>Duração</dt>
                <dd>{formatarDuracao(resultado.duracaoMs)}</dd>
              </div>
              <div>
                <dt>Copiado para a Entrada</dt>
                <dd className="dialogo-registar-caminho">
                  {resultado.caminhoDestino}
                </dd>
              </div>
            </dl>
            <p className="dialogo-registar-ajuda">
              O Play It! verifica a pasta de Entrada e indexa o
              ficheiro sozinho — não é preciso carregar o mapa. O
              registo ficou em {nomeFicheiro(resultado.registoCentral)}.
            </p>
            <footer className="dialogo-registar-acoes">
              <button
                className="botao"
                type="button"
                onClick={aoRegistarOutro}
              >
                Registar outro ficheiro
              </button>
              <button
                className="botao botao-primario"
                type="button"
                onClick={p.aoFechar}
              >
                Fechar
              </button>
            </footer>
          </>
        )}
      </section>
    </div>
  );
}
