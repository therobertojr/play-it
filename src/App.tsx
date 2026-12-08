import { useCallback, useEffect, useRef, useState } from "react";
import NoAr from "./components/NoAr";
import Fila from "./components/Fila";
import Spaces from "./components/Spaces";
import Gestor, { CATEGORIAS } from "./components/Gestor";
import Toolbar from "./components/Toolbar";
import SeletorTema from "./components/SeletorTema";
import Icone from "./components/Icone";
import BlocosExecutados, { logCsvParaBlocos } from "./components/BlocosExecutados";
import Pastas from "./components/Pastas";
import {
  carregarMapa,
  estaNoTauri,
  guardarPastas,
  lerConfigLayout,
  listarPastas,
  motorAdicionarManual,
  motorBotoneira,
  motorCarregarMapa,
  motorDefinirRepetirAtual,
  motorDefinirVolumeAtual,
  motorDispararPasta,
  motorEstado,
  motorGravarMix,
  motorIniciarAudio,
  motorLimparFila,
  motorLogCsv,
  motorMoverFila,
  motorPararAudio,
  motorPausar,
  motorPular,
  motorRenderizarOffline,
  motorRetomar,
  motorTocar,
  registrarExecucao,
  versaoCore,
  type EstadoMotor,
  type PastaRegistada,
  type ResumoItem,
} from "./lib/api";
import {
  EXECUTADOS_EXEMPLO,
  FILA_EXEMPLO,
  PASTAS_EXEMPLO,
  type BlocoExecutado,
  type BotaoBotoneira,
  type ItemFila,
} from "./lib/exemplo";
import {
  LAYOUT_OMISSAO,
  carregarLayout,
  chaveBotao,
  guardarLayout,
  normalizarLayout,
  PAINEIS,
  type LayoutPrefs,
  type PainelId,
} from "./lib/layout";
import {
  aplicarTema,
  TEMA_PERSONALIZADO_ID,
  type TemaCores,
} from "./lib/tema";

/**
 * Tela inicial do Play It!: No Ar grande, fila do dia, Spaces
 * (botoneira de acesso rápido), Blocos Executados, pastas, Gestor de
 * pastas e painel de áudio — com barra de ferramentas fixa no topo e
 * layout personalizável (e travável) pelo operador.
 *
 * O estado vem do motor (`motor_estado`, a ~1 Hz); sem backend, a UI
 * mostra os dados de exemplo e o aviso "Modo de exemplo".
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

function converterItem(item: ResumoItem, hora: string): ItemFila {
  return {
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
  };
}

/** O que vem a seguir, na ordem do motor (índice = índice no motor). */
function estadoParaProximos(estado: EstadoMotor): ItemFila[] {
  const linhas: ItemFila[] = [];
  if (estado.proximo) linhas.push(converterItem(estado.proximo, "--:--"));
  for (const item of estado.fila) linhas.push(converterItem(item, "--:--"));
  return linhas;
}

const COR_POR_TIPO: Record<string, string> = {
  musica: "musica",
  vinheta: "vinheta",
  comercial: "comercial",
  trilha: "efeito",
  texto: "efeito",
  locucao: "musica",
  hora_certa: "hora",
  temperatura: "hora",
  pausa: "efeito",
  comando: "efeito",
};

