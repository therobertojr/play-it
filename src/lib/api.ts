// src/lib/api.ts — Chamadas ao backend Tauri (comandos finos).
//
// Regra do guia (§3.2): a UI só desenha estado; toda a lógica de rádio
// vive no radio-core e os comandos Tauri são finos (delegam ao core).
// Esta camada só empacota os `invoke`s. Se o backend não responder
// (por exemplo, a correr só com `npm run dev`, sem o Tauri), cada função
// devolve `null` e a UI usa os dados de exemplo de `src/lib/exemplo.ts`.
//
// Nomes dos comandos — têm de ser EXATAMENTE estes em src-tauri/src/lib.rs:
//   motor_carregar_mapa, motor_estado, motor_log_csv, motor_tocar,
//   motor_pausar, motor_retomar, motor_parar, motor_pular,
//   motor_limpar_fila, motor_adicionar_manual, motor_botoneria,
//   motor_mover_fila, motor_definir_volume_atual/fila,
//   motor_definir_repetir_atual/fila, motor_disparar_pasta,
//   listar_pastas, guardar_pastas, listar_icones,
//   ler_config_layout, guardar_config_layout,
//   motor_iniciar_audio, motor_parar_audio, motor_dispositivos,
//   motor_gravar_mix, motor_renderizar_offline,
//   carregar_mapa, registrar_execucao, versao_core,
//   listar_ficheiros_registados, guardar_registo_ficheiro,
//   remover_registo_ficheiro, importar_sidecars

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

/** Resumo de um item da fila / do ar (tal como vem do radio-core). */
export interface ResumoItem {
  titulo: string;
  codigo: string | null;
  tipo: string;
  origem: string;
  duracao_ms: number | null;
}

/** Estado do motor (serializado pelo radio-core, lido a ~1 Hz). */
export interface EstadoMotor {
  tocando: boolean;
  pausado: boolean;
  atual: ResumoItem | null;
  posicao_ms: number;
  restante_ms: number | null;
  proximo: ResumoItem | null;
  fila: ResumoItem[];
  silencio_ms: number;
  emergencia_ativa: boolean;
  total_log: number;
}

/** Carrega o mapa do dia no motor e devolve (estado, avisos do parser). */
export function motorCarregarMapa(
  caminhoMapa: string,
  pastaBase: string,
): Promise<[EstadoMotor, string[]] | null> {
  return invocar<[EstadoMotor, string[]]>("motor_carregar_mapa", {
    caminhoMapa,
    pastaBase,
  });
}

/** Estado atual do motor (No Ar, próximo, fila, silêncio, log). */
export function motorEstado(): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_estado");
}

/** Log de execução em CSV (fonte da verdade do Record It!). */
export function motorLogCsv(): Promise<string | null> {
  return invocar<string>("motor_log_csv");
}

export function motorTocar(): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_tocar");
}

export function motorPausar(): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_pausar");
}

export function motorRetomar(): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_retomar");
}

export function motorParar(): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_parar");
}

export function motorPular(): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_pular");
}

export function motorLimparFila(): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_limpar_fila");
}

/** Adiciona um item manual à fila (urgente = a seguir ao item atual). */
export function motorAdicionarManual(
  rotulo: string,
  tipo: string,
  origem: string,
  caminho: string | null,
  urgente: boolean,
): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_adicionar_manual", {
    rotulo,
    tipo,
    origem,
    caminho,
    urgente,
  });
}

/**
 * Dispara um código da botoneira/Spaces (VH, 55, VHTVP1, …).
 * `volume` (0–100) e `repetir` (loop) são os do botão que disparou.
 */
export function motorBotoneira(
  codigo: string,
  volume?: number,
  repetir?: boolean,
): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_botoneria", { codigo, volume, repetir });
}

/** Reordena a fila do motor (`de` → `para`, 0 = próximo a ir ao ar). */
export function motorMoverFila(de: number, para: number): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_mover_fila", { de, para });
}

/** Volume (0–100) do item no ar, aplicado já. */
export function motorDefinirVolumeAtual(volume: number): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_definir_volume_atual", { volume });
}

/** Volume (0–100) de um item da fila, por índice (0 = próximo). */
export function motorDefinirVolumeFila(indice: number, volume: number): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_definir_volume_fila", { indice, volume });
}

/** Liga/desliga o loop do item no ar. */
export function motorDefinirRepetirAtual(repetir: boolean): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_definir_repetir_atual", { repetir });
}

/** Liga/desliga o loop de um item da fila, por índice (0 = próximo). */
export function motorDefinirRepetirFila(indice: number, repetir: boolean): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_definir_repetir_fila", { indice, repetir });
}

/**
 * Dispara uma pasta registada no Gestor (atalho do Spaces criado a
 * partir de uma pasta): sorteia um ficheiro da pasta e insere-o a
 * seguir ao item atual.
 */
export function motorDispararPasta(
  codigo: string,
  volume: number,
  repetir: boolean,
): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_disparar_pasta", { codigo, volume, repetir });
}

/** Uma pasta de trabalho registada (Gestor / `pastas.json`). */
export interface PastaRegistada {
  codigo: string;
  nome: string;
  caminho: string;
  tipo: string;
  icone?: string | null;
  comando?: string | null;
}

