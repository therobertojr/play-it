// Gestor — cadastro de pastas de trabalho do Play It!
//
// É a nossa versão do utilitário de configuração de pastas dos sistemas
// de automação: regista as pastas do acervo (músicas, comerciais,
// vinhetas, trilhas, locuções, hora certa, textos, pausa,
// comando) com título, categoria, código e ícone, e cria o atalho para
// o painel Spaces num só passo — sem reiniciar o programa.
//
// Regras:
// - Só operadores com papel de administrador criam/editam/removem
//   pastas — o nível vem da sessão de login (`nivel`), nunca de um
//   interruptor na tela (o velho flag `admin` em localStorage era o
//   AU-A1: qualquer pessoa marcava a caixa e ficava administradora).
//   Sem sessão, ou com sessão de Operador/Visitante, o Gestor é só
//   de consulta; o backend recusa a escrita na mesma (o erro mostra-se
//   aqui em vez de deixar o operador pensar que guardou).
// - Remover só remove o cadastro: os ficheiros no disco ficam intactos.
// - O código é sugerido a partir do título e pode ser editado; vale a
//   mesma validação dos códigos personalizáveis (A–Z0–9, máx. 10,
//   sem colidir com códigos existentes) — com uma excepção (P0-8):
//   um código reservado é aceite quando corresponde à categoria da
//   pasta (Hora Certa → HC; vinhetas → VH/VHC); TEMP continua sempre
//   proibido.
// - Os ícones vêm da pasta `Icones` da pasta base da rádio — é preciso
//   criar a pasta e lá pôr os ficheiros de imagem (.png, .ico, .svg).
// - Persistência em `pastas.json` na pasta base, o mesmo ficheiro que
//   o Make It! lê (aba “Cadastro de pastas”).
//
// Comportamento de cada categoria no ar (ver `docs/EXECUCAO.md`):
// músicas/comerciais sorteiam ou resolvem por código; vinheta entra em
// rodízio; trilha fica em loop; hora certa procura o ficheiro HHMM da
// hora atual;
// texto é só leitura ao vivo; pausa e comando ainda não executam nada
// no motor — ficam registados para uso futuro.
//
// A categoria Temperatura foi descontinuada em 08/12/2026 (a emissora
// não usa leitura de temperatura): já não se pode criar nem escolher,
// e o código TEMP deixou de resolver. Pastas antigas com essa categoria
// continuam no cadastro marcadas como "Temperatura (descontinuada)" —
// os ficheiros no disco ficam intactos — mas já não vão ao ar; ao
// editar uma delas é preciso escolher uma categoria actual.

import { useEffect, useState } from "react";
import {
  estaNoTauri,
  escolherPasta,
  guardarRegistoFicheiro,
  importarSidecars,
  listarFicheirosRegistados,
  removerRegistoFicheiro,
  type FicheiroRegistado,
} from "../lib/api";
import { listarIcones } from "../lib/api";
import type { PastaRegistada } from "../lib/exemplo";
import Icone from "./Icone";
import GestaoOperadores from "./GestaoOperadores";

export interface CategoriaPasta {
  id: string;
  rotulo: string;
  cor: string;
  comportamento: string;
}

export const CATEGORIAS: CategoriaPasta[] = [
  { id: "musica", rotulo: "Músicas", cor: "musica", comportamento: "Sorteio da pasta na grade e no mapa." },
  { id: "comercial", rotulo: "Comerciais", cor: "comercial", comportamento: "Ficheiros registados por código numérico; vão ao ar pelo mapa." },
  { id: "texto", rotulo: "Textos", cor: "texto", comportamento: "Só .txt/.rtf — leitura ao vivo, sem áudio." },
  { id: "vinheta", rotulo: "Vinhetas", cor: "vinheta", comportamento: "Sorteio com rodízio (evita repetição)." },
  { id: "trilha", rotulo: "Trilhas", cor: "trilha", comportamento: "Fica em loop até o operador parar; botão dos Spaces entra em loop." },
  { id: "locucao", rotulo: "Locuções", cor: "musica", comportamento: "Locuções gravadas; no motor, por agora, comporta-se como música (sorteio)." },
  { id: "hora_certa", rotulo: "Hora certa", cor: "hora", comportamento: "Procura o ficheiro HHMM.mp3 da hora atual." },
  { id: "pausa", rotulo: "Pausa", cor: "efeito", comportamento: "Insere uma pausa no bloco, sem áudio. Sem ação no motor, por agora." },
  { id: "comando", rotulo: "Comando", cor: "efeito", comportamento: "Guarda uma linha de comando (ex.: SAT ON). Execução ainda não implementada." },
];

