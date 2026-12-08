import { useCallback, useEffect, useState } from "react";
import NoAr from "./components/NoAr";
import Fila from "./components/Fila";
import Botoneira from "./components/Botoneira";
import BlocosExecutados from "./components/BlocosExecutados";
import Pastas from "./components/Pastas";
import {
  carregarMapa,
  estaNoTauri,
  motorAdicionarManual,
  motorBotoneira,
  motorCarregarMapa,
  motorEstado,
  motorGravarMix,
  motorIniciarAudio,
  motorLimparFila,
  motorLogCsv,
  motorPararAudio,
  motorPausar,
  motorPular,
  motorRenderizarOffline,
  motorRetomar,
  motorTocar,
  registrarExecucao,
  versaoCore,
  type EstadoMotor,
  type ResumoItem,
} from "./lib/api";
import { FILA_EXEMPLO, type ItemFila } from "./lib/exemplo";

/**
 * Tela inicial do Play It! (§4.1 do guia): No Ar grande, fila do dia,
 * botoneira com abas, Blocos Executados e pastas.
 *
 * O estado vem do motor (`motor_estado`, a ~1 Hz); sem backend, a UI
 * mostra os dados de exemplo e o aviso "Modo de exemplo".
 *
 * Caminhos por omissão (relativos à pasta do app quando corre em
 * `npm run tauri dev` / instalado — ajuste na tela de configuração
 * quando existir): o mapa do dia e a pasta base de demonstração com
 * os ficheiros de teste (`fixtures/radio/`).
 */

const MAPA_DEMO = "fixtures/mapas/2026-12-08-seg.txt";
const PASTA_BASE_DEMO = "fixtures/radio";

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

/** Converte o estado do motor em linhas da fila (atual + resto). */
function estadoParaFila(estado: EstadoMotor): ItemFila[] {
  const converter = (item: ResumoItem, hora: string): ItemFila => ({
    hora,
    tipo:
      item.tipo === "hora_certa"
        ? "hora_certa"
        : item.tipo === "musica"
          ? "musica"
          : item.tipo === "comercial"
            ? "comercial"
            : item.tipo === "texto"
              ? "texto"
              : "vinheta",
    titulo: item.titulo,
    detalhe: `origem: ${item.origem}${item.codigo ? ` · código ${item.codigo}` : ""}`,
  });
  const linhas: ItemFila[] = [];
  if (estado.atual) linhas.push(converter(estado.atual, "AGORA"));
  if (estado.proximo) linhas.push(converter(estado.proximo, "SEGUIR"));
  for (const item of estado.fila) linhas.push(converter(item, "--:--"));
  return linhas;
}

