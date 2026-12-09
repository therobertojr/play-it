// src/lib/api.ts — Chamadas ao backend Tauri (comandos finos).
//
// Regra do guia (§3.2): a UI só desenha estado; toda a lógica de rádio
// vive no radio-core e os comandos Tauri são finos (delegam ao core).
// Esta camada só empacota os `invoke`s. Sem backend Tauri (por
// exemplo, a correr só com `npm run dev`), cada função devolve
// `null` e a UI usa os dados de exemplo de `src/lib/exemplo.ts`.
// COM backend, o erro do backend propaga-se (a função lança) — a UI
// mostra o erro real e nunca finge que a acção resultou (C3): `null`
// só significa "sem backend", nunca "o backend recusou".
//
// Nomes dos comandos — têm de ser EXATAMENTE estes em src-tauri/src/lib.rs:
//   motor_carregar_mapa, motor_carregar_grade, motor_verificar_agendador,
//   motor_estado, motor_log_csv, motor_tocar,
//   motor_pausar, motor_retomar, motor_parar, motor_pular,
//   motor_limpar_fila, motor_adicionar_manual, motor_inserir_pausa,
//   motor_inserir_pausa_em, motor_inserir_item_em, motor_botoneria,
//   motor_botoneria_em, motor_mover_fila, motor_remover_da_fila,
//   motor_definir_volume_atual/fila,
//   motor_definir_repetir_atual/fila, motor_disparar_pasta,
//   motor_disparar_pasta_em,
//   escolher_mapa, escolher_pasta, sugerir_mapa_do_dia,
//   pasta_base_por_omissao, preparar_base,
//   ler_preferencias, guardar_preferencias,
//   listar_pastas, guardar_pastas, listar_icones, listar_ficheiros_pasta,
//   ler_config_layout, guardar_config_layout,
//   motor_iniciar_audio, motor_parar_audio, motor_dispositivos,
//   motor_dispositivo_ar, motor_gravar_mix, motor_renderizar_offline,
//   pre_escutar, parar_pre_escuta, estado_pre_escuta,
//   definir_dispositivo_pre_escuta,
//   carregar_mapa, registrar_execucao, versao_core,
//   listar_ficheiros_registados, guardar_registo_ficheiro,
//   remover_registo_ficheiro, importar_sidecars,
//   escolher_ficheiro_registar, proximo_codigo_registar,
//   registar_ficheiro_dialogo,
//   iniciar_sessao_operador, encerrar_sessao_operador, sessao_operador,
//   listar_operadores, alterar_senha_operador,
//   criar_operador, repor_senha_operador, desativar_operador,
//   ativar_operador

import { invoke } from "@tauri-apps/api/core";