const RESERVADOS = ["VH", "VHC", "HC", "TEMP"];

/**
 * Códigos reservados que podem ser código de pasta quando correspondem
 * à categoria (P0-8, opção A). A definição canónica da regra vive em
 * `radio-core/src/codigos.rs`
 * (`codigo_reservado_permitido_para_categoria`); esta tabela
 * espelha-a — não há pacote TypeScript partilhado entre o Play It! e
 * o Make It!, por isso a regra vive duplicada nos dois (o Cadastro de
 * Pastas do Make It! tem a mesma tabela, com um comentário a apontar
 * para aqui). Sem a excepção, o Gestor recusava o código `HC` da
 * pasta padrão de Hora Certa que o próprio Play It! cria.
 */
const RESERVADOS_PERMITIDOS_POR_CATEGORIA: Record<string, string[]> = {
  hora_certa: ["HC"],
  vinheta: ["VH", "VHC"],
};

/** `true` se o código reservado pode ser o código de uma pasta desta
 * categoria (P0-8). `TEMP` nunca é permitido: a temperatura foi
 * descontinuada e nenhuma categoria actual o usa. */
function codigoReservadoPermitido(codigo: string, categoria?: string): boolean {
  if (!categoria) return false;
  return (RESERVADOS_PERMITIDOS_POR_CATEGORIA[categoria] ?? []).includes(codigo);
}

/**
 * Aviso na criação (AU-M35): estes tipos de pasta ainda não são
 * executados pelo motor — o operador tem de saber no momento em
 * que cria a pasta, não só quando dispara no ar e nada acontece.
 */
const AVISO_TIPO: Record<string, string> = {
  comando:
    "Atenção: pastas de comando ainda não são executadas pelo Play It! — a linha de comando fica só guardada (ex.: SAT ON não liga nada).",
  pausa:
    "Atenção: pastas de pausa ainda não inserem nenhuma pausa no ar — ficam só registadas.",
  locucao:
    "Atenção: locuções ainda não têm tipo próprio no motor — por agora comportam-se como músicas (sorteio).",
};

/** Rótulo de uma categoria na lista de pastas. Pastas antigas de
 * temperatura (categoria descontinuada em 08/12/2026) mostram-se
 * como tal — o cadastro fica, os ficheiros no disco ficam intactos,
 * mas a pasta já não vai ao ar. */
function rotuloCategoria(tipo: string): string {
  if (tipo === "temperatura") return "Temperatura (descontinuada)";
  return CATEGORIAS.find((c) => c.id === tipo)?.rotulo ?? tipo;
}

/** Tipos de ficheiro registado (os mesmos do cadastro central). */
const TIPOS_FICHEIRO: Array<{ id: string; rotulo: string }> = [
  { id: "comercial", rotulo: "Comercial" },
  { id: "vinheta", rotulo: "Vinheta" },
  { id: "locucao", rotulo: "Locução" },
  { id: "musica", rotulo: "Música" },
  { id: "trilha", rotulo: "Trilha" },
  { id: "texto", rotulo: "Texto" },
];

/** Rótulo legível do tipo (o backend guarda o id em minúsculas). */
export function rotuloTipoFicheiro(tipo: string): string {
  return TIPOS_FICHEIRO.find((t) => t.id === tipo)?.rotulo ?? tipo;
}

