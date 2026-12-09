import { useCallback, useEffect, useRef, useState } from "react";
import NoAr from "./components/NoAr";
import Fila from "./components/Fila";
import Spaces from "./components/Spaces";
import Gestor, { CATEGORIAS } from "./components/Gestor";
import Toolbar from "./components/Toolbar";
import SeletorTema from "./components/SeletorTema";
import DialogoRegistar from "./components/DialogoRegistar";
import Icone from "./components/Icone";
import Login, { rotuloNivel } from "./components/Login";
import BlocosExecutados, { logCsvParaBlocos } from "./components/BlocosExecutados";
import Pastas from "./components/Pastas";
import "./components/PreEscuta.css";
import {
  carregarMapa,
  definirDispositivoPreEscuta,
  encerrarSessaoOperador,
  escolherMapa,
  escolherPasta,
  estaNoTauri,
  estadoPreEscuta,
  guardarPastas,
  guardarPreferencias,
  lerConfigLayout,
  lerPreferencias,
  listarPastas,
  mensagemErro,
  motorAdicionarManual,
  motorBotoneira,
  motorCarregarMapa,
  motorCarregarMapaDoDiaSistema,
  motorDefinirRepetirAtual,
  motorDefinirVolumeAtual,
  motorDispararPasta,
  motorInserirPausa,
  motorDispositivoAr,
  motorDispositivos,
  motorErroGravacao,
  motorGravarMix,
  motorIniciarAudio,
  motorLimparErroGravacao,
  motorLimparFila,
  motorLogCsv,
  motorMoverFila,
  motorPararAudio,
  motorPausar,
  motorParar,
  motorPular,
  motorRemoverDaFila,
  motorRenderizarOffline,
  motorRetomar,
  motorTocar,
  motorVerificarAgendador,
  pararPreEscuta,
  preEscutar,
  prepararBase,
  registrarExecucao,
  sugerirMapaDoDia,
  verificarEntrada,
  versaoCore,
  type EstadoAgendador,
  type EstadoMotor,
  type EstadoPreEscuta,
  type FicheiroDaPasta,
  type PastaRegistada,
  type ResumoItem,
  type ResultadoRegisto,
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
 * O estado vem do motor (verificação do agendador, a ~1 Hz — um só
 * invoke por tique); sem backend, a UI mostra os dados de exemplo e
 * o aviso "Modo de exemplo".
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
  // H17: um item da programação sem ficheiro é um MARCADOR "por
  // resolver" (o ficheiro ainda não foi registado) — não é uma
  // pausa manual (origem "manual") nem um erro: fica na fila com
  // selo próprio e resolve-se sozinho quando o ficheiro chegar.
  const porResolver = item.origem === "programado" && !item.caminho;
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
              : item.tipo === "pausa"
                ? "pausa"
                : "vinheta",
    titulo: item.titulo,
    detalhe: `origem: ${item.origem}${item.codigo ? ` · código ${item.codigo}` : ""}${porResolver ? " · por resolver" : ""}`,
    caminho: item.caminho ?? null,
    porResolver,
  };
}

