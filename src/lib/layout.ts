// src/lib/layout.ts — Preferências de layout e da grade do Play It!
//
// Tudo o que o operador personaliza na UI vive aqui e persiste em dois
// sítios: `localStorage` (chave `playit-layout-v1`, sempre) e, quando
// há backend Tauri, no ficheiro `playit-layout.json` da pasta de
// configuração da app (ver `ler_config_layout` / `guardar_config_layout`
// em `api.ts`). O ficheiro é um espelho: se ele faltar ou estiver
// corrompido, o `localStorage` manda.

import { guardarConfigLayout } from "./api";
import {
  normalizarTemaCores,
  TEMA_OMISSAO_ID,
  TEMA_PERSONALIZADO_OMISSAO,
  type TemaCores,
} from "./tema";
import type { BotaoBotoneira } from "./exemplo";

export type PainelId =
  | "noar"
  | "fila"
  | "spaces"
  | "executados"
  | "pastas"
  | "gestor"
  | "audio";

export const PAINEIS: Array<{ id: PainelId; rotulo: string }> = [
  { id: "noar", rotulo: "No Ar" },
  { id: "fila", rotulo: "Fila" },
  { id: "spaces", rotulo: "Spaces" },
  { id: "executados", rotulo: "Blocos Executados" },
  { id: "pastas", rotulo: "Pastas" },
  { id: "gestor", rotulo: "Gestor" },
  { id: "audio", rotulo: "Áudio e testes" },
];

export interface LayoutPrefs {
  /** Ordem dos painéis na grade (de cima para baixo, esquerda→direita). */
  ordem: PainelId[];
  /** Painéis escondidos pelo operador. */
  ocultos: PainelId[];
  /** Com o layout travado, mover/ocultar painéis fica desabilitado. */
  travado: boolean;
  /** Quantos áudios já executados mostrar na Fila (0–20). */
  executadosVisiveis: number;
  /**
   * Espaço = Passar (P0-2): com `true` (omissão), a barra de espaços
   * avança para o próximo áudio; com `false`, o Espaço não faz nada
   * (o operador usa o botão Pular). Desliga-se no Menu da Toolbar.
   */
  espacoPassar: boolean;
  /**
   * Quantas horas no futuro mostrar na Fila (1–24). O controle
   * está escondido (AU-A12) até o motor indicar a hora de cada
   * item — o valor fica guardado para o agendador o voltar a usar.
   */
  horasFuturo: number;
  /** Volume por botão dos Spaces (chave `aba:código`, 0–100). */
  volumes: Record<string, number>;
  /** Loop por botão dos Spaces (chave `aba:código`). */
  loops: Record<string, boolean>;
  /** Botões dos Spaces criados no Gestor, por aba. */
  spacesExtras: Record<string, BotaoBotoneira[]>;
  /**
   * Tema da interface: id de um tema embutido (`claro`, `escuro`,
   * `estudio`, `alto-contraste`) ou `personalizado`. O tema claro é
   * a omissão. Viaja junto ao layout no mesmo ficheiro
   * (`playit-layout.json`) — ver `src/lib/tema.ts`.
   */
  tema: string;
  /** Cores do tema personalizado (só valem com `tema: "personalizado"`). */
  temaPersonalizado: TemaCores;
}

export const CHAVE_LAYOUT = "playit-layout-v1";

export const LAYOUT_OMISSAO: LayoutPrefs = {
  ordem: ["noar", "fila", "spaces", "executados", "pastas", "gestor", "audio"],
  ocultos: [],
  travado: false,
  executadosVisiveis: 5,
  espacoPassar: true,
  horasFuturo: 6,
  volumes: {},
  loops: {},
  spacesExtras: {},
  tema: TEMA_OMISSAO_ID,
  temaPersonalizado: { ...TEMA_PERSONALIZADO_OMISSAO },
};

function limitar(valor: number, minimo: number, maximo: number, omissao: number): number {
  if (!Number.isFinite(valor)) return omissao;
  return Math.min(maximo, Math.max(minimo, Math.round(valor)));
}

/** Valida/normaliza preferências lidas de fora (nunca confiar no JSON). */
export function normalizarLayout(parcial: Partial<LayoutPrefs>): LayoutPrefs {
  const ordemValida = (parcial.ordem ?? []).filter((id): id is PainelId =>
    PAINEIS.some((p) => p.id === id),
  );
  const ordem: PainelId[] = [
    ...ordemValida,
    ...LAYOUT_OMISSAO.ordem.filter((id) => !ordemValida.includes(id)),
  ];
  const ocultos = (parcial.ocultos ?? []).filter((id): id is PainelId =>
    PAINEIS.some((p) => p.id === id),
  );
  return {
    ordem,
    ocultos,
    travado: parcial.travado === true,
    executadosVisiveis: limitar(
      parcial.executadosVisiveis ?? LAYOUT_OMISSAO.executadosVisiveis,
      0,
      20,
      LAYOUT_OMISSAO.executadosVisiveis,
    ),
    espacoPassar: parcial.espacoPassar !== false,
    horasFuturo: limitar(
      parcial.horasFuturo ?? LAYOUT_OMISSAO.horasFuturo,
      1,
      24,
      LAYOUT_OMISSAO.horasFuturo,
    ),
    volumes: parcial.volumes ?? {},
    loops: parcial.loops ?? {},
    spacesExtras: parcial.spacesExtras ?? {},
    tema:
      typeof parcial.tema === "string" && parcial.tema.trim() !== ""
        ? parcial.tema
        : TEMA_OMISSAO_ID,
    temaPersonalizado: normalizarTemaCores(parcial.temaPersonalizado),
  };
}

export function carregarLayout(): LayoutPrefs {
  try {
    const guardado = window.localStorage.getItem(CHAVE_LAYOUT);
    if (!guardado) return { ...LAYOUT_OMISSAO };
    return normalizarLayout(JSON.parse(guardado) as Partial<LayoutPrefs>);
  } catch {
    return { ...LAYOUT_OMISSAO };
  }
}

/** Guarda em `localStorage` e, se houver backend, no ficheiro local. */
export function guardarLayout(prefs: LayoutPrefs): void {
  try {
    window.localStorage.setItem(CHAVE_LAYOUT, JSON.stringify(prefs));
  } catch {
    // Sem armazenamento local: as preferências vivem só nesta sessão.
  }
  void guardarConfigLayout(JSON.stringify(prefs, null, 2));
}

/** Chave de um botão dos Spaces nas preferências (`aba:código`). */
export function chaveBotao(aba: string, codigo: string): string {
  return `${aba}:${codigo}`;
}
