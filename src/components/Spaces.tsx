// Spaces — painel de botões de acesso rápido por abas (a botoneira).
//
// Cada botão dispara sem parar o ar — resolve o seu código (VH, 55,
// VHTVP1, …) para ficheiro e insere o item a seguir ao item atual.
// Botões criados no Gestor a partir de uma pasta disparam a pasta
// (sorteiam um ficheiro).
//
// Volume por gesto (item 4 do feedback v0.1.0): premir o botão e
// arrastar para cima aumenta o volume, para baixo baixa (1% por
// ~2 px); o valor aparece em cima do botão enquanto se arrasta.
// Um clique normal (sem arrastar) continua a disparar o áudio.
// O volume e o loop valem quando o botão é disparado; se o áudio
// desse botão estiver no ar, a mudança aplica-se já.
//
// Arrastar para a fila (item 3): o botão é arrastável — largado na
// fila, o seu ficheiro resolvido entra na posição largada. O gesto
// de volume e o arrasto partilham o botão: um arrasto que começa na
// vertical é lido como gesto de volume (o arrasto é cancelado no
// `dragstart`); para largar na fila, arraste na diagonal ou na
// horizontal.
//
// O botão "Pausa" (fixo, por cima da grelha) arrasta-se para a fila
// e insere uma pausa manual na posição largada (item 2).

import { useRef, useState } from "react";
import { SPACES_EXEMPLO, type BotaoBotoneira } from "../lib/exemplo";
import { chaveBotao } from "../lib/layout";
import { escreverPayloadArrasto } from "../lib/arrastar";
import Icone from "./Icone";
import "./SpacesGesto.css";

/** Sensibilidade do gesto de volume: 1% por cada 2 px verticais. */
const PX_POR_PORCENTO = 2;

function limitarVolume(volume: number): number {
  return Math.min(100, Math.max(0, Math.round(volume)));
}

interface PropriedadesBotao {
  botao: BotaoBotoneira;
  aba: string;
  volume: number;
  emLoop: boolean;
  /** Só leitura (sem sessão, ou Visitante): disparar e os controlos ficam desabilitados. */
  somenteLeitura: boolean;
  aoDisparar: (botao: BotaoBotoneira, aba: string) => void;
  aoMudarVolume: (chave: string, volume: number) => void;
  aoMudarLoop: (chave: string, loop: boolean) => void;
}

/**
 * Um botão dos Spaces: clique dispara, arrasto vertical ajusta o
 * volume (com o valor em cima do botão), arrasto para a fila larga
 * o ficheiro resolvido na posição largada.
 */
