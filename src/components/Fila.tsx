// Fila de execução — o que já foi ao ar e o que vem a seguir.
//
// Secção de cima: áudios já executados (do log do motor), com o número
// visível configurável (0–20, omissão 5). A seguir, o item NO AR
// (faixa vermelha + selo) e o que vem a seguir, por ordem de execução
// — o primeiro leva o selo PROX e borda verde. O operador pode
// reordenar com as setas ↑/↓ ou arrastando a linha (linha vermelha
// de largada — P0-1); a ordem passa a valer no motor. Clicar numa
// linha selecciona-a: Delete, o X da linha ou o botão direito
// removem-na (P0-4). Cada linha com ficheiro tem "Escuta" — ouvir
// o item sem ir ao ar, num canal separado, com Parar (P0-6). Quando o operador rola para longe do item atual,
// aparece o botão “Voltar ao agora”.
//
// AU-A12: o filtro "horas no futuro" está escondido — o motor ainda
// não indica a hora de cada item (todos chegam como "--:--"), por
// isso o filtro não filtrava nada e mostrava o dia inteiro. Quando
// o agendador passar a indicar a hora de cada item, o controle volta
// (o valor guardado em `horasFuturo` continua nas preferências).
//
// Cada linha tem faixa lateral de 4 px + chip com o código do tipo
// (MUS, COM, VIN, …) — nunca só cor. A legenda das cores fica no
// rodapé da fila. Item com erro: texto vermelho riscado + ✕.

import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import type { BlocoExecutado, ItemFila } from "../lib/exemplo";
import { TIPO_VISUAL, visualDoTipo } from "../lib/tema";
import {
  motorBotoneiraEm,
  motorDispararPastaEm,
  motorInserirItemEm,
  motorInserirPausaEm,
  mensagemErro,
  type EstadoPreEscuta,
} from "../lib/api";
import {
  lerPayloadArrasto,
  temPayloadArrasto,
  type PayloadArrasto,
} from "../lib/arrastar";
import Icone from "./Icone";
import "./FilaLargar.css";
import "./PreEscuta.css";

const TIPOS_LEGENDA = [
  "musica",
  "comercial",
  "vinheta",
  "trilha",
  "hora_certa",
  "texto",
  "pausa",
] as const;

/** Chip do tipo: código curto (MUS, COM, …) + rótulo completo em tooltip. */
function ChipTipo({ tipo }: { tipo: string }) {
  const visual = visualDoTipo(tipo);
  const classe =
    tipo === "hora_certa" ? "hora-certa" : tipo;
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
  aoMudarExecutadosVisiveis: (n: number) => void;
  aoMover: (de: number, para: number) => void;
  /** Remove um item da fila (P0-4), por índice (0 = próximo). */
  aoRemover: (indice: number) => void;
  /** Linha seleccionada na fila (`null` = nenhuma) — é a que o
   * Delete remove (P0-2) e a que o X / botão direito removem (P0-4). */
  selecionado: number | null;
  aoSelecionar: (indice: number | null) => void;
  /** Com o layout travado, reordenar os PAINÉIS fica desabilitado —
   * a fila continua a operar (H2: o travão trava painéis, não o ar). */
  travado: boolean;
  /** Só leitura (sem sessão, ou Visitante): reordenar e o filtro ficam desabilitados. */
  somenteLeitura: boolean;
  modoExemplo: boolean;
  /** Estado da pré-escuta (P0-6 — botão Escuta/Parar por linha). */
  preEscuta: EstadoPreEscuta | null;
  /** Pré-escutar um item da fila, por índice (0 = próximo). */
  aoPreEscutarFila: (indice: number) => void;
  /** Parar a pré-escuta. */
  aoPararPreEscuta: () => void;
  /** Mostrar uma mensagem na barra de estado (ex.: o erro real de
   * um largar recusado pelo backend — C3). */
  aoMensagem: (mensagem: string) => void;
}

