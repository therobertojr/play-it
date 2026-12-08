// Fila de execução — o que já foi ao ar e o que vem a seguir.
//
// Secção de cima: áudios já executados (do log do motor), com o número
// visível configurável (0–20, omissão 5). A seguir, o item NO AR
// (faixa vermelha + selo) e o que vem a seguir, por ordem de execução
// — o primeiro leva o selo PROX e borda verde. O operador pode
// reordenar com as setas ↑/↓ ou arrastando a linha; a ordem passa a
// valer no motor. Só se mostram os itens até `horasFuturo` horas a
// partir do item atual (omissão 6 h). Quando o operador rola para
// longe do item atual, aparece o botão “Voltar ao agora”.
//
// Cada linha tem faixa lateral de 4 px + chip com o código do tipo
// (MUS, COM, VIN, …) — nunca só cor. A legenda das cores fica no
// rodapé da fila. Item com erro: texto vermelho riscado + ✕.

import { useCallback, useEffect, useRef, useState } from "react";
import type { BlocoExecutado, ItemFila } from "../lib/exemplo";
import { TIPO_VISUAL, visualDoTipo } from "../lib/tema";
import Icone from "./Icone";

const TIPOS_LEGENDA = [
  "musica",
  "comercial",
  "vinheta",
  "trilha",
  "hora_certa",
  "temperatura",
  "texto",
  "pausa",
] as const;

function minutosDe(hora: string): number | null {
  const m = /^(\d{1,2}):(\d{2})/.exec(hora.trim());
  if (!m) return null;
  return Number(m[1]) * 60 + Number(m[2]);
}

/** Chip do tipo: código curto (MUS, COM, …) + rótulo completo em tooltip. */
function ChipTipo({ tipo }: { tipo: string }) {
  const visual = visualDoTipo(tipo);
  const classe =
    tipo === "hora_certa" ? "hora-certa" : tipo === "temperatura" ? "temperatura" : tipo;
  return (
    <span className={`etiqueta etiqueta-${classe}`} title={visual.rotulo}>
      {visual.codigo}
    </span>
  );
}

interface Propriedades {
  /** Item no ar (ou null sem backend). */
  atual: ItemFila | null;
  /** O que vem a seguir, na ordem do motor (índice = índice no motor). */
  proximos: ItemFila[];
  /** Já executados, do mais antigo ao mais recente. */
  executados: BlocoExecutado[];
  executadosVisiveis: number;
  horasFuturo: number;
  aoMudarExecutadosVisiveis: (n: number) => void;
  aoMudarHorasFuturo: (h: number) => void;
  aoMover: (de: number, para: number) => void;
  /** Com o layout travado, reordenar fica desabilitado. */
  travado: boolean;
  modoExemplo: boolean;
}

