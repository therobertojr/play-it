# Play It! — Automação / Playout de Rádio 24/7

**Play It!** é o módulo de automação e playout do projeto de automação de
rádio do Roberto: toca a programação da emissora 24 horas por dia, 7 dias
por semana, com ou sem operador, no **Windows 10/11 e no Linux
(Ubuntu/Debian)** — sempre **offline**.

O operador não precisa reaprender rádio: o Play It! copia o vocabulário,
os fluxos e os atalhos mentais do **Playlist Digital** (Playlist
Solutions), do **Sysrad** (YoungTech) e do **Áudio Master** (Access Web).
Quem já operou um deles opera o Play It! no primeiro dia.

> Fonte da verdade do projeto: `../guia-design-automacao-radio.md`
> (§§3, 4 e 5.1) e `../AGENTS.md`. Em caso de conflito, **o guia vence**.

---

## Índice

1. [O que é, para que serve](#1-o-que-é-para-que-serve)
2. [Como funciona — em 1 minuto](#2-como-funciona--em-1-minuto)
3. [Arquitetura](#3-arquitetura)
4. [Mapa de pastas](#4-mapa-de-pastas)
5. [Como o Play It! lê o `.txt` sem o Make It!](#5-como-o-play-it-lê-o-txt-sem-o-make-it)
6. [Instalação e execução](#6-instalação-e-execução)
7. [Primeiro uso — passo a passo](#7-primeiro-uso--passo-a-passo)
8. [O radio-core (dependência)](#8-o-radio-core-dependência)
9. [Registrar no menu de contexto (Ligacao.exe)](#9-registrar-no-menu-de-contexto-ligacaoexe)
10. [Estado atual — o que é scaffold, o que é real](#10-estado-atual--o-que-é-scaffold-o-que-é-real)
11. [Testes e CI](#11-testes-e-ci)
12. [Licença](#12-licença)

---

## 1. O que é, para que serve

O Play It! é o **Player do Ar**: a tela que fica aberta no PC do ar e
que decide, a cada segundo, o que o ouvinte ouve.

Serve para:

- **Tocar a programação do dia automaticamente** — músicas, comerciais,
  vinhetas, hora certa e textos ao vivo, na ordem e na hora certas,
  sem operador (guia §4.2).
- **Deixar o operador intervir sem parar o ar** — inserir um áudio na
  fila, pular o item atual, disparar uma vinheta na botoneira ou ler um
  texto ao vivo (guia §4.1).
- **Provar o que foi ao ar** — cada item tocado, pulado ou excluído fica
  no log de execução, com hora, origem (programado / manual / excluído)
  e operador. É esse log que o **Record It!** usa para o relatório ECAD
  e para o comprovante de anunciante (guia §6).
- **Não parar nunca** — ficheiro em falta ou corrompido é saltado e
  registado, nunca congela a fila; silêncio prolongado dispara a
  playlist de emergência (guia §4.3).

Não serve para (fora do escopo — guia §5.3):

- Gestão comercial/financeira (contratos, faturamento, boletos,
  comissões) — isso é o **Make It! / Sysrad Manager** (fase 2 ou sistema
  à parte).
- Rádio Visual (OBS/vMix), RDS físico e rede matriz/afiliada — fase 2.
- Gerar a grade musical e o mapa comercial — isso é o **Make It!**,
  que é **opcional** (ver secção 5).

---

## 2. Como funciona — em 1 minuto

1. O operador (ou o OPEC) escreve o mapa do dia num ficheiro `.txt`
   — no Bloco de Notas, se quiser — com horários e códigos:
   `06:00 VH, 55, 23, VH, 62, 12, VH, 42, VHC, HC`.
2. O Play It! lê esse `.txt` com o parser do `radio-core`, resolve cada
   código para um ficheiro na pasta registada (o código numérico é a
   chave: `0055 - Cliente X.mp3` é o comercial `55`) e monta a fila do dia.
3. Às 06:00, toca a vinheta `VH`, os comerciais `55`, `23`… e a vinheta
   de hora certa `VHC` com a hora certa `HC`. Quando a fila esvazia,
   sorteia músicas da pasta (ou toca a playlist de emergência).
4. Tudo o que vai ao ar fica no log de execução (Blocos Executados).

---

## 3. Arquitetura

```
┌─────────────────────────────────────────────────────────┐
│  UI — React/TypeScript + Vite (src/)                    │  ← só desenha estado
├─────────────────────────────────────────────────────────┤
│  Tauri commands (IPC fino) — src-tauri/src/lib.rs       │  ← sem lógica de rádio
├─────────────────────────────────────────────────────────┤
│  radio-core (Rust puro, sem Tauri, sem SO)              │
│   • map_parser  • queue  • play_log  • track  • schedule│
├─────────────────────────────────────────────────────────┤
│  Adaptadores de plataforma (Prompt 2: cpal/symphonia)   │
│   Windows: WASAPI  •  Linux: ALSA/Pulse/PipeWire       │
└─────────────────────────────────────────────────────────┘
  Disco:  SQLite (índice)  +  pastas de áudio (verdade)  +  .txt (mapas/grades)
```

Regras (guia §3.2, não-negociáveis):

1. O `core` nunca importa Tauri nem chama API de SO diretamente — tudo
   passa por um `trait` (`AudioSink`, `Clock`, `FileStore`).
2. O callback de áudio só drena um ring buffer. Decodificação corre
   noutra thread; pré-carrega o início da próxima faixa (gapless).
3. Um único caminho canónico por ação (ex.: “inserir na fila”) — UI,
   botoneira, mapa e rede chamam o mesmo comando.
4. Estado persistido em SQLite + ficheiros `.txt`/`.json` legíveis por
   humanos. Nunca um formato binário proprietário como única fonte da
   grade.
5. Runtime 100% offline: nenhuma chamada de rede, nenhuma telemetria.

Detalhe completo em [`docs/ARQUITETURA.md`](docs/ARQUITETURA.md).

---

## 4. Mapa de pastas

```
play-it/
├── package.json                  React 18 + TS 5 + Vite 5 + Tauri CLI 2
├── vite.config.ts                dev na porta 1420 (a que o Tauri espera)
├── tsconfig.json
├── index.html
├── src/
│   ├── main.tsx                  arranque React
│   ├── App.tsx                   tela inicial: No Ar + fila + botoneira +
│   │                             Blocos Executados + pastas
│   ├── styles.css                modo dark de estúdio (por defeito)
│   ├── components/
│   │   ├── NoAr.tsx              painel "No Ar" (grande)
│   │   ├── Fila.tsx              fila do dia, cor por tipo
│   │   ├── Botoneira.tsx         QuickStart, abas por utilizador
│   │   ├── BlocosExecutados.tsx  auditoria do que já foi ao ar
│   │   └── Pastas.tsx            pastas registadas + busca instantânea
│   └── lib/
│       ├── api.ts                chamadas invoke aos comandos Tauri
│       └── exemplo.ts            dados de exemplo (fallback sem backend)
├── src-tauri/
│   ├── Cargo.toml                tauri 2 + serde + radio-core (git)
│   ├── tauri.conf.json           identifier com.therobertojr.playit;
│   │                             bundle .msi (Windows) + .deb/.AppImage (Linux)
│   ├── build.rs
│   ├── capabilities/default.json permissões Tauri 2
│   └── src/
│       ├── main.rs               arranque + CLI do Registrar
│       │                         (--install / --register / --uninstall)
│       ├── lib.rs                comandos Tauri finos → radio-core
│       ├── audio.rs              ESQUELETO do motor (Prompt 2)
│       └── registrar.rs          "Registrar no Play It!" (menu de contexto)
├── fixtures/
│   ├── audio/                    áudios CURTOS de teste (tons senoidais 2 s)
│   └── mapas/
│       └── 2026-12-08-seg.txt   mapa 06:00–08:00 do manual do Playlist Digital 5
├── docs/
│   ├── INSTALACAO.md             pré-requisitos e instalação passo a passo
│   ├── EXECUCAO.md               dev, produção, instalador, problemas comuns
│   ├── ARQUITETURA.md            arquitetura, contrato com o core, decisões
│   ├── FORMATO-TXT.md            gramática do mapa/grade .txt
│   └── REGISTRAR.md              Registrar.exe (equivalente ao Ligacao.exe)
└── .github/workflows/ci.yml      CI Windows + Linux
```

---

## 5. Como o Play It! lê o `.txt` sem o Make It!

O **Make It! é opcional** (guia §5.1, requisito R5). O contrato é o
ficheiro `.txt` — a GUI é só um editor mais confortável do mesmo ficheiro.

- O operador escreve o mapa no **Bloco de Notas** (Windows) ou em
  qualquer editor de texto (Linux), um ficheiro por dia, na pasta
  `Mapas/` — por exemplo `2026-12-08-seg.txt`.
- O Play It! lê esse ficheiro com o parser do `radio-core`
  (`map_parser::parse_map`) e monta a fila do dia. O comando Tauri é
  `carregar_mapa(caminho)`.
- Se o Make It! estiver instalado, ele gera **o mesmo ficheiro** — e o
  Play It! lê-o sem qualquer conversão.

Gramática completa (com o exemplo 06:00–08:00 do manual do Playlist
Digital 5): [`docs/FORMATO-TXT.md`](docs/FORMATO-TXT.md).

```
06:00 VH, 55, 23, VH, 62, 12, VH, 42, VHC, HC
06:15 VH, 45, HC, 18, 03, VHC, HC
06:30 VH, 23, 62, 12, 42, 55, VHC, HC
08:00 VH, 23, 62, 12, 42, 55, VHC, HC
```

Códigos reservados: `VH` (vinheta de hora), `VHC` (vinheta de hora
certa), `HC` (hora certa — voz `HH`+`MM`), `TEMP` (temperatura),
`55`/`23`/… (comercial por código numérico), `MUS:<código>`,
`TRILHA:<código>`, `TEXTO:<código>`.

---

## 6. Instalação e execução

Pré-requisitos e instalação passo a passo (Windows 10/11 e Linux
Ubuntu/Debian): [`docs/INSTALACAO.md`](docs/INSTALACAO.md).

Resumo:

```bash
# Desenvolvimento (UI + backend Tauri)
npm install
npm run tauri dev        # ou: cargo tauri dev  (dentro de src-tauri)

# Só a UI (sem backend — mostra os dados de exemplo)
npm run dev              # http://localhost:1420

# Produção / instalador
npm run tauri build      # .msi no Windows; .deb/.AppImage no Linux
```

Detalhe de execução, primeiro uso e solução de problemas:
[`docs/EXECUCAO.md`](docs/EXECUCAO.md).

---

## 7. Primeiro uso — passo a passo

1. Instala as dependências ([`docs/INSTALACAO.md`](docs/INSTALACAO.md)).
2. Corre `npm run tauri dev`.
3. Na tela inicial, carrega o mapa de exemplo com o botão
   **“Carregar mapa do dia (.txt)”** — lê
   `fixtures/mapas/2026-12-08-seg.txt` (o exemplo 06:00–08:00 do manual
   do Playlist Digital 5).
4. Explora a botoneira (abas Vinhetas / Comerciais / Efeitos /
   Hora certa), os Blocos Executados e a busca de pastas.
5. Regista um áudio de teste com o Registrar — ver
   [`docs/REGISTRAR.md`](docs/REGISTRAR.md).

---

## 8. O radio-core (dependência)

O Play It! depende do crate **`radio-core`** — o núcleo de rádio em Rust
puro (parser do `.txt`, fila, log de execução, faixas, blocos), partilhado
pelos três módulos (Play It!, Make It!, Record It!). Está a ser construído
em paralelo.

```toml
# src-tauri/Cargo.toml
radio-core = { git = "https://github.com/therobertojr/radio-core", branch = "main" }
```

### radio-core local por path (quando os 4 repos estiverem lado a lado)

Se clonaste os 4 repositórios lado a lado em
`~/workspace/radio-automacao/repos/` (ver `docs/INSTALACAO.md`), podes
usar a cópia local em vez do git — útil enquanto o core ainda não foi
publicado no GitHub, ou para testar uma alteração ao core sem dar push:

```toml
# src-tauri/Cargo.toml — substituir a linha do git por:
radio-core = { path = "../radio-core" }
```

Depois volta a correr `cargo build` (ou `npm run tauri dev`); o Cargo
passa a compilar o `radio-core` da pasta ao lado. Para voltar ao git,
repõe a linha original e apaga `src-tauri/Cargo.lock` antes de compilar.

### Contrato (nomes exatos — não inventar outra API)

```rust
use radio_core::map_parser::{parse_map, MapFile, MapItemKind};
use radio_core::queue::{PlayQueue, QueueItem, QueueItemKind, QueueOrigin};
use radio_core::play_log::{PlayLog, PlayLogEntry};
use radio_core::track::{Track, CuePoints};
use radio_core::schedule::{Block, BlockMode};
```

Os comandos Tauri (`src-tauri/src/lib.rs`) usam **só** estes nomes. As
assinaturas exatas (construtores, métodos, variantes) ainda estão a ser
congeladas pelo core em paralelo — as assunções feitas neste scaffold
estão listadas no cabeçalho de `src-tauri/src/lib.rs` (A1–A8) e em
[`docs/ARQUITETURA.md`](docs/ARQUITETURA.md#contrato-com-o-radio-core).
Se precisares de algo que o core não tem, **não inventes**: deixa um
`TODO(CONTRATO)` documentado e avisa.

---

## 9. Registrar no menu de contexto (Ligacao.exe)

O equivalente ao `Ligacao.exe` do Playlist Digital (guia §11.4): corrido
uma vez, regista **“Registrar no Play It!”** no menu de contexto do
Windows; depois, botão direito num áudio → “Registrar” → o spot vai para
a pasta de entrada do PC do ar e é auto-indexado com o próximo código.

```bash
play-it --install                # regista o menu de contexto (uma vez)
play-it --register "spot 55.mp3" # regista um áudio (o clique no menu)
play-it --uninstall              # remove o menu de contexto
```

Detalhe completo (registo `HKCU\Software\Classes\SystemFileAssociations`,
ressalva Windows 11 — menu clássico “Mostrar mais opções” — e equivalente
Linux: script Nautilus + ServiceMenu Dolphin):
[`docs/REGISTRAR.md`](docs/REGISTRAR.md).

---

## 10. Estado atual — o que é scaffold, o que é real

| Peça | Estado |
|---|---|
| UI React (No Ar, fila, botoneira, Blocos Executados, pastas) | ✅ Real e funcional (estado local + fallback de exemplo); `npm run build` verificado |
| Comandos Tauri finos (`carregar_mapa`, `fila_*`, `obter_fila`, `registrar_execucao`, `versao_core`) | ✅ Escritos, delegam ao core — **por verificar com `cargo check`** (o core ainda não publicou; ver abaixo) |
| Parser do mapa `.txt` | 🔶 No `radio-core` (em paralelo); o Play It! só o chama |
| Motor de áudio (cpal/symphonia, crossfade, silêncio) | ⏳ Esqueleto em `src-tauri/src/audio.rs` — **Prompt 2** |
| Registrar (`--install` / `--register`) | ✅ Implementado só com `std` (Windows via `reg.exe`, Linux via Nautilus/Dolphin) — **por testar no Windows** |
| Registo de pastas, SQLite, utilizadores, ECAD | ⏳ Fatias seguintes (Make It! / Record It!) |
| CI Windows + Linux | ✅ Configurado (`.github/workflows/ci.yml`) |

**O que falta para compilar o Rust:** o crate `radio-core` ainda não
existe no GitHub (`https://github.com/therobertojr/radio-core` — verificado
em 08/12/2026: repositório não encontrado) e **não há Rust instalado
nesta máquina** (`cargo: command not found`). Por isso o `cargo test` /
`cargo check` do `src-tauri` **não foi executado** — ver
[`docs/EXECUCAO.md`](docs/EXECUCAO.md#o-que-não-foi-verificado-neste-scaffold).
O frontend foi verificado: `npm run build` (`tsc` + `vite build`) passa.

---

## 11. Testes e CI

- **Frontend:** `npm run build` (TypeScript estrito + Vite). Verificado
  neste scaffold.
- **Rust:** `cargo test --manifest-path src-tauri/Cargo.toml` (quando o
  `radio-core` existir e o Rust estiver instalado).
- **CI:** `.github/workflows/ci.yml` — `ubuntu-latest` + `windows-latest`:
  `npm ci` + `npm run build`, `cargo test` e build Tauri
  (`.msi` no Windows; `.deb` + `.AppImage` no Linux).

Fixtures de teste (áudios curtos gerados com FFmpeg, tons senoidais de
2 s — **não são músicas reais**):

```
fixtures/audio/vinheta-teste.wav    880 Hz, 2 s
fixtures/audio/musica-teste.wav     440 Hz, 2 s
fixtures/audio/spot-0055-teste.wav  660 Hz, 2 s  (comercial de código 55)
```

---

## 12. Licença

MIT — ver [`LICENSE`](LICENSE).
