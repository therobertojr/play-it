// Lista de ficheiros de uma pasta registada (P0-1) — o conteúdo da
// pasta seleccionada no painel Pastas: nome + duração + código
// quando registado. Duplo clique insere o ficheiro na fila (a
// seguir ao item actual); arrastar para a fila insere-o na posição
// largada (o mesmo payload `application/x-playit-item` dos outros
// arrastos — ver `src/lib/arrastar.ts`).
//
// A duração vem do backend: primeiro do registo (`registos.json`,
// já medida no registo) e só depois do `ffmpeg -i` (só metadados);
// sem registo e sem ffmpeg, mostra-se "—" em vez de inventar um
// valor. A lista é só de leitura — listar não precisa de sessão.
//
// P0-6: cada linha tem "Escuta" — ouvir o ficheiro sem ir ao ar
// (canal separado, com Parar); é preciso configurar o dispositivo
// de pré-escuta nas configurações de áudio.

import { useEffect, useState } from "react";
import {
  listarFicheirosPasta,
  mensagemErro,
  motorInserirItemEm,
  type EstadoPreEscuta,
  type FicheiroDaPasta,
} from "../lib/api";
import { escreverPayloadArrasto } from "../lib/arrastar";
import type { PastaRegistada } from "../lib/exemplo";
import "./ListaFicheiros.css";
import "./PreEscuta.css";

/** Duração em ms para "m:ss" ("—" sem duração medida). */
function formatarDuracao(duracaoMs: number | null): string {
  if (duracaoMs === null || !Number.isFinite(duracaoMs) || duracaoMs < 0) return "—";
  const totalSegundos = Math.round(duracaoMs / 1000);
  const minutos = Math.floor(totalSegundos / 60);
  const segundos = totalSegundos % 60;
  return `${minutos}:${String(segundos).padStart(2, "0")}`;
}

/** Nome sem extensão, para o título do item na fila. */
function tituloFicheiro(nome: string): string {
  const ponto = nome.lastIndexOf(".");
  return ponto > 0 ? nome.slice(0, ponto) : nome;
}

interface Propriedades {
  /** Pasta aberta (código, nome, caminho, tipo). */
  pasta: PastaRegistada;
  /** Pasta base da rádio (`null` sem backend — mostra os dados de exemplo). */
  pastaBase: string | null;
  /** Voltar à lista de pastas. */
  aoVoltar: () => void;
  /** Mensagem para a barra de estado da App (inserção, erros). */
  aoMensagem: (mensagem: string) => void;
  /** Estado da pré-escuta (para o botão Escuta/Parar por linha). */
  preEscuta: EstadoPreEscuta | null;
  /** Pré-escutar um ficheiro (ouvir sem ir ao ar, canal separado). */
  aoPreEscutar: (ficheiro: FicheiroDaPasta) => void;
  /** Parar a pré-escuta. */
  aoPararPreEscuta: () => void;
  /** Só leitura (sem sessão, ou Visitante): a escuta fica desabilitada. */
  somenteLeitura: boolean;
}