export default function Fila({
  atual,
  proximos,
  executados,
  executadosVisiveis,
  aoMudarExecutadosVisiveis,
  aoMover,
  aoRemover,
  selecionado,
  aoSelecionar,
  travado,
  somenteLeitura,
  modoExemplo,
  preEscuta,
  aoPreEscutarFila,
  aoPararPreEscuta,
  aoMensagem,
}: Propriedades) {
  const listaRef = useRef<HTMLDivElement>(null);
  const atualRef = useRef<HTMLLIElement>(null);
  const arrastarDe = useRef<number | null>(null);
  const [afastado, setAfastado] = useState(false);
  /**
   * Linha vermelha de largada (P0-1): índice de inserção (0..=len)
   * por onde o rato passa — 0 = a seguir ao item actual, `len` = no
   * fim da fila. Vale para o arrasto interno (reordenar) e para o
   * externo (pausa, pasta, botão, ficheiro das Pastas). A linha é a
   * metade da linha sob o rato: acima da metade = antes dessa linha,
   * abaixo = depois dela.
   */
  const [linhaLargar, setLinhaLargar] = useState<number | null>(null);
  /** Menu de contexto mínimo da fila (P0-4): só "Remover". É um menu
   * próprio, não o do navegador — o do navegador oferece acções
   * irrelevantes (voltar, inspeccionar) e não pode chamar a remoção. */
  const [menuContexto, setMenuContexto] = useState<{
    indice: number;
    x: number;
    y: number;
  } | null>(null);

  // Largar externo na fila (itens 2 e 3 do feedback v0.1.0): a
  // pausa, um ficheiro de pasta ou um botão dos Spaces entra na
  // posição largada (0 = a seguir ao item atual). O estado da fila
  // actualiza-se sozinho: a App lê o estado do motor a ~1 Hz.
  // Com backend, um largar recusado (código desconhecido, pasta
  // vazia, sem permissão) mostra o erro real (C3) — nunca se finge
  // que entrou na fila. Sem backend, os comandos devolvem `null`
  // e o largar fica sem efeito (modo de exemplo).
  const largarNaFila = useCallback(
    async (payload: PayloadArrasto, indice: number) => {
      try {
        switch (payload.origem) {
          case "pausa":
            await motorInserirPausaEm(indice);
            break;
          case "pasta":
            // Uma pasta larga UM ficheiro resolvido dela (sorteio com
            // rodízio e validade, no backend), com volume 100% e sem loop.
            if (payload.codigo) {
              await motorDispararPastaEm(payload.codigo, 100, false, indice);
            }
            break;
          case "botao":
            if (!payload.codigo) break;
            if (payload.pasta) {
              await motorDispararPastaEm(
                payload.codigo,
                payload.volume ?? 100,
                payload.repetir ?? false,
                indice,
              );
            } else {
              await motorBotoneiraEm(
                payload.codigo,
                payload.volume ?? 100,
                payload.repetir ?? false,
                indice,
              );
            }
            break;
          case "ficheiro":
            await motorInserirItemEm(
              indice,
              payload.tipo ?? "musica",
              payload.titulo ?? "Áudio",
              payload.caminho ?? null,
              payload.ganho ?? 100,
              payload.repetir ?? false,
            );
            break;
        }
      } catch (erro) {
        aoMensagem(`Não foi possível largar na fila: ${mensagemErro(erro)}`);
      }
    },
    [aoMensagem],
  );

  /** "＋ Pausa": insere uma pausa a seguir ao item atual (C3: com
   * backend, o erro real mostra-se em vez de ficar em silêncio). */
  const aoInserirPausa = useCallback(async () => {
    try {
      await motorInserirPausaEm(0);
    } catch (erro) {
      aoMensagem(`Não foi possível inserir a pausa: ${mensagemErro(erro)}`);
    }
  }, [aoMensagem]);

  // Fechar o menu de contexto ao clicar fora dele ou com Escape.
  useEffect(() => {
    if (!menuContexto) return;
    const aoCliqueFora = () => setMenuContexto(null);
    const aoTecla = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenuContexto(null);
    };
    document.addEventListener("mousedown", aoCliqueFora);
    document.addEventListener("keydown", aoTecla);
    return () => {
      document.removeEventListener("mousedown", aoCliqueFora);
      document.removeEventListener("keydown", aoTecla);
    };
  }, [menuContexto]);

  /**
   * Índice de inserção por onde o rato passa sobre uma linha
   * (`indice` = a linha sob o rato): acima da metade = antes dela,
   * abaixo = depois dela. É a posição da linha vermelha de largada.
   */
  const insercaoPorRato = (e: React.DragEvent, indice: number): number => {
    const rect = e.currentTarget.getBoundingClientRect();
    return e.clientY < rect.top + rect.height / 2 ? indice : indice + 1;
  };

  /**
   * Reordenar interno pela linha vermelha: a inserção `insercao`
   * (0..=len) converte-se no destino de `aoMover` — depois de tirar
   * o item de `de`, o índice da frente desce um, por isso a inserção
   * a seguir ao item arrastado é um não-operação.
   */
  const moverPelaLinha = (de: number, insercao: number) => {
    const para = insercao > de ? insercao - 1 : insercao;
    if (para !== de && para >= 0 && para < proximos.length) {
      aoMover(de, para);
    }
  };

  // AU-A12: sem a hora real de cada item, não há filtro — mostra-se
  // a fila toda (ver o comentário no topo do ficheiro).
  const visiveis = proximos;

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
      <div className="fila-cabecalho">
        <h2>Fila de execução</h2>
        <button
          type="button"
          className="botao fila-botao-pausa"
          disabled={somenteLeitura}
          title={
            somenteLeitura
              ? "Só leitura — inicie sessão como Operador ou Administrador para inserir uma pausa."
              : "Inserir uma pausa manual a seguir ao item atual — segura a programação até ser pulada (Pular)."
          }
          onClick={() => void aoInserirPausa()}
        >
          ＋ Pausa
        </button>
      </div>

      <div className="fila-config">
        <label>
          Já executados visíveis
          <input
            type="number"
            min={0}
            max={20}
            value={executadosVisiveis}
            aria-label="Quantos áudios já executados mostrar"
            disabled={somenteLeitura}
            title={somenteLeitura ? "Só leitura — inicie sessão como Operador ou Administrador para mudar o layout." : undefined}
            onChange={(e) => aoMudarExecutadosVisiveis(Number(e.target.value))}
          />
        </label>
        <span className="fila-config-nota">
          {modoExemplo ? "Modo de exemplo. " : ""}
          A mostrar a fila toda. O filtro de horas no futuro fica
          indisponível até o motor indicar a hora de cada item.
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
          <div
            onDragOver={(e) => {
              e.preventDefault();
              if (temPayloadArrasto(e.dataTransfer)) {
                e.dataTransfer.dropEffect = "copy";
                setLinhaLargar(0);
              }
            }}
            onDragLeave={() => setLinhaLargar(null)}
            onDrop={(e) => {
              e.preventDefault();
              setLinhaLargar(null);
              const payload = lerPayloadArrasto(e.dataTransfer);
              if (payload) void largarNaFila(payload, 0);
            }}
          >
            {linhaLargar === 0 && (
              <div className="linha-vermelha-largar" aria-hidden="true" />
            )}
            <p style={{ color: "var(--texto-fraco)" }}>
              Nada na fila — carregue o mapa do dia.
            </p>
          </div>
        ) : (
          <ul
            className="lista"
            onDragOver={(e) => {
              e.preventDefault();
              if (temPayloadArrasto(e.dataTransfer)) {
                e.dataTransfer.dropEffect = "copy";
              } else if (arrastarDe.current !== null) {
                // Reordenar interno no espaço vazio do fim: a linha
                // vermelha vai para o fim da fila.
                e.dataTransfer.dropEffect = "move";
                setLinhaLargar(proximos.length);
              }
            }}
            onDragLeave={() => setLinhaLargar(null)}
            onDrop={(e) => {
              e.preventDefault();
              // Só cai aqui quando o alvo é a lista (espaço vazio
              // no fim): os largares nas linhas param a propagação
              // e tratam a sua própria posição.
              if (e.target !== e.currentTarget) return;
              setLinhaLargar(null);
              const payload = lerPayloadArrasto(e.dataTransfer);
              if (payload) {
                void largarNaFila(payload, proximos.length);
                return;
              }
              if (arrastarDe.current !== null) {
                const de = arrastarDe.current;
                arrastarDe.current = null;
                moverPelaLinha(de, proximos.length);
              }
            }}
          >
            {visiveis.map((item, posicao) => {
              // Índice real no motor: posição no array `proximos`.
              const indice = proximos.indexOf(item);
              const eProximo = posicao === 0;
              const eSelecionado = selecionado === indice;
              // H2: o travão do layout trava os PAINÉIS, não a
              // operação do ar — remover/mover/pausa na fila
              // continuam com o layout travado. Só o modo só de
              // leitura (sem sessão, ou Visitante) desabilita.
              const podeEditar = !somenteLeitura;
              // Linha a tocar na pré-escuta (P0-6): o botão passa a
              // "Parar" e a linha fica marcada.
              const aEscutar =
                preEscuta?.a_tocar === true &&
                preEscuta.origem === "fila" &&
                preEscuta.indice_fila === indice;
              return (
                <Fragment key={`${item.hora}-${item.titulo}-${indice}`}>
                  {linhaLargar === indice && (
                    <li
                      className="linha-vermelha-largar"
                      aria-hidden="true"
                    />
                  )}
                <li
                  key={`${item.hora}-${item.titulo}-${indice}`}
                  className={`tipo-${item.tipo} ${eProximo ? "linha-proximo" : ""} ${item.erro ? "linha-erro" : ""} ${eSelecionado ? "linha-selecionada" : ""} ${aEscutar ? "linha-a-escutar" : ""}`}
                  draggable={podeEditar}
                  tabIndex={0}
                  aria-label={`${item.titulo}${eSelecionado ? " (seleccionado)" : ""}`}
                  onClick={() => aoSelecionar(indice)}
                  onContextMenu={(e) => {
                    // Botão direito (P0-4): menu mínimo próprio com
                    // "Remover" — ver o comentário em `menuContexto`.
                    if (!podeEditar) return;
                    e.preventDefault();
                    aoSelecionar(indice);
                    setMenuContexto({ indice, x: e.clientX, y: e.clientY });
                  }}
                  onDragStart={() => {
                    arrastarDe.current = indice;
                  }}
                  onDragEnd={() => {
                    arrastarDe.current = null;
                    setLinhaLargar(null);
                  }}
                  onDragOver={(e) => {
                    e.preventDefault();
                    // Arrasto externo (pausa/pasta/botão/ficheiro) ou
                    // reordenar interno: a linha vermelha mostra onde
                    // o item vai entrar (antes/depois desta linha).
                    // Distinguem-se pelo `types` — o interno não traz
                    // payload (ver `src/lib/arrastar.ts`).
                    const insercao = insercaoPorRato(e, indice);
                    if (temPayloadArrasto(e.dataTransfer)) {
                      e.dataTransfer.dropEffect = "copy";
                    } else if (arrastarDe.current !== null) {
                      e.dataTransfer.dropEffect = "move";
                    } else {
                      return;
                    }
                    setLinhaLargar(insercao);
                  }}
                  onDragLeave={() =>
                    setLinhaLargar((atual) => (atual === indice || atual === indice + 1 ? null : atual))
                  }
                  onDrop={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setLinhaLargar(null);
                    // Largar externo: com payload é pausa, pasta,
                    // botão dos Spaces ou ficheiro das Pastas; sem
                    // payload é o reordenar interno (o índice
                    // guardado no `onDragStart`).
                    const insercao = insercaoPorRato(e, indice);
                    const payload = lerPayloadArrasto(e.dataTransfer);
                    if (payload) {
                      void largarNaFila(payload, insercao);
                      arrastarDe.current = null;
                      return;
                    }
                    if (arrastarDe.current !== null) {
                      const de = arrastarDe.current;
                      arrastarDe.current = null;
                      moverPelaLinha(de, insercao);
                    }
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
                  {item.porResolver && (
                    <span
                      className="selo-por-resolver"
                      title="Sem ficheiro — fica na fila até o ficheiro ser registado; entra sozinho quando isso acontecer, sem recarregar o mapa"
                    >
                      Por resolver
                    </span>
                  )}
                  {eProximo && !item.erro && <span className="selo-prox">PROX</span>}
                  {item.caminho &&
                    (aEscutar ? (
                      <button
                        type="button"
                        className="botao-mini botao-escuta"
                        title="Parar a pré-escuta deste item"
                        aria-label={`Parar a pré-escuta de ${item.titulo}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          aoPararPreEscuta();
                        }}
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
                        aria-label={`Pré-escutar ${item.titulo} sem ir ao ar`}
                        onClick={(e) => {
                          e.stopPropagation();
                          aoPreEscutarFila(indice);
                        }}
                      >
                        ▶ Escuta
                      </button>
                    ))}
                  {podeEditar && (
                    <button
                      type="button"
                      className="botao-mini fila-remover"
                      title={`Remover “${item.titulo}” da fila`}
                      aria-label={`Remover ${item.titulo} da fila`}
                      onClick={(e) => {
                        e.stopPropagation();
                        aoRemover(indice);
                      }}
                    >
                      ✕
                    </button>
                  )}
                  <span className="fila-mover">
                    <button
                      type="button"
                      className="botao-mini"
                      disabled={somenteLeitura || indice === 0}
                      title="Subir (toca mais cedo)"
                      aria-label={`Subir ${item.titulo}`}
                      onClick={() => aoMover(indice, indice - 1)}
                    >
                      <Icone nome="up" />
                    </button>
                    <button
                      type="button"
                      className="botao-mini"
                      disabled={somenteLeitura || indice === proximos.length - 1}
                      title="Descer (toca mais tarde)"
                      aria-label={`Descer ${item.titulo}`}
                      onClick={() => aoMover(indice, indice + 1)}
                    >
                      <Icone nome="down" />
                    </button>
                  </span>
                </li>
                </Fragment>
              );
            })}
            {linhaLargar === proximos.length && (
              <li
                key="linha-fim"
                className="linha-vermelha-largar"
                aria-hidden="true"
              />
            )}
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
          Layout travado — os painéis não se movem nem se escondem, mas
          a fila continua a operar (remover, mover e pausa funcionam).
        </p>
      )}
      {somenteLeitura && (
        <p style={{ color: "var(--texto-fraco)", fontSize: 12, margin: "8px 0 0" }}>
          Só leitura — inicie sessão como Operador ou Administrador para reordenar a fila.
        </p>
      )}
      {menuContexto && (
        <div
          className="menu-contexto-fila"
          style={{ left: menuContexto.x, top: menuContexto.y }}
          role="menu"
          aria-label="Acções do item da fila"
        >
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              const indice = menuContexto.indice;
              setMenuContexto(null);
              aoRemover(indice);
            }}
          >
            Remover
          </button>
        </div>
      )}
    </section>
  );
}
