// src/lib/exemplo.ts — Dados de exemplo (fallback).
//
// Usados quando o backend Tauri não responde — por exemplo, ao correr a UI
// só com `npm run dev`, ou antes de o radio-core estar ligado.
// NUNCA são dados reais da emissora: são os códigos do mapa de exemplo do
// mapa de exemplo 06:00–08:00 e nomes genéricos.

export interface ItemFila {
  hora: string;
  tipo: "musica" | "comercial" | "vinheta" | "hora_certa" | "texto" | "pausa";
  titulo: string;
  detalhe: string;
  /** Item com ficheiro em falta / erro — mostra-se riscado, a vermelho, com ✕. */
  erro?: boolean;
  /** Marcador sem ficheiro (H17): item da programação cujo ficheiro
   * ainda não foi registado — fica na fila "por resolver" até o
   * ficheiro chegar; mostra-se com selo próprio, sem riscar. */
  porResolver?: boolean;
  /** Caminho do ficheiro de áudio (P0-6 — pré-escuta da linha);
   * ausente/`null` = pausa, texto ou item sem ficheiro. */
  caminho?: string | null;
}

export const NO_AR_EXEMPLO = {
  titulo: "Vinheta de hora — 08:00",
  artista: "Vinheta (VH) · Bloco das 08:00",
  decorrido: "00:04",
  restante: "00:06",
  duracaoSegundos: 10,
  decorridoSegundos: 4,
  proxima: "Comercial 0023 — Cliente Exemplo (spot 23)",
};

export const FILA_EXEMPLO: ItemFila[] = [
  { hora: "08:00", tipo: "vinheta", titulo: "VH — Vinheta de hora", detalhe: "Vinhetas/" },
  { hora: "08:00", tipo: "comercial", titulo: "Comercial 0023", detalhe: "Comerciais/ · código 23" },
  { hora: "08:00", tipo: "comercial", titulo: "Comercial 0062", detalhe: "Comerciais/ · código 62" },
  { hora: "08:00", tipo: "comercial", titulo: "Comercial 0012", detalhe: "Comerciais/ · código 12" },
  { hora: "08:00", tipo: "comercial", titulo: "Comercial 0042", detalhe: "Comerciais/ · código 42" },
  { hora: "08:00", tipo: "comercial", titulo: "Comercial 0055", detalhe: "Comerciais/ · código 55" },
  { hora: "08:00", tipo: "vinheta", titulo: "VHC — Vinheta de hora certa", detalhe: "Vinhetas/" },
  { hora: "08:00", tipo: "hora_certa", titulo: "HC — Hora certa (08:00)", detalhe: "HoraCerta/ · voz 08 + 00" },
  { hora: "08:05", tipo: "musica", titulo: "Música 1234 — Artista Exemplo", detalhe: "Musicas_FM/ · MUS:1234" },
  { hora: "08:09", tipo: "musica", titulo: "Música 0871 — Artista Exemplo", detalhe: "Musicas_FM/ · MUS:0871" },
];

export interface BotaoBotoneira {
  rotulo: string;
  detalhe: string;
  cor: string;
  /** Código que o botão dispara no motor (VH, 55, VHTVP1, …). */
  codigo: string;
  /**
   * Quando definido, o botão é um atalho de pasta criado no Gestor:
   * dispara a pasta com este código (`motor_disparar_pasta`) em vez
   * de um código do mapa.
   */
  pasta?: string;
}

export const SPACES_EXEMPLO: Record<string, BotaoBotoneira[]> = {
  Vinhetas: [
    { rotulo: "VH — Hora", detalhe: "Vinheta", cor: "vinheta", codigo: "VH" },
    { rotulo: "VHC — Hora certa", detalhe: "Vinheta", cor: "vinheta", codigo: "VHC" },
    { rotulo: "Abertura jornal", detalhe: "Vinheta", cor: "vinheta", codigo: "VH" },
    { rotulo: "Encerramento", detalhe: "Vinheta", cor: "vinheta", codigo: "VH" },
  ],
  Comerciais: [
    { rotulo: "Spot 0023", detalhe: "Comercial", cor: "comercial", codigo: "23" },
    { rotulo: "Spot 0055", detalhe: "Comercial", cor: "comercial", codigo: "55" },
    { rotulo: "Spot 0062", detalhe: "Comercial", cor: "comercial", codigo: "62" },
  ],
  Efeitos: [
    { rotulo: "Aplausos", detalhe: "Efeito", cor: "efeito", codigo: "VH" },
    { rotulo: "Sirene", detalhe: "Efeito", cor: "efeito", codigo: "VH" },
    { rotulo: "Risadas", detalhe: "Efeito", cor: "efeito", codigo: "VH" },
  ],
  "Hora certa": [
    { rotulo: "Hora certa", detalhe: "HC", cor: "hora", codigo: "HC" },
  ],
};

export interface BlocoExecutado {
  hora: string;
  tipo: ItemFila["tipo"];
  titulo: string;
  origem: "programado" | "manual" | "excluído";
}

export const EXECUTADOS_EXEMPLO: BlocoExecutado[] = [
  { hora: "06:00", tipo: "vinheta", titulo: "VH — Vinheta de hora", origem: "programado" },
  { hora: "06:00", tipo: "comercial", titulo: "Comercial 0055", origem: "programado" },
  { hora: "06:00", tipo: "comercial", titulo: "Comercial 0023", origem: "programado" },
  { hora: "06:15", tipo: "hora_certa", titulo: "HC — Hora certa (06:15)", origem: "programado" },
  { hora: "07:02", tipo: "vinheta", titulo: "Vinheta de aniversário", origem: "manual" },
  { hora: "07:30", tipo: "comercial", titulo: "Comercial 0045", origem: "excluído" },
];

export interface PastaRegistada {
  codigo: string;
  nome: string;
  caminho: string;
  tipo: string;
  /** Nome do ícone escolhido na pasta `Icones` (opcional). */
  icone?: string | null;
  /** Linha de comando (só para pastas do tipo `comando`). */
  comando?: string | null;
}

export const PASTAS_EXEMPLO: PastaRegistada[] = [
  { codigo: "MUS_FM", nome: "Músicas FM", caminho: "~/Radio/Musicas_FM/", tipo: "música" },
  { codigo: "VIN", nome: "Vinhetas", caminho: "~/Radio/Vinhetas/", tipo: "vinheta" },
  { codigo: "COM", nome: "Comerciais", caminho: "~/Radio/Comerciais/", tipo: "comercial" },
  { codigo: "TRI", nome: "Trilhas", caminho: "~/Radio/Trilhas/", tipo: "trilha" },
  { codigo: "HC", nome: "Hora certa", caminho: "~/Radio/HoraCerta/", tipo: "hora certa" },
  { codigo: "TXT", nome: "Textos ao vivo", caminho: "~/Radio/Textos/", tipo: "texto" },
];
