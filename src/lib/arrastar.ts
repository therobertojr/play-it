// src/lib/arrastar.ts — Payload único de arrasto para a fila.
//
// Itens 2 e 3 do feedback v0.1.0: a fila aceita largares (drop) de
// fora — o botão "Pausa" dos Spaces, uma pasta (larga um ficheiro
// resolvido dela) e um botão dos Spaces (larga o seu ficheiro
// resolvido). O arrasto interno da fila (reordenar) NÃO usa este
// payload — continua pelo índice guardado em `Fila.tsx` — e é por
// isso que a fila distingue os dois: com payload é largar externo,
// sem payload é reordenar.
//
// O payload viaja no `dataTransfer` com o tipo MIME
// `application/x-playit-item` (JSON). Escreve-se também um
// `text/plain` com um rótulo legível, para o arrasto funcionar em
// todos os navegadores e o operador ver o que está a arrastar.

/** Tipo MIME do payload de arrasto para a fila. */
export const MIME_ARRASTAR_ITEM = "application/x-playit-item";

/** Origem do item largado na fila. */
export type OrigemArrasto = "pausa" | "ficheiro" | "pasta" | "botao";

/**
 * Payload de arrasto para a fila. Só os campos da origem valem:
 * - `pausa`: nenhum campo (a pausa não tem ficheiro nem volume);
 * - `pasta`: `codigo` (+ `nome` para o rótulo) — o backend sorteia
 *   um ficheiro da pasta e insere-o na posição largada;
 * - `botao`: `codigo`, `volume`, `repetir` e, quando o botão é um
 *   atalho de pasta, `pasta` — o backend resolve o ficheiro do
 *   botão e insere-o na posição largada;
 * - `ficheiro`: `tipo`, `titulo`, `caminho`, `ganho` (0–100) e
 *   `repetir` — um ficheiro já resolvido, pronto a inserir.
 */
export interface PayloadArrasto {
  origem: OrigemArrasto;
  /** Código da pasta ou do botão (VH, 55, MUS_FM, …). */
  codigo?: string;
  /** Nome legível (pasta ou botão), para o rótulo do arrasto. */
  nome?: string;
  /** Código da pasta quando o botão é um atalho de pasta. */
  pasta?: string;
  /** Volume do botão (0–100). */
  volume?: number;
  /** Loop do botão. */
  repetir?: boolean;
  /** Tipo do ficheiro ("musica" | "comercial" | "vinheta" | …). */
  tipo?: string;
  /** Título do ficheiro a inserir. */
  titulo?: string;
  /** Caminho do ficheiro a inserir (ou null, sem áudio). */
  caminho?: string | null;
  /** Ganho do ficheiro em percentagem (0–100). */
  ganho?: number;
}

/** Rótulo legível do payload (para o `text/plain` do arrasto). */
function rotuloPayload(payload: PayloadArrasto): string {
  switch (payload.origem) {
    case "pausa":
      return "Pausa manual";
    case "pasta":
      return `Pasta ${payload.nome ?? payload.codigo ?? ""}`.trim();
    case "botao":
      return payload.nome ?? payload.codigo ?? "Botão dos Spaces";
    case "ficheiro":
      return payload.titulo ?? "Áudio";
  }
}

/**
 * Escreve o payload no `dataTransfer` (no `onDragStart` da origem).
 * `effectAllowed = "copy"`: largar na fila nunca remove a origem.
 */
export function escreverPayloadArrasto(
  dataTransfer: DataTransfer,
  payload: PayloadArrasto,
): void {
  dataTransfer.setData(MIME_ARRASTAR_ITEM, JSON.stringify(payload));
  dataTransfer.setData("text/plain", rotuloPayload(payload));
  dataTransfer.effectAllowed = "copy";
}

/**
 * Lê o payload do `dataTransfer` (no `onDrop` da fila). Devolve
 * `null` quando o arrasto não traz o nosso payload — é o caso do
 * reordenar interno da fila. Só é fiável no `drop`: no
 * `dragover`/`dragenter` os dados estão vazios na maior parte dos
 * navegadores — ver `temPayloadArrasto`.
 */
export function lerPayloadArrasto(
  dataTransfer: DataTransfer,
): PayloadArrasto | null {
  const texto = dataTransfer.getData(MIME_ARRASTAR_ITEM);
  if (!texto) return null;
  try {
    const payload: unknown = JSON.parse(texto);
    if (
      payload &&
      typeof payload === "object" &&
      "origem" in payload &&
      typeof (payload as { origem: unknown }).origem === "string"
    ) {
      return payload as PayloadArrasto;
    }
    return null;
  } catch {
    return null;
  }
}

/**
 * Verdadeiro quando o arrasto em curso traz o nosso payload — é o
 * que o `dragover`/`dragenter` da fila usa para mostrar o alvo do
 * largar. Os `types` do `dataTransfer` estão disponíveis durante
 * todo o arrasto, ao contrário dos dados (`getData`).
 */
export function temPayloadArrasto(dataTransfer: DataTransfer): boolean {
  return Array.from(dataTransfer.types).includes(MIME_ARRASTAR_ITEM);
}
