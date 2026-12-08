// src/lib/api.ts — Chamadas ao backend Tauri (comandos finos).
//
// Regra do guia (§3.2): a UI só desenha estado; toda a lógica de rádio
// vive no radio-core e os comandos Tauri são finos (delegam ao core).
// Esta camada só empacota os `invoke`s. Se o backend não responder
// (por exemplo, a correr só com `npm run dev`, sem o Tauri), cada função
// devolve `null` e a UI usa os dados de exemplo de `src/lib/exemplo.ts`.
//
// Nomes dos comandos — têm de ser EXATAMENTE estes em src-tauri/src/lib.rs:
//   carregar_mapa, fila_adicionar, fila_pular, fila_limpar, obter_fila,
//   registrar_execucao, versao_core

import { invoke } from "@tauri-apps/api/core";

/** Verdadeiro quando o JS está a correr dentro da janela Tauri. */
export function estaNoTauri(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

async function invocar<T>(comando: string, args?: Record<string, unknown>): Promise<T | null> {
  if (!estaNoTauri()) return null;
  try {
    return await invoke<T>(comando, args);
  } catch (erro) {
    console.warn(`Comando Tauri "${comando}" falhou; a usar dados de exemplo:`, erro);
    return null;
  }
}

/** Lê um mapa .txt com o parser do radio-core e devolve os itens legíveis. */
export function carregarMapa(caminho: string): Promise<string[] | null> {
  return invocar<string[]>("carregar_mapa", { caminho });
}

/** Adiciona um item à fila (tipo: musica | comercial | vinheta | hora_certa | texto). */
export function filaAdicionar(
  rotulo: string,
  tipo: string,
  origem: string,
): Promise<string[] | null> {
  return invocar<string[]>("fila_adicionar", { rotulo, tipo, origem });
}

/** Pula o item atual da fila e devolve a fila restante. */
export function filaPular(): Promise<string[] | null> {
  return invocar<string[]>("fila_pular");
}

/** Limpa a fila toda. */
export function filaLimpar(): Promise<string[] | null> {
  return invocar<string[]>("fila_limpar");
}

/** Devolve a fila atual como strings legíveis. */
export function obterFila(): Promise<string[] | null> {
  return invocar<string[]>("obter_fila");
}

/** Regista uma execução no log (esqueleto: grava PlayLogEntry em memória). */
export function registrarExecucao(
  descricao: string,
  origem: string,
  operador: string,
): Promise<string | null> {
  return invocar<string>("registrar_execucao", { descricao, origem, operador });
}

/** Versão/origem do radio-core ligado a este build. */
export function versaoCore(): Promise<string | null> {
  return invocar<string>("versao_core");
}