/** Verdadeiro quando o JS está a correr dentro da janela Tauri. */
export function estaNoTauri(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

/**
 * Chama um comando Tauri. Sem backend devolve `null` (modo de
 * exemplo); com backend, o erro do comando propaga-se para quem
 * chama mostrar o erro real — nunca se devolve `null` a fingir
 * que correu bem (C3).
 */
async function invocar<T>(comando: string, args?: Record<string, unknown>): Promise<T | null> {
  if (!estaNoTauri()) return null;
  return invoke<T>(comando, args);
}

/** Mensagem legível de um erro lançado por um comando Tauri (ou outro). */
export function mensagemErro(erro: unknown): string {
  if (erro instanceof Error) return erro.message;
  if (typeof erro === "string") return erro;
  return String(erro);
}

/** Resumo de um item da fila / do ar (tal como vem do radio-core). */
export interface ResumoItem {
  titulo: string;
  codigo: string | null;
  tipo: string;
  origem: string;
  duracao_ms: number | null;
  /** Caminho do ficheiro de áudio (P0-6 — pré-escuta da fila);
   * `null` = pausa, texto ou item sem ficheiro. */
  caminho?: string | null;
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
  /** `true` quando o motor está parado numa pausa manual (item 2 do
   * feedback v0.1.0): o ar segura em silêncio até a pausa ser pulada.
   * Opcional por compatibilidade — o radio-core já o serializa. */
  pausa_manual?: boolean;
  /** ID do bloco operacional que cobre a hora atual, quando há agenda. */
  bloco_atual?: string | null;
  /** Avisos do agendador para a UI (últimos 8). */
  avisos_agenda?: string[];
}

/** Estado do agendador (ver `motor_verificar_agendador`). */
export interface EstadoAgendador {
  estado: EstadoMotor;
  repostos: number;
  trocarDia: boolean;
  mapaSugerido: string | null;
}

/** Carrega o mapa do dia no motor e devolve (estado, avisos do parser).
 * H18: o portão é sempre verificado no backend (sessão com
 * CarregarMapaDia) — não há parâmetro `automatico` a desligá-lo. */
export function motorCarregarMapa(
  caminhoMapa: string,
  pastaBase: string,
): Promise<[EstadoMotor, string[]] | null> {
  return invocar<[EstadoMotor, string[]]>("motor_carregar_mapa", {
    caminhoMapa,
    pastaBase,
  });
}

/**
 * Carrega o mapa do dia actual pela via do SISTEMA (O3-N1): é o
 * arranque e a virada do dia. NÃO exige sessão de operador e NÃO
 * aceita um caminho arbitrário — o backend carrega o mapa do dia
 * actual e preserva os itens manuais/pausas (O1-N1). Devolve
 * (estado, avisos, caminho efectivo do mapa carregado).
 */
export function motorCarregarMapaDoDiaSistema(
  pastaBase: string,
): Promise<[EstadoMotor, string[], string] | null> {
  return invocar<[EstadoMotor, string[], string]>(
    "motor_carregar_mapa_do_dia_sistema",
    { pastaBase },
  );
}

/**
 * Avalia o relógio operacional (~1×/s) e repõe a grade quando a fila
 * está curta (no máximo 1×/30 s). `trocarDia` a `true` com
 * `mapaSugerido` significa que a agenda é de outro dia e o bloco
 * noturno já terminou: a UI deve carregar o mapa do dia seguinte.
 */
export function motorVerificarAgendador(): Promise<EstadoAgendador | null> {
  return invocar<EstadoAgendador>("motor_verificar_agendador");
}

/** Carrega uma grade musical (.txt com linhas BLOCO) no motor.
 * H18: o portão é sempre verificado no backend, como no mapa. */
export function motorCarregarGrade(
  caminhoGrade: string,
  pastaBase: string,
): Promise<[EstadoMotor, string[], number] | null> {
  return invocar<[EstadoMotor, string[], number]>("motor_carregar_grade", {
    caminhoGrade,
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

/**
 * Larga um botão dos Spaces na fila, na posição `indice` (0 = a
 * seguir ao item atual): resolve o código para ficheiro como
 * `motorBotoneira` e insere-o na posição largada.
 */
export function motorBotoneiraEm(
  codigo: string,
  volume: number,
  repetir: boolean,
  indice: number,
): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_botoneria_em", {
    codigo,
    volume,
    repetir,
    indice,
  });
}

/** Insere uma pausa manual no fim da fila (segura o ar até Pular). */
export function motorInserirPausa(): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_inserir_pausa");
}

/**
 * Insere uma pausa manual na posição `indice` da fila (0 = a seguir
 * ao item atual). É o botão "＋ Pausa" da fila e o largar do botão
 * "Pausa" dos Spaces. `indice` é o índice da lista que o operador
 * vê; o motor traduz-o para o índice cru (H4).
 */
export function motorInserirPausaEm(indice: number): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_inserir_pausa_em", { indice });
}

/**
 * Insere um item manual na posição `indice` da fila (0 = a seguir
 * ao item atual). `ganho` é o volume em percentagem (0–100).
 * Caminho canónico dos largares (drop) de ficheiros na fila.
 * `indice` é o índice da lista que o operador vê; o motor
 * traduz-o para o índice cru (H4).
 */