/** Duração em ms para "m:ss" ("—" sem duração medida). */
function formatarDuracaoMs(duracaoMs: number | null): string {
  if (duracaoMs === null || !Number.isFinite(duracaoMs) || duracaoMs < 0) return "—";
  const totalSegundos = Math.round(duracaoMs / 1000);
  const minutos = Math.floor(totalSegundos / 60);
  const segundos = totalSegundos % 60;
  return `${minutos}:${String(segundos).padStart(2, "0")}`;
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
  /** Diálogo interactivo do Registrar (P0-7). */
  const [dialogoRegistarAberto, setDialogoRegistarAberto] = useState(false);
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
  /** Há ficheiros novos na Entrada já no Gestor (H17): os do mapa
   * carregado entram na fila sozinhos; mostra o botão
   * «Actualizar fila» para os restantes. */
  const [entradaNovos, setEntradaNovos] = useState(false);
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
  /** Total de entradas do log já trazidas para a UI (`motorLogCsv` só
   * se volta a pedir quando este número muda — ver `atualizarEstado`). */
  const logTotalVisto = useRef(0);
  /** Painel a arrastar pelo cabeçalho (reordenar o layout, item 3d). */
  const painelArrastado = useRef<PainelId | null>(null);
  /** Painel sobre o qual está o painel arrastado (alvo da largada). */
  const [painelAlvo, setPainelAlvo] = useState<PainelId | null>(null);
  /** Linha seleccionada na fila (`null` = nenhuma) — é a que o
   * Delete remove (P0-2) e a que o X / botão direito removem (P0-4). */
  const [selecionado, setSelecionado] = useState<number | null>(null);
  /** Contador de pedidos de foco do painel Pastas (atalho Insert, P0-2). */
  const [pastasFoco, setPastasFoco] = useState(0);
  /** Estado da pré-escuta (P0-6), lido a ~1 Hz com o estado do motor. */
  const [preEscuta, setPreEscuta] = useState<EstadoPreEscuta | null>(null);
  /** Dispositivos de saída (cpal) para a escolha do dispositivo CUE. */
  const [dispositivos, setDispositivos] = useState<string[]>([]);
  /** Dispositivo de saída do ar neste momento (`null` = áudio desligado). */
  const [dispositivoAr, setDispositivoAr] = useState<string | null>(null);

  /** Nível da sessão: "admin" | "operador" | "visitante" | "" (sem sessão). */
  const nivel = sessao?.nivel ?? "";
  /** Sem sessão, ou com sessão de Visitante, tudo é só leitura. */
  const somenteLeitura = sessao === null || sessao.nivel === "visitante";
  const podeOperar = !somenteLeitura;

  const { data, hora } = formatarDataHora(agora);

  // Relógio antes do login: depois do acesso decidido, o tique de
  // ~1 Hz (`atualizarEstado`) já actualiza `agora` no mesmo render.
  useEffect(() => {
    if (acessoDecidido) return;
    const temporizador = setInterval(() => setAgora(new Date()), 1000);
    return () => clearInterval(temporizador);
  }, [acessoDecidido]);

  useEffect(() => {
    versaoCore()
      .then((versao) => {
        if (versao) {
          setInfoCore(versao);
          setModoExemplo(false);
        }
      })
      .catch(() => {
        // Sem backend (ou com erro): fica o modo de exemplo.
      });
  }, []);

  // Layout guardado no ficheiro local (espelho do localStorage).
  useEffect(() => {
    if (!estaNoTauri()) return;
    lerConfigLayout()
      .then((conteudo) => {
        if (!conteudo) return;
        try {
          setLayout(normalizarLayout(JSON.parse(conteudo) as Partial<LayoutPrefs>));
        } catch {
          // Ficheiro corrompido: fica o localStorage.
        }
      })
      .catch(() => {
        // Sem layout guardado (ou com erro): fica o localStorage.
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
    // C3: o auto-guardar não finge que guardou — o erro mostra-se.
    void guardarPastas(pastaBase, pastas).catch((e: unknown) => {
      setMensagem(`Não foi possível guardar as pastas: ${mensagemErro(e)}`);
    });
  }, [pastas, pastaBase, nivel]);

  // Vigilância da pasta Entrada (AU-A11): de 15 em 15 s, o backend
  // re-lê `registos.json` e importa os sidecars novos da Entrada —
  // o spot registado na redação fica disponível no Gestor. Para a
  // fila actual, entra sozinho só se for um item fixo da grade
  // carregada (a reposição resolve-o de novo com o registo actual);
  // um item do mapa que falhou na carga precisa de «Actualizar
  // fila» (recarrega o mapa do dia) — ver a mensagem abaixo (H17).
  // C8: sem sessão (ou expirada), o comando recusa-se — não é um
  // erro assustador: avisa uma só vez e fica em silêncio até haver
  // sessão outra vez.
  const avisoSessaoEntrada = useRef(false);
  useEffect(() => {
    if (!estaNoTauri() || !pastaBase || !acessoDecidido) return;
    const temporizador = setInterval(async () => {
      let novos: number | null;
      try {
        novos = await verificarEntrada(pastaBase);
      } catch (erro) {
        const texto = mensagemErro(erro).toLowerCase();
        if (
          !avisoSessaoEntrada.current &&
          (texto.includes("sessão") || texto.includes("senha temporária"))
        ) {
          avisoSessaoEntrada.current = true;
          setMensagem(
            "Sem sessão, a verificação da Entrada está parada — inicie sessão para os spots novos entrarem no ar.",
          );
        }
        return;
      }
      avisoSessaoEntrada.current = false;
      if (novos !== null && novos > 0) {
        setVersaoEntrada((v) => v + 1);
        // H17 completo: a verificação da Entrada re-resolve os
        // marcadores sem ficheiro da fila — um spot registado
        // depois da carga ENTRA sozinho (sem "Actualizar fila").
        // O «Actualizar fila» fica como recurso manual (recarrega
        // o mapa do dia) para os casos que a re-resolução não
        // cobre (ex.: itens saltados por hora passada).
        setEntradaNovos(true);
        setMensagem(
          `${novos} ficheiro(s) novo(s) na Entrada indexado(s) — já disponíveis no Gestor. Os do mapa carregado entram na fila sozinhos; para os restantes, use «Actualizar fila» (recarrega o mapa do dia).`,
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
      try {
        const erro = await motorErroGravacao();
        if (erro !== null) setErroGravacao(erro);
      } catch {
        // Erro transitório do tique: o próximo (5 s) tenta outra vez.
      }
    };
    verificar();
    const temporizador = setInterval(verificar, 5000);
    return () => clearInterval(temporizador);
  }, [acessoDecidido]);

  const aoDispensarErroGravacao = useCallback(async () => {
    try {
      await motorLimparErroGravacao();
    } catch (erro) {
      setMensagem(`Não foi possível limpar o erro da gravação: ${mensagemErro(erro)}`);
      return;
    }
    setErroGravacao(null);
  }, []);

  const exigirOperacao = useCallback((): boolean => {
    if (podeOperar) return true;
    setMensagem(
      sessao === null
        ? "Sem sessão: inicie sessão como Operador ou Administrador para operar o ar — sem operador, tudo é só leitura."
        : "O seu nível (Visitante) é só leitura — inicie sessão como Operador ou Administrador para operar o ar.",
    );
    return false;
  }, [podeOperar, sessao]);

  // Pré-escuta (P0-6): a lista de dispositivos de saída carrega-se
  // uma vez, depois do acesso decidido — é a lista do selector do
  // dispositivo CUE no painel de áudio. (A lista raramente muda
  // durante a sessão; o dispositivo do ar lê-se a ~1 Hz no tique.)
  useEffect(() => {
    if (!estaNoTauri() || !acessoDecidido) return;
    void motorDispositivos().then((lista) => {
      if (lista !== null) setDispositivos(lista);
    });
  }, [acessoDecidido]);

  /**
   * Pré-escutar um ficheiro das Pastas (P0-6): ouve sem ir ao ar.
   * O backend recusa sem dispositivo configurado ou com o
   * dispositivo do ar — o erro propaga-se e mostra-se na barra de
   * estado (o aviso também vive no painel de áudio).
   */
  const aoPreEscutarFicheiro = useCallback(
    async (ficheiro: FicheiroDaPasta) => {
      if (!exigirOperacao()) return;
      try {
        const estadoCue = await preEscutar(ficheiro.caminho);
        setPreEscuta(estadoCue);
        setMensagem(`A pré-escutar “${ficheiro.nome}” (sem ir ao ar).`);
      } catch (erro) {
        setMensagem(
          erro instanceof Error
            ? erro.message
            : "Não foi possível pré-escutar — verifique o dispositivo de pré-escuta nas configurações de áudio.",
        );
      }
    },
    [exigirOperacao],
  );

  /** Pré-escutar um item da fila (P0-6), por índice (0 = próximo). */
  const aoPreEscutarFila = useCallback(
    async (indice: number) => {
      if (!exigirOperacao()) return;
      const item = proximos[indice];
      const caminho = item?.caminho;
      if (!caminho) {
        setMensagem(
          "Este item não tem ficheiro para pré-escutar (pausa, texto ou item sem áudio).",
        );
        return;
      }
      try {
        const estadoCue = await preEscutar(caminho, item.titulo, "fila", indice);
        setPreEscuta(estadoCue);
        setMensagem(`A pré-escutar “${item.titulo}” (sem ir ao ar).`);
      } catch (erro) {
        setMensagem(
          erro instanceof Error
            ? erro.message
            : "Não foi possível pré-escutar — verifique o dispositivo de pré-escuta nas configurações de áudio.",
        );
      }
    },
    [exigirOperacao, proximos],
  );

  /** Parar a pré-escuta (o ar e o motor ficam intactos). */
  const aoPararPreEscuta = useCallback(async () => {
    try {
      const estadoCue = await pararPreEscuta();
      setPreEscuta(estadoCue);
      setMensagem("Pré-escuta parada.");
    } catch (erro) {
      setMensagem(
        erro instanceof Error
          ? erro.message
          : "Não foi possível parar a pré-escuta.",
      );
    }
  }, []);

  /** Escolher o dispositivo de pré-escuta (P0-6) e guardá-lo. */
  const aoMudarDispositivoPreEscuta = useCallback(
    async (dispositivo: string | null) => {
      if (!exigirOperacao()) return;
      try {
        const guardado = await definirDispositivoPreEscuta(dispositivo);
        setPreEscuta((anterior) =>
          anterior ? { ...anterior, dispositivo: guardado } : anterior,
        );
        setMensagem(
          guardado
            ? `Dispositivo de pré-escuta: ${guardado}.`
            : "Dispositivo de pré-escuta limpo — a pré-escuta fica por configurar.",
        );
      } catch (erro) {
        setMensagem(
          erro instanceof Error
            ? erro.message
            : "Não foi possível guardar o dispositivo de pré-escuta.",
        );
      }
    },
    [exigirOperacao],
  );

  /**
   * Portão das ações de escrita na UI: sem sessão, ou com sessão de
   * Visitante, a ação é recusada com mensagem clara (os botões já
   * vêm desabilitados; isto cobre qualquer outro caminho que chame
   * a ação). Devolve `true` quando pode operar.
   */

  const aplicarEstado = useCallback((novo: EstadoMotor | null) => {
    if (!novo) return;
    setEstado(novo);
    setAtualItem(novo.atual ? converterItem(novo.atual, "AGORA") : null);
    setProximos(estadoParaProximos(novo));
  }, []);

  /** Carrega um mapa por caminho (seletor, «Actualizar fila» ou
   * último mapa do arranque). H18: o portão é sempre verificado no
   * backend — sem sessão, ou com Visitante, o comando recusa-se e
   * o erro mostra-se (C3). As cargas do SISTEMA (arranque e virada
   * do dia) NÃO passam por aqui: usam `carregarMapaDoDiaSistema`
   * (O3-N1). Com backend, o erro do comando mostra-se tal como veio
   * (C3) — a pré-visualização / o exemplo só existem sem backend
   * (`null`). */
  const carregarMapaPorCaminho = useCallback(
    async (caminho: string, base: string) => {
      let resultado: [EstadoMotor, string[]] | null;
      try {
        resultado = await motorCarregarMapa(caminho, base);
      } catch (erro) {
        setMensagem(`Não foi possível carregar o mapa: ${mensagemErro(erro)}`);
        return;
      }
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

  /**
   * Carrega o mapa do dia actual pela via do SISTEMA (O3-N1): o
   * arranque e a virada do dia. Não exige sessão de operador e não
   * aceita caminho arbitrário — o backend carrega o mapa do dia
   * actual e preserva os itens manuais e as pausas em espera
   * (O1-N1). O caminho efectivo volta no resultado e fica guardado
   * para o «Actualizar fila». Com backend, o erro mostra-se tal
   * como veio (C3); sem backend (`null`), não há mapa para
   * pré-visualizar — a fila de exemplo vive no carregamento por
   * caminho. Devolve `true` quando o mapa foi carregado e `false`
   * quando a carga falhou (O3-N10: o arranque repõe `arranqueFeito`
   * a `false` nesse caso, para o login despoletar nova tentativa —
   * antes, o erro era engolido aqui e o arranque ficava parado).
   */
  const carregarMapaDoDiaSistema = useCallback(
    async (base: string): Promise<boolean> => {
      let resultado: [EstadoMotor, string[], string] | null;
      try {
        resultado = await motorCarregarMapaDoDiaSistema(base);
      } catch (erro) {
        setMensagem(`Não foi possível carregar o mapa do dia: ${mensagemErro(erro)}`);
        return false;
      }
      if (resultado) {
        const [novoEstado, avisos, caminho] = resultado;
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
        return true;
      } else {
        setMensagem("Backend indisponível — não foi possível carregar o mapa do dia.");
        return false;
      }
    },
    [aplicarEstado],
  );

  /**
   * Único tique de ~1 Hz da UI (fusão dos três intervalos de 1 s:
   * relógio, estado do motor e agendador — item 5b): um só invoke
   * (`motorVerificarAgendador`, que já devolve o `EstadoMotor`), um
   * só `setState` por tique, e o CSV do log só se volta a pedir quando
   * o `total_log` muda (antes, o CSV inteiro era reconstruído e
   * enviado a cada segundo).
   *
   * Com backend, um erro do tique mostra-se (uma só vez por erro —
   * o tique corre a cada segundo e não pode encher a barra de
   * mensagens); sem backend (`null`), o tique fica em silêncio (C3).
   */
  const ultimoErroTique = useRef("");
  const atualizarEstado = useCallback(async () => {
    setAgora(new Date());
    let resultado: EstadoAgendador | null;
    try {
      resultado = await motorVerificarAgendador();
      if (!resultado) return;
      ultimoErroTique.current = "";
      const novo = resultado.estado;
      aplicarEstado(novo);
      setModoExemplo(false);
      // Pré-escuta (P0-6): o estado CUE é pequeno e lido no mesmo
      // tique — é ele que faz o botão "Escuta" voltar a "Escuta"
      // quando o ficheiro acaba sozinho e actualiza a posição.
      const cue = await estadoPreEscuta();
      if (cue !== null) setPreEscuta(cue);
      setDispositivoAr(await motorDispositivoAr());
      if (novo.total_log !== logTotalVisto.current) {
        logTotalVisto.current = novo.total_log;
        const csv = await motorLogCsv();
        if (csv !== null) setLogCsv(csv);
      }
      if (resultado.repostos > 0) {
        setMensagem(`${resultado.repostos} música(s) da grade reposta(s) na fila.`);
      }
      if (resultado.trocarDia && resultado.mapaSugerido) {
        const base = pastaBaseRef.current;
        if (base && resultado.mapaSugerido !== caminhoMapaRef.current) {
          setMensagem(`Virar do dia: a carregar o mapa de hoje (${resultado.mapaSugerido}).`);
          // O3-N1: a virada é uma carga do SISTEMA — corre sem
          // sessão (o backend carrega o mapa do dia actual e
          // preserva os itens manuais); o comando da UI com caminho
          // arbitrário ficaria bloqueado sem operador.
          await carregarMapaDoDiaSistema(base);
        }
      } else if (resultado.trocarDia && !resultado.mapaSugerido) {
        setMensagem(
          "Virar do dia: não há mapa do dia seguinte em Mapas/ — o ar continua com a grade/emergência. Carregue o mapa de hoje em «Carregar mapa».",
        );
      }
    } catch (erro) {
      const texto = mensagemErro(erro);
      if (texto !== ultimoErroTique.current) {
        ultimoErroTique.current = texto;
        setMensagem(`Não foi possível ler o estado do motor: ${texto}`);
      }
      return;
    }
  }, [aplicarEstado, carregarMapaPorCaminho, carregarMapaDoDiaSistema]);

  useEffect(() => {
    if (!estaNoTauri() || !acessoDecidido) return;
    const temporizador = setInterval(atualizarEstado, 1000);
    atualizarEstado();
    return () => clearInterval(temporizador);
  }, [atualizarEstado, acessoDecidido]);

  /** "Carregar mapa": abre o seletor nativo de ficheiros (.txt).
   * H16: carregar um mapa SUBSTITUI a fila — com itens por tocar,
   * pede confirmação antes de os deitar fora.
   * H9: sem pasta base definida, não se assume a omissão em
   * silêncio — pede-se a pasta base primeiro. */
  const aoCarregarMapa = useCallback(async () => {
    if (!exigirOperacao()) return;
    if (!pastaBase) {
      setMensagem("Sem pasta base — escolha primeiro a pasta base da rádio em «Pasta base…».");
      return;
    }
    if (
      proximos.length > 0 &&
      !window.confirm(
        `Carregar outro mapa substitui a fila actual (${proximos.length} item(ns) por tocar)? Os itens por tocar saem da fila.`,
      )
    ) {
      return;
    }
    try {
      const base = pastaBase;
      const escolhido = await escolherMapa();
      if (!escolhido) return; // Operador cancelou o seletor.
      setPastaBase(base);
      await carregarMapaPorCaminho(escolhido, base);
    } catch (erro) {
      setMensagem(`Não foi possível carregar o mapa: ${mensagemErro(erro)}`);
    }
  }, [pastaBase, carregarMapaPorCaminho, exigirOperacao, proximos.length]);

  /**
   * "Actualizar fila" (H17): recarrega o mapa do dia para re-resolver
   * os itens pendentes com o registo actual — é o recurso manual
   * para os casos que a re-resolução automática não cobre (ex.:
   * itens saltados por hora passada). Os marcadores sem ficheiro
   * resolvem-se sozinhos na verificação da Entrada / reposição,
   * sem precisar disto. Como carregar um mapa substitui a fila
   * (H16), pede confirmação com itens por tocar.
   */
  const aoAtualizarFila = useCallback(async () => {
    if (!exigirOperacao()) return;
    if (!caminhoMapa || !pastaBase) {
      setMensagem("Sem mapa carregado — use «Carregar mapa» para escolher o ficheiro .txt do dia.");
      return;
    }
    if (
      proximos.length > 0 &&
      !window.confirm(
        `Actualizar a fila recarrega o mapa do dia e substitui a fila actual (${proximos.length} item(ns) por tocar)? Os itens por tocar saem da fila.`,
      )
    ) {
      return;
    }
    await carregarMapaPorCaminho(caminhoMapa, pastaBase);
    setEntradaNovos(false);
  }, [caminhoMapa, pastaBase, carregarMapaPorCaminho, exigirOperacao, proximos.length]);

  /** "Pasta base…": escolhe a pasta base e sugere o mapa do dia nela. */
  const aoEscolherPastaBase = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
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
    } catch (erro) {
      // C3: com backend, o erro real mostra-se.
      setMensagem(`Não foi possível preparar a pasta base: ${mensagemErro(erro)}`);
    }
  }, [carregarMapaPorCaminho, exigirOperacao]);

  // Arranque (só com backend, depois de o acesso estar decidido na
  // tela de login, e uma só vez): preparar a pasta base (os Spaces
  // ficam prontos sem mapa), sugerir o mapa do dia e carregá-lo.
  // Com mapa do dia, o arranque é uma carga do SISTEMA (O3-N1) —
  // corre sem sessão. Sem sugestão, cai no caminho do operador
  // (preparar a base + último mapa, com portão). Ao sair e voltar a
  // entrar, o arranque NÃO se repete: o motor, a fila e o mapa
  // ficam intactos.
  useEffect(() => {
    if (!estaNoTauri() || !acessoDecidido || arranqueFeito.current) return;
    arranqueFeito.current = true;
    let cancelado = false;
    (async () => {
      try {
        const prefs = await lerPreferencias();
        let base = prefs?.pastaBase ?? "";
        if (!base) {
          // H9: primeiro arranque sem pasta base definida — pede-se
          // a pasta ao operador; nunca se assume a omissão em
          // silêncio. Uma pasta já guardada nas preferências é uma
          // escolha anterior, não uma assunção — usa-se directa.
          setMensagem(
            "Primeiro arranque: escolha a pasta base da rádio (onde vivem Mapas, Grades, Musicas…).",
          );
          const escolhida = await escolherPasta();
          if (!escolhida || cancelado) {
            // Operador cancelou: não se assume nada. O arranque
            // fica por fazer (tenta outra vez no próximo login) e
            // a tela pede a pasta base.
            arranqueFeito.current = false;
            if (!cancelado) {
              setMensagem(
                "Sem pasta base — escolha a pasta base da rádio em «Pasta base…» para carregar o mapa do dia.",
              );
            }
            return;
          }
          base = escolhida;
          setPastaBase(base);
          // O3-N1: guardar a preferência é um comando com portão —
          // sem sessão, falha; não é fatal: a carga do sistema
          // guarda as preferências (último mapa + pasta base)
          // quando corre, por isso o arranque continua.
          try {
            await guardarPreferencias({ pastaBase: base });
          } catch {
            // Sem sessão: a carga do sistema guarda-as a seguir.
          }
        }
        if (cancelado) return;
        setPastaBase(base);
        const sugestao = await sugerirMapaDoDia(base);
        if (cancelado) return;
        if (sugestao) {
          // O3-N1: com mapa do dia, o arranque é uma carga do
          // SISTEMA — corre sem sessão e prepara a base por dentro
          // (pastas e aviso de emergência chegam nos avisos).
          // O3-N10: se a carga do sistema falhar, o arranque fica
          // por fazer (`arranqueFeito` a `false`) — como nos outros
          // três falhanços — e o login despoleta nova tentativa.
          const ok = await carregarMapaDoDiaSistema(base);
          if (!ok && !cancelado) {
            arranqueFeito.current = false;
          }
          return;
        }
        // Sem mapa do dia: sem sessão não há caminho do operador
        // — o arranque fica por fazer e tenta outra vez depois do
        // login (O3-N3).
        if (!sessao) {
          arranqueFeito.current = false;
          setMensagem(
            "Nenhum mapa do dia encontrado em Mapas/ — inicie sessão para carregar o mapa do dia em «Carregar mapa».",
          );
          return;
        }
        const prep = await prepararBase(base);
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
        const mapa = prefs?.ultimoMapa ?? null;
        if (mapa) {
          await carregarMapaPorCaminho(mapa, base);
        } else {
          setMensagem(
            "Nenhum mapa do dia encontrado em Mapas/ — use «Carregar mapa» para escolher o ficheiro .txt do dia.",
          );
        }
      } catch (erro) {
        // C3: com backend, o erro real do arranque mostra-se (ex.:
        // sem sessão para preparar a base) em vez de ficar em
        // silêncio com a tela vazia. O3-N3: o arranque falhado NÃO
        // marca `arranqueFeito` e o efeito depende da sessão — ao
        // iniciar sessão depois, o arranque tenta outra vez (sem
        // isto, quem entrasse sem operador ficava sem mapa até
        // carregar à mão).
        if (!cancelado) {
          arranqueFeito.current = false;
          setMensagem(`Arranque incompleto: ${mensagemErro(erro)}`);
        }
      }
    })();
    return () => {
      cancelado = true;
    };
  }, [carregarMapaPorCaminho, carregarMapaDoDiaSistema, acessoDecidido, sessao]);

  // Agendador por relógio (0.6 — AU-C5/AU-C6): ~1×/s, no mesmo ritmo
  // do estado do motor. Avalia os blocos FIXO/DESCARTE, dispara o
  // motor parado no próximo bloco e repõe a grade quando a fila fica
  // curta (no máximo 1×/30 s). Quando a agenda é de outro dia e o
  // bloco noturno já terminou, carrega o mapa do dia seguinte — a
  // madrugada pertence ao dia anterior, por isso a troca espera.
  // (O efeito do agendador vivia aqui; foi fundido em `atualizarEstado`,
  // acima — item 5b: um só invoke de ~1 Hz em vez de três.)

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
    try {
      await encerrarSessaoOperador();
    } catch (erro) {
      setMensagem(`Não foi possível encerrar a sessão: ${mensagemErro(erro)}`);
      return;
    }
    setSessao(null);
    setAcessoDecidido(false);
    setMensagem("Sessão encerrada.");
  }, []);

  const aoTocar = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
      const novo = await motorTocar();
      if (novo) {
        aplicarEstado(novo);
        setMensagem("Motor a tocar.");
      }
    } catch (erro) {
      // C3: com backend, o erro real mostra-se — nunca se finge
      // que tocou. `null` (sem backend) fica em silêncio.
      setMensagem(`Não foi possível tocar: ${mensagemErro(erro)}`);
    }
  }, [aplicarEstado, exigirOperacao]);

  const aoPular = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
      const novo = await motorPular();
      if (novo) {
        aplicarEstado(novo);
        setMensagem("Item atual pulado.");
      } else {
        // Só sem backend (`null`): modo de exemplo.
        setProximos((anterior) => anterior.slice(1));
        setMensagem("Item atual pulado (modo de exemplo).");
      }
    } catch (erro) {
      // C3: com backend, o erro real mostra-se e a fila local NÃO
      // se toca — o item "ressuscitado" no tique seguinte era a
      // prova de que a UI tinha mentido.
      setMensagem(`Não foi possível pular: ${mensagemErro(erro)}`);
    }
  }, [aplicarEstado, exigirOperacao]);

  const aoPausarRetomar = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
      const novo = estado?.pausado ? await motorRetomar() : await motorPausar();
      if (novo) {
        aplicarEstado(novo);
        setMensagem(novo.pausado ? "Motor pausado." : "Motor retomado.");
      }
    } catch (erro) {
      setMensagem(
        `Não foi possível ${estado?.pausado ? "retomar" : "pausar"}: ${mensagemErro(erro)}`,
      );
    }
  }, [estado?.pausado, aplicarEstado, exigirOperacao]);

  /**
   * Parar (C2): pára o motor e limpa a fila — é o `motorParar` do
   * backend, não um segundo Pausar. Pede confirmação porque limpa
   * a fila (o item no ar pára e o resto não volta). Sem backend,
   * fica o exemplo (nada a parar).
   */
  const aoParar = useCallback(async () => {
    if (!exigirOperacao()) return;
    if (
      estaNoTauri() &&
      (estado?.tocando || proximos.length > 0) &&
      !window.confirm(
        "Parar o motor e limpar a fila? O item no ar pára e os itens por tocar saem da fila.",
      )
    ) {
      return;
    }
    try {
      const novo = await motorParar();
      if (novo) {
        aplicarEstado(novo);
        setMensagem("Motor parado e fila limpa.");
      } else {
        setMensagem("Motor parado (modo de exemplo).");
      }
    } catch (erro) {
      setMensagem(`Não foi possível parar: ${mensagemErro(erro)}`);
    }
  }, [aplicarEstado, exigirOperacao, estado?.tocando, proximos.length]);

  const aoLimpar = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
      const novo = await motorLimparFila();
      if (novo) {
        aplicarEstado(novo);
        setMensagem("Fila limpa.");
      } else {
        // Só sem backend (`null`): modo de exemplo.
        setProximos([]);
        setMensagem("Fila limpa (modo de exemplo).");
      }
    } catch (erro) {
      // C3: com backend, o erro real mostra-se e a fila local NÃO
      // se limpa.
      setMensagem(`Não foi possível limpar a fila: ${mensagemErro(erro)}`);
    }
  }, [aplicarEstado, exigirOperacao]);

  const aoMoverFila = useCallback(
    async (de: number, para: number) => {
      if (!exigirOperacao()) return;
      try {
        const novo = await motorMoverFila(de, para);
        if (novo) {
          aplicarEstado(novo);
          setMensagem(`Item movido da posição ${de + 1} para ${para + 1}.`);
        } else {
          // Só sem backend (`null`): modo de exemplo.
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
      } catch (erro) {
        // C3: com backend, o erro real mostra-se e a fila local NÃO
        // se reordena.
        setMensagem(`Não foi possível mover o item: ${mensagemErro(erro)}`);
      }
    },
    [aplicarEstado, exigirOperacao],
  );

  /**
   * Remove um item da fila (P0-4): X por linha, botão direito ou
   * Delete (atalho P0-2, sobre a linha seleccionada). O backend
   * recusa sem sessão/sem permissão, com índice inválido e com
   * itens de blocos bloqueados (LOCKED) — com backend, o erro
   * mostra-se tal como veio (C3) e a fila local NÃO se toca; o
   * "modo de exemplo" só existe sem backend (`null`).
   */
  const aoRemoverFila = useCallback(
    async (indice: number) => {
      if (!exigirOperacao()) return;
      if (indice < 0 || indice >= proximos.length) return;
      const titulo = proximos[indice]?.titulo ?? `item ${indice + 1}`;
      try {
        const novo = await motorRemoverDaFila(indice);
        if (novo) {
          aplicarEstado(novo);
          setSelecionado((atual) => {
            if (atual === null) return null;
            const resto = proximos.length - 1;
            if (resto <= 0) return null;
            return Math.min(atual, resto - 1);
          });
          setMensagem(`“${titulo}” removido da fila.`);
        } else {
          // Só sem backend (`null`): modo de exemplo.
          setProximos((anterior) => anterior.filter((_, i) => i !== indice));
          setSelecionado(null);
          setMensagem(`“${titulo}” removido da fila (modo de exemplo).`);
        }
      } catch (erro) {
        setMensagem(`Não foi possível remover “${titulo}”: ${mensagemErro(erro)}`);
      }
    },
    [aplicarEstado, exigirOperacao, proximos],
  );

  // A selecção da fila não sobrevive a uma fila mais curta (novo
  // mapa, fim de itens): fora do intervalo, limpa-se.
  useEffect(() => {
    setSelecionado((atual) =>
      atual === null || atual < proximos.length ? atual : null,
    );
  }, [proximos.length]);

  // ── Atalhos globais de teclado (P0-2) ───────────────────────────
  //
  // Espaço = Passar; Enter = retomar (ou pular a pausa manual);
  // Delete = remover a linha seleccionada; Insert = abrir o painel
  // Pastas e focar a busca (o diálogo flutuante de inserção é P1 —
  // este é o mínimo desta ronda).
  //
  // Nunca disparam com o foco num campo de texto/busca nem antes do
  // login, e sem sessão de operação ignoram-se em silêncio (só
  // leitura — sem encher a barra de estado a cada tecla).
  //
  // Foco em botões — decisão explícita: o Espaço é SEMPRE Passar e
  // previne-se a activação nativa do botão focado (o Espaço é o gesto
  // principal do operador; os botões continuam a activar-se com o
  // rato e com Enter). O Enter, com um botão focado, deixa a
  // activação nativa acontecer e não retoma/pula — evita a dupla
  // acção (clique no botão + retomar).
  useEffect(() => {
    if (!acessoDecidido) return;
    const aoTecla = (e: KeyboardEvent) => {
      const alvo = e.target as HTMLElement | null;
      const tag = alvo?.tagName ?? "";
      if (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        alvo?.isContentEditable
      ) {
        return;
      }
      if (!podeOperar) return;
      switch (e.key) {
        case " ": {
          if (!layout.espacoPassar) return;
          e.preventDefault();
          void aoPular();
          break;
        }
        case "Enter": {
          if (tag === "BUTTON") return;
          if (estado?.pausado) {
            e.preventDefault();
            void aoPausarRetomar();
          } else if (estado?.pausa_manual) {
            e.preventDefault();
            void aoPular();
          }
          break;
        }
        case "Delete": {
          if (selecionado === null) return;
          e.preventDefault();
          void aoRemoverFila(selecionado);
          break;
        }
        case "Insert": {
          e.preventDefault();
          setLayout((a) => ({
            ...a,
            ocultos: a.ocultos.filter((id) => id !== "pastas"),
          }));
          setPastasFoco((v) => v + 1);
          break;
        }
      }
    };
    document.addEventListener("keydown", aoTecla);
    return () => document.removeEventListener("keydown", aoTecla);
  }, [
    acessoDecidido,
    podeOperar,
    layout.espacoPassar,
    estado?.pausado,
    estado?.pausa_manual,
    selecionado,
    aoPular,
    aoPausarRetomar,
    aoRemoverFila,
  ]);

  const aoDispararSpaces = useCallback(
    async (botao: BotaoBotoneira, aba: string) => {
      if (!exigirOperacao()) return;
      const chave = chaveBotao(aba, botao.codigo);
      const volume = layout.volumes[chave] ?? 100;
      const emLoop = layout.loops[chave] ?? false;
      let novo: EstadoMotor | null;
      try {
        novo = botao.pasta
          ? await motorDispararPasta(botao.codigo, volume, emLoop)
          : await motorBotoneira(botao.codigo, volume, emLoop);
      } catch (erro) {
        // C4: com backend, um disparo recusado (código desconhecido,
        // pasta vazia, sem permissão) mostra o erro real — nunca cai
        // no fallback de exemplo, que inseria um item fantasma sem
        // ficheiro na fila.
        setMensagem(`Não foi possível disparar "${botao.rotulo}": ${mensagemErro(erro)}`);
        return;
      }
      if (novo) {
        aplicarEstado(novo);
        botaoNoAr.current = { codigo: botao.codigo, rotulo: botao.rotulo };
        setMensagem(
          `"${botao.rotulo}" (${botao.codigo}) inserido a seguir ao item atual${emLoop ? " — em loop" : ""}.`,
        );
      } else {
        // Só sem backend (`null`): modo de exemplo. Com backend, os
        // erros lançam acima e nunca chegam aqui.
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

  /** Clique no botão "Pausa" dos Spaces (H1): insere uma pausa
   * manual no fim da fila (segura o ar até Pular). */
  const aoInserirPausaSpaces = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
      const novo = await motorInserirPausa();
      if (novo) {
        aplicarEstado(novo);
        setMensagem("Pausa manual inserida no fim da fila — segura a programação até ser pulada (Pular).");
      } else {
        setMensagem("Pausa manual inserida no fim da fila (modo de exemplo).");
      }
    } catch (erro) {
      setMensagem(`Não foi possível inserir a pausa: ${mensagemErro(erro)}`);
    }
  }, [aplicarEstado, exigirOperacao]);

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
        try {
          const novo = await motorDefinirVolumeAtual(volume);
          if (novo) aplicarEstado(novo);
        } catch (erro) {
          // C3: com backend, o erro real mostra-se.
          setMensagem(`Não foi possível aplicar o volume no ar: ${mensagemErro(erro)}`);
        }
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
        try {
          const novo = await motorDefinirRepetirAtual(emLoop);
          if (novo) aplicarEstado(novo);
        } catch (erro) {
          // C3: com backend, o erro real mostra-se.
          setMensagem(`Não foi possível aplicar o loop no ar: ${mensagemErro(erro)}`);
        }
      }
    },
    [estado?.atual?.titulo, aplicarEstado],
  );

  const aoRegistar = useCallback(async () => {
    if (!exigirOperacao()) return;
    const titulo = estado?.atual?.titulo ?? "Vinheta de hora — 08:00";
    try {
      const resultado = await registrarExecucao(titulo, "programado");
      setMensagem(
        resultado ??
          "Execução registada (modo de exemplo — log em memória só existe com o backend).",
      );
    } catch (erro) {
      // C3: com backend, o erro real mostra-se em vez de fingir
      // que a execução ficou registada.
      setMensagem(`Não foi possível registar a execução: ${mensagemErro(erro)}`);
      return;
    }
    atualizarEstado();
  }, [estado?.atual?.titulo, atualizarEstado, exigirOperacao]);

  /** Diálogo do Registrar (P0-7): o ficheiro ficou registado e
   * copiado para a Entrada; o diálogo já mostra o código atribuído
   * — aqui fica só a confirmação curta na barra de mensagens. */
  const aoRegistado = useCallback((resultado: ResultadoRegisto) => {
    setMensagem(
      resultado.jaRegistado
        ? `"${resultado.ficheiro}" já estava registado${resultado.codigo ? ` (código ${resultado.codigo})` : ""} — nada foi copiado outra vez.`
        : `"${resultado.ficheiro}" registado${resultado.codigo ? ` com o código ${resultado.codigo}` : " sem código"} e copiado para a Entrada.`,
    );
  }, []);

  const aoLigarAudio = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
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
    } catch (erro) {
      // C3: com backend, o erro real mostra-se.
      setMensagem(`Não foi possível ${audioLigado ? "parar" : "ligar"} o áudio: ${mensagemErro(erro)}`);
    }
  }, [audioLigado, exigirOperacao]);

  const aoRenderizarOffline = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
      const resultado = await motorRenderizarOffline(30, pastaRender);
      setMensagem(
        resultado
          ? `Render offline (30 s, sem hardware): ${resultado}`
          : "Render offline indisponível sem backend.",
      );
    } catch (erro) {
      setMensagem(`Não foi possível renderizar offline: ${mensagemErro(erro)}`);
    }
  }, [pastaRender, exigirOperacao]);

  const aoEscolherPastaMix = useCallback(async () => {
    try {
      const escolhida = await escolherPasta();
      if (escolhida) setPastaMix(escolhida);
    } catch (erro) {
      setMensagem(`Não foi possível escolher a pasta do mix: ${mensagemErro(erro)}`);
    }
  }, []);

  const aoEscolherPastaRender = useCallback(async () => {
    try {
      const escolhida = await escolherPasta();
      if (escolhida) setPastaRender(escolhida);
    } catch (erro) {
      setMensagem(`Não foi possível escolher a pasta do render: ${mensagemErro(erro)}`);
    }
  }, []);

  const aoGravarMix = useCallback(async () => {
    if (!exigirOperacao()) return;
    try {
      const resultado = await motorGravarMix(!gravandoMix, pastaMix, 900_000);
      if (resultado) {
        setGravandoMix((anterior) => !anterior);
        setMensagem(resultado);
      } else {
        setMensagem("Gravação do mix indisponível sem backend.");
      }
    } catch (erro) {
      setMensagem(`Não foi possível ${gravandoMix ? "parar" : "iniciar"} a gravação do mix: ${mensagemErro(erro)}`);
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
    try {
      if (caminhoMapa) await carregarMapa(caminhoMapa);
      if (pastaBase) {
        const lista = await listarPastas(pastaBase);
        if (lista) setPastas(lista);
      }
    } catch (erro) {
      setMensagem(`Não foi possível reiniciar a interface: ${mensagemErro(erro)}`);
      return;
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

  /** Move um painel para imediatamente antes de outro (largada do
   * arrasto pelo cabeçalho, item 3d). Só corre com o layout
   * destravado e fora do modo só de leitura — a largada verifica. */
  const moverPainelPara = useCallback((id: PainelId, antesDe: PainelId) => {
    if (id === antesDe) return;
    setLayout((anterior) => {
      const ordem = anterior.ordem.filter((p) => p !== id);
      const alvo = ordem.indexOf(antesDe);
      if (alvo < 0) return anterior;
      ordem.splice(alvo, 0, id);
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
            aoRemover={aoRemoverFila}
            selecionado={selecionado}
            aoSelecionar={setSelecionado}
            travado={layout.travado}
            somenteLeitura={somenteLeitura}
            modoExemplo={modoExemplo}
            preEscuta={preEscuta}
            aoPreEscutarFila={aoPreEscutarFila}
            aoPararPreEscuta={aoPararPreEscuta}
            aoMensagem={setMensagem}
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
            aoInserirPausa={aoInserirPausaSpaces}
          />
        );
      case "executados":
        return <BlocosExecutados logCsv={logCsv} />;
      case "pastas":
        return (
          <Pastas
            pastas={pastas}
            pastaBase={pastaBase}
            aoMensagem={setMensagem}
            pedidoFoco={pastasFoco}
            preEscuta={preEscuta}
            aoPreEscutar={aoPreEscutarFicheiro}
            aoPararPreEscuta={aoPararPreEscuta}
            somenteLeitura={somenteLeitura}
          />
        );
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
            <div className="pre-escuta-config">
              <h3>Pré-escuta (CUE)</h3>
              {(() => {
                const dispositivo = preEscuta?.dispositivo ?? null;
                if (!dispositivo) {
                  return (
                    <p className="aviso" role="status">
                      Pré-escuta não configurada: escolha o dispositivo
                      de pré-escuta abaixo.
                    </p>
                  );
                }
                if (dispositivoAr !== null && dispositivo === dispositivoAr) {
                  return (
                    <p className="aviso" role="status">
                      A pré-escuta está no mesmo dispositivo do ar —
                      escolha outro dispositivo para não ouvir a
                      pré-escuta no ar.
                    </p>
                  );
                }
                return null;
              })()}
              <label>
                Dispositivo de pré-escuta
                <select
                  value={preEscuta?.dispositivo ?? ""}
                  disabled={somenteLeitura}
                  title={
                    somenteLeitura
                      ? "Só leitura — inicie sessão como Operador ou Administrador para escolher o dispositivo de pré-escuta."
                      : "Dispositivo onde a pré-escuta sai (auscultadores ou segunda saída — nunca o dispositivo do ar)"
                  }
                  aria-label="Dispositivo de pré-escuta"
                  onChange={(e) =>
                    void aoMudarDispositivoPreEscuta(
                      e.target.value === "" ? null : e.target.value,
                    )
                  }
                >
                  <option value="">— por configurar —</option>
                  {(preEscuta?.dispositivo &&
                  !dispositivos.includes(preEscuta.dispositivo)
                    ? [...dispositivos, preEscuta.dispositivo]
                    : dispositivos
                  ).map((dispositivo) => (
                    <option key={dispositivo} value={dispositivo}>
                      {dispositivo}
                      {preEscuta?.dispositivo === dispositivo &&
                      !dispositivos.includes(dispositivo)
                        ? " (não encontrado)"
                        : ""}
                    </option>
                  ))}
                </select>
              </label>
              <p style={{ color: "var(--texto-fraco)", fontSize: 13 }}>
                A pré-escuta ouve sem ir ao ar, noutro dispositivo —
                é preciso uma segunda saída (ou auscultadores noutra
                saída). Dispositivo do ar:{" "}
                {dispositivoAr ?? "áudio desligado"}.
              </p>
              {preEscuta?.a_tocar && (
                <div className="pre-escuta-estado">
                  <span className="selo-cue">CUE</span>
                  <span>
                    A tocar na pré-escuta:{" "}
                    <b>{preEscuta.titulo ?? "Áudio"}</b> (
                    {formatarDuracaoMs(preEscuta.posicao_ms)} /{" "}
                    {formatarDuracaoMs(preEscuta.duracao_ms)})
                  </span>
                  <button
                    type="button"
                    className="botao"
                    onClick={() => void aoPararPreEscuta()}
                  >
                    Parar pré-escuta
                  </button>
                </div>
              )}
            </div>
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
          Play It! 0.2.0-beta.1 — motor ligado ao radio-core (PlayoutEngine +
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
        espacoPassar={layout.espacoPassar}
        aoMudarEspacoPassar={(ligado) =>
          setLayout((a) => ({ ...a, espacoPassar: ligado }))
        }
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
        aoRegistarFicheiro={() => setDialogoRegistarAberto(true)}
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

      {dialogoRegistarAberto && (
        <DialogoRegistar
          pastaBase={pastaBase}
          aoFechar={() => setDialogoRegistarAberto(false)}
          aoRegistado={aoRegistado}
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

      {entradaNovos && (
        <p className="aviso" role="status">
          Há ficheiro(s) novo(s) na Entrada já disponíveis no Gestor —
          os do mapa carregado entram na fila sozinhos (sem recarregar
          o mapa); para trazer os restantes, use «Actualizar fila».{" "}
          <button
            type="button"
            className="botao-mini"
            onClick={() => void aoAtualizarFila()}
            disabled={somenteLeitura}
            title={
              somenteLeitura
                ? "Só leitura — inicie sessão como Operador ou Administrador para actualizar a fila."
                : "Recarrega o mapa do dia para trazer os ficheiros novos para a fila actual (substitui a fila — pede confirmação com itens por tocar)"
            }
          >
            Actualizar fila
          </button>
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
              <div
                key={id}
                className={`painel-wrapper painel-wrapper--${id}${painelAlvo === id ? " painel-wrapper--alvo" : ""}`}
                onDragOver={(e) => {
                  if (painelArrastado.current === null || painelArrastado.current === id) return;
                  e.preventDefault();
                  if (painelAlvo !== id) setPainelAlvo(id);
                }}
                onDragLeave={() => {
                  if (painelAlvo === id) setPainelAlvo(null);
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  const arrastado = painelArrastado.current;
                  painelArrastado.current = null;
                  setPainelAlvo(null);
                  if (arrastado === null || arrastado === id) return;
                  if (layout.travado || somenteLeitura) return;
                  moverPainelPara(arrastado, id);
                }}
              >
                {!layout.travado && !somenteLeitura && (
                  <div
                    className="painel-controles"
                    aria-label={`Controles do painel ${rotulo}`}
                    draggable
                    title="Arrastar para reordenar o painel — largar sobre outro painel para ficar antes dele"
                    onDragStart={(e) => {
                      painelArrastado.current = id;
                      e.dataTransfer.effectAllowed = "move";
                      e.dataTransfer.setData("text/plain", id);
                    }}
                    onDragEnd={() => {
                      painelArrastado.current = null;
                      setPainelAlvo(null);
                    }}
                  >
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
        Play It! 0.2.0-beta.1 — motor ligado ao radio-core (PlayoutEngine +
        Symphonia, fallback ffmpeg para Opus/WMA) ·{" "}
        {infoCore || "radio-core: por ligar"} · Offline por defeito
      </footer>
    </div>
  );
}