export default function Fila({
  atual,
  proximos,
  executados,
  executadosVisiveis,
  horasFuturo,
  aoMudarExecutadosVisiveis,
  aoMudarHorasFuturo,
  aoMover,
  travado,
  modoExemplo,
}: Propriedades) {
  const listaRef = useRef<HTMLDivElement>(null);
  const atualRef = useRef<HTMLLIElement>(null);
  const arrastarDe = useRef<number | null>(null);
  const [afastado, setAfastado] = useState(false);

  // Hora de referência: a do item atual (ou a do primeiro da fila).
  const referencia = atual?.hora ?? proximos[0]?.hora ?? null;
  const refMin = referencia ? minutosDe(referencia) : null;
  const visiveis =
    refMin === null
      ? proximos
      : proximos.filter((item) => {
          const min = minutosDe(item.hora);
          if (min === null) return true;
          const diferenca = min - refMin;
          return diferenca >= 0 && diferenca < horasFuturo * 60;
        });
  const escondidos = proximos.length - visiveis.length;

  const verificarAfastamento = useCallback(() => {
    const lista = listaRef.current;
    const linha = atualRef.current;
    if (!lista || !linha) {
      setAfastado(false);
      return;
    }
    const rLista = lista.getBoundingClientRect();
    const rLinha = linha.getBoundingClientRect();
    setAfastado(rLinha.top < rLista.top - 40 || rLinha.bottom > rLista.bottom + 40);
  }, []);

  useEffect(() => {
    verificarAfastamento();
  }, [visiveis.length, verificarAfastamento]);

  const voltarAoAgora = () => {
    atualRef.current?.scrollIntoView({ block: "center", behavior: "smooth" });
  };

  const executadosMostrar =
    executadosVisiveis > 0 ? executados.slice(-executadosVisiveis) : [];

  return (
    <section className="painel painel-fila" aria-label="Fila de execução">
      <h2>Fila de execução</h2>

      <div className="fila-config">
        <label>
          Já executados visíveis
          <input
            type="number"
            min={0}
            max={20}
            value={executadosVisiveis}
            aria-label="Quantos áudios já executados mostrar"
            onChange={(e) => aoMudarExecutadosVisiveis(Number(e.target.value))}
          />
        </label>
        <label>
          Horas no futuro
          <input
            type="number"
            min={1}
            max={24}
            value={horasFuturo}
            aria-label="Quantas horas no futuro mostrar"
            onChange={(e) => aoMudarHorasFuturo(Number(e.target.value))}
          />
        </label>
        <span className="fila-config-nota">
          {modoExemplo ? "Modo de exemplo. " : ""}
          {escondidos > 0
            ? `${escondidos} item(ns) além das próximas ${horasFuturo} h escondidos.`
            : `A mostrar as próximas ${horasFuturo} h.`}
        </span>
      </div>

      <div className="fila-scroll" ref={listaRef} onScroll={verificarAfastamento}>
        {executadosMostrar.length > 0 && (
          <>
            <h3 className="fila-secao">
              Já executados ({executadosMostrar.length} de {executados.length})
            </h3>
            <ul className="lista lista-executados">
              {executadosMostrar.map((item, indice) => (
                <li
                  key={`exec-${item.hora}-${item.titulo}-${indice}`}
                  className={`tipo-${item.tipo}`}
                >
                  <span className="hora">{item.hora}</span>
                  <ChipTipo tipo={item.tipo} />
                  <span>
                    <b>{item.titulo}</b>
                    <br />
                    <small style={{ color: "var(--texto-fraco)" }}>Origem: {item.origem}</small>
                  </span>
                </li>
              ))}
            </ul>
          </>
        )}

        <h3 className="fila-secao">No ar agora</h3>
        {atual ? (
          <ul className="lista">
            <li
              ref={atualRef}
              className={`linha-no-ar tipo-${atual.tipo} ${atual.erro ? "linha-erro" : ""}`}
            >
              <span className="hora">{atual.hora}</span>
              <ChipTipo tipo={atual.tipo} />
              <span>
                <b className="titulo-item">{atual.titulo}</b>
                <br />
                <small style={{ color: "var(--texto-fraco)" }}>{atual.detalhe}</small>
              </span>
              {atual.erro ? (
                <span className="erro-marca" title="Ficheiro em falta ou com erro">✕ Erro</span>
              ) : (
                <span className="selo-no-ar" style={{ marginLeft: "auto" }}>● NO AR</span>
              )}
            </li>
          </ul>
        ) : (
          <p style={{ color: "var(--texto-fraco)" }}>Nada no ar — carregue o mapa do dia.</p>
        )}

        <h3 className="fila-secao">A seguir</h3>
        {visiveis.length === 0 ? (
          <p style={{ color: "var(--texto-fraco)" }}>
            Nada nas próximas {horasFuturo} h — carregue o mapa do dia.
          </p>
        ) : (
          <ul className="lista">
            {visiveis.map((item, posicao) => {
              // Índice real no motor: posição no array `proximos`.
              const indice = proximos.indexOf(item);
              const eProximo = posicao === 0;
              return (
                <li
                  key={`${item.hora}-${item.titulo}-${indice}`}
                  className={`tipo-${item.tipo} ${eProximo ? "linha-proximo" : ""} ${item.erro ? "linha-erro" : ""}`}
                  draggable={!travado}
                  onDragStart={() => {
                    arrastarDe.current = indice;
                  }}
                  onDragOver={(e) => e.preventDefault()}
                  onDrop={() => {
                    if (arrastarDe.current !== null && arrastarDe.current !== indice) {
                      aoMover(arrastarDe.current, indice);
                    }
                    arrastarDe.current = null;
                  }}
                >
                  <span className="hora">{item.hora}</span>
                  <ChipTipo tipo={item.tipo} />
                  <span>
                    <b className="titulo-item">{item.titulo}</b>
                    <br />
                    <small style={{ color: "var(--texto-fraco)" }}>{item.detalhe}</small>
                  </span>
                  {item.erro && (
                    <span className="erro-marca" title="Ficheiro em falta ou com erro">✕ Erro</span>
                  )}
                  {eProximo && !item.erro && <span className="selo-prox">PROX</span>}
                  <span className="fila-mover">
                    <button
                      type="button"
                      className="botao-mini"
                      disabled={travado || indice === 0}
                      title="Subir (toca mais cedo)"
                      aria-label={`Subir ${item.titulo}`}
                      onClick={() => aoMover(indice, indice - 1)}
                    >
                      <Icone nome="up" />
                    </button>
                    <button
                      type="button"
                      className="botao-mini"
                      disabled={travado || indice === proximos.length - 1}
                      title="Descer (toca mais tarde)"
                      aria-label={`Descer ${item.titulo}`}
                      onClick={() => aoMover(indice, indice + 1)}
                    >
                      <Icone nome="down" />
                    </button>
                  </span>
                </li>
              );
            })}
          </ul>
        )}
        {afastado && (
          <button type="button" className="botao-voltar-agora" onClick={voltarAoAgora}>
            <Icone nome="refresh" /> Voltar ao agora
          </button>
        )}
      </div>

      <p className="legenda" aria-label="Legenda das cores por tipo">
        {TIPOS_LEGENDA.map((tipo) => (
          <span key={tipo}>
            <i style={{ background: TIPO_VISUAL[tipo].cor }} />
            {TIPO_VISUAL[tipo].codigo} — {TIPO_VISUAL[tipo].rotulo}
          </span>
        ))}
        <span>
          <i style={{ background: "var(--no-ar)" }} /> NO AR / erro
        </span>
        <span>
          <i style={{ background: "var(--verde)" }} /> PROX — próximo
        </span>
      </p>
      {travado && (
        <p style={{ color: "var(--texto-fraco)", fontSize: 12, margin: "8px 0 0" }}>
          Layout travado — destrave na barra de ferramentas para reordenar a fila.
        </p>
      )}
    </section>
  );
}