export function motorInserirItemEm(
  indice: number,
  tipo: string,
  titulo: string,
  caminho: string | null,
  ganho: number,
  repetir: boolean,
): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_inserir_item_em", {
    indice,
    tipo,
    titulo,
    caminho,
    ganho,
    repetir,
  });
}

/**
 * Reordena a fila do motor (`de` → `para`, 0 = próximo a ir ao ar).
 * `de` e `para` são índices da lista que o operador vê; o motor
 * traduz-os para índices crus (H4).
 */
export function motorMoverFila(de: number, para: number): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_mover_fila", { de, para });
}

/**
 * Remove um item da fila do motor (P0-4), por índice (0 = próximo
 * a ir ao ar — o mesmo índice que a UI usa em `motorMoverFila`).
 * O backend recusa sem sessão/sem permissão, com índice inválido
 * e com itens de blocos bloqueados (LOCKED). O índice é o da lista
 * que o operador vê; o motor traduz-o para o índice cru (H4).
 */
export function motorRemoverDaFila(indice: number): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_remover_da_fila", { indice });
}

/** Volume (0–100) do item no ar, aplicado já. */
export function motorDefinirVolumeAtual(volume: number): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_definir_volume_atual", { volume });
}

/** Volume (0–100) de um item da fila, por índice da lista que o operador vê (0 = próximo). */
export function motorDefinirVolumeFila(indice: number, volume: number): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_definir_volume_fila", { indice, volume });
}

/** Liga/desliga o loop do item no ar. */
export function motorDefinirRepetirAtual(repetir: boolean): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_definir_repetir_atual", { repetir });
}

/** Liga/desliga o loop de um item da fila, por índice da lista que o operador vê (0 = próximo). */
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

/**
 * Larga uma pasta na fila, na posição `indice` (0 = a seguir ao
 * item atual): sorteia um ficheiro da pasta como
 * `motorDispararPasta` (com rodízio e validade) e insere-o na
 * posição largada. Uma pasta larga UM ficheiro resolvido dela.
 */
