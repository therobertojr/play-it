// src/lib/tema.ts — Sistema de temas do Play It! (Material Design 3)
//
// A "pele" da suíte segue o Material Design 3 (m3.material.io):
// papéis de cor (primary, on-primary, primary-container, secondary,
// tertiary, surface, surface-container, surface-variant, on-surface,
// on-surface-variant, outline, error), escala tipográfica e formas
// consistentes. A lógica de playout continua a do estudo de
// automação (tudo numa só tela, No Ar + Próximo no topo, fila densa,
// log adjacente) — só a pele é Material.
//
// O tema é CLARO por omissão. O vermelho (error) fica reservado a
// "no ar"/erro e o verde (tertiary) a tocando/próximo/ok; o primary
// azul só marca seleção, foco e ações — nada de roxo/azul neon em
// tudo, nada de gradientes chamativos.
//
// O tema vive nas preferências de layout (`LayoutPrefs.tema` +
// `LayoutPrefs.temaPersonalizado`, em `src/lib/layout.ts`) e persiste
// nos mesmos dois sítios do layout: `localStorage`
// (chave `playit-layout-v1`) e o ficheiro `playit-layout.json` da
// pasta de configuração da app (comandos `ler_config_layout` /
// `guardar_config_layout`). Não há ficheiro próprio de tema: o tema
// viaja junto ao layout, que já tem o mecanismo de ficheiro.
//
// Aplicação: `aplicarTema()` escreve os papéis como variáveis CSS
// (`--md-primary`, …) e como variáveis de compatibilidade
// (`--fundo`, `--fundo-painel`, …) no `<html>`; todo o `styles.css`
// lê só variáveis, por isso a troca é imediata e sem recarregar.

export interface TemaCores {
  /** Primary — destaque, seleção, foco, botões preenchidos. */
  primary: string;
  /** On-primary — texto/ícone sobre o primary. */
  onPrimary: string;
  /** Primary-container — fundo tonal (abas ativas, destaques suaves). */
  primaryContainer: string;
  /** On-primary-container — texto sobre o primary-container. */
  onPrimaryContainer: string;
  /** Secondary — elementos secundários. */
  secondary: string;
  /** Tertiary — tocando / próximo / ok (verde). */
  tertiary: string;
  /** Surface — fundo da aplicação. */
  surface: string;
  /** Surface-container — fundo dos painéis (cards). */
  surfaceContainer: string;
  /** Surface-variant — fundo secundário (inputs, botões, barras). */
  surfaceVariant: string;
  /** On-surface — texto principal. */
  onSurface: string;
  /** On-surface-variant — texto secundário (hora, duração, rótulos). */
  onSurfaceVariant: string;
  /** Texto já tocado / desabilitado. */
  desativado: string;
  /** Outline — bordas e divisores (1 px). */
  outline: string;
  /** Error — "no ar" e erro, só para isto. */
  error: string;
}

export interface TemaEmbutido {
  id: string;
  rotulo: string;
  descricao: string;
  cores: TemaCores;
}

/** Claro — o tema por omissão (esquema claro Material). */
export const TEMA_CLARO: TemaCores = {
  primary: "#2563EB",
  onPrimary: "#FFFFFF",
  primaryContainer: "#DBEAFE",
  onPrimaryContainer: "#1E3A8A",
  secondary: "#475569",
  tertiary: "#15803D",
  surface: "#F2F3F5",
  surfaceContainer: "#FFFFFF",
  surfaceVariant: "#E8EAED",
  onSurface: "#1A1D21",
  onSurfaceVariant: "#5A636C",
  desativado: "#9AA3AB",
  outline: "#D9DEE3",
  error: "#DC2626",
};

