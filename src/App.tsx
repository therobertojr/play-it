import { useCallback, useEffect, useState } from "react";
import NoAr from "./components/NoAr";
import Fila from "./components/Fila";
import Botoneira from "./components/Botoneira";
import BlocosExecutados from "./components/BlocosExecutados";
import Pastas from "./components/Pastas";
import {
  carregarMapa,
  estaNoTauri,
  filaAdicionar,
  filaLimpar,
  filaPular,
  obterFila,
  registrarExecucao,
  versaoCore,
} from "./lib/api";
import { FILA_EXEMPLO, type ItemFila } from "./lib/exemplo";

/**
 * Tela inicial do Play It! (§4.1 do guia): No Ar grande, fila do dia,
 * botoneira com abas, Blocos Executados e pastas.
 *
 * Estado local + comandos Tauri com fallback para dados de exemplo quando
 * o backend não responde (a correr só com `npm run dev`, ou com o core
 * ainda por ligar). O aviso "Modo de exemplo" deixa isso visível.
 */

function formatarDataHora(agora: Date): { data: string; hora: string } {
  const data = agora.toLocaleDateString("pt-BR", {
    weekday: "long",
    day: "2-digit",
    month: "long",
    year: "numeric",
  });
  const hora = agora.toLocaleTimeString("pt-BR", { hour12: false });
  return { data, hora };
}

/** Converte as strings legíveis do backend em linhas da fila (MVP). */
function linhasParaFila(linhas: string[]): ItemFila[] {
  return linhas.map((linha) => ({
    hora: "--:--",
    tipo: "vinheta",
    titulo: linha,
    detalhe: "via radio-core",
  }));
}

export default function App() {
  const [agora, setAgora] = useState(() => new Date());
  const [fila, setFila] = useState<ItemFila[]>(FILA_EXEMPLO);
  const [mensagem, setMensagem] = useState<string>("");
  const [infoCore, setInfoCore] = useState<string>("");
  const [modoExemplo, setModoExemplo] = useState(!estaNoTauri());

  useEffect(() => {
    const temporizador = setInterval(() => setAgora(new Date()), 1000);
    return () => clearInterval(temporizador);
  }, []);

  useEffect(() => {
    versaoCore().then((versao) => {
      if (versao) {
        setInfoCore(versao);
        setModoExemplo(false);
      }
    });
  }, []);

  const { data, hora } = formatarDataHora(agora);

  const aoCarregarMapa = useCallback(async () => {
    const linhas = await carregarMapa("fixtures/mapas/2026-12-08-seg.txt");
    if (linhas) {
      setFila(linhasParaFila(linhas));
      setMensagem(`Mapa carregado: ${linhas.length} item(ns) lido(s) pelo radio-core.`);
      setModoExemplo(false);
    } else {
      setFila(FILA_EXEMPLO);
      setMensagem(
        "Backend indisponível — a mostrar a fila de exemplo (mapa 06:00–08:00 do manual do Playlist Digital 5).",
      );
      setModoExemplo(true);
    }
  }, []);

  const aoPular = useCallback(async () => {
    const restante = await filaPular();
    if (restante) {
      setFila(linhasParaFila(restante));
      setMensagem("Item atual pulado.");
    } else {
      setFila((anterior) => anterior.slice(1));
      setMensagem("Item atual pulado (modo de exemplo).");
    }
  }, []);

  const aoLimpar = useCallback(async () => {
    const restante = await filaLimpar();
    if (restante !== null) {
      setFila(linhasParaFila(restante));
      setMensagem("Fila limpa.");
    } else {
      setFila([]);
      setMensagem("Fila limpa (modo de exemplo).");
    }
  }, []);

  const aoDispararBotoneira = useCallback(async (rotulo: string, tipo: string) => {
    const atualizada = await filaAdicionar(rotulo, tipo, "botoneira");
    if (atualizada) {
      setFila(linhasParaFila(atualizada));
      setMensagem(`"${rotulo}" adicionado à fila (origem: botoneira).`);
    } else {
      setMensagem(
        `"${rotulo}" disparado (modo de exemplo — sem motor de áudio, o item não toca ainda).`,
      );
    }
  }, []);

  const aoRegistar = useCallback(async () => {
    const resultado = await registrarExecucao(
      "Vinheta de hora — 08:00",
      "programado",
      "operador",
    );
    setMensagem(
      resultado ??
        "Execução registada (modo de exemplo — log em memória só existe com o backend).",
    );
  }, []);

  const aoAtualizarFila = useCallback(async () => {
    const atual = await obterFila();
    if (atual) setFila(linhasParaFila(atual));
  }, []);

  // Sincroniza a fila com o backend quando ele existe.
  useEffect(() => {
    aoAtualizarFila();
  }, [aoAtualizarFila]);

  return (
    <div className="app">
      <header className="cabecalho">
        <h1>
          Play It! <span>●</span> Automação de Rádio
        </h1>
        <div className="relogio">
          {hora}
          <small>{data}</small>
        </div>
      </header>

      {modoExemplo && (
        <p className="aviso">
          Modo de exemplo — o backend Tauri / radio-core não respondeu. Os
          dados da tela são os do mapa de exemplo do manual do Playlist
          Digital 5. Corre com <code>npm run tauri dev</code> para ligar o
          backend (ver <code>docs/EXECUCAO.md</code>).
        </p>
      )}

      {mensagem && (
        <p className="aviso" role="status">
          {mensagem}
        </p>
      )}

      <main className="grade">
        <NoAr modoExemplo={modoExemplo} aoPular={aoPular} aoRegistar={aoRegistar} />
        <Fila itens={fila} aoCarregarMapa={aoCarregarMapa} aoLimpar={aoLimpar} />
        <Botoneira aoDisparar={aoDispararBotoneira} />
        <div style={{ display: "flex", flexDirection: "column", gap: 12, minHeight: 0 }}>
          <BlocosExecutados />
          <Pastas />
        </div>
      </main>

      <footer className="rodape">
        Play It! 0.1.0 — scaffold (MVP em construção, guia §4.4) ·{" "}
        {infoCore || "radio-core: por ligar"} · Offline por defeito
      </footer>
    </div>
  );
}