/** Ficheiros de exemplo, para quando a app corre sem Tauri. */
const FICHEIROS_EXEMPLO: FicheiroRegistado[] = [
  {
    ficheiro: "C:\\Radio\\Comerciais\\0055 - Cliente X.mp3",
    nome: "0055 - Cliente X.mp3",
    tipo: "comercial",
    codigo: "55",
    duracao_ms: 30000,
    registado_em: 1796265600,
    valido_de: 1796265600,
    valido_ate: 1798857600,
  },
  {
    ficheiro: "C:\\Radio\\Vinhetas\\verao-passagem1.mp3",
    nome: "verao-passagem1.mp3",
    tipo: "vinheta",
    codigo: "VHTVP1",
    duracao_ms: 5000,
    registado_em: 1796265600,
    valido_de: null,
    valido_ate: 1796352000,
  },
  {
    ficheiro: "C:\\Radio\\Musicas\\1234 - Musica FM.mp3",
    nome: "1234 - Musica FM.mp3",
    tipo: "musica",
    codigo: null,
    duracao_ms: 210000,
    registado_em: 1796265600,
    valido_de: null,
    valido_ate: null,
  },
];

/** Época (segundos) → valor para `<input type="datetime-local">` (hora local). */
function epochParaInput(epoch: number | null | undefined): string {
  if (epoch == null) return "";
  const d = new Date(epoch * 1000);
  const dois = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${dois(d.getMonth() + 1)}-${dois(d.getDate())}T${dois(d.getHours())}:${dois(d.getMinutes())}`;
}

/** Valor de `<input type="datetime-local">` (hora local) → época (segundos). */
function inputParaEpoch(valor: string): number | null {
  if (valor.trim() === "") return null;
  const ms = new Date(valor).getTime();
  return Number.isNaN(ms) ? null : Math.floor(ms / 1000);
}

/** Época (segundos) → "08/12/2026 06:00" (hora local). */
function formatarEpoch(epoch: number): string {
  return new Date(epoch * 1000).toLocaleString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** Estado da validade de um ficheiro registado, neste instante. */
function estadoValidade(f: FicheiroRegistado, agora: number): {
  estado: "sem" | "valido" | "expirado" | "futuro";
  texto: string;
} {
  if (f.valido_de == null && f.valido_ate == null) {
    return { estado: "sem", texto: "Sem validade — veicula desde o registo" };
  }
  if (f.valido_de != null && agora < f.valido_de) {
    return {
      estado: "futuro",
      texto: `Válido só a partir de ${formatarEpoch(f.valido_de)}`,
    };
  }
  if (f.valido_ate != null && agora > f.valido_ate) {
    return {
      estado: "expirado",
      texto: `Validade terminada em ${formatarEpoch(f.valido_ate)}`,
    };
  }
  if (f.valido_de != null && f.valido_ate != null) {
    return {
      estado: "valido",
      texto: `Válido de ${formatarEpoch(f.valido_de)} até ${formatarEpoch(f.valido_ate)}`,
    };
  }
  if (f.valido_de != null) {
    return { estado: "valido", texto: `Válido desde ${formatarEpoch(f.valido_de)} (sem data limite)` };
  }
  return {
    estado: "valido",
    texto: `Válido até ${formatarEpoch(f.valido_ate as number)}`,
  };
}

/** Sugestão de código a partir do título: maiúsculas, só A–Z0–9, máx. 10. */
export function sugerirCodigo(titulo: string): string {
  const limpo = titulo
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toUpperCase()
    .replace(/[^A-Z0-9]/g, "");
  return limpo.slice(0, 10) || "PASTA";
}

export function validarCodigo(
  codigo: string,
  pastas: PastaRegistada[],
  codigoAtual?: string,
  categoria?: string,
): string | null {
  const limpo = codigo.trim().toUpperCase();
  if (!/^[A-Z0-9]{1,10}$/.test(limpo)) {
    return "O código tem de ter 1 a 10 caracteres, só letras A–Z e números 0–9.";
  }
  if (
    codigoAtual !== limpo &&
    RESERVADOS.includes(limpo) &&
    !codigoReservadoPermitido(limpo, categoria)
  ) {
    return `O código ${limpo} é reservado (VH, VHC, HC, TEMP) — escolha outro.`;
  }
  if (
    codigoAtual !== limpo &&
    pastas.some((p) => p.codigo.toUpperCase() === limpo)
  ) {
    return `Já existe uma pasta com o código ${limpo}.`;
  }
  return null;
}

interface Propriedades {
  pastas: PastaRegistada[];
  aoMudarPastas: (pastas: PastaRegistada[]) => void;
  pastaBase: string;
  /** Incrementado quando a vigilância da Entrada indexa ficheiros
   * novos (AU-A11): o Gestor recarrega a lista de registados. */
  versaoEntrada: number;
  /**
   * Nível da sessão actual ("admin" | "operador" | "visitante" |
   * "" sem sessão). Só "admin" gere pastas, registos e operadores.
   */
  nivel: string;
  aoCriarAtalhoSpaces: (pasta: PastaRegistada) => void;
}

export default function Gestor({
  pastas,
  aoMudarPastas,
  pastaBase,
  versaoEntrada,
  nivel,
  aoCriarAtalhoSpaces,
}: Propriedades) {
  /** Só o administrador cria/edita/remove pastas e registos. */
  const podeGerir = nivel === "admin";
  const [titulo, setTitulo] = useState("");
  const [caminho, setCaminho] = useState("");
  const [categoria, setCategoria] = useState("musica");
  const [codigo, setCodigo] = useState("");
  const [codigoEditado, setCodigoEditado] = useState(false);
  const [icone, setIcone] = useState("");
  const [comando, setComando] = useState("");
  const [editando, setEditando] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [icones, setIcones] = useState<string[]>([]);
  const [info, setInfo] = useState<string | null>(null);

  useEffect(() => {
    if (!pastaBase.trim()) return;
    listarIcones(pastaBase).then((lista) => {
      if (lista) setIcones(lista);
    });
  }, [pastaBase]);

  const categoriaAtiva =
    CATEGORIAS.find((c) => c.id === categoria) ?? CATEGORIAS[0];

  function limparFormulario() {
    setTitulo("");
    setCaminho("");
    setCategoria("musica");
    setCodigo("");
    setCodigoEditado(false);
    setIcone("");
    setComando("");
    setEditando(null);
    setErro(null);
  }

  /** Seletor nativo de pastas (AU-A3): nada de caminhos digitados à mão. */
  async function aoEscolherCaminho() {
    if (!estaNoTauri()) {
      setErro("O seletor de pastas só funciona dentro da app Tauri.");
      return;
    }
    const escolhida = await escolherPasta();
    if (escolhida) setCaminho(escolhida);
  }

  function guardar() {
    setErro(null);
    setInfo(null);
    if (!titulo.trim() || !caminho.trim()) {
      setErro("Preencha o título e o caminho da pasta.");
      return;
    }
    // AU-M35: comando e pausa não executam nada no motor — o
    // operador confirma que sabe, no momento da criação.
    if (categoria === "comando" || categoria === "pausa") {
      if (
        !window.confirm(
          `${AVISO_TIPO[categoria]}\n\nRegistar a pasta na mesma?`,
        )
      ) {
        return;
      }
    }
    const codigoFinal = (codigoEditado ? codigo : sugerirCodigo(titulo))
      .trim()
      .toUpperCase();
    const problema = validarCodigo(codigoFinal, pastas, editando ?? undefined, categoria);
    if (problema) {
      setErro(problema);
      return;
    }
    const pasta: PastaRegistada = {
      codigo: codigoFinal,
      nome: titulo.trim(),
      caminho: caminho.trim(),
      tipo: categoria,
      icone: icone || null,
      comando: categoria === "comando" ? comando.trim() || null : null,
    };
    if (editando) {
      aoMudarPastas(pastas.map((p) => (p.codigo === editando ? pasta : p)));
      setInfo(`Pasta ${codigoFinal} atualizada.`);
    } else {
      aoMudarPastas([...pastas, pasta]);
      setInfo(`Pasta ${codigoFinal} registada. Já pode criar o atalho no Spaces.`);
    }
    limparFormulario();
  }

  function comecarEdicao(pasta: PastaRegistada) {
    setTitulo(pasta.nome);
    setCaminho(pasta.caminho);
    // Pasta antiga de temperatura (categoria descontinuada em
    // 08/12/2026): a edição obriga a escolher uma categoria actual.
    if (pasta.tipo === "temperatura") {
      setCategoria("musica");
      setInfo("A categoria Temperatura foi descontinuada em 08/12/2026 — escolha uma categoria actual para esta pasta.");
    } else {
      setCategoria(pasta.tipo);
    }
    setCodigo(pasta.codigo);
    setCodigoEditado(true);
    setIcone(pasta.icone ?? "");
    setComando(pasta.comando ?? "");
    setEditando(pasta.codigo);
    setErro(null);
    setInfo(null);
  }

  function remover(pasta: PastaRegistada) {
    if (
      !window.confirm(
        `Remover o cadastro da pasta "${pasta.nome}" (${pasta.codigo})?\n\nIsto só remove o cadastro — os ficheiros no disco ficam intactos.`,
      )
    ) {
      return;
    }
    aoMudarPastas(pastas.filter((p) => p.codigo !== pasta.codigo));
    setInfo(`Cadastro de ${pasta.codigo} removido. Os ficheiros no disco não foram apagados.`);
  }

  // ─── Ficheiros registados (`registos.json`) ────────────────────────
  // Tipo, código único e validade de cada ficheiro registado. Sem
  // validade, o ficheiro veicula desde o registo; com validade, o
  // motor não o veicula fora do intervalo (salta o item e regista
  // "fora da validade" no log). Só administradores editam/removem.
  const [ficheiros, setFicheiros] = useState<FicheiroRegistado[]>(FICHEIROS_EXEMPLO);
  const [ficheirosErro, setFicheirosErro] = useState<string | null>(null);
  const [ficheirosInfo, setFicheirosInfo] = useState<string | null>(null);
  const [editFicheiro, setEditFicheiro] = useState<FicheiroRegistado | null>(null);
  const [editTipo, setEditTipo] = useState("musica");
  const [editCodigo, setEditCodigo] = useState("");
  const [editValidoDe, setEditValidoDe] = useState("");
  const [editValidoAte, setEditValidoAte] = useState("");
  const [editSemValidade, setEditSemValidade] = useState(true);

  useEffect(() => {
    if (!estaNoTauri() || !pastaBase.trim()) return;
    listarFicheirosRegistados(pastaBase).then((lista) => {
      if (lista) setFicheiros(lista);
    });
  }, [pastaBase, versaoEntrada]);

  function carregarFicheiros() {
    if (!estaNoTauri() || !pastaBase.trim()) return;
    listarFicheirosRegistados(pastaBase).then((lista) => {
      if (lista) setFicheiros(lista);
    });
  }

  function comecarEdicaoFicheiro(f: FicheiroRegistado) {
    setEditFicheiro(f);
    setEditTipo(f.tipo);
    setEditCodigo(f.codigo ?? "");
    setEditValidoDe(epochParaInput(f.valido_de));
    setEditValidoAte(epochParaInput(f.valido_ate));
    setEditSemValidade(f.valido_de == null && f.valido_ate == null);
    setFicheirosErro(null);
    setFicheirosInfo(null);
  }

  function limparEdicaoFicheiro() {
    setEditFicheiro(null);
    setEditTipo("musica");
    setEditCodigo("");
    setEditValidoDe("");
    setEditValidoAte("");
    setEditSemValidade(true);
    setFicheirosErro(null);
  }

  async function guardarFicheiro() {
    if (!editFicheiro) return;
    setFicheirosErro(null);
    setFicheirosInfo(null);
    const codigo = editCodigo.trim().toUpperCase();
    if (codigo !== "" && !/^[A-Z0-9]{1,10}$/.test(codigo)) {
      setFicheirosErro("O código tem de ter 1 a 10 caracteres, só letras A–Z e números 0–9.");
      return;
    }
    const validoDe = editSemValidade ? null : inputParaEpoch(editValidoDe);
    const validoAte = editSemValidade ? null : inputParaEpoch(editValidoAte);
    if (!editSemValidade && editValidoDe.trim() !== "" && validoDe === null) {
      setFicheirosErro("A data de início da validade não é válida.");
      return;
    }
    if (!editSemValidade && editValidoAte.trim() !== "" && validoAte === null) {
      setFicheirosErro("A data de fim da validade não é válida.");
      return;
    }
    if (validoDe !== null && validoAte !== null && validoAte <= validoDe) {
      setFicheirosErro("A validade termina antes de começar: o fim tem de ser depois do início.");
      return;
    }
    const registo: FicheiroRegistado = {
      ...editFicheiro,
      tipo: editTipo,
      codigo: codigo === "" ? null : codigo,
      valido_de: validoDe,
      valido_ate: validoAte,
    };
    if (!estaNoTauri() || !pastaBase.trim()) {
      // Sem backend: só mostra o resultado (modo de exemplo).
      setFicheiros((antes) =>
        antes.map((f) => (f.ficheiro === editFicheiro.ficheiro ? registo : f)),
      );
      setFicheirosInfo(
        `Registo de "${registo.nome}" atualizado (modo de exemplo — sem Tauri não grava registos.json).`,
      );
      limparEdicaoFicheiro();
      return;
    }
    try {
      const lista = await guardarRegistoFicheiro(pastaBase, registo);
      setFicheiros(lista);
      setFicheirosInfo(`Registo de "${registo.nome}" atualizado em registos.json.`);
      limparEdicaoFicheiro();
    } catch (e) {
      setFicheirosErro(String(e));
    }
  }

  async function removerFicheiro(f: FicheiroRegistado) {
    if (
      !window.confirm(
        `Remover o registo de "${f.nome}"${f.codigo ? ` (código ${f.codigo})` : ""}?\n\nIsto só remove o cadastro — o ficheiro no disco fica intacto.`,
      )
    ) {
      return;
    }
    setFicheirosErro(null);
    setFicheirosInfo(null);
    if (!estaNoTauri() || !pastaBase.trim()) {
      setFicheiros((antes) => antes.filter((x) => x.ficheiro !== f.ficheiro));
      setFicheirosInfo(`Registo de "${f.nome}" removido (modo de exemplo).`);
      return;
    }
    try {
      const lista = await removerRegistoFicheiro(pastaBase, f.ficheiro);
      setFicheiros(lista);
      setFicheirosInfo(`Registo de "${f.nome}" removido. O ficheiro no disco não foi apagado.`);
    } catch (e) {
      setFicheirosErro(String(e));
    }
  }

  async function aoImportarSidecars() {
    setFicheirosErro(null);
    setFicheirosInfo(null);
    if (!estaNoTauri() || !pastaBase.trim()) {
      setFicheirosInfo("Importar sidecars só funciona dentro da app Tauri.");
      return;
    }
    try {
      const quantos = await importarSidecars(pastaBase);
      carregarFicheiros();
      setFicheirosInfo(
        quantos === 0
          ? "Nenhum sidecar novo para importar."
          : `${quantos} ficheiro(s) importado(s) dos sidecars para registos.json.`,
      );
    } catch (e) {
      setFicheirosErro(String(e));
    }
  }

  const agoraSegundos = Math.floor(Date.now() / 1000);

  return (
    <section className="painel" aria-label="Gestor de pastas">
      <h2>Gestor — pastas de trabalho</h2>

      {!podeGerir && (
        <p className="aviso" style={{ marginTop: 8 }}>
          {nivel === ""
            ? "Sem sessão — o Gestor é só de consulta. Inicie sessão como administrador para criar, editar ou remover pastas e gerir operadores."
            : "Só operadores com papel de administrador criam, editam ou removem pastas e gerem operadores. Inicie sessão como administrador para alterar isto."}
        </p>
      )}

      <fieldset disabled={!podeGerir} className="gestor-form">
        <div className="gestor-linha">
          <label>
            Título
            <input
              value={titulo}
              onChange={(e) => {
                setTitulo(e.target.value);
                if (!codigoEditado) setCodigo(sugerirCodigo(e.target.value));
              }}
              placeholder="Ex.: Vinhetas de Verão"
            />
          </label>
          <label>
            Código (campo “Registrar”)
            <input
              value={codigo}
              onChange={(e) => {
                setCodigo(e.target.value.toUpperCase());
                setCodigoEditado(true);
              }}
              placeholder="Sugerido a partir do título"
            />
          </label>
        </div>
        <div className="gestor-linha">
          <label style={{ flex: 1 }}>
            Diretório da pasta
            <input
              value={caminho}
              onChange={(e) => setCaminho(e.target.value)}
              placeholder="Ex.: C:\Radio\Vinhetas\Verao  ou  ~/Radio/Vinhetas/Verao"
            />
          </label>
          <button
            type="button"
            className="botao"
            onClick={aoEscolherCaminho}
            title="Escolher a pasta no seletor do sistema"
          >
            Escolher…
          </button>
        </div>
        <div className="gestor-linha">
          <label>
            Categoria
            <select value={categoria} onChange={(e) => setCategoria(e.target.value)}>
              {CATEGORIAS.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.rotulo}
                </option>
              ))}
            </select>
          </label>
          <label>
            Ícone
            <select value={icone} onChange={(e) => setIcone(e.target.value)}>
              <option value="">(sem ícone)</option>
              {icones.map((nome) => (
                <option key={nome} value={nome}>
                  {nome}
                </option>
              ))}
            </select>
          </label>
        </div>
        <p className="gestor-dica">{categoriaAtiva.comportamento}</p>
        {AVISO_TIPO[categoria] && (
          <p className="aviso" role="alert">
            {AVISO_TIPO[categoria]}
          </p>
        )}
        {categoria === "comando" && (
          <label>
            Linha de comando
            <input
              value={comando}
              onChange={(e) => setComando(e.target.value)}
              placeholder="Ex.: SAT ON"
            />
          </label>
        )}
        {icones.length === 0 && (
          <p className="gestor-dica">
            Sem pasta de ícones: crie uma pasta <code>Icones</code> dentro da
            pasta base da rádio ({pastaBase.trim() || "defina a pasta base no Make It! ou ao carregar o mapa"})
            e coloque lá os ficheiros de imagem (.png, .ico, .svg).
          </p>
        )}
        {erro && <p className="aviso">{erro}</p>}
        {info && (
          <p className="aviso" role="status" style={{ background: "color-mix(in srgb, var(--verde) 12%, transparent)", borderColor: "var(--verde)" }}>
            {info}
          </p>
        )}
        <div className="acoes">
          <button type="button" className="botao botao-primario" onClick={guardar}>
            {editando ? "Guardar alterações" : "Registar pasta"}
          </button>
          {editando && (
            <button type="button" className="botao" onClick={limparFormulario}>
              Cancelar edição
            </button>
          )}
        </div>
      </fieldset>

      <ul className="lista" style={{ marginTop: 12 }}>
        {pastas.map((pasta) => (
          <li key={pasta.codigo} className="pasta-item">
            <span>
              <b>{pasta.nome}</b>{" "}
              <small>
                ({pasta.codigo} · {rotuloCategoria(pasta.tipo)}
                {pasta.icone ? ` · ícone ${pasta.icone}` : ""})
              </small>
              <br />
              <code>{pasta.caminho}</code>
            </span>
            <span className="gestor-acoes">
              <button
                type="button"
                className="botao-mini"
                title="Criar atalho no Spaces — aparece logo no painel Spaces, sem reiniciar"
                onClick={() => aoCriarAtalhoSpaces(pasta)}
              >
                <Icone nome="arrow-right" /> Spaces
              </button>
              <button
                type="button"
                className="botao-mini"
                disabled={!podeGerir}
                onClick={() => comecarEdicao(pasta)}
              >
                Editar
              </button>
              <button
                type="button"
                className="botao-mini"
                disabled={!podeGerir}
                title="Remove só o cadastro — os ficheiros no disco ficam intactos"
                onClick={() => remover(pasta)}
              >
                Remover
              </button>
            </span>
          </li>
        ))}
      </ul>

      <h3 style={{ marginTop: 20 }}>Ficheiros registados</h3>
      <p className="gestor-dica">
        Cadastro central (<code>registos.json</code> na pasta base): tipo,
        código único e validade de cada ficheiro registado. Sem validade, o
        ficheiro veicula desde o registo e só para quando o código sai do
        mapa/grade; com validade, o motor não o veicula fora do intervalo —
        salta o item e regista “fora da validade” no log, sem parar o ar.
        Os comerciais podem partilhar código (rodízio de spots do mesmo
        cliente); os outros tipos não.
      </p>
      {!estaNoTauri() && (
        <p className="aviso">
          A correr no navegador (sem Tauri): a lista abaixo é de exemplo. A
          leitura e a gravação em <code>registos.json</code> só funcionam
          dentro da app Tauri.
        </p>
      )}
      {ficheirosErro && <p className="aviso">{ficheirosErro}</p>}
      {ficheirosInfo && (
        <p className="aviso" role="status" style={{ background: "color-mix(in srgb, var(--verde) 12%, transparent)", borderColor: "var(--verde)" }}>
          {ficheirosInfo}
        </p>
      )}
      <div className="acoes" style={{ marginBottom: 8 }}>
        <button type="button" className="botao" disabled={!podeGerir} onClick={aoImportarSidecars}>
          <Icone nome="refresh" />Importar sidecars
        </button>
      </div>
      <ul className="lista">
        {ficheiros.length === 0 && (
          <li>
            <span>Nenhum ficheiro registado. Registe um áudio (botão direito
            → “Registrar no Play It!”) ou importe os sidecars antigos.</span>
          </li>
        )}
        {ficheiros.map((f) => {
          const validade = estadoValidade(f, agoraSegundos);
          return (
            <li key={f.ficheiro} className="pasta-item">
              <span>
                <b>{f.nome}</b>{" "}
                <small>
                  ({rotuloTipoFicheiro(f.tipo)}
                  {f.codigo ? ` · código ${f.codigo}` : " · sem código"})
                </small>
                <br />
                <small>{validade.texto}</small>
                {validade.estado === "expirado" && (
                  <small> — <b>fora da validade (não vai ao ar)</b></small>
                )}
                {validade.estado === "futuro" && (
                  <small> — <b>ainda não válido</b></small>
                )}
                <br />
                <code>{f.ficheiro}</code>
              </span>
              <span className="gestor-acoes">
                <button
                  type="button"
                  className="botao-mini"
                  disabled={!podeGerir}
                  onClick={() => comecarEdicaoFicheiro(f)}
                >
                  Editar
                </button>
                <button
                  type="button"
                  className="botao-mini"
                  disabled={!podeGerir}
                  title="Remove só o cadastro — o ficheiro no disco fica intacto"
                  onClick={() => removerFicheiro(f)}
                >
                  Remover
                </button>
              </span>
            </li>
          );
        })}
      </ul>

      {editFicheiro && (
        <fieldset disabled={!podeGerir} className="gestor-form" style={{ marginTop: 12 }}>
          <h3>Editar registo — {editFicheiro.nome}</h3>
          <div className="gestor-linha">
            <label>
              Tipo
              <select value={editTipo} onChange={(e) => setEditTipo(e.target.value)}>
                {TIPOS_FICHEIRO.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.rotulo}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Código único
              <input
                value={editCodigo}
                onChange={(e) => setEditCodigo(e.target.value.toUpperCase())}
                placeholder="Ex.: 55 ou VHTVP1"
                maxLength={10}
              />
            </label>
          </div>
          <label className="gestor-admin">
            <input
              type="checkbox"
              checked={editSemValidade}
              onChange={(e) => setEditSemValidade(e.target.checked)}
            />
            Sem validade — veicula desde o registo
          </label>
          {!editSemValidade && (
            <div className="gestor-linha">
              <label>
                Válido de (data e hora)
                <input
                  type="datetime-local"
                  value={editValidoDe}
                  onChange={(e) => setEditValidoDe(e.target.value)}
                />
              </label>
              <label>
                Válido até (data e hora)
                <input
                  type="datetime-local"
                  value={editValidoAte}
                  onChange={(e) => setEditValidoAte(e.target.value)}
                />
              </label>
            </div>
          )}
          <p className="gestor-dica">
            O código é único por ficheiro: se já pertencer a outro ficheiro
            (que não seja um comercial em rodízio com este), o registo é
            recusado. Deixe o código vazio para o ficheiro se resolver pela
            pasta, por sorteio.
          </p>
          <div className="acoes">
            <button type="button" className="botao botao-primario" onClick={guardarFicheiro}>
              Guardar registo
            </button>
            <button type="button" className="botao" onClick={limparEdicaoFicheiro}>
              Cancelar
            </button>
          </div>
        </fieldset>
      )}

      {podeGerir && <GestaoOperadores />}
    </section>
  );
}
