import { useEffect, useMemo, useRef, useState } from "react";
import type { PastaRegistada } from "../lib/exemplo";
import type { EstadoPreEscuta, FicheiroDaPasta } from "../lib/api";
import { escreverPayloadArrasto } from "../lib/arrastar";
import ListaFicheiros from "./ListaFicheiros";
import "./PastasArrastar.css";

/**
 * Pastas — atalhos para as pastas registadas (músicas, vinhetas,
 * comerciais, trilhas, hora certa, textos), com busca instantânea
 * por nome, código ou tipo. A pasta é a verdade: não há cadastro
 * de áudio obrigatório.
 *
 * A lista vem da App (Gestor / `pastas.json`); sem backend, são as
 * pastas de exemplo.
 *
 * P0-1: duplo clique sobre a pasta abre-a e mostra os ficheiros
 * (`ListaFicheiros` — nome + duração + código quando registado);
 * duplo clique no ficheiro (ou arrastá-lo para a fila) insere-o na
 * fila. Arrastar a pasta inteira larga um ficheiro sorteado dela
 * na posição largada (o sorteio vive no backend).
 */
export default function Pastas({
  pastas,
  pastaBase,
  aoMensagem,
  pedidoFoco,
  preEscuta,
  aoPreEscutar,
  aoPararPreEscuta,
  somenteLeitura,
}: {
  pastas: PastaRegistada[];
  /** Pasta base da rádio (`null` sem backend — sem lista de ficheiros). */
  pastaBase: string | null;
  /** Mensagem para a barra de estado da App. */
  aoMensagem: (mensagem: string) => void;
  /**
   * Contador de pedidos de foco (atalho Insert, P0-2): quando muda,
   * o painel rola para a vista e a busca recebe o foco — é o mínimo
   * desta ronda; o diálogo flutuante de inserção é P1.
   */
  pedidoFoco: number;
  /** Estado da pré-escuta (P0-6 — botão Escuta/Parar por ficheiro). */
  preEscuta: EstadoPreEscuta | null;
  /** Pré-escutar um ficheiro (ouvir sem ir ao ar, canal separado). */
  aoPreEscutar: (ficheiro: FicheiroDaPasta) => void;
  /** Parar a pré-escuta. */
  aoPararPreEscuta: () => void;
  /** Só leitura (sem sessão, ou Visitante): a escuta fica desabilitada. */
  somenteLeitura: boolean;
}) {
  const [busca, setBusca] = useState("");
  /** Pasta aberta (`null` = lista de pastas). */
  const [aberta, setAberta] = useState<PastaRegistada | null>(null);
  const seccaoRef = useRef<HTMLElement>(null);
  const buscaRef = useRef<HTMLInputElement>(null);

  // Atalho Insert (P0-2): rolar o painel para a vista e focar a
  // busca, para o operador escolher o ficheiro.
  useEffect(() => {
    if (pedidoFoco <= 0) return;
    seccaoRef.current?.scrollIntoView({ block: "nearest" });
    buscaRef.current?.focus();
  }, [pedidoFoco]);

  const filtradas = useMemo(() => {
    const termo = busca.trim().toLowerCase();
    if (!termo) return pastas;
    return pastas.filter((pasta) =>
      `${pasta.codigo} ${pasta.nome} ${pasta.caminho} ${pasta.tipo}`
        .toLowerCase()
        .includes(termo),
    );
  }, [busca]);

  return (
    <section className="painel" aria-label="Pastas" ref={seccaoRef}>
      <h2>Pastas</h2>
      {aberta ? (
        <ListaFicheiros
          pasta={aberta}
          pastaBase={pastaBase}
          aoVoltar={() => setAberta(null)}
          aoMensagem={aoMensagem}
          preEscuta={preEscuta}
          aoPreEscutar={aoPreEscutar}
          aoPararPreEscuta={aoPararPreEscuta}
          somenteLeitura={somenteLeitura}
        />
      ) : (
        <>
          <input
            className="busca"
            type="search"
            placeholder="Buscar pasta por nome, código ou tipo…"
            value={busca}
            onChange={(evento) => setBusca(evento.target.value)}
            aria-label="Buscar pastas"
            ref={buscaRef}
          />
          {filtradas.length === 0 ? (
            <p style={{ color: "var(--texto-fraco)" }}>
              Nenhuma pasta corresponde a “{busca}”.
            </p>
          ) : (
            <ul className="lista">
              {filtradas.map((pasta) => (
                <li
                  key={pasta.codigo}
                  className="pasta-item pasta-arrastavel"
                  draggable
                  title={`Duplo clique abre a pasta. Arraste para a fila de execução — larga um ficheiro sorteado de “${pasta.nome}” na posição largada.`}
                  onDragStart={(e) =>
                    escreverPayloadArrasto(e.dataTransfer, {
                      origem: "pasta",
                      codigo: pasta.codigo,
                      nome: pasta.nome,
                    })
                  }
                  onDoubleClick={() => setAberta(pasta)}
                >
                  <span>
                    <b>{pasta.nome}</b> <small>({pasta.codigo} · {pasta.tipo})</small>
                  </span>
                  <code>{pasta.caminho}</code>
                </li>
              ))}
            </ul>
          )}
          <p style={{ color: "var(--texto-fraco)", fontSize: 12, margin: "8px 0 0" }}>
            Duplo clique abre a pasta; arrastar a pasta inteira sorteia
            um ficheiro para a fila.
          </p>
        </>
      )}
    </section>
  );
}