/** Lista as pastas registadas (`pastas.json` na pasta base). */
export function listarPastas(pastaBase: string): Promise<PastaRegistada[] | null> {
  return invocar<PastaRegistada[]>("listar_pastas", { pastaBase });
}

/** Guarda as pastas registadas em `pastas.json` na pasta base. */
export function guardarPastas(
  pastaBase: string,
  pastas: PastaRegistada[],
): Promise<void> {
  return invocar<void>("guardar_pastas", { pastaBase, pastas }).then(() => undefined);
}

/** Ícones disponíveis na pasta `Icones` da pasta base. */
export function listarIcones(pastaBase: string): Promise<string[] | null> {
  return invocar<string[]>("listar_icones", { pastaBase });
}

/** Layout/preferências guardado no ficheiro local (`playit-layout.json`). */
export function lerConfigLayout(): Promise<string | null> {
  return invocar<string>("ler_config_layout");
}

/** Guarda o layout/preferências no ficheiro local. */
export function guardarConfigLayout(conteudo: string): Promise<void> {
  return invocar<void>("guardar_config_layout", { conteudo }).then(() => undefined);
}

/** Arranca a saída de áudio (cpal) e a thread produtora. */
export function motorIniciarAudio(): Promise<string | null> {
  return invocar<string>("motor_iniciar_audio");
}

/** Para a saída de áudio (motor, fila e log ficam intactos). */
export function motorPararAudio(): Promise<string | null> {
  return invocar<string>("motor_parar_audio");
}

/** Dispositivos de saída disponíveis (nomes do cpal). */
export function motorDispositivos(): Promise<string[] | null> {
  return invocar<string[]>("motor_dispositivos");
}

/** Liga/desliga a gravação do mix bus. `corteMs` em ms (900000 = 15 min). */
export function motorGravarMix(
  ligar: boolean,
  pasta: string,
  corteMs: number,
): Promise<string | null> {
  return invocar<string>("motor_gravar_mix", { ligar, pasta, corteMs });
}

/** Renderiza o motor, sem hardware, para um WAV. Devolve "caminho|sha256|duracao_ms". */
export function motorRenderizarOffline(
  segundos: number,
  pastaSaida: string,
): Promise<string | null> {
  return invocar<string>("motor_renderizar_offline", { segundos, pastaSaida });
}

/** Lê um mapa .txt com o parser do radio-core e devolve os itens legíveis. */
export function carregarMapa(caminho: string): Promise<string[] | null> {
  return invocar<string[]>("carregar_mapa", { caminho });
}

/** Regista uma execução manual no log do motor. */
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

// ─── Ficheiros registados (`registos.json`) ──────────────────────────
//
// O cadastro central de ficheiros (tipo, código único, validade).
// `valido_de`/`valido_ate` são segundos desde a época Unix (UTC);
// `null` = sem limite. Sem validade, o ficheiro veicula desde o
// registo e só para quando o código sai do mapa/grade.
//
// As leituras usam `invocar` (fora do Tauri devolvem `null` e a UI
// usa os dados de exemplo). As escritas usam `invoke` direto e
// propagam o erro do backend — ex.: código duplicado — para a UI
// mostrar a mensagem exata.

/** Um ficheiro registado, tal como vive em `registos.json`. */
export interface FicheiroRegistado {
  ficheiro: string;
  nome: string;
  /** "comercial" | "vinheta" | "locucao" | "musica" | "trilha" | "texto" */
  tipo: string;
  codigo?: string | null;
  sha256?: string | null;
  md5?: string | null;
  duracao_ms?: number | null;
  /** Segundos desde a época Unix (UTC). */
  registado_em: number;
  /** Segundos desde a época Unix (UTC); `null` = sem limite. */
  valido_de?: number | null;
  /** Segundos desde a época Unix (UTC); `null` = sem limite. */
  valido_ate?: number | null;
}

/** Todos os ficheiros registados (`registos.json` na pasta base). */
export function listarFicheirosRegistados(
  pastaBase: string,
): Promise<FicheiroRegistado[] | null> {
  return invocar<FicheiroRegistado[]>("listar_ficheiros_registados", { pastaBase });
}

/**
 * Guarda (cria ou atualiza) o registo de um ficheiro e devolve a
 * lista completa. O código é único por ficheiro (só os comerciais
 * partilham código, para o rodízio); um código já usado por outro
 * ficheiro é recusado com erro.
 */
export async function guardarRegistoFicheiro(
  pastaBase: string,
  registo: FicheiroRegistado,
): Promise<FicheiroRegistado[]> {
  return invoke<FicheiroRegistado[]>("guardar_registo_ficheiro", {
    pastaBase,
    registo,
  });
}

/**
 * Remove o registo de um ficheiro (só o cadastro — o ficheiro no
 * disco fica intacto) e devolve a lista completa.
 */
export async function removerRegistoFicheiro(
  pastaBase: string,
  ficheiro: string,
): Promise<FicheiroRegistado[]> {
  return invoke<FicheiroRegistado[]>("remover_registo_ficheiro", {
    pastaBase,
    ficheiro,
  });
}

/**
 * Importa os sidecars `<ficheiro>.registro.json` das pastas da rádio
 * para o registro central. Devolve quantos ficheiros foram
 * importados ou atualizados.
 */
export async function importarSidecars(pastaBase: string): Promise<number> {
  return invoke<number>("importar_sidecars", { pastaBase });
}
