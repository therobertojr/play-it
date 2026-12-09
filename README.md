# Play It! — Automação / Playout de Rádio 24/7

**Play It!** é o módulo de automação e playout do projeto de automação de
rádio do Roberto: toca a programação da emissora 24 horas por dia, 7 dias
por semana, com ou sem operador, no **Windows 10/11 e no Linux
(Ubuntu/Debian)** — sempre **offline**.

O operador não precisa reaprender rádio: o Play It! usa o vocabulário,
os fluxos e os atalhos mentais habituais de quem já operou automação de
rádio. Quem já operou um sistema destes opera o Play It! no primeiro dia.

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
9. [Registrar no menu de contexto](#9-registrar-no-menu-de-contexto)
10. [Estado atual — o que está pronto, o que falta](#10-estado-atual--o-que-está-pronto-o-que-falta)
11. [Testes e CI](#11-testes-e-ci)
12. [Licença](#12-licença)
13. [Barra de ferramentas, Spaces, layout e Gestor](#13-barra-de-ferramentas-spaces-layout-e-gestor)
14. [Temas — claro por omissão, personalizável](#14-temas--claro-por-omissão-personalizável)
15. [Code signing policy](#15-code-signing-policy)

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
  lista de emergência (guia §4.3).

Não serve para (fora do escopo — guia §5.3):

- Gestão comercial/financeira (contratos, faturamento, boletos,
  comissões) — isso é o **Make It!** (fase 2 ou sistema à parte).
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
   sorteia músicas da pasta (ou toca a lista de emergência).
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
│   ├── App.tsx                   tela inicial: No Ar + fila + Spaces +
│   │                             Blocos Executados + pastas + Gestor
│   ├── styles.css                tema claro por omissão, por variáveis CSS
│   ├── components/
│   │   ├── NoAr.tsx              painel "No Ar" (grande)
│   │   ├── Fila.tsx              fila do dia, cor por tipo
│   │   ├── Botoneira.tsx         Spaces, abas por utilizador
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
│       └── 2026-12-08-seg.txt   mapa de exemplo 06:00–08:00
├── docs/
│   ├── INSTALACAO.md             pré-requisitos e instalação passo a passo
│   ├── EXECUCAO.md               dev, produção, instalador, problemas comuns
│   ├── ARQUITETURA.md            arquitetura, contrato com o core, decisões
│   ├── FORMATO-TXT.md            gramática do mapa/grade .txt
│   └── REGISTRAR.md              Registrar no menu de contexto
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

Gramática completa (com o exemplo 06:00–08:00): [`docs/FORMATO-TXT.md`](docs/FORMATO-TXT.md).

```
06:00 VH, 55, 23, VH, 62, 12, VH, 42, VHC, HC
06:15 VH, 45, HC, 18, 03, VHC, HC
06:30 VH, 23, 62, 12, 42, 55, VHC, HC
08:00 VH, 23, 62, 12, 42, 55, VHC, HC
```

Códigos reservados: `VH` (vinheta de hora), `VHC` (vinheta de hora
certa), `HC` (hora certa — voz `HH`+`MM`), `55`/`23`/… (comercial por
código numérico), `MUS:<código>`, `TRILHA:<código>`,
`TEXTO:<código>`. `TEMP` (temperatura) foi descontinuado em
08/12/2026 — continua reservado, mas já não resolve; mapas com `TEMP`
dão um aviso de validação.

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
npm run tauri build      # .msi no Windows; .deb no Linux
```

Detalhe de execução, primeiro uso e solução de problemas:
[`docs/EXECUCAO.md`](docs/EXECUCAO.md).

---

## 7. Primeiro uso — passo a passo

1. Instala as dependências ([`docs/INSTALACAO.md`](docs/INSTALACAO.md)).
2. Corre `npm run tauri dev`.
3. Na tela inicial, carrega o mapa de exemplo com o botão
   **“Carregar mapa”** na barra de ferramentas — lê
   `fixtures/mapas/2026-12-08-seg.txt` (o exemplo 06:00–08:00).
4. Explora os Spaces (abas Vinhetas / Comerciais / Efeitos /
   Hora certa), os Blocos Executados e a busca de pastas. Abre o
   Gestor (botão na barra de ferramentas) para registar uma pasta e
   criar o atalho no Spaces.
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

## 9. Registrar no menu de contexto

O Registrar (guia §11.4): corrido uma vez, regista **“Registrar no Play It!”** no menu de contexto do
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

## 10. Estado atual — o que está pronto, o que falta

| Peça | Estado |
|---|---|
| UI React (No Ar, fila, Spaces, Blocos Executados, pastas, Gestor, toolbar, layout travável) | ✅ Real e funcional; `npm run build` verificado |
| Comandos Tauri finos (`carregar_mapa`, `fila_*`, `obter_fila`, `registrar_execucao`, `versao_core`) | ✅ Escritos, delegam ao core, verificados com `cargo check` e no CI |
| Parser do mapa `.txt` | ✅ No `radio-core` (público); o Play It! só o chama |
| Motor de áudio (cpal/symphonia, crossfade, silêncio) | ✅ Implementado; saída de áudio real ainda por testar no PC da emissora (sem placa de som neste VM) |
| Registrar (`--install` / `--register`) | ✅ Implementado só com `std` (Windows via `reg.exe`, Linux via Nautilus/Dolphin) — **por testar o clique real no Windows**; o comando registado é `--register` |
| Registo de pastas, SQLite, utilizadores, ECAD | 🔶 Registo de pastas e ficheiros feito; login de operadores e relatório ECAD `.exp` em curso/em pausa — ver o plano de execução |
| CI Windows + Linux | ✅ Verde (play-it #17, tentativa 2, 08/12/2026) |

O crate `radio-core` existe e é público
(`https://github.com/therobertojr/radio-core`). O `cargo test` /
`cargo check` do `src-tauri` corre no CI (Windows + Linux). O
frontend foi verificado: `npm run build` (`tsc` + `vite build`) passa.

---

## 11. Testes e CI

- **Frontend:** `npm run build` (TypeScript estrito + Vite). Verificado
  neste scaffold.
- **Rust:** `cargo test --manifest-path src-tauri/Cargo.toml`.
- **CI:** `.github/workflows/ci.yml` — `ubuntu-latest` + `windows-latest`:
  `npm ci` + `npm run build`, `cargo test` e build Tauri
  (`.msi` no Windows; `.deb` no Linux).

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

---

## 13. Barra de ferramentas, Spaces, layout e Gestor

- **Barra de ferramentas** fixa no topo com todas as ações: Tocar,
  Pausar/Retomar, Pular, Parar, Carregar mapa, Limpar fila, Ligar/
  Desligar áudio, Gravar mix, Render offline, Registar execução,
  Reiniciar interface, Gestor, Travar layout e Repor layout.
- **Spaces** (botoneira de acesso rápido): cada botão tem volume
  próprio (0–100%) e pode ser marcado como loop (trilhas). O volume e
  o loop aplicam-se no motor (ganho por item, `radio-core`).
- **Fila de execução**: secção de já executados (0–20, omissão 5),
  futuro configurável (1–24 h, omissão 6 h), reordenação por setas ou
  arrastar (vale no motor) e botão “Voltar ao agora”.
- **Layout personalizável e travável**: mover/ocultar painéis; travar
  para ninguém desarrumar. Guarda em `localStorage`
  (`playit-layout-v1`) e em `playit-layout.json` na pasta de
  configuração da app.
- **Reiniciar interface**: re-lê estado, log, mapa e pastas sem parar
  o áudio nem limpar a fila.
- **Gestor**: cadastro de pastas de trabalho dentro do Play It!
  (título, categoria, código, ícone), com atalho para o Spaces num só
  passo e sem reiniciar. Só administradores mexem nas pastas (o login
  ainda não está ligado à UI — há um interruptor provisório). Persiste
  em `pastas.json`, o mesmo ficheiro que o Make It! lê.

Detalhe completo (incluindo categorias, pendências e onde fica cada
ficheiro): [`docs/EXECUCAO.md`](docs/EXECUCAO.md) §§8–10.

---

## 14. Temas — claro por omissão, personalizável (Material Design 3)

A pele da suíte segue o **Material Design 3** (Material You, do
Google — diretrizes em <https://m3.material.io>): papéis de cor,
escala tipográfica, formas consistentes e componentes Material. A
lógica de playout continua a do estudo de automação (tudo numa só
tela, No Ar + Próximo no topo, fila densa, log adjacente) — só a
pele é Material: superfícies claras, divisores de 1 px, elevação
suave em vez de bordas grossas, sem gradientes chamativos, sem
roxo/azul neon em tudo.

**Tokens de cor (papéis Material)** — tema claro, o padrão:

| Papel | Valor (claro) | Uso |
|---|---|---|
| `primary` | `#2563EB` | Destaque, seleção, foco, botões preenchidos |
| `on-primary` | `#FFFFFF` | Texto/ícone sobre o primary |
| `primary-container` | `#DBEAFE` | Fundo tonal (abas ativas) |
| `on-primary-container` | `#1E3A8A` | Texto sobre o container |
| `secondary` | `#475569` | Elementos secundários |
| `tertiary` | `#15803D` | Tocando / próximo / ok (verde) |
| `surface` | `#F2F3F5` | Fundo da aplicação |
| `surface-container` | `#FFFFFF` | Fundo dos painéis (cards) |
| `surface-variant` | `#E8EAED` | Inputs, botões, barras |
| `on-surface` | `#1A1D21` | Texto principal |
| `on-surface-variant` | `#5A636C` | Texto secundário |
| `outline` | `#D9DEE3` | Bordas e divisores (1 px) |
| `error` | `#DC2626` | “No ar” / erro — só para isto |

Os mesmos papéis existem nos temas Escuro, Estúdio (escuro
azulado) e Alto contraste, com valores próprios — ver
`src/lib/tema.ts` (`TEMAS_EMBUTIDOS`). O CSS lê os papéis como
variáveis `--md-primary`, `--md-surface`, … (com variáveis de
compatibilidade `--fundo`, `--fundo-painel`, …). **Os outros módulos
da suíte devem reutilizar estes papéis e valores** — é o que faz a
suíte parecer uma só família.

**Temas embutidos** (seletor “Tema” na barra de ferramentas):

| Tema | Descrição |
|---|---|
| Claro | O padrão — fundo claro, painéis brancos. |
| Escuro | Esquema escuro Material, para estúdio com pouca luz. |
| Estúdio | Escuro azulado, pensado para o monitor do ar. |
| Alto contraste | Texto preto sobre branco, bordas pretas. |
| Personalizado | As cores escolhidas pelo operador (ver abaixo). |

**Personalizar cores** — o botão “Personalizar cores” na barra de
ferramentas abre o painel de cores, que expõe os **papéis Material**
(primary, primary-container, secondary, tertiary, surface,
surface-container, on-surface, on-surface-variant, outline, error) —
não cores avulsas sem nome. Cada mudança aplica-se logo à tela
(pré-visualização imediata) e fica guardada; `on-primary` e
`on-primary-container` derivam-se do primary pelo contraste.
“Repor padrões” volta às cores do tema claro.

**Tipografia (escala Material, fonte de sistema):** relógio =
display (26 px, bold, tabular); título no ar = title large (17 px,
bold); rótulos de painel = label large (11 px, caixa alta); corpo =
body medium (13 px); botões = label large (500). Números tabulares
em todos os tempos e no relógio.

**Formas (uma escala, em toda a suíte):** listas densas 4 px,
chips/inputs/botões pequenos 8 px, cards/painéis 12 px, botões de
ação em pill (999 px). Elevação suave (`0 1px 2px` nos cards,
`0 4px 8px` no FAB) — nunca sombras pesadas.

**Componentes Material:** botões filled (primário), outlined e
text; chips de tipo; abas tonais (ativa = primary-container);
sliders e switches com o primary; FAB estendido (“Voltar ao agora”,
com ícone + texto). Ícones no estilo Material Symbols, como SVG
inline em `src/components/Icone.tsx` (play, pause, skip, stop,
loop, lock, refresh, close, up, down, folder, settings, volume,
search, check, arrow-right) — sem emojis, sem fonte externa.

**Onde persiste:** o tema viaja junto às preferências de layout —
`localStorage` (chave `playit-layout-v1`) e o ficheiro
`playit-layout.json` na pasta de configuração da app (Linux:
`~/.config/play-it/`; Windows: `%APPDATA%\play-it\`), gerido pelos
comandos `ler_config_layout` / `guardar_config_layout`. Não há
ficheiro próprio de tema. “Repor layout” não mexe no tema.

**Cores por tipo na fila** (faixa lateral de 4 px + chip com o código
do tipo, nunca só cor): música âmbar `MUS`, comercial verde `COM`,
vinheta azul `VIN`, trilha laranja `TRI`, hora certa cinza-azulado
`HC`, texto violeta `TXT`, pausa/comando
cinza. (A temperatura saiu da legenda: o código `TEMP` foi
descontinuado em 08/12/2026.) A legenda fica sempre visível no rodapé da fila. O item no ar
leva selo vermelho `NO AR`; o próximo, borda verde + selo `PROX`; o
já tocado fica cinzento; o item com erro, texto vermelho riscado +
`✕`.

Detalhe completo: [`docs/EXECUCAO.md`](docs/EXECUCAO.md) §12.

---

## 15. Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io),
certificate by [SignPath Foundation](https://signpath.org).

- Committers and reviewers: [Roberto Oliveira de Lima Junior](https://github.com/therobertojr)
- Approvers: [Roberto Oliveira de Lima Junior](https://github.com/therobertojr)

Privacy: this program will not transfer any information to other networked
systems unless specifically requested by the user or the person installing or
operating it.
