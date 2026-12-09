# Arquitetura — Play It!

Como o Play It! está organizado, porque está organizado assim, e qual é
o contrato com o `radio-core`. Base: `guia-design-automacao-radio.md`
§3 (stack e camadas) e §4 (Play It!), e `AGENTS.md` §§2–3.

---

## Índice

1. [Visão geral — camadas](#1-visão-geral--camadas)
2. [A UI (React/TypeScript)](#2-a-ui-reacttypescript)
3. [A camada Tauri (comandos finos)](#3-a-camada-tauri-comandos-finos)
4. [O radio-core](#4-o-radio-core)
5. [Contrato com o radio-core](#5-contrato-com-o-radio-core)
6. [O motor de áudio (Prompt 2)](#6-o-motor-de-áudio-prompt-2)
7. [Dados — o que vive onde](#7-dados--o-que-vive-onde)
8. [Decisões tomadas (e alternativas descartadas)](#8-decisões-tomadas-e-alternativas-descartadas)
9. [O que falta (roadmap do Play It!)](#9-o-que-falta-roadmap-do-play-it)

---

## 1. Visão geral — camadas

```
┌─────────────────────────────────────────────────────────┐
│  UI — React/TS (Play It! / Make It! / Record It!)       │  ← só desenha estado
├─────────────────────────────────────────────────────────┤
│  Tauri commands (IPC fino) — play, pause, skip, cue...  │  ← sem lógica de rádio aqui
├─────────────────────────────────────────────────────────┤
│  radio-core (Rust puro, sem Tauri, sem SO)              │
│   • scheduler  • playout engine  • mixer / DSP          │
│   • txt-map parser  • logger / audit  • recorder        │
│   • library indexer (ID3 + hash)  • audit reports (CSV)      │
├─────────────────────────────────────────────────────────┤
│  Adaptadores de plataforma (AudioSink / AudioSource)    │
│   Windows: WASAPI  •  Linux: ALSA/Pulse/PipeWire       │
└─────────────────────────────────────────────────────────┘
  Disco:  SQLite (índice)  +  pastas de áudio (verdade)  +  .txt (mapas/grades)
```

**Porquê esta separação (guia §3.2):**

- A UI web (React) é onde a equipa — e os agentes de IA — produzem
  interface mais rápido e com mais qualidade do que em UI nativa.
- O núcleo em Rust puro dá ao callback de áudio o que ele precisa:
  sem GC, sem pausas, sem alocação no caminho do som. O mesmo `core`
  serve aos três módulos (Play It!, Make It!, Record It!).
- O Tauri é só a cola: uma janela leve (~30–50 MB em idle, contra
  200–300 MB do Electron) com o WebView nativo do SO (WebView2 no
  Windows, WebKitGTK no Linux) e arranque < 0,5 s.

**Regras duras:**

1. O `core` nunca importa Tauri nem chama API de SO diretamente — tudo
   passa por um `trait` (`AudioSink`, `Clock`, `FileStore`).
2. O callback de áudio só drena um ring buffer. Decodificação corre
   noutra thread; pré-carrega o início da próxima faixa (gapless).
3. Um único caminho canónico por ação (ex.: “inserir na fila”) — UI,
   botoneira, mapa e rede chamam o mesmo comando.
4. Estado persistido em SQLite + ficheiros `.txt`/`.json` legíveis por
   humanos. Nunca um formato binário proprietário como única fonte da
   grade.
5. Runtime 100% offline.

---

## 2. A UI (React/TypeScript)

Ficheiros em `src/`:

| Ficheiro | Papel |
|---|---|
| `main.tsx` | Arranque React (StrictMode) |
| `App.tsx` | Tela inicial: relógio da emissora, grelha No Ar + fila + botoneira + Blocos Executados + pastas; estado local + chamadas à `api.ts` |
| `styles.css` | Modo dark de estúdio por defeito (fundo escuro, vermelho “NO AR”, etiquetas por tipo) |
| `components/NoAr.tsx` | Painel “No Ar” grande: faixa atual, tempos, próxima faixa, Pular / Registar execução |
| `components/Spaces.tsx` | Spaces (botoneira): abas, botões com cor, volume próprio e loop por botão |
| `components/Toolbar.tsx` | Barra de ferramentas fixa no topo (todas as ações do operador) |
| `components/Gestor.tsx` | Gestor: cadastro de pastas de trabalho, atalho para o Spaces |
| `components/Fila.tsx` | Fila de execução: reordenar, já executados, futuro configurável, “Voltar ao agora” |
| `components/BlocosExecutados.tsx` | Auditoria do que já foi ao ar, com origem (programado / manual / excluído) |
| `components/Pastas.tsx` | Pastas registadas + busca instantânea por nome/código/tipo |
| `lib/api.ts` | Chamadas `invoke` aos comandos Tauri; devolve `null` se o backend não responder |
| `lib/layout.ts` | Preferências de layout e da grade (`localStorage` + `playit-layout.json`) |
| `lib/exemplo.ts` | Dados de exemplo (fallback): mapa de exemplo 06:00–08:00 |

**Princípio do fallback:** cada função de `api.ts` devolve `null` quando
não está dentro do Tauri ou quando o `invoke` falha; o `App.tsx` usa
então os dados de exemplo e mostra o aviso **“Modo de exemplo”**. Isto
permite desenvolver a UI com `npm run dev` sem compilar Rust — e deixa
sempre visível ao operador quando os dados não são reais.

**Modo dark por defeito:** `:root { color-scheme: dark; }` e uma paleta
de estúdio (fundo `#101214`, painéis `#171a1d`, vermelho `#e53935` para
“NO AR”). O layout por operador (cores, fontes, painéis) guardado em
SQLite é uma fatia seguinte (guia §4.1).

---

## 3. A camada Tauri (comandos finos)

Ficheiro: `src-tauri/src/lib.rs`. Estado partilhado:

```rust
pub struct EstadoApp {
    fila: Mutex<PlayQueue>,   // a fila vive no radio-core
    log: Mutex<PlayLog>,      // o log vive no radio-core (só em memória, por agora)
}
```

Comandos (nomes exatos — a UI em `src/lib/api.ts` chama estes nomes):

| Comando | Assinatura | O que faz |
|---|---|---|
| `carregar_mapa` | `(caminho: String) -> Result<Vec<String>, String>` | Lê o `.txt`, chama `parse_map` do core, devolve os itens legíveis |
| `fila_adicionar` | `(rotulo: String, tipo: String, origem: String) -> Result<Vec<String>, String>` | Converte tipo/origem para os enums do core e adiciona à fila |
| `fila_pular` | `() -> Result<Vec<String>, String>` | Pula o item atual, devolve a fila restante |
| `fila_limpar` | `() -> Result<Vec<String>, String>` | Limpa a fila |
| `obter_fila` | `() -> Result<Vec<String>, String>` | Devolve a fila atual como strings legíveis |
| `registrar_execucao` | `(descricao: String, origem: String, operador: String) -> Result<String, String>` | Grava `PlayLogEntry` em memória (esqueleto) |
| `versao_core` | `() -> String` | Origem/versão do core + tipos do contrato |

**Porque `Vec<String>` e não os tipos do core serializados?** Decisão
deliberada do scaffold: evita exigir `Serialize` aos tipos do core antes
de a API dele congelar. Quando o core congelar, troca-se a formatação
`Debug` por `serde_json` — os pontos estão marcados com
`TODO(CONTRATO)` no `lib.rs`.

**O Registrar não passa por aqui:** `src-tauri/src/main.rs` trata os
argumentos `--install` / `--register` / `--uninstall` antes de abrir a
janela; a lógica vive em `src-tauri/src/registrar.rs` (só `std`).
Ver `docs/REGISTRAR.md`.

---

## 4. O radio-core

Crate Rust pura, sem Tauri, construída em paralelo em
<https://github.com/therobertojr/radio-core> (branch `main`) e declarada
em `src-tauri/Cargo.toml`:

```toml
radio-core = { git = "https://github.com/therobertojr/radio-core", branch = "main" }
```

Alternativa local (4 repos lado a lado em `repos/`):

```toml
radio-core = { path = "../radio-core" }
```

Módulos do core usados pelo Play It! (nomes do contrato):

- **`map_parser`** — parser do mapa/grade `.txt` (§5.1 do guia).
- **`queue`** — a fila de playout (ordem, origens, prioridades).
- **`play_log`** — o log de execução (a fonte da verdade do Record It!).
- **`track`** — faixas: metadados ID3 + `CuePoints` (pontos
  não-destrutivos: início/fim, fade, intro, ponto de mixagem).
- **`schedule`** — blocos do relógio operacional (`Block`, `BlockMode`:
  `FIXO` / `LOCKED` / `DESCARTE`, guia §4.2).

---

## 5. Contrato com o radio-core

### 5.1 Nomes exatos (não inventar outra API)

```rust
use radio_core::map_parser::{parse_map, MapFile, MapItemKind};
use radio_core::queue::{PlayQueue, QueueItem, QueueItemKind, QueueOrigin};
use radio_core::play_log::{PlayLog, PlayLogEntry};
use radio_core::track::{Track, CuePoints};
use radio_core::schedule::{Block, BlockMode};
```

Se precisares de algo que o core não tem, **não inventes**: deixa um
`TODO(CONTRATO)` documentado e reporta. É preferível um TODO visível a
uma API inventada que diverge do core em paralelo.

### 5.2 Assunções feitas neste scaffold (a confirmar)

Como o core ainda não publicou o primeiro commit, o `lib.rs` foi escrito
contra assunções explícitas — o primeiro `cargo check` depois de o core
existir confirma-as ou aponta o sítio exato a corrigir (só as funções
marcadas com `TODO(CONTRATO)`):

| # | Assunção |
|---|---|
| A1 | `parse_map(&str) -> Result<MapFile, E>` onde `E: Display` |
| A2 | `MapFile`, `QueueItem` e `PlayLogEntry` implementam `Debug` |
| A3 | `PlayQueue::new()`, com `adicionar(item)`, `pular() -> Option<QueueItem>`, `limpar()` e `itens() -> &[QueueItem]` |
| A4 | `QueueItem::novo(kind: QueueItemKind, origem: QueueOrigin, rotulo: String)` |
| A5 | Variantes de `QueueItemKind`: `Musica`, `Comercial`, `Vinheta`, `VinhetaHora`, `HoraCerta`, `Texto`, `Trilha` |
| A6 | Variantes de `QueueOrigin`: `Programado`, `Manual`, `Botoneira` |
| A7 | `PlayLog::new()`, com `registar(entrada: PlayLogEntry)` |
| A8 | `PlayLogEntry::novo(descricao: String, origem: QueueOrigin, operador: String, foi_ao_ar: bool)` |

`Track`/`CuePoints` e `Block`/`BlockMode` são referenciados em
`versao_core()` (via `type_name`) para provar que os nomes existem no
core; o consumo real deles é do motor (Prompt 2), não desta camada.

---

## 6. O motor de áudio (Prompt 2)

`src-tauri/src/audio.rs` é **só um trait/esqueleto** — não há nenhuma
chamada a `cpal` ou `symphonia` neste scaffold, de propósito.

```rust
pub trait SaidaAudio { fn nome_dispositivo(&self) -> &str; fn escrever(&mut self, amostras: &[Amostra]); }
pub trait FonteAudio { fn proximo_bloco(&mut self) -> Option<Vec<Amostra>>; fn taxa_amostragem(&self) -> u32; fn canais(&self) -> u16; }
pub trait MotorPlayout { fn tocar(&mut self); fn pausar(&mut self); fn pular(&mut self); fn parar(&mut self); }
```

Decisões já tomadas (guia §3.1, §11.2) para o Prompt 2:

- **Saída:** `cpal` (WASAPI no Windows, ALSA/PulseAudio/PipeWire no
  Linux), um dispositivo por tipo (música / comercial / CUE / trilha).
- **Decodificação:** Symphonia primeiro (MP3, FLAC, AAC-LC, Vorbis, WAV,
  MP4/M4A) + FFmpeg (GPLv3, só decoders) ou `libopus` para **Opus (áudio
  do WhatsApp) e WMA**.
- **DSP:** crossfade, fade-in/out, ReplayGain, detector de silêncio,
  limiter no master — fora do callback.
- **Regras duras:** o callback nunca aloca, nunca faz lock, nunca lê
  ficheiros; decodificação noutra thread; gapless por pré-carregamento.

O Prompt 2 **tem de confirmar cada API em docs.rs** antes de usar.

---

## 7. Dados — o que vive onde

(Guia §7 — modelo mínimo v1; o Play It! usa as duas primeiras tabelas
nesta fase, o resto chega com Make It! / Record It!.)

```sql
-- pastas registadas (Make It! / Play It!)
folders(id, code TEXT UNIQUE, name, path, kind)

-- acervo indexado (leitura de ID3 + hash no cadastro)
tracks(id, folder_id, code, path, filename,
       title, artist, album, genre, duration_ms,
       sha256, md5 NULL, id3_json, file_mtime, indexed_at)

-- execução (Play It! escreve; Record It! lê)
play_log(id, started_at, ended_at, track_id NULL, schedule_id NULL,
         item_type, code, title_snapshot, artist_snapshot, sha256_snapshot,
         origin, operator, aired BOOLEAN, cut_reason NULL)
```

Ficheiros no disco:

```
~/Radio/
  Musicas_FM/  Vinhetas/  Comerciais/  Trilhas/  HoraCerta/  Textos/
  Mapas/2026-12-08-seg.txt
  Grades/Semanal/seg.txt
  Gravacoes/2026-12-08/2026-12-08_06-00-00_mix.mp3
  radio.db            ← SQLite
  pastas.json         ← espelho legível das pastas registadas
  nowplaying.json     ← última faixa (para site/app/RDS futuro)
```

**A pasta é a verdade:** o índice SQLite é um espelho do disco, nunca a
única fonte. Se a base se perder, reindexa-se a partir das pastas.
**Edição não-destrutiva:** pontos de início/fim/fade/intro vivem em
SQLite (`cue_points`), nunca reescrevem o MP3/WAV original.

**Hash de auditoria:** SHA-256 (recomendado). MD5 só por compatibilidade
/ deteção de duplicados — nunca como prova de integridade (colisões
conhecidas). ID3 é metadado declarativo: pode estar errado ou mentir;
guarda-se cópia no cadastro (guia §6.3).

---

## 8. Decisões tomadas (e alternativas descartadas)

(Guia §3.1 — resumo.)

| Decisão | Porquê | Alternativa descartada |
|---|---|---|
| Tauri 2 + Rust + React/TS | Binário leve, startup < 0,5 s, WebView nativo; UI web produz-se mais rápido | Electron (200–300 MB, risco de engasgo no playout) |
| `radio-core` Rust puro | Mesmo core nos 3 módulos; callback de áudio sem GC | Flutter (áudio nativo exige FFI), Qt (iteração mais lenta), Python (latência/distribuição) |
| Symphonia + FFmpeg fallback | Symphonia cobre MP3/FLAC/AAC/Vorbis/WAV/M4A; FFmpeg cobre Opus (WhatsApp) e WMA | Depender dos codecs do SO (mudam entre Windows e Linux) |
| SQLite + pastas + `.txt` | Um ficheiro só, offline, backup por cópia; `.txt` legível no Bloco de Notas | Formato binário proprietário como única fonte da grade |
| `.msi` / `.deb` / `.AppImage` | Um build por SO a partir do mesmo código (Tauri Bundler + GitHub Actions) | Instalador manual por SO |

---

## 9. O que falta (roadmap do Play It!)

Ordem do guia §4.4 (MVP):

1. ✅ Scaffold (este repositório) — UI + comandos + Registrar + fixtures.
2. ⏳ **Prompt 2** — motor de áudio: leitura de pasta + fila +
   play/pause/skip com crossfade (cpal/symphonia, `audio.rs` → real).
3. ⏳ Mapa `.txt` do dia + blocos `FIXO` (o parser já existe no core;
   falta ligar o relógio operacional).
4. ⏳ Botoneira + pré-escuta (CUE em canal separado) + mini player.
5. ⏳ Pontos não-destrutivos + detector de silêncio + emergência.
6. ⏳ Log de execução persistido (SQLite) + `nowplaying.json`.
7. ⏳ Multi-saída + hora certa + texto ao vivo.
8. ⏳ Utilizadores com permissões (admin / operador / locutor / opec)
   e LOG de eventos por utilizador (guia §11.3).

Fase 2 (nunca bloquear o MVP): RDS/`nowplaying` para site/app, Rádio
Visual (OBS/vMix), rede matriz/afiliada, financeiro.