export default function App() {
  const [agora, setAgora] = useState(() => new Date());
  const [fila, setFila] = useState<ItemFila[]>(FILA_EXEMPLO);
  const [estado, setEstado] = useState<EstadoMotor | null>(null);
  const [logCsv, setLogCsv] = useState<string | null>(null);
  const [mensagem, setMensagem] = useState<string>("");
  const [infoCore, setInfoCore] = useState<string>("");
  const [modoExemplo, setModoExemplo] = useState(!estaNoTauri());
  const [audioLigado, setAudioLigado] = useState(false);
  const [avisosMapa, setAvisosMapa] = useState<string[]>([]);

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

  /** Lê o estado do motor e o log; chamado a ~1 Hz quando há backend. */
  const atualizarEstado = useCallback(async () => {
    const novo = await motorEstado();
    if (novo) {
      setEstado(novo);
      setFila(estadoParaFila(novo));
      setModoExemplo(false);
      const csv = await motorLogCsv();
      if (csv !== null) setLogCsv(csv);
    }
  }, []);

  useEffect(() => {
    if (!estaNoTauri()) return;
    const temporizador = setInterval(atualizarEstado, 1000);
    atualizarEstado();
    return () => clearInterval(temporizador);
  }, [atualizarEstado]);

  const aoCarregarMapa = useCallback(async () => {
    const resultado = await motorCarregarMapa(MAPA_DEMO, PASTA_BASE_DEMO);
    if (resultado) {
      const [novoEstado, avisos] = resultado;
      setEstado(novoEstado);
      setFila(estadoParaFila(novoEstado));
      setAvisosMapa(avisos);
      setMensagem(
        `Mapa carregado: ${novoEstado.fila.length + (novoEstado.atual ? 1 : 0)} item(ns) na fila. ${avisos.length > 0 ? `${avisos.length} aviso(s) do parser — ver abaixo.` : "Sem avisos do parser."}`,
      );
      setModoExemplo(false);
    } else {
      const linhas = await carregarMapa(MAPA_DEMO);
      if (linhas) {
        setMensagem(`Mapa lido (só pré-visualização): ${linhas.length} linha(s).`);
      } else {
        setFila(FILA_EXEMPLO);
        setMensagem(
          "Backend indisponível — a mostrar a fila de exemplo (mapa 06:00–08:00 do manual do Playlist Digital 5).",
        );
        setModoExemplo(true);
      }
    }
  }, []);

  const aoTocar = useCallback(async () => {
    const novo = await motorTocar();
    if (novo) {
      setEstado(novo);
      setMensagem("Motor a tocar.");
    }
  }, []);

  const aoPular = useCallback(async () => {
    const novo = await motorPular();
    if (novo) {
      setEstado(novo);
      setFila(estadoParaFila(novo));
      setMensagem("Item atual pulado.");
    } else {
      setFila((anterior) => anterior.slice(1));
      setMensagem("Item atual pulado (modo de exemplo).");
    }
  }, []);

  const aoPausarRetomar = useCallback(async () => {
    const novo = estado?.pausado ? await motorRetomar() : await motorPausar();
    if (novo) {
      setEstado(novo);
      setMensagem(novo.pausado ? "Motor pausado." : "Motor retomado.");
    }
  }, [estado?.pausado]);

  const aoParar = useCallback(async () => {
    const novo = await motorPausar();
    if (novo) setEstado(novo);
  }, []);

  const aoLimpar = useCallback(async () => {
    const novo = await motorLimparFila();
    if (novo) {
      setEstado(novo);
      setFila(estadoParaFila(novo));
      setMensagem("Fila limpa.");
    } else {
      setFila([]);
      setMensagem("Fila limpa (modo de exemplo).");
    }
  }, []);

  const aoDispararBotoneira = useCallback(async (codigo: string, rotulo: string) => {
    const novo = await motorBotoneira(codigo);
    if (novo) {
      setEstado(novo);
      setFila(estadoParaFila(novo));
      setMensagem(`"${rotulo}" (${codigo}) inserido a seguir ao item atual.`);
    } else {
      // Sem backend: tenta o caminho manual antigo (só regista na fila).
      const atualizada = await motorAdicionarManual(rotulo, "vinheta", "botoneira", null, true);
      if (atualizada) {
        setEstado(atualizada);
        setFila(estadoParaFila(atualizada));
        setMensagem(`"${rotulo}" adicionado à fila (origem: botoneira).`);
      } else {
        setMensagem(
          `"${rotulo}" disparado (modo de exemplo — sem motor de áudio, o item não toca ainda).`,
        );
      }
    }
  }, []);

  const aoRegistar = useCallback(async () => {
    const titulo = estado?.atual?.titulo ?? "Vinheta de hora — 08:00";
    const resultado = await registrarExecucao(titulo, "programado", "operador");
    setMensagem(
      resultado ??
        "Execução registada (modo de exemplo — log em memória só existe com o backend).",
    );
    atualizarEstado();
  }, [estado?.atual?.titulo, atualizarEstado]);

  const aoLigarAudio = useCallback(async () => {
    if (audioLigado) {
      await motorPararAudio();
      setAudioLigado(false);
      setMensagem("Áudio parado (o motor, a fila e o log ficam intactos).");
    } else {
      const resultado = await motorIniciarAudio();
      if (resultado) {
        setAudioLigado(true);
        setMensagem(resultado);
      } else {
        setMensagem(
          "Não foi possível ligar o áudio — sem backend Tauri ou sem dispositivo de saída.",
        );
      }
    }
  }, [audioLigado]);

  const aoRenderizarOffline = useCallback(async () => {
    const resultado = await motorRenderizarOffline(30, "fixtures/render");
    setMensagem(
      resultado
        ? `Render offline (30 s, sem hardware): ${resultado}`
        : "Render offline indisponível sem backend.",
    );
  }, []);

  const aoGravarMix = useCallback(async () => {
    const resultado = await motorGravarMix(true, "gravacoes/mix", 900_000);
    setMensagem(resultado ?? "Gravação do mix indisponível sem backend.");
  }, []);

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

      {avisosMapa.length > 0 && (
        <p className="aviso" role="status">
          Avisos do parser: {avisosMapa.join(" | ")}
        </p>
      )}

      <main className="grade">
        <NoAr
          modoExemplo={modoExemplo}
          estado={estado}
          aoPular={aoPular}
          aoRegistar={aoRegistar}
          aoPausarRetomar={aoPausarRetomar}
          aoParar={aoParar}
        />
        <Fila itens={fila} aoCarregarMapa={aoCarregarMapa} aoLimpar={aoLimpar} />
        <Botoneira aoDisparar={aoDispararBotoneira} />
        <div style={{ display: "flex", flexDirection: "column", gap: 12, minHeight: 0 }}>
          <BlocosExecutados logCsv={logCsv} />
          <Pastas />
          <section className="painel" aria-label="Áudio e testes">
            <h2>Áudio e testes</h2>
            <div className="acoes" style={{ marginTop: 0 }}>
              <button className="botao botao-primario" onClick={aoTocar}>
                Tocar
              </button>
              <button className="botao" onClick={aoLigarAudio}>
                {audioLigado ? "Desligar áudio" : "Ligar áudio (cpal)"}
              </button>
              <button className="botao" onClick={aoRenderizarOffline}>
                Render offline (30 s → WAV)
              </button>
              <button className="botao" onClick={aoGravarMix}>
                Gravar mix (15 min)
              </button>
            </div>
            <p style={{ color: "var(--texto-fraco)", fontSize: 13 }}>
              O render offline grava o motor para WAV sem placa de som
              (fixtures/render/). A gravação do mix só corre com o áudio
              ligado.
            </p>
          </section>
        </div>
      </main>

      <footer className="rodape">
        Play It! 0.1.0 — motor ligado ao radio-core (PlayoutEngine +
        Symphonia, fallback ffmpeg para Opus/WMA) ·{" "}
        {infoCore || "radio-core: por ligar"} · Offline por defeito
      </footer>
    </div>
  );
}