export const TEMAS_EMBUTIDOS: TemaEmbutido[] = [
  {
    id: "claro",
    rotulo: "Claro",
    descricao: "Tema por omissão — fundo claro, painéis brancos.",
    cores: TEMA_CLARO,
  },
  {
    id: "escuro",
    rotulo: "Escuro",
    descricao: "Esquema escuro Material, para estúdio com pouca luz.",
    cores: {
      primary: "#8AB4F8",
      onPrimary: "#003A6B",
      primaryContainer: "#1D4ED8",
      onPrimaryContainer: "#DBEAFE",
      secondary: "#94A3B8",
      tertiary: "#4ADE80",
      surface: "#101214",
      surfaceContainer: "#171A1D",
      surfaceVariant: "#1E2226",
      onSurface: "#E8EAED",
      onSurfaceVariant: "#9AA0A6",
      desativado: "#6B7280",
      outline: "#2C3136",
      error: "#F87171",
    },
  },
  {
    id: "estudio",
    rotulo: "Estúdio",
    descricao: "Escuro azulado, pensado para o monitor do ar.",
    cores: {
      primary: "#38BDF8",
      onPrimary: "#082F49",
      primaryContainer: "#0C4A6E",
      onPrimaryContainer: "#E0F2FE",
      secondary: "#7DD3FC",
      tertiary: "#34D399",
      surface: "#0E1622",
      surfaceContainer: "#16222F",
      surfaceVariant: "#1B2A3A",
      onSurface: "#E6EDF3",
      onSurfaceVariant: "#93A5B5",
      desativado: "#64748B",
      outline: "#2A3B4D",
      error: "#F87171",
    },
  },
  {
    id: "alto-contraste",
    rotulo: "Alto contraste",
    descricao: "Texto preto sobre branco, bordas pretas — máxima legibilidade.",
    cores: {
      primary: "#0033CC",
      onPrimary: "#FFFFFF",
      primaryContainer: "#DBEAFE",
      onPrimaryContainer: "#002080",
      secondary: "#333333",
      tertiary: "#006600",
      surface: "#FFFFFF",
      surfaceContainer: "#FFFFFF",
      surfaceVariant: "#F2F2F2",
      onSurface: "#000000",
      onSurfaceVariant: "#333333",
      desativado: "#666666",
      outline: "#000000",
      error: "#CC0000",
    },
  },
];

export const TEMA_OMISSAO_ID = "claro";
export const TEMA_PERSONALIZADO_ID = "personalizado";

/** Cores de partida do tema personalizado: as do tema claro. */
export const TEMA_PERSONALIZADO_OMISSAO: TemaCores = { ...TEMA_CLARO };

/**
 * Papéis que o operador pode personalizar (o personalizador expõe
 * papéis Material, não cores avulsas sem nome). `on-primary` e
 * `on-primary-container` derivam-se do primary / primary-container
 * (ver `derivarOnCores`).
 */
export const CAMPOS_PERSONALIZAVEIS: Array<{
  chave: keyof TemaCores;
  rotulo: string;
  papel: string;
}> = [
  { chave: "primary", rotulo: "Destaque e botões", papel: "primary" },
  { chave: "primaryContainer", rotulo: "Fundo tonal (abas ativas)", papel: "primary-container" },
  { chave: "secondary", rotulo: "Secundário", papel: "secondary" },
  { chave: "tertiary", rotulo: "Tocando / próximo / ok", papel: "tertiary" },
  { chave: "surface", rotulo: "Fundo da aplicação", papel: "surface" },
  { chave: "surfaceContainer", rotulo: "Fundo dos painéis", papel: "surface-container" },
  { chave: "onSurface", rotulo: "Texto principal", papel: "on-surface" },
  { chave: "onSurfaceVariant", rotulo: "Texto secundário", papel: "on-surface-variant" },
  { chave: "outline", rotulo: "Bordas e divisores", papel: "outline" },
  { chave: "error", rotulo: '“No ar” / erro', papel: "error" },
];

const HEX_COR = /^#[0-9A-Fa-f]{6}$/;

export function corValida(valor: string): boolean {
  return HEX_COR.test(valor.trim());
}

/** Luminância relativa (0–1) para escolher texto claro/escuro sobre uma cor. */
function luminancia(hex: string): number {
  const r = parseInt(hex.slice(1, 3), 16) / 255;
  const g = parseInt(hex.slice(3, 5), 16) / 255;
  const b = parseInt(hex.slice(5, 7), 16) / 255;
  const canal = (c: number) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * canal(r) + 0.7152 * canal(g) + 0.0722 * canal(b);
}

/**
 * Deriva `on-primary` (branco ou quase-preto, pelo contraste com o
 * primary) e `on-primary-container` (o próprio primary, legível sobre
 * o container claro). Só se usa no tema personalizado; os embutidos
 * trazem os dois papéis explícitos.
 */
function derivarOnCores(cores: TemaCores): TemaCores {
  return {
    ...cores,
    onPrimary: luminancia(cores.primary) > 0.45 ? "#1A1D21" : "#FFFFFF",
    onPrimaryContainer: cores.primary,
  };
}

/** Valida/normaliza cores lidas de fora (nunca confiar no JSON). */
export function normalizarTemaCores(
  parcial: Partial<TemaCores> | undefined,
  omissao: TemaCores = TEMA_CLARO,
): TemaCores {
  const saida = { ...omissao };
  if (!parcial) return saida;
  (Object.keys(omissao) as Array<keyof TemaCores>).forEach((chave) => {
    const valor = parcial[chave];
    if (typeof valor === "string" && corValida(valor)) {
      saida[chave] = valor.trim().toUpperCase();
    }
  });
  return saida;
}

export function resolverTema(
  id: string,
  personalizado: TemaCores,
): TemaCores {
  if (id === TEMA_PERSONALIZADO_ID) return derivarOnCores(personalizado);
  return TEMAS_EMBUTIDOS.find((t) => t.id === id)?.cores ?? TEMA_CLARO;
}