export default function App() {
  const [agora, setAgora] = useState(() => new Date());
  const [proximos, setProximos] = useState<ItemFila[]>(FILA_EXEMPLO.slice(1));
  const [atualItem, setAtualItem] = useState<ItemFila | null>(FILA_EXEMPLO[0]);
  const [estado, setEstado] = useState<EstadoMotor | null>(null);
  const [logCsv, setLogCsv] = useState<string | null>(null);
  const [mensagem, setMensagem] = useState<string>("");
  const [infoCore, setInfoCore] = useState<string>("");
  const [modoExemplo, setModoExemplo] = useState(!estaNoTauri());
  const [audioLigado, setAudioLigado] = useState(false);
  const [gravandoMix, setGravandoMix] = useState(false);
  const [avisosMapa, setAvisosMapa] = useState<string[]>([]);
  const [layout, setLayout] = useState<LayoutPrefs>(() => carregarLayout());
  const [mostrarTema, setMostrarTema] = useState(false);
  const [pastas, setPastas] = useState<PastaRegistada[]>(PASTAS_EXEMPLO);
  const pastasProntas = useRef(false);
  /** Botão dos Spaces cujo áudio está no ar (para volume/loop ao vivo). */
  const botaoNoAr = useRef<{ codigo: string; rotulo: string } | null>(null);

  const { data, hora } = formatarDataHora(agora);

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

  // Layout guardado no ficheiro local (espelho do localStorage).
  useEffect(() => {
    if (!estaNoTauri()) return;
    lerConfigLayout().then((conteudo) => {
      if (!conteudo) return;
      try {
        setLayout(normalizarLayout(JSON.parse(conteudo) as Partial<LayoutPrefs>));
      } catch {
        // Ficheiro corrompido: fica o localStorage.
      }
    });
  }, []);

  useEffect(() => {
    guardarLayout(layout);
  }, [layout]);

  // Tema: aplica-se logo que muda (variáveis CSS no <html>).
  useEffect(() => {
    aplicarTema(layout.tema, layout.temaPersonalizado);
  }, [layout.tema, layout.temaPersonalizado]);

  const aoMudarTema = useCallback((tema: string) => {
    setLayout((a) => ({ ...a, tema }));
  }, []);

  const aoMudarTemaPersonalizado = useCallback((cores: TemaCores) => {
    setLayout((a) => ({
      ...a,
      tema: TEMA_PERSONALIZADO_ID,
      temaPersonalizado: cores,
    }));
  }, []);

  // Pastas do Gestor: ler `pastas.json` com backend, guardar a cada mudança.
  useEffect(() => {
    if (!estaNoTauri()) return;
    listarPastas(PASTA_BASE_DEMO).then((lista) => {
      if (lista) {
        setPastas(lista);
        pastasProntas.current = true;
      }
    });
  }, []);

  useEffect(() => {
    if (!pastasProntas.current || !estaNoTauri()) return;
    void guardarPastas(PASTA_BASE_DEMO, pastas);
  }, [pastas]);

  /** Lê o estado do motor e o log; chamado a ~1 Hz quando há backend. */
  const atualizarEstado = useCallback(async () => {
    const novo = await motorEstado();
    if (novo) {
      setEstado(novo);
      setAtualItem(novo.atual ? converterItem(novo.atual, "AGORA") : null);
      setProximos(estadoParaProximos(novo));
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

  const aplicarEstado = useCallback((novo: EstadoMotor | null) => {
    if (!novo) return;
    setEstado(novo);
    setAtualItem(novo.atual ? converterItem(novo.atual, "AGORA") : null);
    setProximos(estadoParaProximos(novo));
  }, []);

  const aoCarregarMapa = useCallback(async () => {
    const resultado = await motorCarregarMapa(MAPA_DEMO, PASTA_BASE_DEMO);
    if (resultado) {
      const [novoEstado, avisos] = resultado;
      aplicarEstado(novoEstado);
      setAvisosMapa(avisos);
      setMensagem(
        `Mapa carregado: ${novoEstado.fila.length + (novoEstado.atual ? 1 : 0)} item(ns) na fila. ${avisos.length > 0 ? `${avisos.length} aviso(s) do parser — ver abaixo.` : "Sem avisos do parser."}`,
      );
      setModoExemplo(false);
      const lista = await listarPastas(PASTA_BASE_DEMO);
      if (lista) {
        setPastas(lista);
        pastasProntas.current = true;
      }
    } else {
      const linhas = await carregarMapa(MAPA_DEMO);
      if (linhas) {
        setMensagem(`Mapa lido (só pré-visualização): ${linhas.length} linha(s).`);
      } else {
        setProximos(FILA_EXEMPLO.slice(1));
        setAtualItem(FILA_EXEMPLO[0]);
        setMensagem(
          "Backend indisponível — a mostrar a fila de exemplo (mapa 06:00–08:00).",
        );
        setModoExemplo(true);
      }
    }
  }, [aplicarEstado]);

  const aoTocar = useCallback(async () => {
    const novo = await motorTocar();
    if (novo) {
      aplicarEstado(novo);
      setMensagem("Motor a tocar.");
    }
  }, [aplicarEstado]);

  const aoPular = useCallback(async () => {
    const novo = await motorPular();
    if (novo) {
      aplicarEstado(novo);
      setMensagem("Item atual pulado.");
    } else {
      setProximos((anterior) => anterior.slice(1));
      setMensagem("Item atual pulado (modo de exemplo).");
    }
  }, [aplicarEstado]);

  const aoPausarRetomar = useCallback(async () => {
    const novo = estado?.pausado ? await motorRetomar() : await motorPausar();
    if (novo) {
      aplicarEstado(novo);
      setMensagem(novo.pausado ? "Motor pausado." : "Motor retomado.");
    }
  }, [estado?.pausado, aplicarEstado]);

  const aoParar = useCallback(async () => {
    const novo = await motorPausar();
    if (novo) aplicarEstado(novo);
  }, [aplicarEstado]);

  const aoLimpar = useCallback(async () => {
    const novo = await motorLimparFila();
    if (novo) {
      aplicarEstado(novo);
      setMensagem("Fila limpa.");
    } else {
      setProximos([]);
      setMensagem("Fila limpa (modo de exemplo).");
    }
  }, [aplicarEstado]);

  const aoMoverFila = useCallback(
    async (de: number, para: number) => {
      const novo = await motorMoverFila(de, para);
      if (novo) {
        aplicarEstado(novo);
        setMensagem(`Item movido da posição ${de + 1} para ${para + 1}.`);
      } else {
        setProximos((anterior) => {
          if (de < 0 || para < 0 || de >= anterior.length || para >= anterior.length) {
            return anterior;
          }
          const copia = [...anterior];
          const [item] = copia.splice(de, 1);
          copia.splice(para, 0, item);
          return copia;
        });
        setMensagem("Item movido (modo de exemplo — sem backend, a ordem só vale nesta tela).");
      }
    },
    [aplicarEstado],
  );

  const aoDispararSpaces = useCallback(
    async (botao: BotaoBotoneira, aba: string) => {
      const chave = chaveBotao(aba, botao.codigo);
      const volume = layout.volumes[chave] ?? 100;
      const emLoop = layout.loops[chave] ?? false;
      const novo = botao.pasta
        ? await motorDispararPasta(botao.codigo, volume, emLoop)
        : await motorBotoneira(botao.codigo, volume, emLoop);
      if (novo) {
        aplicarEstado(novo);
        botaoNoAr.current = { codigo: botao.codigo, rotulo: botao.rotulo };
        setMensagem(
          `"${botao.rotulo}" (${botao.codigo}) inserido a seguir ao item atual${emLoop ? " — em loop" : ""}.`,
        );
      } else {
        const atualizada = await motorAdicionarManual(botao.rotulo, "vinheta", "botoneira", null, true);
        if (atualizada) {
          aplicarEstado(atualizada);
          setMensagem(`"${botao.rotulo}" adicionado à fila (origem: botoneira).`);
        } else {
          setMensagem(
            `"${botao.rotulo}" disparado (modo de exemplo — sem motor de áudio, o item não toca ainda).`,
          );
        }
      }
    },
    [layout.volumes, layout.loops, aplicarEstado],
  );

  const aoMudarVolumeBotao = useCallback(
    async (chave: string, volume: number) => {
      setLayout((anterior) => ({
        ...anterior,
        volumes: { ...anterior.volumes, [chave]: volume },
      }));
      // Se o áudio desse botão está no ar, o volume aplica-se já.
      // (Botões de código: título = código; botões de pasta:
      // título = "Nome — ficheiro".)
      const tituloNoAr = estado?.atual?.titulo ?? "";
      if (
        botaoNoAr.current &&
        (tituloNoAr === botaoNoAr.current.codigo ||
          tituloNoAr.startsWith(`${botaoNoAr.current.rotulo} — `))
      ) {
        const novo = await motorDefinirVolumeAtual(volume);
        if (novo) aplicarEstado(novo);
      }
    },
    [estado?.atual?.titulo, aplicarEstado],
  );

  const aoMudarLoopBotao = useCallback(
    async (chave: string, emLoop: boolean) => {
      setLayout((anterior) => ({
        ...anterior,
        loops: { ...anterior.loops, [chave]: emLoop },
      }));
      const tituloNoAr = estado?.atual?.titulo ?? "";
      if (
        botaoNoAr.current &&
        (tituloNoAr === botaoNoAr.current.codigo ||
          tituloNoAr.startsWith(`${botaoNoAr.current.rotulo} — `))
      ) {
        const novo = await motorDefinirRepetirAtual(emLoop);
        if (novo) aplicarEstado(novo);
      }
    },
    [estado?.atual?.titulo, aplicarEstado],
  );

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
    const resultado = await motorGravarMix(!gravandoMix, "gravacoes/mix", 900_000);
    if (resultado) {
      setGravandoMix((anterior) => !anterior);
      setMensagem(resultado);
    } else {
      setMensagem("Gravação do mix indisponível sem backend.");
    }
  }, [gravandoMix]);

  /**
   * Reiniciar a interface sem parar a grade: re-lê o estado do motor,
   * o log e o mapa (pré-visualização) e as pastas — sem chamar
   * `motorPararAudio`, sem limpar a fila e sem tocar no item no ar.
   * O áudio continua; só a UI é que se refresca.
   */
  const aoReiniciarInterface = useCallback(async () => {
    setMensagem("A reiniciar a interface (o áudio não pára)…");
    await atualizarEstado();
    await carregarMapa(MAPA_DEMO);
    const lista = await listarPastas(PASTA_BASE_DEMO);
    if (lista) setPastas(lista);
    setMensagem("Interface reiniciada — o motor e a fila não foram tocados.");
  }, [atualizarEstado]);

  // ── Layout personalizável ──────────────────────────────────────────
  const moverPainel = useCallback((id: PainelId, direcao: -1 | 1) => {
    setLayout((anterior) => {
      const ordem = [...anterior.ordem];
      const i = ordem.indexOf(id);
      const j = i + direcao;
      if (i < 0 || j < 0 || j >= ordem.length) return anterior;
      [ordem[i], ordem[j]] = [ordem[j], ordem[i]];
      return { ...anterior, ordem };
    });
  }, []);

  const ocultarPainel = useCallback((id: PainelId) => {
    setLayout((anterior) => ({ ...anterior, ocultos: [...anterior.ocultos, id] }));
  }, []);

  const mostrarGestor = useCallback(() => {
    setLayout((anterior) =>
      anterior.ocultos.includes("gestor")
        ? { ...anterior, ocultos: anterior.ocultos.filter((id) => id !== "gestor") }
        : { ...anterior, ocultos: [...anterior.ocultos, "gestor"] },
    );
  }, []);

  const aoReporLayout = useCallback(() => {
    setLayout((anterior) => ({
      ...LAYOUT_OMISSAO,
      admin: anterior.admin,
      volumes: anterior.volumes,
      loops: anterior.loops,
      spacesExtras: anterior.spacesExtras,
      tema: anterior.tema,
      temaPersonalizado: anterior.temaPersonalizado,
    }));
    setMensagem("Layout reposto (ordem e visibilidade originais).");
  }, []);

  // ── Gestor ─────────────────────────────────────────────────────────
  const aoMudarPastas = useCallback((novas: PastaRegistada[]) => {
    setPastas(novas);
  }, []);

  const aoCriarAtalhoSpaces = useCallback(
    (pasta: PastaRegistada) => {
      const aba = "Pastas";
      const botao: BotaoBotoneira = {
        rotulo: pasta.nome,
        detalhe: CATEGORIAS.find((c) => c.id === pasta.tipo)?.rotulo ?? pasta.tipo,
        cor: COR_POR_TIPO[pasta.tipo] ?? "efeito",
        codigo: pasta.codigo,
        pasta: pasta.codigo,
      };
      setLayout((anterior) => {
        const extras = { ...anterior.spacesExtras };
        const lista = [...(extras[aba] ?? [])];
        if (!lista.some((b) => b.codigo === pasta.codigo)) lista.push(botao);
        extras[aba] = lista;
        const loops = { ...anterior.loops };
        if (pasta.tipo === "trilha") {
          loops[chaveBotao(aba, pasta.codigo)] = true;
        }
        return { ...anterior, spacesExtras: extras, loops };
      });
      setMensagem(
        `Atalho de "${pasta.nome}" criado na aba Pastas do Spaces — já pode disparar sem reiniciar.`,
      );
    },
    [],
  );

  const executados: BlocoExecutado[] =
    logCsv !== null && logCsv.trim() !== ""
      ? logCsvParaBlocos(logCsv)
      : EXECUTADOS_EXEMPLO;

  const renderPainel = (id: PainelId) => {
    switch (id) {
      case "noar":
        return (
          <NoAr
            modoExemplo={modoExemplo}
            estado={estado}
            aoPular={aoPular}
            aoRegistar={aoRegistar}
            aoPausarRetomar={aoPausarRetomar}
            aoParar={aoParar}
          />
        );
      case "fila":
        return (
          <Fila
            atual={atualItem}
            proximos={proximos}
            executados={executados}
            executadosVisiveis={layout.executadosVisiveis}
            horasFuturo={layout.horasFuturo}
            aoMudarExecutadosVisiveis={(n) =>
              setLayout((a) => ({ ...a, executadosVisiveis: n }))
            }
            aoMudarHorasFuturo={(h) =>
              setLayout((a) => ({ ...a, horasFuturo: h }))
            }
            aoMover={aoMoverFila}
            travado={layout.travado}
            modoExemplo={modoExemplo}
          />
        );
      case "spaces":
        return (
          <Spaces
            extras={layout.spacesExtras}
            volumes={layout.volumes}
            loops={layout.loops}
            aoDisparar={aoDispararSpaces}
            aoMudarVolume={aoMudarVolumeBotao}
            aoMudarLoop={aoMudarLoopBotao}
          />
        );
      case "executados":
        return <BlocosExecutados logCsv={logCsv} />;
      case "pastas":
        return <Pastas pastas={pastas} />;
      case "gestor":
        return (
          <Gestor
            pastas={pastas}
            aoMudarPastas={aoMudarPastas}
            pastaBase={PASTA_BASE_DEMO}
            admin={layout.admin}
            aoMudarAdmin={(admin) => setLayout((a) => ({ ...a, admin }))}
            aoCriarAtalhoSpaces={aoCriarAtalhoSpaces}
          />
        );
      case "audio":
        return (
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
                {gravandoMix ? "Parar gravação do mix" : "Gravar mix (15 min)"}
              </button>
            </div>
            <p style={{ color: "var(--texto-fraco)", fontSize: 13 }}>
              O render offline grava o motor para WAV sem placa de som
              (fixtures/render/). A gravação do mix só corre com o áudio
              ligado.
            </p>
          </section>
        );
    }
  };

  const modoTexto = modoExemplo
    ? "Automático"
    : estado?.pausado
      ? "Pausado"
      : estado?.tocando
        ? "Automático"
        : "Parado";

  return (
    <div className="app">
      <header className="cabecalho">
        <h1>
          Play It! <span>●</span> Automação de Rádio
        </h1>
        <div className="cabecalho-direita">
          <span className="modo-operacao" title="Modo de operação">
            Modo: <b>{modoTexto}</b>
          </span>
          <div className="relogio">
            {hora}
            <small>{data}</small>
          </div>
        </div>
      </header>

      <Toolbar
        tocando={estado?.tocando ?? false}
        pausado={estado?.pausado ?? false}
        audioLigado={audioLigado}
        gravandoMix={gravandoMix}
        travado={layout.travado}
        gestorVisivel={!layout.ocultos.includes("gestor")}
        tema={layout.tema}
        aoMudarTema={aoMudarTema}
        aoPersonalizarTema={() => setMostrarTema((v) => !v)}
        aoTocar={aoTocar}
        aoPausarRetomar={aoPausarRetomar}
        aoPular={aoPular}
        aoParar={aoParar}
        aoCarregarMapa={aoCarregarMapa}
        aoLimparFila={aoLimpar}
        aoLigarDesligarAudio={aoLigarAudio}
        aoGravarMix={aoGravarMix}
        aoRenderizarOffline={aoRenderizarOffline}
        aoRegistar={aoRegistar}
        aoReiniciarInterface={aoReiniciarInterface}
        aoTravarDestravar={() =>
          setLayout((a) => ({ ...a, travado: !a.travado }))
        }
        aoMostrarGestor={mostrarGestor}
        aoReporLayout={aoReporLayout}
      />

      {mostrarTema && (
        <SeletorTema
          cores={layout.temaPersonalizado}
          aoMudar={aoMudarTemaPersonalizado}
          aoFechar={() => setMostrarTema(false)}
        />
      )}

      {modoExemplo && (
        <p className="aviso">
          Modo de exemplo — o backend Tauri / radio-core não respondeu. Os
          dados da tela são os do mapa de exemplo 06:00–08:00. Corre com{" "}
          <code>npm run tauri dev</code> para ligar o backend (ver{" "}
          <code>docs/EXECUCAO.md</code>).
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
        {layout.ordem
          .filter((id) => !layout.ocultos.includes(id))
          .map((id) => {
            const rotulo = PAINEIS.find((p) => p.id === id)?.rotulo ?? id;
            const indice = layout.ordem.indexOf(id);
            return (
              <div key={id} className={`painel-wrapper painel-wrapper--${id}`}>
                {!layout.travado && (
                  <div className="painel-controles" aria-label={`Controles do painel ${rotulo}`}>
                    <span>{rotulo}</span>
                    <button
                      type="button"
                      className="botao-mini"
                      disabled={indice === 0}
                      title="Mover painel para cima"
                      aria-label={`Mover ${rotulo} para cima`}
                      onClick={() => moverPainel(id, -1)}
                    >
                      <Icone nome="up" />
                    </button>
                    <button
                      type="button"
                      className="botao-mini"
                      disabled={indice === layout.ordem.length - 1}
                      title="Mover painel para baixo"
                      aria-label={`Mover ${rotulo} para baixo`}
                      onClick={() => moverPainel(id, 1)}
                    >
                      <Icone nome="down" />
                    </button>
                    <button
                      type="button"
                      className="botao-mini"
                      title={`Esconder o painel ${rotulo}`}
                      aria-label={`Esconder ${rotulo}`}
                      onClick={() => ocultarPainel(id)}
                    >
                      <Icone nome="close" />
                    </button>
                  </div>
                )}
                {renderPainel(id)}
              </div>
            );
          })}
        {layout.ocultos.length > 0 && !layout.travado && (
          <p className="aviso">
            Painéis escondidos:{" "}
            {layout.ocultos
              .map((id) => PAINEIS.find((p) => p.id === id)?.rotulo ?? id)
              .join(", ")}
            . Para os mostrar outra vez, use o botão “Gestor” na barra de
            ferramentas (só o Gestor) ou “Repor layout”.
          </p>
        )}
      </main>

      <footer className="rodape">
        Play It! 0.1.0 — motor ligado ao radio-core (PlayoutEngine +
        Symphonia, fallback ffmpeg para Opus/WMA) ·{" "}
        {infoCore || "radio-core: por ligar"} · Offline por defeito
      </footer>
    </div>
  );
}
