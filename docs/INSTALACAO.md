# Instalação — Play It!

Guia passo a passo para instalar tudo o que o Play It! precisa, no
**Windows 10/11** e no **Linux (Ubuntu/Debian)**. Os comandos são exatos:
copia e cola, um de cada vez, e confirma que cada um termina sem erro
antes de passar ao seguinte.

> Tempo estimado: 15–30 min (a maior parte é o download do Rust e das
> dependências Tauri no Linux).

---

## Índice

1. [Pré-requisitos (resumo)](#1-pré-requisitos-resumo)
2. [Windows 10/11 — passo a passo](#2-windows-1011--passo-a-passo)
3. [Linux Ubuntu/Debian — passo a passo](#3-linux-ubuntudebian--passo-a-passo)
4. [Clonar os 4 repositórios lado a lado](#4-clonar-os-4-repositórios-lado-a-lado)
5. [FFmpeg (áudios de teste e importação)](#5-ffmpeg-áudios-de-teste-e-importação)
6. [Verificar a instalação](#6-verificar-a-instalação)
7. [Problemas comuns na instalação](#7-problemas-comuns-na-instalação)

---

## 1. Pré-requisitos (resumo)

| Ferramenta | Versão mínima | Para quê |
|---|---|---|
| Git | qualquer recente | Clonar os repositórios |
| Rust (via `rustup`) | estável (stable) | Compilar o `src-tauri` e o `radio-core` |
| Node.js | **20+** | Frontend React/Vite e Tauri CLI |
| npm | vem com o Node | Instalar dependências JS |
| FFmpeg | qualquer recente | Gerar áudios de teste; importar áudios do WhatsApp (Opus/WMA) no futuro |
| Dependências Tauri (só Linux) | ver §3.3 | WebKitGTK, etc. — o WebView do Tauri no Linux |

O Play It! **não precisa de internet em runtime** — só na instalação
(downloads de pacotes) e para ir buscar o `radio-core` via git. Depois
de instalado, toca offline.

---

## 2. Windows 10/11 — passo a passo

### 2.1 Git

1. Vai a <https://git-scm.com/download/win> e descarrega o instalador.
2. Corre o instalador e aceita as opções por defeito.
3. Abre o **PowerShell** (ou o Terminal do Windows) e confirma:

```powershell
git --version
```

Deve mostrar algo como `git version 2.4x.x.windows.x`.

### 2.2 Rust (via rustup)

1. Vai a <https://rustup.rs> e descarrega o `rustup-init.exe`.
   (Alternativa direta: <https://win.rustup.rs/x86_64>.)
2. Corre o instalador e escolhe a opção **1** (instalação por defeito).
   O instalador pede o **Visual Studio Build Tools** (o Rust no Windows
   precisa do compilador C da Microsoft) — se ainda não os tens, instala
   primeiro o **Visual Studio 2022 Build Tools** com a carga de trabalho
   **“Desenvolvimento para desktop com C++”**:
   <https://visualstudio.microsoft.com/pt-br/downloads/> → “Ferramentas
   para Visual Studio” → “Build Tools para Visual Studio 2022”.
3. **Fecha e reabre o PowerShell** (para carregar o `PATH` novo) e confirma:

```powershell
rustc --version
cargo --version
```

Deve mostrar, por exemplo, `rustc 1.8x.x` e `cargo 1.8x.x`.

> Se `cargo` não for reconhecido, fecha o terminal e reabre; se continuar,
> verifica se `%USERPROFILE%\.cargo\bin` está no `PATH` do sistema.

### 2.3 Node.js 20+

1. Vai a <https://nodejs.org> e descarrega o **LTS** (20 ou superior).
2. Corre o instalador (aceita as opções por defeito — inclui o npm).
3. Fecha e reabre o PowerShell e confirma:

```powershell
node --version
npm --version
```

Deve mostrar `v20.x.x` (ou superior) e `npm 10.x.x` (ou superior).

### 2.4 FFmpeg

1. Vai a <https://www.gyan.dev/ffmpeg/builds/> e descarrega o
   `ffmpeg-release-essentials.zip`.
2. Extrai para `C:\ffmpeg` (fica `C:\ffmpeg\bin\ffmpeg.exe`).
3. Adiciona `C:\ffmpeg\bin` ao `PATH`:
   **Definições → Sistema → Sobre → Definições avançadas do sistema →
   Variáveis de Ambiente → Path → Editar → Novo → `C:\ffmpeg\bin` → OK**.
4. Fecha e reabre o PowerShell e confirma:

```powershell
ffmpeg -version
```

### 2.5 Tauri no Windows — nada a instalar à parte

No Windows, o Tauri usa o **WebView2** (Edge), que já vem com o
Windows 10/11 atualizado. O instalador `.msi` do Play It! traz o
bootstrapper do WebView2 embutido (`webviewInstallMode:
embedBootstrapper`): se o WebView2 não estiver instalado, o instalador
descarrega o runtime da Microsoft nessa altura — é preciso internet
nesse momento. Num PC sem internet e sem WebView2, instale antes o
runtime "Evergreen" a partir de outro PC:
<https://developer.microsoft.com/microsoft-edge/webview2/>.

---

## 3. Linux Ubuntu/Debian — passo a passo

Testado no Ubuntu 24.04. Os comandos usam `apt`; no Debian são os mesmos.

### 3.1 Git, curl e ferramentas de build

```bash
sudo apt update
sudo apt install -y git curl build-essential pkg-config
```

Confirma:

```bash
git --version
```

### 3.2 Rust (via rustup)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Aceita a opção **1** (instalação por defeito). Depois carrega o Rust na
sessão atual:

```bash
source "$HOME/.cargo/env"
```

Confirma:

```bash
rustc --version
cargo --version
```

> Para as próximas sessões, o `rustup` já deixa o `PATH` configurado
> (adiciona `source "$HOME/.cargo/env"` ao `~/.bashrc` se for preciso).

### 3.3 Dependências do Tauri no Linux

O Tauri 2 usa o WebView do sistema (WebKitGTK). Instala as bibliotecas
de desenvolvimento — **sem elas o `cargo build` do `src-tauri` falha
com erros de `pkg-config` / `webkit2gtk`**:

```bash
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  libssl-dev \
  libgtk-3-dev \
  pkg-config
```

Notas:

- `libwebkit2gtk-4.1-dev` — o WebView (a janela do Play It!).
- `libayatana-appindicator3-dev` — ícone na bandeja do sistema.
- `librsvg2-dev` — ícones SVG do bundle.
- `libssl-dev` — TLS (só usado em build; o runtime é offline).
- No Ubuntu 22.04 o pacote pode chamar-se `libwebkit2gtk-4.0-dev` em vez
  de `4.1` — nesse caso instala o `4.0` e ajusta se o Tauri reclamar.
  No Ubuntu 24.04 / Debian 12+, usa `4.1`.

### 3.4 Node.js 20+

**Não uses o Node do `apt` do Ubuntu** (é antigo). Usa o NodeSource:

```bash
curl -fsSL https://deb.nodesource.com/setup_20.x | sudo -E bash -
sudo apt install -y nodejs
```

Confirma:

```bash
node --version   # v20.x.x ou superior
npm --version    # 10.x.x ou superior
```

### 3.5 FFmpeg

```bash
sudo apt install -y ffmpeg
ffmpeg -version
```

---

## 4. Clonar os 4 repositórios lado a lado

Os 4 repositórios do projeto vivem lado a lado em
`~/workspace/radio-automacao/repos/` (no Windows:
`%USERPROFILE%\workspace\radio-automacao\repos\`). Esta disposição é
importante por dois motivos:

1. O `README` explica como usar o `radio-core` local por `path`
   (`radio-core = { path = "../radio-core" }`) em vez do git.
2. Os agentes do Antigravity (Manager) trabalham um por módulo, cada um
   no seu workspace — e todos dependem do `radio-core` primeiro
   (guia §8.2, regra 3).

```bash
mkdir -p ~/workspace/radio-automacao/repos
cd ~/workspace/radio-automacao/repos

git clone https://github.com/therobertojr/radio-core.git
git clone https://github.com/therobertojr/play-it.git
git clone https://github.com/therobertojr/make-it.git
git clone https://github.com/therobertojr/record-it.git
```

Resultado esperado:

```
repos/
├── radio-core/    ← crate Rust pura (parser, fila, log, faixas, blocos)
├── play-it/       ← este repositório (playout/automação)
├── make-it/       ← grade musical + mapa comercial (opcional)
└── record-it/     ← gravação de censura + relatórios de auditoria
```

> **Nota:** os 4 repositórios existem e são públicos no GitHub
> desde 08/12/2026
> (`github.com/therobertojr/radio-core`, `play-it`, `make-it`,
> `record-it`). Se um `git clone` falhar com `repository not found`,
> confirme o URL e a rede — não é o estado esperado.

Depois de clonar o `play-it`, instala as dependências JS:

```bash
cd ~/workspace/radio-automacao/repos/play-it
npm install
```

Isto cria `node_modules/` e `package-lock.json`. (O `npm ci` do CI usa o
`package-lock.json` — nunca apagues o ficheiro do repo.)

---

## 5. FFmpeg (áudios de teste e importação)

Os áudios de teste de `fixtures/audio/` já vêm gerados no repositório
(tons senoidais de 2 s — não são músicas reais). Se precisares de os
regenerar, ou de gerar outros tons:

```bash
cd ~/workspace/radio-automacao/repos/play-it/fixtures/audio

# Vinheta de teste — 880 Hz, 2 s
ffmpeg -y -f lavfi -i "sine=frequency=880:duration=2" -ar 44100 -ac 2 vinheta-teste.wav

# Música de teste — 440 Hz, 2 s
ffmpeg -y -f lavfi -i "sine=frequency=440:duration=2" -ar 44100 -ac 2 musica-teste.wav

# Spot de teste (comercial de código 55) — 660 Hz, 2 s
ffmpeg -y -f lavfi -i "sine=frequency=660:duration=2" -ar 44100 -ac 2 spot-0055-teste.wav
```

Verificar a duração:

```bash
ffprobe -v error -show_entries format=duration -of csv=p=0 vinheta-teste.wav
# 2.000000
```

O FFmpeg também é o fallback de decodificação do projeto para **Opus
(áudio do WhatsApp) e WMA** — formatos que o Symphonia não cobre bem
(guia §11.2). A importação direta de áudio do WhatsApp (`.ogg`/`.opus`,
`.m4a`) chega com o motor (Prompt 2) e com o Registrar.

---

## 6. Verificar a instalação

Corre, dentro de `play-it/`:

```bash
node --version     # v20+
npm --version      # 10+
cargo --version    # 1.8x+
rustc --version    # 1.8x+
git --version
ffmpeg -version    # primeira linha: ffmpeg version ...
npm run build      # tsc + vite build — deve terminar com "✓ built"
```

Se `npm run build` passar, o frontend está pronto. O passo seguinte
(`npm run tauri dev`) exige o `radio-core` — ver `docs/EXECUCAO.md`.

---

## 7. Problemas comuns na instalação

| Sintoma | Causa provável | Correção |
|---|---|---|
| `cargo: command not found` (Linux) | A sessão não carregou o `PATH` do rustup | `source "$HOME/.cargo/env"`; fecha e reabre o terminal |
| `cargo: command not found` (Windows) | Terminal aberto antes da instalação | Fecha e reabre o PowerShell; verifica `%USERPROFILE%\.cargo\bin` no `PATH` |
| `node --version` mostra v18 ou inferior | Node antigo do `apt`/do sistema | Reinstala pelo NodeSource (§3.4) ou pelo instalador LTS (§2.3) |
| `npm ci` falha: `package-lock.json` em falta | O lockfile não foi gerado | Corre `npm install` uma vez (gera o lockfile) e depois `npm ci` |
| `cargo build` falha: `webkit2gtk` / `pkg-config` | Dependências Tauri em falta (Linux) | Instala os pacotes do §3.3 e volta a correr |
| `git clone` do radio-core: `repository not found` | URL errado ou sem rede — os 4 repos são públicos desde 08/12/2026 | Confirme o URL (`github.com/therobertojr/radio-core`) e a rede |
| `ffmpeg: command not found` | FFmpeg não instalado / fora do `PATH` | §2.4 (Windows) ou §3.5 (Linux) |
| Build Tools em falta (Windows) | Rust precisa do compilador C da Microsoft | Instala o Visual Studio 2022 Build Tools com “Desenvolvimento para desktop com C++” (§2.2) |

---

## 8. Instalador unificado da suíte (para os colegas da emissora)

Este guia acima é para instalar a partir do código (desenvolvimento).
Para **usar** o programa, não é preciso compilar nada: há instaladores
prontos na aba **Releases** do GitHub.

- **Instalar os 3 programas de uma só vez:** descarregue
  `AutomacaoRadio-0.1.0-Windows-x64.exe` (Windows) ou
  `automacao-radio-0.1.0-linux.tar.gz` (Linux) na Release da suíte, em
  https://github.com/therobertojr/play-it/releases — guia completo em
  `instalador/README.md` neste repositório.
- **Instalar só o Play It!:** o `.msi` (Windows) ou o `.deb` (Linux)
  desta app, na mesma Release.

O instalador unificado não é assinado por certificado de código: no
Windows aparece o aviso do SmartScreen ("editor desconhecido") — é
esperado; clique em "Mais informações" e depois em "Executar mesmo
assim".