/**
 * Aplica o tema: escreve os papéis Material (`--md-*`) e as
 * variáveis de compatibilidade (`--fundo`, `--fundo-painel`, …) no
 * `<html>`, marca `data-tema` e `color-scheme` (para controlos
 * nativos — scrollbars, inputs — seguirem o tema).
 */
export function aplicarTema(id: string, personalizado: TemaCores): void {
  if (typeof document === "undefined") return;
  const cores = resolverTema(id, personalizado);
  const raiz = document.documentElement;
  const mapa: Array<[string, string]> = [
    // Papéis Material.
    ["--md-primary", cores.primary],
    ["--md-on-primary", cores.onPrimary],
    ["--md-primary-container", cores.primaryContainer],
    ["--md-on-primary-container", cores.onPrimaryContainer],
    ["--md-secondary", cores.secondary],
    ["--md-tertiary", cores.tertiary],
    ["--md-surface", cores.surface],
    ["--md-surface-container", cores.surfaceContainer],
    ["--md-surface-variant", cores.surfaceVariant],
    ["--md-on-surface", cores.onSurface],
    ["--md-on-surface-variant", cores.onSurfaceVariant],
    ["--md-outline", cores.outline],
    ["--md-error", cores.error],
    // Compatibilidade (o CSS lê estes nomes).
    ["--fundo", cores.surface],
    ["--fundo-painel", cores.surfaceContainer],
    ["--fundo-painel-2", cores.surfaceVariant],
    ["--borda", cores.outline],
    ["--texto", cores.onSurface],
    ["--texto-fraco", cores.onSurfaceVariant],
    ["--texto-desativado", cores.desativado],
    ["--destaque", cores.primary],
    ["--no-ar", cores.error],
    ["--verde", cores.tertiary],
  ];
  for (const [variavel, valor] of mapa) {
    raiz.style.setProperty(variavel, valor);
  }
  raiz.setAttribute("data-tema", id);
  raiz.style.colorScheme =
    id === "claro" || id === "alto-contraste" ? "light" : "dark";
}

// ── Cores por tipo de item (§3.4 do estudo) ──────────────────────────
//
// Faixa lateral de 4 px + chip de texto com o código do tipo — nunca
// só cor, e nunca a linha inteira saturada. O tipo repete-se sempre
// em texto (MUS, COM, VIN, …) para daltonismo e monitores mal
// calibrados. As cores são fixas (não seguem o tema): são o código
// de tipos da emissora, e o chip usa fundo translúcido sobre a cor,
// por isso lê bem no claro e no escuro.

export interface TipoVisual {
  /** Cor da faixa lateral e do chip. */
  cor: string;
  /** Fundo subtil da linha (só no tema claro; no escuro é ignorado). */
  fundoClaro: string;
  /** Código curto do tipo, para o chip. */
  codigo: string;
  /** Rótulo completo. */
  rotulo: string;
}

export const TIPO_VISUAL: Record<string, TipoVisual> = {
  musica: { cor: "#D97706", fundoClaro: "#FFFBEB", codigo: "MUS", rotulo: "Música" },
  comercial: { cor: "#15803D", fundoClaro: "#F0FDF4", codigo: "COM", rotulo: "Comercial" },
  vinheta: { cor: "#2563EB", fundoClaro: "#EFF6FF", codigo: "VIN", rotulo: "Vinheta" },
  trilha: { cor: "#EA580C", fundoClaro: "#FFF7ED", codigo: "TRI", rotulo: "Trilha" },
  hora_certa: { cor: "#475569", fundoClaro: "#F8FAFC", codigo: "HC", rotulo: "Hora certa" },
  temperatura: { cor: "#0891B2", fundoClaro: "#ECFEFF", codigo: "TEMP", rotulo: "Temperatura" },
  texto: { cor: "#7C3AED", fundoClaro: "#F5F3FF", codigo: "TXT", rotulo: "Texto" },
  pausa: { cor: "#6B7280", fundoClaro: "#F9FAFB", codigo: "PAU", rotulo: "Pausa" },
  comando: { cor: "#6B7280", fundoClaro: "#F9FAFB", codigo: "CMD", rotulo: "Comando" },
  locucao: { cor: "#D97706", fundoClaro: "#FFFBEB", codigo: "LOC", rotulo: "Locução" },
  efeito: { cor: "#EA580C", fundoClaro: "#FFF7ED", codigo: "EFE", rotulo: "Efeito" },
};

export function visualDoTipo(tipo: string): TipoVisual {
  return TIPO_VISUAL[tipo] ?? { cor: "#6B7280", fundoClaro: "#F9FAFB", codigo: "???", rotulo: tipo };
}
