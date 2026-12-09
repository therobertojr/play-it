import { useCallback, useEffect, useRef, useState } from "react";
import NoAr from "./components/NoAr";
import Fila from "./components/Fila";
import Spaces from "./components/Spaces";
import Gestor, { CATEGORIAS } from "./components/Gestor";
import Toolbar from "./components/Toolbar";
import SeletorTema from "./components/SeletorTema";
import Icone from "./components/Icone";
import Login, { rotuloNivel } from "./components/Login";
import BlocosExecutados, { logCsvParaBlocos } from "./components/BlocosExecutados";
import Pastas from "./components/Pastas";
import {
  carregarMapa,
  encerrarSessaoOperador,
  escolherMapa,
  escolherPasta,
  estaNoTauri,
  guardarPastas,
  guardarPreferencias,
  lerConfigLayout,
  lerPreferencias,
  listarPastas,
  motorAdicionarManual,
  motorBotoneira,
  motorCarregarMapa,
  motorDefinirRepetirAtual,
  motorDefinirVolumeAtual,
  motorDispararPasta,
  motorErroGravacao,
  motorEstado,
  motorGravarMix,
  motorIniciarAudio,
  motorLimparErroGravacao,
  motorLimparFila,
  motorLogCsv,
  motorMoverFila,
  motorPararAudio,
  motorPausar,
  motorPular,
  motorRenderizarOffline,
  motorRetomar,
  motorTocar,
  motorVerificarAgendador,
  pastaBasePorOmissao,
  prepararBase,
  registrarExecucao,
  sugerirMapaDoDia,
  verificarEntrada,
  versaoCore,
  type EstadoMotor,
  type PastaRegistada,
  type ResumoItem,
  type SessaoInfo,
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
 *
 * O mapa do dia nunca é fixo (AU-C1): ao arranque, a app prepara a
 * pasta base (para os Spaces funcionarem sem mapa), sugere o arquivo
 * do dia (ordem: data completa → dia do mês → dia da semana →
 * genérico) e carrega-o; sem sugestão, o operador escolhe o ficheiro
 * no seletor nativo ("Carregar mapa").
 *
 * O agendador por relógio (0.6 — AU-C5/AU-C6) é avaliado ~1×/s: a
 * agenda do dia define-se antes de carregar o mapa (da grade do dia
 * ou do próprio mapa), a grade repõe a fila quando ela fica curta e,
 * ao virar do dia, o mapa seguinte só entra depois de o bloco
 * noturno terminar.
 *
 * Sessão do operador (0.4 — AU-C3, AU-A1): ao abrir, a app arranca
 * em modo "sem operador" e mostra a tela de login — nada de escrita
 * sem sessão. A sessão não é guardada entre arranques (a cada
 * arranque é preciso iniciar sessão outra vez). Sem sessão, ou com
 * sessão de Visitante, tudo é só leitura: os botões de escrita ficam
 * desabilitados e o Gestor é só de consulta.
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
  /** Pasta base da rádio (ex.: `~/Radio`); nula até o arranque a definir. */
  const [pastaBase, setPastaBase] = useState<string | null>(null);
  /** Caminho do mapa carregado (para "Reiniciar interface"). */
  const [caminhoMapa, setCaminhoMapa] = useState<string | null>(null);
  /** Espelhos em ref para o temporizador do agendador (sem recriar o intervalo). */
  const pastaBaseRef = useRef<string | null>(null);
  const caminhoMapaRef = useRef<string | null>(null);
  useEffect(() => {
    pastaBaseRef.current = pastaBase;
  }, [pastaBase]);
  useEffect(() => {
    caminhoMapaRef.current = caminhoMapa;
  }, [caminhoMapa]);
  /** Pastas da gravação do mix e do render offline (com seletor). */
  const [pastaMix, setPastaMix] = useState("gravacoes/mix");
  const [pastaRender, setPastaRender] = useState("fixtures/render");
  /** Contador de verificações da Entrada com ficheiros novos (AU-A11). */
  const [versaoEntrada, setVersaoEntrada] = useState(0);
  /** Erro persistente da gravação do mix (AU-A4) — banner vermelho. */
  const [erroGravacao, setErroGravacao] = useState<string | null>(null);
  /** Botão dos Spaces cujo áudio está no ar (para volume/loop ao vivo). */
  const botaoNoAr = useRef<{ codigo: string; rotulo: string } | null>(null);
  /** Sessão do operador (`null` = sem sessão: modo "sem operador"). */
  const [sessao, setSessao] = useState<SessaoInfo | null>(null);
  /** `true` depois de o operador entrar ou continuar sem operador. */
  const [acessoDecidido, setAcessoDecidido] = useState(false);
  /** O arranque (preparar a base + sugerir o mapa) corre uma só vez. */
  const arranqueFeito = useRef(false);

  /** Nível da sessão: "admin" | "operador" | "visitante" | "" (sem sessão). */
  const nivel = sessao?.nivel ?? "";
  /** Sem sessão, ou com sessão de Visitante, tudo é só leitura. */
  const somenteLeitura = sessao === null || sessao.nivel === "visitante";
  const podeOperar = !somenteLeitura;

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

  // Pastas do Gestor: guardar a cada mudança (depois do arranque
  // as ter lido — ver o efeito de arranque abaixo). Só o Admin
  // escreve em `pastas.json`: sem sessão Admin, o backend recusaria
  // e a UI não deve fingir que guardou.
  useEffect(() => {
    if (!pastasProntas.current || !estaNoTauri() || !pastaBase) return;
    if (nivel !== "admin") return;
    void guardarPastas(pastaBase, pastas);
  }, [pastas, pastaBase, nivel]);

  // Vigilância da pasta Entrada (AU-A11): de 15 em 15 s, o backend
  // re-lê `registos.json` e importa os sidecars novos da Entrada —
  // o spot registado na redação aparece no ar sem passo manual.
  useEffect(() => {
    if (!estaNoTauri() || !pastaBase || !acessoDecidido) return;
    const temporizador = setInterval(async () => {
      const novos = await verificarEntrada(pastaBase);
      if (novos !== null && novos > 0) {
        setVersaoEntrada((v) => v + 1);
        setMensagem(
          `${novos} ficheiro(s) novo(s) na Entrada indexado(s) — já disponíveis no Gestor e no ar.`,
        );
      }
    }, 15_000);
    return () => clearInterval(temporizador);
  }, [pastaBase, acessoDecidido]);

  // Erro persistente da gravação do mix (AU-A4): de 5 em 5 s, o
  // backend diz se a escrita falhou (disco cheio, …) — o banner
  // fica até o operador o dispensar.
  useEffect(() => {
    if (!estaNoTauri() || !acessoDecidido) return;
    const verificar = async () => {
      const erro = await motorErroGravacao();
      if (erro !== null) setErroGravacao(erro);
    };
    verificar();
    const temporizador = setInterval(verificar, 5000);
    return () => clearInterval(temporizador);
  }, [acessoDecidido]);

  const aoDispensarErroGravacao = useCallback(async () => {
    await motorLimparErroGravacao();
    setErroGravacao(null);
  }, []);

  /**
   * Portão das ações de escrita na UI: sem sessão, ou com sessão de
   * Visitante, a ação é recusada com mensagem clara (os botões já
   * vêm desabilitados; isto cobre qualquer outro caminho que chame
   * a ação). Devolve `true` quando pode operar.
   */
  const exigirOperacao = useCallback((): boolean => {
    if (podeOperar) return true;
    setMensagem(
      sessao === null
        ? "Sem sessão: inicie sessão como Operador ou Administrador para operar o ar — sem operador, tudo é só leitura."
        : "O seu nível (Visitante) é só leitura — inicie sessão como Operador ou Administrador para operar o ar.",
    );
    return false;
  }, [podeOperar, sessao]);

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
    if (!estaNoTauri() || !acessoDecidido) return;
    const temporizador = setInterval(atualizarEstado, 1000);
    atualizarEstado();
    return () => clearInterval(temporizador);
  }, [atualizarEstado, acessoDecidido]);

  const aplicarEstado = useCallback((novo: EstadoMotor | null) => {
    if (!novo) return;
    setEstado(novo);
    setAtualItem(novo.atual ? converterItem(novo.atual, "AGORA") : null);
    setProximos(estadoParaProximos(novo));
  }, []);

  /** Carrega um mapa por caminho (seletor, sugestão do dia ou arranque).
   * `automatico = true` só nas cargas do sistema (arranque e virar do
   * dia — A1): o backend não exige sessão de operador nesses casos. */
  const carregarMapaPorCaminho = useCallback(
    async (caminho: string, base: string, automatico?: boolean) => {
      const resultado = await motorCarregarMapa(caminho, base, automatico);
      if (resultado) {
        const [novoEstado, avisos] = resultado;
        aplicarEstado(novoEstado);
        setAvisosMapa(avisos);
        setCaminhoMapa(caminho);
        setMensagem(
          `Mapa carregado: ${novoEstado.fila.length + (novoEstado.atual ? 1 : 0)} item(ns) na fila. ${avisos.length > 0 ? `${avisos.length} aviso(s) — ver abaixo.` : "Sem avisos."}`,
        );
        setModoExemplo(false);
        const lista = await listarPastas(base);
        if (lista) {
          setPastas(lista);
          pastasProntas.current = true;
        }
      } else {
        const linhas = await carregarMapa(caminho);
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
    },
    [aplicarEstado],
  );

  /** "Carregar mapa": abre o seletor nativo de ficheiros (.txt). */
  const aoCarregarMapa = useCallback(async () => {
    if (!exigirOperacao()) return;
    const base = pastaBase ?? (await pastaBasePorOmissao()) ?? "";
    if (!base) {
      setMensagem("Sem pasta base — escolha primeiro a pasta base da rádio.");
      return;
    }
    const escolhido = await escolherMapa();
    if (!escolhido) return; // Operador cancelou o seletor.
    setPastaBase(base);
    await carregarMapaPorCaminho(escolhido, base);
  }, [pastaBase, carregarMapaPorCaminho, exigirOperacao]);

  /** "Pasta base…": escolhe a pasta base e sugere o mapa do dia nela. */
  const aoEscolherPastaBase = useCallback(async () => {
    if (!exigirOperacao()) return;
    const escolhida = await escolherPasta();
    if (!escolhida) return;
    setPastaBase(escolhida);
    const prep = await prepararBase(escolhida);
    if (prep) {
      setPastas(prep.pastas);
      pastasProntas.current = true;
    }
    await guardarPreferencias({ pastaBase: escolhida });
    const sugestao = await sugerirMapaDoDia(escolhida);
    if (sugestao) {
      await carregarMapaPorCaminho(sugestao, escolhida);
    } else {
      setMensagem(
        `Pasta base: ${escolhida}. Nenhum mapa do dia encontrado — use «Carregar mapa» para escolher o ficheiro .txt do dia.`,
      );
    }
  }, [carregarMapaPorCaminho, exigirOperacao]);

  // Arranque (só com backend, depois de o acesso estar decidido na
  // tela de login, e uma só vez): preparar a pasta base (os Spaces
  // ficam prontos sem mapa), sugerir o mapa do dia e carregá-lo.
  // Sem sugestão, fica a mensagem a pedir o mapa — nunca se carrega
  // um mapa de exemplo fixo (AU-C1). Ao sair e voltar a entrar, o
  // arranque NÃO se repete: o motor, a fila e o mapa ficam intactos.
  useEffect(() => {
    if (!estaNoTauri() || !acessoDecidido || arranqueFeito.current) return;
    arranqueFeito.current = true;
    let cancelado = false;
    (async () => {
      const prefs = await lerPreferencias();
      const base = prefs?.pastaBase ?? (await pastaBasePorOmissao()) ?? "";
      if (!base || cancelado) return;
      setPastaBase(base);
      const prep = await prepararBase(base, true);
      if (cancelado) return;
      if (prep) {
        setPastas(prep.pastas);
        pastasProntas.current = true;
        if (prep.emergenciaVazia) {
          setAvisosMapa((a) => [
            ...a,
            "Aviso: a pasta Emergência está vazia — em caso de silêncio no ar não há áudio de emergência para tocar.",
          ]);
        }
      }
      const sugestao = await sugerirMapaDoDia(base);
      if (cancelado) return;
      const mapa = sugestao ?? prefs?.ultimoMapa ?? null;
      if (mapa) {
        await carregarMapaPorCaminho(mapa, base, true);
      } else {
        setMensagem(
          "Nenhum mapa do dia encontrado em Mapas/ — use «Carregar mapa» para escolher o ficheiro .txt do dia.",
        );
      }
    })();
    return () => {
      cancelado = true;
    };
  }, [carregarMapaPorCaminho, acessoDecidido]);

  // Agendador por relógio (0.6 — AU-C5/AU-C6): ~1×/s, no mesmo ritmo
  // do estado do motor. Avalia os blocos FIXO/DESCARTE, dispara o
  // motor parado no próximo bloco e repõe a grade quando a fila fica
  // curta (no máximo 1×/30 s). Quando a agenda é de outro dia e o
  // bloco noturno já terminou, carrega o mapa do dia seguinte — a
  // madrugada pertence ao dia anterior, por isso a troca espera.
  useEffect(() => {
    if (!estaNoTauri() || !acessoDecidido) return;
    const temporizador = setInterval(async () => {
      const resultado = await motorVerificarAgendador();
      if (!resultado) return;
      if (resultado.repostos > 0) {
        setMensagem(
          `${resultado.repostos} música(s) da grade reposta(s) na fila.`,
        );
      }
      if (resultado.trocarDia && resultado.mapaSugerido) {
        const base = pastaBaseRef.current;
        if (base && resultado.mapaSugerido !== caminhoMapaRef.current) {
          setMensagem(
            `Virar do dia: a carregar o mapa de hoje (${resultado.mapaSugerido}).`,
          );
          await carregarMapaPorCaminho(resultado.mapaSugerido, base, true);
        }
      } else if (resultado.trocarDia && !resultado.mapaSugerido) {
        // NF-M2: o dia virou mas não há mapa do dia seguinte — antes
        // isto falhava em silêncio; agora o operador vê o aviso.
        setMensagem(
          "Virar do dia: não há mapa do dia seguinte em Mapas/ — o ar continua com a grade/emergência. Carregue o mapa de hoje em «Carregar mapa».",
        );
      }
    }, 1000);
    return () => clearInterval(temporizador);
  }, [carregarMapaPorCaminho, acessoDecidido]);

  // ── Sessão do operador (0.4 — AU-C3, AU-A1) ─────────────────────
  /** Login concluído (depois da troca de senha, se for obrigatória). */
  const aoEntrar = useCallback((novaSessao: SessaoInfo) => {
    setSessao(novaSessao);
    setAcessoDecidido(true);
    setMensagem(
      `Sessão iniciada: ${novaSessao.nome} (${rotuloNivel(novaSessao.nivel)}).`,
    );
  }, []);

  /** Continuar em modo "sem operador" (só leitura). */
  const aoContinuarSemOperador = useCallback(() => {
    setSessao(null);
    setAcessoDecidido(true);
    setMensagem(
      "Sem operador — só leitura. O ar toca sozinho e o log regista “sem operador”. Para operar, inicie sessão no cabeçalho.",
    );
  }, []);

  /** Logout: a sessão termina e volta a tela de login (o motor, a
   * fila e o mapa ficam intactos — só a UI volta a pedir login). */
  const aoSair = useCallback(async () => {
    await encerrarSessaoOperador();
    setSessao(null);
    setAcessoDecidido(false);
    setMensagem("Sessão encerrada.");
  }, []);

  const aoTocar = useCallback(async () => {
    if (!exigirOperacao()) return;
    const novo = await motorTocar();
    if (novo) {
      aplicarEstado(novo);
      setMensagem("Motor a tocar.");
    }
  }, [aplicarEstado, exigirOperacao]);

  const aoPular = useCallback(async () => {
    if (!exigirOperacao()) return;
    const novo = await motorPular();
    if (novo) {
      aplicarEstado(novo);
      setMensagem("Item atual pulado.");
    } else {
      setProximos((anterior) => anterior.slice(1));
      setMensagem("Item atual pulado (modo de exemplo).");
    }
  }, [aplicarEstado, exigirOperacao]);

  const aoPausarRetomar = useCallback(async () => {
    if (!exigirOperacao()) return;
    const novo = estado?.pausado ? await motorRetomar() : await motorPausar();
    if (novo) {
      aplicarEstado(novo);
      setMensagem(novo.pausado ? "Motor pausado." : "Motor retomado.");
    }
  }, [estado?.pausado, aplicarEstado, exigirOperacao]);

  const aoParar = useCallback(async () => {
    if (!exigirOperacao()) return;
    const novo = await motorPausar();
    if (novo) aplicarEstado(novo);
  }, [aplicarEstado, exigirOperacao]);

  const aoLimpar = useCallback(async () => {
    if (!exigirOperacao()) return;
    const novo = await motorLimparFila();
    if (novo) {
      aplicarEstado(novo);
      setMensagem("Fila limpa.");
    } else {
      setProximos([]);
      setMensagem("Fila limpa (modo de exemplo).");
    }
  }, [aplicarEstado, exigirOperacao]);

  const aoMoverFila = useCallback(
    async (de: number, para: number) => {
      if (!exigirOperacao()) return;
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
    [aplicarEstado, exigirOperacao],
  );

  const aoDispararSpaces = useCallback(
    async (botao: BotaoBotoneira, aba: string) => {
      if (!exigirOperacao()) return;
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
    [layout.volumes, layout.loops, aplicarEstado, exigirOperacao],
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
    if (!exigirOperacao()) return;
    const titulo = estado?.atual?.titulo ?? "Vinheta de hora — 08:00";
    const resultado = await registrarExecucao(titulo, "programado");
    setMensagem(
      resultado ??
        "Execução registada (modo de exemplo — log em memória só existe com o backend).",
    );
    atualizarEstado();
  }, [estado?.atual?.titulo, atualizarEstado, exigirOperacao]);

  const aoLigarAudio = useCallback(async () => {
    if (!exigirOperacao()) return;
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
  }, [audioLigado, exigirOperacao]);

  const aoRenderizarOffline = useCallback(async () => {
    if (!exigirOperacao()) return;
    const resultado = await motorRenderizarOffline(30, pastaRender);
    setMensagem(
      resultado
        ? `Render offline (30 s, sem hardware): ${resultado}`
        : "Render offline indisponível sem backend.",
    );
  }, [pastaRender, exigirOperacao]);

  const aoEscolherPastaMix = useCallback(async () => {
    const escolhida = await escolherPasta();
    if (escolhida) setPastaMix(escolhida);
  }, []);

  const aoEscolherPastaRender = useCallback(async () => {
    const escolhida = await escolherPasta();
    if (escolhida) setPastaRender(escolhida);
  }, []);

  const aoGravarMix = useCallback(async () => {
    if (!exigirOperacao()) return;
    const resultado = await motorGravarMix(!gravandoMix, pastaMix, 900_000);
    if (resultado) {
      setGravandoMix((anterior) => !anterior);
      setMensagem(resultado);
    } else {
      setMensagem("Gravação do mix indisponível sem backend.");
    }
  }, [gravandoMix, pastaMix, exigirOperacao]);

  /**
   * Reiniciar a interface sem parar a grade: re-lê o estado do motor,
   * o log e o mapa (pré-visualização) e as pastas — sem chamar
   * `motorPararAudio`, sem limpar a fila e sem tocar no item no ar.
   * O áudio continua; só a UI é que se refresca.
   */
  const aoReiniciarInterface = useCallback(async () => {
    setMensagem("A reiniciar a interface (o áudio não pára)…");
    await atualizarEstado();
    if (caminhoMapa) await carregarMapa(caminhoMapa);
    if (pastaBase) {
      const lista = await listarPastas(pastaBase);
      if (lista) setPastas(lista);
    }
    setMensagem("Interface reiniciada — o motor e a fila não foram tocados.");
  }, [atualizarEstado, caminhoMapa, pastaBase]);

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
            somenteLeitura={somenteLeitura}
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
            aoMudarExecutadosVisiveis={(n) =>
              setLayout((a) => ({ ...a, executadosVisiveis: n }))
            }
            aoMover={aoMoverFila}
            travado={layout.travado}
            somenteLeitura={somenteLeitura}
            modoExemplo={modoExemplo}
          />
        );
      case "spaces":
        return (
          <Spaces
            extras={layout.spacesExtras}
            volumes={layout.volumes}
            loops={layout.loops}
            somenteLeitura={somenteLeitura}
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
            pastaBase={pastaBase ?? ""}
            versaoEntrada={versaoEntrada}
            nivel={nivel}
            aoCriarAtalhoSpaces={aoCriarAtalhoSpaces}
          />
        );
      case "audio":
        return (
          <section className="painel" aria-label="Áudio e testes">
            <h2>Áudio e testes</h2>
            <div className="acoes" style={{ marginTop: 0 }}>
              <button
                className="botao botao-primario"
                onClick={aoTocar}
                disabled={somenteLeitura}
                title={somenteLeitura ? "Só leitura — inicie sessão como Operador ou Administrador para operar o ar." : undefined}
              >
                Tocar
              </button>
              <button
                className="botao"
                onClick={aoLigarAudio}
                disabled={somenteLeitura}
                title={somenteLeitura ? "Só leitura — inicie sessão como Operador ou Administrador para operar o ar." : undefined}
              >
                {audioLigado ? "Desligar áudio" : "Ligar áudio (cpal)"}
              </button>
              <button
                className="botao"
                onClick={aoRenderizarOffline}
                disabled={somenteLeitura}
                title={somenteLeitura ? "Só leitura — inicie sessão como Operador ou Administrador para operar o ar." : undefined}
              >
                Render offline (30 s → WAV)
              </button>
              <button
                className="botao"
                onClick={aoGravarMix}
                disabled={somenteLeitura}
                title={somenteLeitura ? "Só leitura — inicie sessão como Operador ou Administrador para operar o ar." : undefined}
              >
                {gravandoMix ? "Parar gravação do mix" : "Gravar mix (15 min)"}
              </button>
              <button className="botao" onClick={aoEscolherPastaMix}>
                Pasta do mix…
              </button>
              <button className="botao" onClick={aoEscolherPastaRender}>
                Pasta do render…
              </button>
            </div>
            <p style={{ color: "var(--texto-fraco)", fontSize: 13 }}>
              O render offline grava o motor para WAV sem placa de som (
              {pastaRender}). A gravação do mix só corre com o áudio
              ligado ({pastaMix}).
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

  // Tela de login (0.4 — AU-C3): enquanto o acesso não está
  // decidido, a app mostra só o cabeçalho e o login — nada da grade,
  // nada de escrita. O motor continua a tocar se já estava no ar.
  if (!acessoDecidido) {
    return (
      <div className="app">
        <header className="cabecalho">
          <h1>
            Play It! <span>●</span> Automação de Rádio
          </h1>
          <div className="cabecalho-direita">
            <div className="relogio">
              {hora}
              <small>{data}</small>
            </div>
          </div>
        </header>
        <main>
          <Login aoEntrar={aoEntrar} aoContinuarSemOperador={aoContinuarSemOperador} />
        </main>
        <footer className="rodape">
          Play It! 0.1.0 — motor ligado ao radio-core (PlayoutEngine +
          Symphonia, fallback ffmpeg para Opus/WMA) ·{" "}
          {infoCore || "radio-core: por ligar"} · Offline por defeito
        </footer>
      </div>
    );
  }

  return (
    <div className="app">
      <header className="cabecalho">
        <h1>
          Play It! <span>●</span> Automação de Rádio
        </h1>
        <div className="cabecalho-direita">
          <span className="sessao" title={sessao ? `Sessão de ${sessao.nome} (${rotuloNivel(sessao.nivel)})` : "Sem sessão — só leitura"}>
            {sessao ? (
              <>
                Operador: <b>{sessao.nome}</b> ({rotuloNivel(sessao.nivel)})
              </>
            ) : (
              <>Sem operador (só leitura)</>
            )}
            <button type="button" className="botao-mini" onClick={sessao ? aoSair : () => setAcessoDecidido(false)}>
              {sessao ? "Sair" : "Iniciar sessão"}
            </button>
          </span>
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
        somenteLeitura={somenteLeitura}
        aoMudarTema={aoMudarTema}
        aoPersonalizarTema={() => setMostrarTema((v) => !v)}
        aoTocar={aoTocar}
        aoPausarRetomar={aoPausarRetomar}
        aoPular={aoPular}
        aoParar={aoParar}
        aoCarregarMapa={aoCarregarMapa}
        aoEscolherPastaBase={aoEscolherPastaBase}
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

      {somenteLeitura && (
        <p className="aviso" role="status">
          {sessao === null
            ? "Você está sem operador (só leitura): vê os painéis, mas não opera o ar nem edita nada. "
            : "Você está com sessão de Visitante (só leitura): vê os painéis e exporta relatórios, mas não opera o ar nem edita nada. "}
          <button
            type="button"
            className="botao-mini"
            onClick={() => setAcessoDecidido(false)}
          >
            Iniciar sessão
          </button>
        </p>
      )}

      {erroGravacao && (
        <p
          className="aviso"
          role="alert"
          style={{
            background: "color-mix(in srgb, var(--no-ar) 12%, transparent)",
            borderColor: "var(--no-ar)",
          }}
        >
          {erroGravacao} A gravação do mix parou — a prova pode estar
          incompleta. Verifique o espaço em disco e volte a ligar a
          gravação.{" "}
          <button
            type="button"
            className="botao"
            onClick={aoDispensarErroGravacao}
          >
            Dispensar
          </button>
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
                {!layout.travado && !somenteLeitura && (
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
        {layout.ocultos.length > 0 && !layout.travado && !somenteLeitura && (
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
