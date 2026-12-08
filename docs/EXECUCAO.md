# Execução — Play It!

Como correr o Play It! em desenvolvimento e em produção, gerar o
instalador, configurar as pastas, fazer o primeiro uso e resolver os
problemas mais comuns — com o **erro exato e a correção**.

---

## Índice

1. [Rodar em desenvolvimento](#1-rodar-em-desenvolvimento)
2. [Rodar em produção (instalado)](#2-rodar-em-produção-instalado)
3. [Gerar o instalador](#3-gerar-o-instalador)
4. [Configurar as pastas](#4-configurar-as-pastas)
5. [Primeiro uso — passo a passo](#5-primeiro-uso--passo-a-passo)
6. [Solução de problemas comuns](#6-solução-de-problemas-comuns)
7. [O que não foi verificado neste scaffold](#7-o-que-não-foi-verificado-neste-scaffold)

---

## 1. Rodar em desenvolvimento

Pré-requisitos instalados ([`docs/INSTALACAO.md`](INSTALACAO.md)) e
dentro da pasta do repositório:

```bash
cd ~/workspace/radio-automacao/repos/play-it
```

### 1.1 UI + backend Tauri (o modo normal de desenvolver)

```bash
npm run tauri dev
```

Equivalente (a partir de `src-tauri/`):

```bash
cargo tauri dev
```

O que acontece:

1. O Vite arranca a UI em `http://localhost:1420`.
2. O Cargo compila o `src-tauri` (incluindo o `radio-core`) e abre a
   janela do Play It! com a UI lá dentro.
3. Alterações ao React recarregam a quente (HMR); alterações ao Rust
   recompilam e reiniciam a janela.

### 1.2 Só a UI (sem backend — modo de exemplo)

```bash
npm run dev
```

Abre <http://localhost:1420> no navegador. A UI mostra o aviso
**“Modo de exemplo”** e usa os dados de `src/lib/exemplo.ts` (mapa
06:00–08:00 do manual do Playlist Digital 5). Serve para trabalhar no
layout sem compilar Rust — mas **nenhum comando Tauri funciona** neste
modo (carregar mapa, fila, registo de execução). É o modo em que este
scaffold foi testado.

### 1.3 Só o build do frontend (verificação rápida)

```bash
npm run build
```

Corre o TypeScript estrito (`tsc`) e o build de produção do Vite.
Saída esperada (versões exatas variam):

```
vite v5.4.x building for production...
✓ 40 modules transformed.
dist/index.html                   0.42 kB
dist/assets/index-*.css           4.68 kB
dist/assets/index-*.js          153.16 kB
✓ built in ~1s
```

Se o `tsc` falhar, lê o erro: é quase sempre um tipo em falta num
componente (`src/components/`) ou numa chamada em `src/lib/api.ts`.

---

## 2. Rodar em produção (instalado)

Depois de gerar o instalador (§3) e de o instalar:

- **Windows:** Menu Iniciar → **Play It!**. O executável fica em
  `C:\Program Files\PlayIt\play-it.exe` (instalação por defeito do `.msi`).
- **Linux (.deb):** Menu de aplicações → **Play It!**; ou no terminal:
  `play-it`. O binário fica em `/usr/bin/play-it`.
- **Linux (.AppImage):** dá permissão de execução e corre o ficheiro:

```bash
chmod +x Play_It-0.1.0-x86_64.AppImage
./Play_It-0.1.0-x86_64.AppImage
```

O Play It! arranca na tela inicial (No Ar + fila + botoneira). Não
precisa de internet nem de conta — tudo local e offline.

**Flags de linha de comando** (o mesmo binário faz de Registrar — ver
`docs/REGISTRAR.md`):

```bash
play-it --install                # regista o menu de contexto (uma vez)
play-it --register <ficheiro>    # regista um áudio para o PC do ar
play-it --uninstall              # remove o menu de contexto
play-it --version                # mostra a versão
play-it --help                   # mostra a ajuda
```

---

## 3. Gerar o instalador

```bash
cd ~/workspace/radio-automacao/repos/play-it
npm run tauri build
```

Equivalente:

```bash
cargo tauri build   # dentro de src-tauri/
```

O que sai (em `src-tauri/target/release/bundle/`):

| SO | Artefactos |
|---|---|
| Windows | `msi/Play_It-0.1.0-x64.msi` (instalador; inclui WebView2 se preciso) |
| Linux | `deb/play-it_0.1.0_amd64.deb` e `appimage/Play_It-0.1.0-x86_64.AppImage` |

A lista de alvos vem de `src-tauri/tauri.conf.json` →
`bundle.targets: ["msi", "deb", "appimage"]`. Para mudar (ex.: juntar
`nsis` no Windows), edita essa lista.

> **Atenção:** o build completo de Tauri exige as dependências de sistema
> listadas em `docs/INSTALACAO.md` — no Linux, sem
> `libwebkit2gtk-4.1-dev` e companhia, o build falha (ver §6).

---

## 4. Configurar as pastas

O Play It! trabalha com **pastas registadas** — a filosofia do Áudio
Master: “a pasta é a verdade” (guia §2.3). Não há cadastro obrigatório
de áudio: o que está na pasta, está no ar.

Estrutura recomendada (guia §7) — cria-a antes do primeiro uso:

```
~/Radio/
├── Musicas_FM/     ← músicas (código MUS:<código>)
├── Vinhetas/       ← vinhetas VH / VHC
├── Comerciais/     ← spots; o nome começa pelo código: 0055 - Cliente X.mp3
├── Trilhas/        ← trilhas TRILHA:<código>
├── HoraCerta/      ← vozes da hora certa (ficheiros HH + MM)
├── Temperatura/    ← vozes da temperatura
├── Textos/         ← textos ao vivo (.rtf / .txt)
├── Mapas/          ← mapas comerciais do dia: 2026-12-08-seg.txt
├── Grades/         ← grades musicais (Grade-Semanal/seg.txt … dom.txt)
├── Entrada/        ← pasta vigiada: o Registrar copia para aqui
└── Gravacoes/      ← gravações do Record It! (futuro)
```

No Windows, `~/Radio/` é `%USERPROFILE%\Radio\` (ex.:
`C:\Users\Roberto\Radio\`).

**Estado neste scaffold:** a tela **Pastas** mostra as pastas de exemplo
(`src/lib/exemplo.ts`). O registo real de pastas — guardar caminho +
código em SQLite (`radio.db`) e num `pastas.json` legível (guia §7) — é
uma fatia seguinte (Make It! / configuração do Play It!). Até lá, usa
esta estrutura de pastas e o mapa de exemplo em `fixtures/mapas/`.

---

## 5. Primeiro uso — passo a passo

1. **Instala** tudo ([`docs/INSTALACAO.md`](INSTALACAO.md)).
2. **Cria a estrutura de pastas** do §4 e copia os áudios de teste:

```bash
mkdir -p ~/Radio/{Musicas_FM,Vinhetas,Comerciais,Trilhas,HoraCerta,Textos,Mapas}
cp fixtures/audio/vinheta-teste.wav ~/Radio/Vinhetas/
cp fixtures/audio/musica-teste.wav ~/Radio/Musicas_FM/
cp fixtures/audio/spot-0055-teste.wav ~/Radio/Comerciais/
cp fixtures/mapas/2026-12-08-seg.txt ~/Radio/Mapas/
```

3. **Arranca em dev:**

```bash
npm run tauri dev
```

4. Na tela inicial, clica em **“Carregar mapa do dia (.txt)”** — o
   Play It! lê `fixtures/mapas/2026-12-08-seg.txt` com o parser do
   `radio-core` e monta a fila do dia (06:00–08:00).
5. Explora a **botoneira** (abas Vinhetas / Comerciais / Efeitos /
   Hora certa): cada botão adiciona o item à fila sem parar o ar.
6. Vê os **Blocos Executados** (o que já foi ao ar, com origem) e usa a
   **busca de pastas** para encontrar uma pasta por nome ou código.
7. **Regista um áudio de teste** com o Registrar (ver
   `docs/REGISTRAR.md`):

```bash
# Windows (PowerShell, depois de instalado)
play-it --install
play-it --register "C:\Users\Roberto\Downloads\spot-teste.mp3"
```

---

## 6. Solução de problemas comuns

### 6.1 `npm run tauri dev` falha: `error: failed to get 'radio-core' as a dependency of 'play-it'`

**Erro exato (exemplo):**

```
error: failed to get `radio-core` as a dependency of `play-it`
Caused by: failed to load source for dependency `radio-core`
Caused by: Unable to update https://github.com/therobertojr/radio-core
Caused by: object not found - no match for id (...)
```

**Causa:** o repositório `radio-core` ainda não existe (ou não é
público) no GitHub. **Correção:** usa o `radio-core` local por `path`
quando ele existir ao lado (ver `README.md` §8):

```toml
# src-tauri/Cargo.toml — substituir a linha do git por:
radio-core = { path = "../radio-core" }
```

Se o `../radio-core` também não existir, o core ainda está a ser
construído em paralelo — trabalha só na UI (`npm run dev`, modo de
exemplo) até ele chegar.

### 6.2 `npm run tauri dev` falha: `cargo: command not found`

**Causa:** Rust não instalado ou fora do `PATH`. **Correção:**
`docs/INSTALACAO.md` §2.2 (Windows) ou §3.2 (Linux) — instala via
`rustup` e reabre o terminal.

### 6.3 Build no Linux falha: `Package webkit2gtk-4.1 was not found in the pkg-config search path`

**Erro exato (exemplo):**

```
error: failed to run custom build command for `webkit2gtk-sys`
Caused by: Package webkit2gtk-4.1 was not found in the pkg-config search path.
```

**Causa:** dependências Tauri em falta. **Correção:**

```bash
sudo apt install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev libssl-dev libgtk-3-dev pkg-config
```

Depois volta a correr `npm run tauri dev`. (No Ubuntu 22.04, o pacote
pode ser `libwebkit2gtk-4.0-dev` — ver `docs/INSTALACAO.md` §3.3.)

### 6.4 `npm ci` falha: `npm error code EUSAGE — clean-install ... must have a lockfile`

**Erro exato:** `npm error ... The npm ci command can only install with an existing package-lock.json`.

**Causa:** o `package-lock.json` não existe (ou foi apagado).
**Correção:** corre `npm install` uma vez (gera o lockfile) e depois
`npm ci`.

### 6.5 A janela abre mas mostra “Modo de exemplo”

**Causa:** a UI está a correr só com `npm run dev` (sem o backend), ou
o comando Tauri falhou. **Correção:** corre `npm run tauri dev` em vez
de `npm run dev`; abre a consola do navegador (F12) e vê o aviso
`Comando Tauri "…" falhou` — o texto do erro diz qual o comando e porquê.

### 6.6 `npm run build` falha no `tsc`: `error TS2307: Cannot find module ...`

**Causa:** dependências JS por instalar ou import com caminho errado.
**Correção:** corre `npm install`; se persistir, confirma que o ficheiro
existe em `src/` e que o import usa o caminho relativo certo
(`../lib/api`, `./components/NoAr`, …).

### 6.7 O mapa carrega mas a fila fica vazia / com erro

**Causa:** o ficheiro `.txt` tem um código desconhecido ou um horário
mal escrito. **Correção:** abre o `.txt` e confirma a gramática em
`docs/FORMATO-TXT.md` — horário `HH:MM`, itens separados por vírgula,
linhas `# comentário` ignoradas. Código desconhecido (ex.: `ZZ`) devolve
erro com o nº da linha — corrige a linha e volta a carregar. O parser
nunca quebra o resto do mapa por causa de um item.

### 6.8 `play-it --install` no Windows 11: o menu não aparece no botão direito

**Causa:** no Windows 11, verbos clássicos de registo só aparecem no
menu clássico (“Mostrar mais opções”), não no menu compacto moderno.
**Correção:** botão direito no áudio → **“Mostrar mais opções”** →
“Registrar no Play It!”. É o comportamento documentado (guia §11.4);
o menu compacto moderno exigiria uma extensão `IExplorerCommand` —
fora do MVP. Ver `docs/REGISTRAR.md`.

---

## 7. O que não foi verificado neste scaffold

Honestidade sobre o que foi e não foi testado, para ninguém afirmar o
contrário:

- ✅ **Verificado:** `npm install` + `npm run build` (`tsc` + `vite build`)
  passam nesta máquina (Node v24.22.1, 08/12/2026). Áudios de teste
  gerados com FFmpeg 8.1.2 e confirmados com `ffprobe` (2,000000 s cada).
- ❌ **Não verificado — `cargo check` / `cargo test` do `src-tauri`:**
  não há Rust instalado nesta máquina (`cargo: command not found`) e o
  `radio-core` ainda não existe no GitHub (verificado em 08/12/2026).
  Os comandos Tauri estão escritos contra o contrato (nomes exatos) com
  as assunções A1–A8 documentadas em `src-tauri/src/lib.rs` — o primeiro
  `cargo check` depois de o core existir vai confirmar ou corrigir essas
  assunções.
- ❌ **Não verificado — `npm run tauri dev` / janela real:** depende do
  ponto anterior (Rust + core).
- ❌ **Não verificado — build Tauri (`.msi` / `.deb` / `.AppImage`):**
  depende dos pontos anteriores + dependências de sistema.
- ❌ **Não verificado — Registrar no Windows:** o código usa só `std`
  (`reg.exe`) e a lógica foi revista, mas não foi corrido num Windows
  real (esta máquina é Linux).
- ❌ **Não verificado — motor de áudio:** é o Prompt 2; `audio.rs` é só
  o trait/esqueleto, sem nenhuma chamada a `cpal`/`symphonia`.