function BotaoSpaces({
  botao,
  aba,
  volume,
  emLoop,
  somenteLeitura,
  aoDisparar,
  aoMudarVolume,
  aoMudarLoop,
}: PropriedadesBotao) {
  const chave = chaveBotao(aba, botao.codigo);
  /** Volume % a mostrar em cima do botão durante o gesto. */
  const [volumeGesto, setVolumeGesto] = useState<number | null>(null);
  const botaoRef = useRef<HTMLButtonElement>(null);
  /** Estado do premir em curso (nulo fora de um premir). */
  const gestoRef = useRef<{
    inicioX: number;
    inicioY: number;
    ultimoX: number;
    ultimoY: number;
    volumeInicial: number;
    volumeAtual: number;
    emGesto: boolean;
  } | null>(null);
  /** O clique a seguir a um gesto não dispara o áudio. */
  const suprimirCliqueRef = useRef(false);
  /** Ouvintes de janela do gesto em curso (para os remover no fim). */
  const ouvintesRef = useRef<{
    mover: (e: PointerEvent) => void;
    soltar: (e: PointerEvent) => void;
    cancelar: () => void;
  } | null>(null);

  const removerOuvintes = () => {
    const ouvintes = ouvintesRef.current;
    if (!ouvintes) return;
    window.removeEventListener("pointermove", ouvintes.mover);
    window.removeEventListener("pointerup", ouvintes.soltar);
    window.removeEventListener("pointercancel", ouvintes.cancelar);
    ouvintesRef.current = null;
  };

  const aoPremir = (e: React.PointerEvent<HTMLButtonElement>) => {
    if (somenteLeitura || e.button !== 0) return;
    gestoRef.current = {
      inicioX: e.clientX,
      inicioY: e.clientY,
      ultimoX: e.clientX,
      ultimoY: e.clientY,
      volumeInicial: volume,
      volumeAtual: volume,
      emGesto: false,
    };
    const mover = (ev: PointerEvent) => {
      const gesto = gestoRef.current;
      if (!gesto) return;
      gesto.ultimoX = ev.clientX;
      gesto.ultimoY = ev.clientY;
      if (!gesto.emGesto) return;
      const novo = limitarVolume(
        gesto.volumeInicial + (gesto.inicioY - ev.clientY) / PX_POR_PORCENTO,
      );
      if (novo !== gesto.volumeAtual) {
        gesto.volumeAtual = novo;
        setVolumeGesto(novo);
        // Durante o gesto, `aoMudarVolume` já aplica o volume ao
        // áudio no ar (quando é o deste botão) — ver App.tsx.
        aoMudarVolume(chave, novo);
      }
    };
    const soltar = (ev: PointerEvent) => {
      const gesto = gestoRef.current;
      removerOuvintes();
      if (!gesto) return;
      gestoRef.current = null;
      if (!gesto.emGesto) return;
      // Fim do gesto: confirma o volume final.
      aoMudarVolume(chave, gesto.volumeAtual);
      setVolumeGesto(null);
      // O clique que se segue ao gesto não dispara o áudio — mas
      // só quando o ponteiro ainda está em cima do botão (fora
      // dele, nem há clique; sem isto, o próximo clique legítimo
      // seria suprimido por engano).
      const retangulo = botaoRef.current?.getBoundingClientRect();
      if (
        retangulo &&
        ev.clientX >= retangulo.left &&
        ev.clientX <= retangulo.right &&
        ev.clientY >= retangulo.top &&
        ev.clientY <= retangulo.bottom
      ) {
        suprimirCliqueRef.current = true;
      }
    };
    const cancelar = () => {
      removerOuvintes();
      gestoRef.current = null;
      setVolumeGesto(null);
    };
    ouvintesRef.current = { mover, soltar, cancelar };
    window.addEventListener("pointermove", mover);
    window.addEventListener("pointerup", soltar);
    window.addEventListener("pointercancel", cancelar);
  };

  const aoComecarArrasto = (e: React.DragEvent<HTMLButtonElement>) => {
    const gesto = gestoRef.current;
    const dx = gesto ? gesto.ultimoX - gesto.inicioX : 0;
    const dy = gesto ? gesto.ultimoY - gesto.inicioY : 0;
    // Arrasto a começar na vertical: é o gesto de volume, não um
    // largar — cancela-se o arrasto e o gesto continua por ponteiro
    // (o `pointermove` da janela já está a ouvir desde o premir).
    // Para largar na fila, arraste na diagonal ou na horizontal.
    if (gesto && Math.abs(dy) > Math.abs(dx)) {
      e.preventDefault();
      gesto.emGesto = true;
      setVolumeGesto(gesto.volumeAtual);
      return;
    }
    escreverPayloadArrasto(e.dataTransfer, {
      origem: "botao",
      codigo: botao.codigo,
      nome: botao.rotulo,
      pasta: botao.pasta,
      volume,
      repetir: emLoop,
    });
  };

  const aoTerminarArrasto = () => {
    removerOuvintes();
    gestoRef.current = null;
    setVolumeGesto(null);
  };

  const aoClicar = () => {
    if (suprimirCliqueRef.current) {
      suprimirCliqueRef.current = false;
      return;
    }
    aoDisparar(botao, aba);
  };

  return (
    <div className="botao-spaces">
      <button
        ref={botaoRef}
        className={`botao-botoneira cor-${botao.cor}`}
        draggable={!somenteLeitura}
        onPointerDown={aoPremir}
        onDragStart={aoComecarArrasto}
        onDragEnd={aoTerminarArrasto}
        onClick={aoClicar}
        disabled={somenteLeitura}
        title={
          somenteLeitura
            ? "Só leitura — inicie sessão como Operador ou Administrador para disparar."
            : `${botao.rotulo} — clica para disparar; prime e arraste para cima/baixo para o volume; arraste para a fila para largar nesta posição`
        }
      >
        {botao.rotulo}
        <small>{botao.detalhe}</small>
        {volumeGesto !== null && (
          <span className="spaces-volume-indicador" aria-hidden>
            {volumeGesto}%
          </span>
        )}
      </button>
      <div className="spaces-controles">
        <span
          className="spaces-volume-valor"
          title={`Volume deste botão (${volume}%) — prime o botão e arraste para cima/baixo para mudar`}
        >
          {volume}%
        </span>
        <button
          type="button"
          className={`botao-loop ${emLoop ? "ativo" : ""}`}
          aria-pressed={emLoop}
          disabled={somenteLeitura}
          title={somenteLeitura ? "Só leitura — inicie sessão como Operador ou Administrador para mudar o loop." : emLoop ? "Em loop — clica para desligar o loop" : "Marcar como loop (repete até parar)"}
          onClick={() => aoMudarLoop(chave, !emLoop)}
        >
          <Icone nome="loop" /> {emLoop ? "Loop ligado" : "Loop"}
        </button>
      </div>
    </div>
  );
}