export function motorDispararPastaEm(
  codigo: string,
  volume: number,
  repetir: boolean,
  indice: number,
): Promise<EstadoMotor | null> {
  return invocar<EstadoMotor>("motor_disparar_pasta_em", {
    codigo,
    volume,
    repetir,
    indice,
  });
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

/**
 * Um ficheiro de uma pasta registada, para a lista do painel
 * Pastas (P0-1): nome, caminho completo, tipo da pasta, duração em
 * ms (`null` = por medir) e código quando registado.
 */
export interface FicheiroDaPasta {
  nome: string;
  caminho: string;
  tipo: string;
  duracaoMs: number | null;
  codigo: string | null;
}

/**
 * Lista os ficheiros de uma pasta registada (P0-1): áudio + texto
 * ao vivo, por nome, com duração e código quando registado.
 */
export function listarFicheirosPasta(
  pastaBase: string,
  codigo: string,
): Promise<FicheiroDaPasta[] | null> {
  return invocar<FicheiroDaPasta[]>("listar_ficheiros_pasta", {
    pastaBase,
    codigo,
  });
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

/** Dispositivo de saída do ar neste momento (`null` = áudio desligado). */
export function motorDispositivoAr(): Promise<string | null> {
  return invocar<string>("motor_dispositivo_ar");
}

// ─── Pré-escuta (CUE, P0-6) ─────────────────────────────────────────
//
// Ouvir um ficheiro sem ir ao ar: canal separado do playout (outro
// dispositivo, outra thread). A pré-escuta nunca toca no motor nem
// no log de execução. Os comandos exigem a permissão de pré-escuta
// (nº 19); sem dispositivo configurado, ou com o dispositivo do ar,
// `preEscutar` falha com o aviso (a UI mostra-o antes de tentar).

/** Estado da pré-escuta, tal como vem do backend (lido a ~1 Hz). */
export interface EstadoPreEscuta {
  a_tocar: boolean;
  titulo: string | null;
  caminho: string | null;
  duracao_ms: number | null;
  posicao_ms: number;
  /** Dispositivo de pré-escuta configurado (`null` = por configurar). */
  dispositivo: string | null;
  /** De onde veio o pedido: "ficheiro" (Pastas) ou "fila". */
  origem: string;
  /** Índice na fila (UI) quando a origem é "fila". */
  indice_fila: number | null;
}

/**
 * Pré-escuta de um ficheiro no dispositivo configurado (ouve sem ir
 * ao ar). `origem` é "ficheiro" (Pastas) ou "fila"; `indiceFila` é
 * o índice na fila (UI) quando a origem é "fila". Usa `invoke`
 * direto (como as outras escritas): sem dispositivo, ou com o
 * dispositivo do ar, o erro do backend propaga-se para a UI mostrar
 * o aviso exato.
 */
export async function preEscutar(
  caminho: string,
  titulo?: string,
  origem?: string,
  indiceFila?: number | null,
): Promise<EstadoPreEscuta> {
  return invoke<EstadoPreEscuta>("pre_escutar", {
    caminho,
    titulo: titulo ?? null,
    origem: origem ?? "ficheiro",
    indiceFila: indiceFila ?? null,
  });
}

/** Para a pré-escuta (o ar e o motor ficam intactos). */
export async function pararPreEscuta(): Promise<EstadoPreEscuta> {
  return invoke<EstadoPreEscuta>("parar_pre_escuta");
}

/** Estado actual da pré-escuta (para a UI, a ~1 Hz). */
export function estadoPreEscuta(): Promise<EstadoPreEscuta | null> {
  return invocar<EstadoPreEscuta>("estado_pre_escuta");
}

/**
 * Define o dispositivo de pré-escuta (nome do cpal, ou `null` para
 * limpar) e guarda-o — sobrevive ao reinício. Devolve o dispositivo
 * guardado (ou `null`). Usa `invoke` direto: o erro do backend
 * propaga-se para a UI.
 */
export async function definirDispositivoPreEscuta(
  dispositivo: string | null,
): Promise<string | null> {
  return invoke<string | null>("definir_dispositivo_pre_escuta", {
    dispositivo,
  });
}

/** Liga/desliga a gravação do mix bus. `corteMs` em ms (900000 = 15 min). */
export function motorGravarMix(
  ligar: boolean,
  pasta: string,
  corteMs: number,
): Promise<string | null> {
  return invocar<string>("motor_gravar_mix", { ligar, pasta, corteMs });
}

/** Erro persistente da gravação do mix (AU-A4), se houver. */
export function motorErroGravacao(): Promise<string | null> {
  return invocar<string>("motor_erro_gravacao");
}

/** Limpa o erro persistente da gravação (banner dispensado). */
export function motorLimparErroGravacao(): Promise<void> {
  return invocar<void>("motor_limpar_erro_gravacao").then(() => undefined);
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

// ─── Mapa do dia e seletores (AU-C1, AU-A3) ──────────────────────────
//
// O mapa do dia nunca é fixo: ao arranque sugere-se o arquivo do
// dia (ordem: data completa → dia do mês → dia da semana → genérico)
// e o operador pode sempre escolher outro ficheiro no seletor
// nativo. Todos os caminhos passam pelo seletor do sistema.

/** Preferências guardadas (último mapa e pasta base). */
export interface Preferencias {
  ultimoMapa?: string | null;
  pastaBase?: string | null;
}

/** Resultado de `preparar_base`: pastas registadas e emergência. */
export interface PreparacaoBase {
  pastas: PastaRegistada[];
  emergenciaVazia: boolean;
  emergenciaTotal: number;
  pastaBase: string;
}

/** Abre o seletor nativo de ficheiros para o mapa do dia (.txt). */
export function escolherMapa(): Promise<string | null> {
  return invocar<string>("escolher_mapa");
}

/** Abre o seletor nativo de pastas. */
export function escolherPasta(): Promise<string | null> {
  return invocar<string>("escolher_pasta");
}

/** Sugere o mapa do dia para a pasta base (ou `null` se não houver nenhum). */
export function sugerirMapaDoDia(pastaBase: string): Promise<string | null> {
  return invocar<string>("sugerir_mapa_do_dia", { pastaBase });
}

/** Pasta base da rádio por omissão (`~/Radio`). */
export function pastaBasePorOmissao(): Promise<string | null> {
  return invocar<string>("pasta_base_por_omissao");
}

/**
 * Prepara a pasta base (pastas, códigos, cadastros) sem carregar
 * nenhum mapa — é o que permite aos Spaces disparar ao arranque.
 * H18: o portão é sempre verificado no backend, como no mapa.
 */
export function prepararBase(
  pastaBase: string,
): Promise<PreparacaoBase | null> {
  return invocar<PreparacaoBase>("preparar_base", { pastaBase });
}

/** Preferências guardadas (último mapa e pasta base). */
export function lerPreferencias(): Promise<Preferencias | null> {
  return invocar<Preferencias>("ler_preferencias");
}

/** Guarda as preferências (último mapa e pasta base). */
export function guardarPreferencias(preferencias: Preferencias): Promise<void> {
  return invocar<void>("guardar_preferencias", { preferencias }).then(
    () => undefined,
  );
}

/** Regista uma execução manual no log do motor.
 * M2: o operador é o da sessão, no backend — a UI já não o passa. */
export function registrarExecucao(
  descricao: string,
  origem: string,
): Promise<string | null> {
  return invocar<string>("registrar_execucao", { descricao, origem });
}

/** Versão/origem do radio-core ligado a este build. */
export function versaoCore(): Promise<string | null> {
  return invocar<string>("versao_core");
}

// ─── Sessão do operador (login — 0.4, AU-C3) ─────────────────────────
//
// A tela de login usa estes comandos: `iniciarSessaoOperador` abre a
// sessão (e define o operador do log), `sessaoOperador` diz quem está
// a operar, `listarOperadores` lista quem pode iniciar sessão (sem o
// hash da senha) e `alterarSenhaOperador` faz a troca forçada da senha
// temporária. Os erros do backend propagam-se (ex.: "Senha incorreta")
// para a UI mostrar a mensagem exata.

/** Sessão aberta: nome, nível e se a senha é temporária. */
export interface SessaoInfo {
  nome: string;
  /** "admin" | "operador" | "visitante". */
  nivel: string;
  trocarSenha: boolean;
}

/** Operador do banco local, sem o hash da senha. */
export interface Operador {
  id: number;
  nome: string;
  nivel: string;
  ativo: boolean;
  trocarSenha: boolean;
}

/** Inicia a sessão do operador e define o operador do log. */
export async function iniciarSessaoOperador(
  nome: string,
  senha: string,
): Promise<SessaoInfo> {
  return invoke<SessaoInfo>("iniciar_sessao_operador", { nome, senha });
}

/** Encerra a sessão (o log volta a "sem operador"). */
export async function encerrarSessaoOperador(): Promise<void> {
  return invoke<void>("encerrar_sessao_operador");
}

/** Sessão atual, se houver. */
export function sessaoOperador(): Promise<SessaoInfo | null> {
  return invocar<SessaoInfo>("sessao_operador");
}

/** Operadores do banco local (o backend envia os campos em snake_case). */
export async function listarOperadores(): Promise<Operador[]> {
  const lista = await invoke<Array<Record<string, unknown>>>(
    "listar_operadores",
  );
  return lista.map((o) => ({
    id: o["id"] as number,
    nome: o["nome"] as string,
    nivel: o["nivel"] as string,
    ativo: o["ativo"] as boolean,
    trocarSenha: o["trocar_senha"] as boolean,
  }));
}

/** Altera a senha do próprio operador (precisa da senha atual). */
export async function alterarSenhaOperador(
  nome: string,
  senhaAtual: string,
  senhaNova: string,
): Promise<void> {
  return invoke<void>("alterar_senha_operador", {
    nome,
    senhaAtual,
    senhaNova,
  });
}

/**
 * Cria um operador (só Admin). `nivel` é "admin" | "operador" |
 * "visitante". Devolve o operador criado, sem o hash da senha.
 */
export async function criarOperador(
  nome: string,
  senha: string,
  nivel: string,
): Promise<Operador> {
  return invoke<Operador>("criar_operador", { nome, senha, nivel });
}

/**
 * Repõe a senha de um operador (só Admin). A senha reposta é
 * temporária: o operador é obrigado a trocá-la no próximo login,
 * antes de operar.
 */
export async function reporSenhaOperador(
  nome: string,
  novaSenha: string,
): Promise<void> {
  return invoke<void>("repor_senha_operador", { nome, novaSenha });
}

/** Desativa um operador (só Admin): deixa de conseguir autenticar. */
export async function desativarOperador(nome: string): Promise<void> {
  return invoke<void>("desativar_operador", { nome });
}

/** Reativa um operador desativado (só Admin). */
export async function ativarOperador(nome: string): Promise<void> {
  return invoke<void>("ativar_operador", { nome });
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

/**
 * Verifica a pasta Entrada e o registo central (AU-A11): re-lê
 * `registos.json` e importa os sidecars novos da Entrada. Devolve
 * quantos ficheiros foram indexados nesta verificação (0 = nada
 * de novo). A UI chama de 15 em 15 s.
 */
export function verificarEntrada(pastaBase: string): Promise<number | null> {
  return invocar<number>("verificar_entrada", { pastaBase });
}

/** Resultado do registo de um ficheiro (diálogo do Registrar, P0-7):
 * o código atribuído, a validade e onde ficou a cópia na Entrada. */
export interface ResultadoRegisto {
  ficheiro: string;
  caminhoDestino: string;
  pastaEntrada: string;
  codigo: string | null;
  tipo: string;
  validade: string;
  duracaoMs: number | null;
  sha256: string;
  sidecar: string;
  registoCentral: string;
  jaRegistado: boolean;
}

/**
 * Abre o seletor nativo de ficheiros de áudio para o diálogo do
 * Registrar. Devolve o caminho escolhido, ou `null` se o operador
 * cancelar (ou sem backend Tauri).
 */
export function escolherFicheiroRegistar(): Promise<string | null> {
  return invocar<string>("escolher_ficheiro_registar");
}

/**
 * Próximo código numérico livre para comerciais (`registos.json` da
 * pasta base): o diálogo pré-preenche-o no campo Código (editável).
 * Sem registo central, o próximo é "1".
 */
export function proximoCodigoRegistar(
  pastaBase?: string | null,
): Promise<string | null> {
  return invocar<string>("proximo_codigo_registar", { pastaBase });
}

/**
 * Regista um ficheiro com tipo, código e validade (diálogo do
 * Registrar, P0-7). A cópia vai para `<pasta base>/Entrada/` e o
 * registo central é o da pasta base. Devolve o resultado com o
 * código atribuído; um código em uso ou uma validade inválida
 * atiram com a mensagem de erro — a UI mostra-a em vez de fingir
 * que registou.
 */
export async function registarFicheiroDialogo(args: {
  caminho: string;
  tipo?: string | null;
  codigo?: string | null;
  validoDe?: string | null;
  validoAte?: string | null;
  pastaBase?: string | null;
}): Promise<ResultadoRegisto> {
  return invoke<ResultadoRegisto>("registar_ficheiro_dialogo", args);
}