export default function ListaFicheiros({
  pasta,
  pastaBase,
  aoVoltar,
  aoMensagem,
  preEscuta,
  aoPreEscutar,
  aoPararPreEscuta,
  somenteLeitura,
}: Propriedades) {
  const [ficheiros, setFicheiros] = useState<FicheiroDaPasta[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    if (!pastaBase) {
      setFicheiros([]);
      setErro(null);
      return;
    }
    let cancelado = false;
    setFicheiros(null);
    setErro(null);
    void listarFicheirosPasta(pastaBase, pasta.codigo)
      .then((lista) => {
        if (cancelado) return;
        if (lista === null) {
          setErro(
            `Não foi possível listar os ficheiros de “${pasta.nome}” — verifique a pasta base e o backend.`,
          );
          setFicheiros([]);
        } else {
          setFicheiros(lista);
        }
      })
      .catch((e: unknown) => {
        // C3: com backend, o erro real mostra-se.
        if (cancelado) return;
        setErro(`Não foi possível listar os ficheiros de “${pasta.nome}”: ${mensagemErro(e)}`);
        setFicheiros([]);
      });
    return () => {
      cancelado = true;
    };
  }, [pastaBase, pasta.codigo, pasta.nome]);

  /** Inserir um ficheiro na fila, a seguir ao item actual (índice 0). */
  const inserir = async (ficheiro: FicheiroDaPasta) => {
    try {
      const novo = await motorInserirItemEm(
        0,
        ficheiro.tipo,
        tituloFicheiro(ficheiro.nome),
        ficheiro.caminho,
        100,
        false,
      );
      if (novo) {
        aoMensagem(`“${tituloFicheiro(ficheiro.nome)}” inserido a seguir ao item actual.`);
      } else {
        // Só sem backend (`null`): modo de exemplo.
        aoMensagem(
          `“${ficheiro.nome}” inserido (modo de exemplo — sem backend, só vale nesta tela).`,
        );
      }
    } catch (erro) {
      // C3: com backend, o erro real mostra-se.
      aoMensagem(
        `Não foi possível inserir “${ficheiro.nome}”: ${mensagemErro(erro)}`,
      );
    }
  };

  return (
    <div className="lista-ficheiros">
      <div className="lista-ficheiros-cabecalho">
        <button
          type="button"
          className="botao-mini"
          onClick={aoVoltar}
          title="Voltar à lista de pastas"
          aria-label="Voltar à lista de pastas"
        >
          ← Voltar
        </button>
        <span>
          <b>{pasta.nome}</b>{" "}
          <small>
            ({pasta.codigo} · {pasta.tipo})
          </small>
        </span>
      </div>
      <code className="lista-ficheiros-caminho">{pasta.caminho}</code>
      {erro && (
        <p style={{ color: "var(--texto-fraco)" }} role="status">
          {erro}
        </p>
      )}
      {ficheiros === null ? (
        <p style={{ color: "var(--texto-fraco)" }}>A listar ficheiros…</p>
      ) : ficheiros.length === 0 ? (
        <p style={{ color: "var(--texto-fraco)" }}>
          {pastaBase
            ? "Pasta vazia (sem áudio nem texto ao vivo)."
            : "Sem backend — a lista de ficheiros só aparece com o Play It! ligado ao motor."}
        </p>
      ) : (
        <ul className="lista lista-ficheiros-lista">
          {ficheiros.map((ficheiro) => {
            // A linha que está a tocar na pré-escuta (P0-6): o
            // botão passa a "Parar" e a linha fica marcada.
            const aEscutar =
              preEscuta?.a_tocar === true && preEscuta.caminho === ficheiro.caminho;
            return (
            <li
              key={ficheiro.caminho}
              className={`ficheiro-item${aEscutar ? " linha-a-escutar" : ""}`}
              draggable
              title="Arraste para a fila para inserir na posição largada — ou duplo clique para inserir a seguir ao item actual."
              onDragStart={(e) =>
                escreverPayloadArrasto(e.dataTransfer, {
                  origem: "ficheiro",
                  tipo: ficheiro.tipo,
                  titulo: tituloFicheiro(ficheiro.nome),
                  caminho: ficheiro.caminho,
                  ganho: 100,
                  repetir: false,
                })
              }
              onDoubleClick={() => void inserir(ficheiro)}
            >
              <span className="ficheiro-nome">
                <b>{ficheiro.nome}</b>
                {ficheiro.codigo && (
                  <small className="ficheiro-codigo"> · código {ficheiro.codigo}</small>
                )}
              </span>
              <span
                className="ficheiro-duracao"
                title={
                  ficheiro.duracaoMs === null
                    ? "Duração por medir (sem registo e sem ffmpeg)"
                    : undefined
                }
              >
                {formatarDuracao(ficheiro.duracaoMs)}
              </span>
              {aEscutar ? (
                <button
                  type="button"
                  className="botao-mini botao-escuta"
                  title="Parar a pré-escuta deste ficheiro"
                  aria-label={`Parar a pré-escuta de ${ficheiro.nome}`}
                  onClick={() => aoPararPreEscuta()}
                >
                  ■ Parar
                </button>
              ) : (
                <button
                  type="button"
                  className="botao-mini botao-escuta"
                  disabled={somenteLeitura}
                  title={
                    somenteLeitura
                      ? "Só leitura — inicie sessão como Operador ou Administrador para pré-escutar."
                      : "Pré-escutar sem ir ao ar (canal separado — é preciso configurar o dispositivo de pré-escuta nas configurações de áudio)"
                  }
                  aria-label={`Pré-escutar ${ficheiro.nome} sem ir ao ar`}
                  onClick={() => aoPreEscutar(ficheiro)}
                >
                  ▶ Escuta
                </button>
              )}
            </li>
            );
          })}
        </ul>
      )}
      <p className="lista-ficheiros-nota">
        Duplo clique insere a seguir ao item actual; arrastar para a
        fila insere na posição largada. “Escuta” ouve o ficheiro sem
        ir ao ar (é preciso configurar o dispositivo de pré-escuta
        nas configurações de áudio).
      </p>
    </div>
  );
}