interface Propriedades {
  /** Botões criados no Gestor, por aba. */
  extras: Record<string, BotaoBotoneira[]>;
  volumes: Record<string, number>;
  loops: Record<string, boolean>;
  /** Só leitura (sem sessão, ou Visitante): disparar e os controlos ficam desabilitados. */
  somenteLeitura: boolean;
  aoDisparar: (botao: BotaoBotoneira, aba: string) => void;
  aoMudarVolume: (chave: string, volume: number) => void;
  aoMudarLoop: (chave: string, loop: boolean) => void;
  /** Clique no botão "Pausa": insere uma pausa manual no fim da
   * fila (H1 — o estudo pedia "clique insere no fim"). */
  aoInserirPausa: () => void;
}

export default function Spaces({
  extras,
  volumes,
  loops,
  somenteLeitura,
  aoDisparar,
  aoMudarVolume,
  aoMudarLoop,
  aoInserirPausa,
}: Propriedades) {
  const abasBase = Object.keys(SPACES_EXEMPLO);
  const abasExtras = Object.keys(extras).filter((a) => extras[a].length > 0);
  const abas = [...abasBase, ...abasExtras.filter((a) => !abasBase.includes(a))];
  const [abaAtiva, setAbaAtiva] = useState(abas[0]);

  const botoes: BotaoBotoneira[] = [
    ...(SPACES_EXEMPLO[abaAtiva] ?? []),
    ...(extras[abaAtiva] ?? []),
  ];

  return (
    <section className="painel" aria-label="Spaces">
      <h2>Spaces</h2>
      <div className="abas" role="tablist">
        {abas.map((aba) => (
          <button
            key={aba}
            role="tab"
            aria-selected={aba === abaAtiva}
            className={`aba ${aba === abaAtiva ? "ativa" : ""}`}
            onClick={() => setAbaAtiva(aba)}
          >
            {aba}
          </button>
        ))}
      </div>
      <div className="spaces-pausa-linha">
        <button
          type="button"
          className="botao-spaces-pausa"
          draggable={!somenteLeitura}
          disabled={somenteLeitura}
          title={
            somenteLeitura
              ? "Só leitura — inicie sessão como Operador ou Administrador para inserir uma pausa."
              : "Clica para inserir uma pausa manual no fim da fila (segura a programação até ser pulada com Pular); arraste para a fila para a inserir na posição largada."
          }
          onClick={aoInserirPausa}
          onDragStart={(e) =>
            escreverPayloadArrasto(e.dataTransfer, { origem: "pausa" })
          }
        >
          ⏸ Pausa
        </button>
        <span className="spaces-pausa-dica">
          Clica para inserir no fim da fila; arraste para a fila para
          segurar a programação numa posição.
        </span>
      </div>
      <div className="botoneira-grade">
        {botoes.map((botao) => {
          const chave = chaveBotao(abaAtiva, botao.codigo);
          const volume = volumes[chave] ?? 100;
          const emLoop = loops[chave] ?? false;
          return (
            <BotaoSpaces
              key={`${botao.rotulo}-${botao.codigo}`}
              botao={botao}
              aba={abaAtiva}
              volume={volume}
              emLoop={emLoop}
              somenteLeitura={somenteLeitura}
              aoDisparar={aoDisparar}
              aoMudarVolume={aoMudarVolume}
              aoMudarLoop={aoMudarLoop}
            />
          );
        })}
      </div>
      <p style={{ color: "var(--texto-fraco)", fontSize: 12, margin: "10px 0 0" }}>
        Clica num botão para disparar; prime e arraste para cima/baixo
        para o volume. Arraste um botão para a fila para o largar numa
        posição (um arrasto vertical ajusta o volume). O volume e o
        loop valem quando o botão é disparado; se o áudio desse botão
        estiver no ar, a mudança aplica-se já. Novos botões criam-se
        no Gestor, a partir de uma pasta.
      </p>
    </section>
  );
}
