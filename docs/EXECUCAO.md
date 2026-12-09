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
8. [Barra de ferramentas, Spaces, layout e reinício suave](#8-barra-de-ferramentas-spaces-layout-e-reinício-suave)
9. [Gestor — cadastro de pastas de trabalho](#9-gestor--cadastro-de-pastas-de-trabalho)
10. [O que ficou pendente (desta fatia)](#10-o-que-ficou-pendente-desta-fatia)
11. [O que não foi verificado](#11-o-que-não-foi-verificado)
12. [Temas — claro por omissão, personalizável](#12-temas--claro-por-omissão-personalizável)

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
06:00–08:00). Serve para trabalhar no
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

O Play It! trabalha com **pastas registadas** — “a pasta é a verdade”.
Não há cadastro obrigatório de áudio: o que está na pasta, está no ar.
As pastas registam-se no **Gestor** (ver §8) e ficam em `pastas.json`
na pasta base, o mesmo ficheiro que o Make It! lê.

Estrutura recomendada (guia §7) — cria-a antes do primeiro uso:

```
~/Radio/
├── Musicas_FM/     ← músicas (código MUS:<código>)
├── Vinhetas/       ← vinhetas VH / VHC
├── Comerciais/     ← spots; o nome começa pelo código: 0055 - Cliente X.mp3
├── Trilhas/        ← trilhas TRILHA:<código>
├── HoraCerta/      ← vozes da hora certa (ficheiros HH + MM)
├── Textos/         ← textos ao vivo (.rtf / .txt)
├── Mapas/          ← mapas comerciais do dia: 2026-12-08-seg.txt
├── Grades/         ← grades musicais (Grade-Semanal/seg.txt … dom.txt)
├── Entrada/        ← pasta de entrada: o Registrar copia para aqui
└── Gravacoes/      ← gravações do Record It!
```

No Windows, `~/Radio/` é `%USERPROFILE%\Radio\` (ex.:
`C:\Users\Roberto\Radio\`).

**Estado atual:** a tela **Pastas** mostra as pastas do Gestor (ou as
de exemplo sem backend). O registo vive em `pastas.json` na pasta base;
o índice SQLite (`radio.db`, guia §7) continua a ser uma fatia seguinte.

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

4. Na tela inicial, clica em **“Carregar mapa”** na barra de
   ferramentas — o Play It! lê `fixtures/mapas/2026-12-08-seg.txt` com
   o parser do `radio-core` e monta a fila do dia (06:00–08:00).
5. Explora os **Spaces** (abas Vinhetas / Comerciais / Efeitos /
   Hora certa): cada botão adiciona o item à fila sem parar o ar.
   Cada botão tem volume próprio e pode ser marcado como loop.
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

**Causa:** o repositório `radio-core` não foi encontrado no URL
usado (URL errado, repo privado noutra conta, ou sem rede). Os 4
repos são públicos desde 08/12/2026
(`github.com/therobertojr/radio-core`). **Correção:** confirme o URL
no `Cargo.toml`; como recurso, usa o `radio-core` local por `path`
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

## 8. Barra de ferramentas, Spaces, layout e reinício suave

### 8.1 Barra de ferramentas

Fixa no topo: Tocar, Pausar/Retomar, Pular, Parar, Carregar mapa,
Limpar fila, Ligar/Desligar áudio, Gravar mix, Render offline,
Registar execução, Reiniciar interface, Gestor, Travar layout e Repor
layout. São as mesmas ações que já existiam espalhadas pelos painéis.

### 8.2 Spaces (botoneira de acesso rápido)

Painel de botões por abas. Cada botão tem:

- **Volume próprio (0–100%)** — vale quando o botão é disparado; se o
  áudio desse botão estiver no ar, o volume aplica-se já (o motor guarda
  um ganho por item; ver `motor_definir_volume_atual` / `..._fila`).
- **Loop** — o botão em loop repete o áudio até o operador o parar ou
  pular (o motor repõe o item no início; conta uma só execução no log).
  Trilhas entram em loop por omissão quando o atalho vem do Gestor.

Os botões dos Spaces e os seus volumes/loops guardam-se nas
preferências de layout (`playit-layout-v1`, ver §8.4).

### 8.3 Fila de execução

- **Já executados** em cima, com o número visível configurável (0–20,
  omissão 5) — vem do log do motor.
- **A seguir**, só até N horas no futuro a partir do item atual
  (1–24 h, omissão 6 h).
- **Reordenar**: setas ↑/↓ em cada linha, ou arrastar a linha. A ordem
  passa a valer no motor (`motor_mover_fila`); sem backend, só vale
  nesta tela (modo de exemplo). Com o layout travado, reordenar fica
  desabilitado.
- **“Voltar ao agora”**: quando o operador rola a fila para longe do
  item atual, aparece um botão flutuante que rola de volta ao item em
  execução.

### 8.4 Layout personalizável (e travável)

Cada painel (No Ar, Fila, Spaces, Blocos Executados, Pastas, Gestor,
Áudio e testes) pode ser **movido** (↑/↓) e **escondido** (✕) com os
controlos no topo do painel. **“Travar layout”** na barra de
ferramentas desabilita mover/ocultar — é a trava para depois de
“arrumar a casa”. **“Repor layout”** repõe a ordem e a visibilidade
originais (não repõe volumes, loops nem atalhos dos Spaces).

Onde fica guardado:

- `localStorage` do WebView, chave `playit-layout-v1` (sempre);
- ficheiro `playit-layout.json` na pasta de configuração da app
  (Linux: `~/.config/play-it/`; Windows:
  `%APPDATA%\play-it\`) — espelho do `localStorage`, gerido pelos
  comandos `ler_config_layout` / `guardar_config_layout`. Se o ficheiro
  faltar ou estiver corrompido, o `localStorage` manda.

### 8.5 Reiniciar a interface sem parar a grade

O botão **“Reiniciar interface”** re-lê o estado do motor, o log, o
mapa (pré-visualização) e as pastas — **sem** parar o áudio, sem
limpar a fila e sem tocar no item no ar. É um reinício suave da UI:
o motor e a thread de áudio sobrevivem. (Não é um reinício do
processo: a janela Tauri não é recarregada.)

## 9. Gestor — cadastro de pastas de trabalho

O Gestor é o painel de registo das pastas do acervo, dentro do
Play It! (não é um executável à parte). Fica como painel na tela
inicial; o botão **“Gestor”** na barra de ferramentas mostra-o ou
esconde-o.

### 9.1 Registar uma pasta

1. Escreva o **título** (ex.: “Vinhetas de Verão”).
2. O **código** é sugerido a partir do título e pode ser editado
   (campo “Registrar”). Validação: 1–10 caracteres, só `A–Z0–9`, sem
   colidir com os reservados `VH` / `VHC` / `HC` / `TEMP` nem com
   códigos de pastas existentes.
3. Escreva o **diretório** (ex.: `C:\Radio\Vinhetas\Verao` ou
   `~/Radio/Vinhetas/Verao`). Não há seletor de pasta nativo nesta
   versão — o caminho escreve-se à mão.
4. Escolha a **categoria** e, se quiser, um **ícone**.

Categorias e comportamento no ar:

| Categoria | Comportamento |
|---|---|
| Músicas | Sorteio da pasta na grade e no mapa. |
| Comerciais | Ficheiros registados por código numérico; vão ao ar pelo mapa. |
| Textos | Só `.txt`/`.rtf` — leitura ao vivo, sem áudio. |
| Vinhetas | Sorteio com rodízio (evita repetição). |
| Trilhas | Fica em loop até o operador parar; o botão dos Spaces entra em loop. |
| Locuções | Locuções gravadas; no motor, por agora, comporta-se como música (sorteio). |
| Hora certa | Procura o ficheiro `HHMM.mp3` da hora atual. |
| Pausa | Insere uma pausa no bloco, sem áudio. Sem ação no motor, por agora. |
| Comando | Guarda uma linha de comando (ex.: `SAT ON`). Execução **ainda não implementada**. |

Não há categorias personalizadas: as categorias são estas nove.

### 9.2 Ícones

Os ícones vêm da pasta `Icones` dentro da pasta base da rádio
(`<pasta base>/Icones/*.png|*.ico|*.svg|*.jpg`). Se a pasta não
existir, o Gestor mostra como a criar. O ícone fica guardado no
cadastro da pasta (`pastas.json`, campo `icone`).

### 9.3 Editar e remover

- **Editar** carrega a pasta no formulário; guardar atualiza o cadastro.
- **Remover só remove o cadastro** — os ficheiros no disco ficam
  intactos (o Gestor avisa disto antes de remover).

### 9.4 Atalho para o Spaces num só passo

No fim de cada linha da lista há o botão **“→ Spaces”**: cria logo um
botão na aba **Pastas** do painel Spaces, que sorteia um ficheiro da
pasta quando disparado — **sem reiniciar o programa**. Pastas de
trilha criam o botão já em loop. O atalho fica guardado nas
preferências de layout.

### 9.5 Quem pode mexer nas pastas

Só operadores com papel de **administrador** criam, editam ou removem
pastas. O login de operadores com papéis ainda não está ligado à UI —
por agora, o Gestor tem um interruptor provisório (“Estou a operar
como administrador”) e o flag `admin` fica guardado no layout
(`playit-layout-v1`). Quando o login existir, este flag passa a vir do
login e o interruptor desaparece.

### 9.6 Onde fica guardado (e a relação com o Make It!)

`pastas.json` na pasta base da rádio — **o mesmo ficheiro que o
Make It! lê e escreve** (aba “Cadastro de pastas”). Os dois leem o
mesmo cadastro. Duas ressalvas:

- Os campos extra do Gestor (`icone`, `comando`) e as categorias novas
  (`locucao`, `pausa`, `comando`) ainda não são conhecidos pelo
  Make It!: ele lê o ficheiro sem quebrar, mas se voltar a guardá-lo,
  os campos `icone`/`comando` perdem-se e as três categorias aparecem
  sem rótulo. A extensão do Make It! para estes campos é uma pendência
  (ver §10).
- Sem backend (modo de exemplo), o Gestor trabalha sobre as pastas de
  exemplo e guarda só em `localStorage` — nada é escrito em disco.

### 9.7 Ficheiros registados — tipo, código e validade

Abaixo da lista de pastas, o Gestor mostra os **ficheiros registados**
do cadastro central (`registos.json` na pasta base): nome, tipo,
código único e validade de cada um. Sem validade, a linha diz “Sem
validade — veicula desde o registo”; com validade, mostra o intervalo
e assinala os ficheiros expirados (“fora da validade — não vai ao
ar”) e os ainda não válidos.

- **Editar** (só administrador): muda o tipo, o código e a validade
  (datas com data e hora); a caixa “Sem validade” limpa as duas datas.
  O código é único por ficheiro — um código já usado por outro ficheiro
  é recusado (exceto entre comerciais em rodízio).
- **Remover** (só administrador): tira só o cadastro — o ficheiro no
  disco fica intacto.
- **Importar sidecars**: lê os sidecars `<ficheiro>.registro.json`
  das pastas da rádio para o cadastro central (migração do formato
  antigo, que só tinha sidecars).

Ver `docs/REGISTRAR.md` §10 e `radio-core/docs/REGISTRO-FICHEIROS.md`.

## 10. O que ficou pendente (desta fatia)

- **Temperatura (descontinuada em 08/12/2026):** a emissora não usa
  leitura de temperatura. A categoria saiu do Gestor, o código `TEMP`
  deixou de resolver e deixou de ser um código padrão (continua
  reservado, para não poder ser recriado com outro significado).
  Pastas antigas de temperatura ficam no cadastro marcadas como
  descontinuadas e já não vão ao ar; mapas com `TEMP` dão um aviso de
  validação e o item é descartado, sem quebrar o mapa.
- **Comando:** a linha fica guardada no cadastro; o Play It! ainda não
  a executa (sem disparo de rede/relé).
- **Pausa:** a categoria existe; o motor ainda não insere pausas
  programadas a partir dela.
- **Locução:** sem tipo próprio no motor — comporta-se como música.
- **Make It!:** alargar os tipos de pasta e os campos `icone`/`comando`
  na aba “Cadastro de pastas”, para o `pastas.json` não perder dados
  quando é guardado lá.
- **Seletor de diretório nativo:** o caminho da pasta escreve-se à mão;
  falta o diálogo de escolha de pasta (plugin de diálogo do Tauri).
- **`cargo test` do `src-tauri` neste VM:** não liga por falta do
  runtime `webkit2gtk-4.1` (ver §11). `cargo check`, `cargo clippy` e
  `cargo fmt` passam; os testes do `radio-core` passam.

## 11. O que não foi verificado

Honestidade sobre o que foi e não foi testado, para ninguém afirmar o
contrário:

- ✅ **Verificado:** `npm install` + `npm run build` (`tsc` + `vite build`)
  passam nesta máquina (Node v24.22.1, 08/12/2026). Áudios de teste
  gerados com FFmpeg 8.1.2 e confirmados com `ffprobe` (2,000000 s cada).
- ✅ **Verificado (08/12/2026):** `cargo check --all-targets`,
  `cargo clippy --all-targets -- -D warnings` e `cargo fmt --check` do
  `src-tauri` passam; `cargo test` do `radio-core` passa (54 testes,
  incluindo ganho por item, loop e reordenação da fila).
- ❌ **Não verificado — `cargo test` do `src-tauri` neste VM:** os
  testes compilam (`cargo check --all-targets` passa) mas não ligam —
  falta o runtime `libwebkit2gtk-4.1` (nem sequer existe
  `libwebkit2gtk-4.1.so` no sistema) e o `apt` não tem os pacotes. No
  CI (GitHub Actions, com as dependências instaladas) os testes devem
  correr; aqui, ficam por correr até o ambiente ter as dependências.
- ❌ **Não verificado — `npm run tauri dev` / janela real:** depende do
  ponto anterior (Rust + core).
- ❌ **Não verificado — build Tauri (`.msi` / `.deb` / `.AppImage`):**
  depende dos pontos anteriores + dependências de sistema.
- ❌ **Não verificado — Registrar no Windows:** o código usa só `std`
  (`reg.exe`) e a lógica foi revista, mas não foi corrido num Windows
  real (esta máquina é Linux).
- ❌ **Não verificado — motor de áudio:** é o Prompt 2; `audio.rs` é só
  o trait/esqueleto, sem nenhuma chamada a `cpal`/`symphonia`.

---

## 12. Temas — claro por omissão, personalizável (Material Design 3)

A pele da suíte segue o **Material Design 3** (Material You, do
Google — diretrizes em <https://m3.material.io>): papéis de cor,
escala tipográfica, formas consistentes e componentes Material. A
lógica de playout continua a do estudo de automação — só a pele é
Material.

### 12.1 O que mudou (08/12/2026)

O tema escuro deixou de ser o padrão. O Play It! arranca no **tema
claro** Material (surface `#F2F3F5`, surface-container `#FFFFFF`,
outline `#D9DEE3` de 1 px, on-surface `#1A1D21`), com tipografia de
sistema em base de 13 px, números tabulares em tempos e relógio,
relógio de 26 px em negrito no topo e rótulos de painel de 11 px em
caixa alta. O redesenho segue o estudo visual dos programas de
automação (`~/workspace/research_notes/visuais-automacao-radio-20261208-2015/report.md`,
§3): uma só tela densa, No Ar e Próximo sempre no topo, fila como a
maior área (≥ 45% da altura), Blocos Executados adjacente à fila e
botoneira de botões quadrados coloridos por categoria — agora com
cards de 12 px, elevação suave, botões em pill e ícones estilo
Material Symbols.

### 12.2 Tokens de cor (papéis Material) — para reutilizar na suíte

Os papéis abaixo são o contrato visual da suíte: os outros módulos
(Make It!, Record It!) devem usar os mesmos papéis e valores, para a
suíte parecer uma só família. Código: `src/lib/tema.ts`
(`TEMAS_EMBUTIDOS`, `TemaCores`); o CSS lê os papéis como variáveis
`--md-primary`, `--md-surface`, … (com variáveis de compatibilidade
`--fundo`, `--fundo-painel`, …).

| Papel | Claro | Escuro | Estúdio | Alto contraste | Uso |
|---|---|---|---|---|---|
| `primary` | `#2563EB` | `#8AB4F8` | `#38BDF8` | `#0033CC` | Destaque, seleção, foco, botões filled |
| `on-primary` | `#FFFFFF` | `#003A6B` | `#082F49` | `#FFFFFF` | Texto/ícone sobre o primary |
| `primary-container` | `#DBEAFE` | `#1D4ED8` | `#0C4A6E` | `#DBEAFE` | Fundo tonal (abas ativas) |
| `on-primary-container` | `#1E3A8A` | `#DBEAFE` | `#E0F2FE` | `#002080` | Texto sobre o container |
| `secondary` | `#475569` | `#94A3B8` | `#7DD3FC` | `#333333` | Elementos secundários |
| `tertiary` | `#15803D` | `#4ADE80` | `#34D399` | `#006600` | Tocando / próximo / ok (verde) |
| `surface` | `#F2F3F5` | `#101214` | `#0E1622` | `#FFFFFF` | Fundo da aplicação |
| `surface-container` | `#FFFFFF` | `#171A1D` | `#16222F` | `#FFFFFF` | Fundo dos painéis (cards) |
| `surface-variant` | `#E8EAED` | `#1E2226` | `#1B2A3A` | `#F2F2F2` | Inputs, botões, barras |
| `on-surface` | `#1A1D21` | `#E8EAED` | `#E6EDF3` | `#000000` | Texto principal |
| `on-surface-variant` | `#5A636C` | `#9AA0A6` | `#93A5B5` | `#333333` | Texto secundário |
| `outline` | `#D9DEE3` | `#2C3136` | `#2A3B4D` | `#000000` | Bordas e divisores (1 px) |
| `error` | `#DC2626` | `#F87171` | `#F87171` | `#CC0000` | “No ar” / erro — só para isto |

O vermelho (error) fica reservado a “no ar”/erro e o verde
(tertiary) a tocando/próximo/ok; o primary azul só marca seleção,
foco e ações — nada de roxo/azul neon em tudo, nada de gradientes
chamativos.

**Tipografia (escala Material, fonte de sistema):** relógio =
display (26 px, bold, tabular); título no ar = title large (17 px,
bold); rótulos de painel = label large (11 px, caixa alta); corpo =
body medium (13 px); botões = label large (500).

**Formas (uma escala, em toda a suíte):** listas densas 4 px,
chips/inputs/botões pequenos 8 px, cards/painéis 12 px, botões de
ação em pill (999 px). Elevação suave (`--elevacao-1` nos cards,
`--elevacao-3` no FAB) — nunca sombras pesadas.

**Componentes Material:** botões filled (primário), outlined e
text; chips de tipo; abas tonais (ativa = primary-container);
sliders e switches com o primary; FAB estendido (“Voltar ao agora”,
com ícone + texto). Ícones no estilo Material Symbols, como SVG
inline em `src/components/Icone.tsx` (play, pause, skip, stop,
loop, lock, lock-open, refresh, close, up, down, folder, settings,
volume, search, check, arrow-right) — sem emojis, sem fonte de
ícones externa, sem dependência de rede.

### 12.3 Temas embutidos e personalizar cores

O seletor **“Tema”** na barra de ferramentas troca o tema logo, sem
recarregar:

| Tema | Quando usar |
|---|---|
| **Claro** (omissão) | O padrão — luz de estúdio, monitores antigos. |
| **Escuro** | Esquema escuro Material, para estúdio com pouca luz. |
| **Estúdio** | Escuro azulado, pensado para o monitor do ar. |
| **Alto contraste** | Texto preto sobre branco, bordas pretas. |
| **Personalizado** | As cores escolhidas pelo operador (abaixo). |

O botão **“Personalizar cores”** (ao lado do seletor, na barra de
ferramentas) abre o painel de cores, que expõe os **papéis Material**
(primary, primary-container, secondary, tertiary, surface,
surface-container, on-surface, on-surface-variant, outline, error)
— não cores avulsas sem nome. Cada mudança aplica-se **logo** à
tela (o tema passa a “Personalizado”) e o painel mostra uma
pré-visualização com um exemplo de painel, de destaque, de aba ativa
e do selo NO AR. `on-primary` e `on-primary-container` derivam-se do
primary pelo contraste (luminância). **“Repor padrões”** volta às
cores do tema claro. **“Concluir”** fecha o painel — as cores já
estão guardadas.

### 12.4 Onde fica guardado

O tema viaja **junto às preferências de layout** — não há ficheiro
próprio de tema:

- `localStorage` do WebView, chave `playit-layout-v1` (campo `tema`
  + campo `temaPersonalizado`), sempre;
- ficheiro `playit-layout.json` na pasta de configuração da app
  (Linux: `~/.config/play-it/`; Windows: `%APPDATA%\play-it\`) —
  espelho do `localStorage`, gerido pelos comandos
  `ler_config_layout` / `guardar_config_layout` (os mesmos do layout;
  não foi preciso mexer no Rust).

Código: `src/lib/tema.ts` (temas embutidos, validação das cores,
`aplicarTema()` que escreve as variáveis CSS no `<html>`) e
`src/components/SeletorTema.tsx` (o painel de cores). Todo o
`src/styles.css` lê só variáveis CSS — por isso a troca é imediata.
“Repor layout” repõe ordem e visibilidade dos painéis, mas **não**
mexe no tema.

### 12.5 Cores por tipo e estados na fila

Cada linha da fila tem **faixa lateral de 4 px + chip com o código do
tipo** — nunca só cor, e o tipo repete-se sempre em texto:

| Tipo | Chip | Cor |
|---|---|---|
| Música | MUS | Âmbar `#D97706` |
| Comercial | COM | Verde `#15803D` |
| Vinheta | VIN | Azul `#2563EB` |
| Trilha | TRI | Laranja `#EA580C` |
| Hora certa | HC | Cinza-azulado `#475569` |
| Texto | TXT | Violeta `#7C3AED` |
| Pausa / comando | PAU / CMD | Cinza `#6B7280` |

A legenda fica sempre visível no rodapé da fila. Estados (por cima
do tipo): item no ar com selo vermelho **NO AR**; próximo com borda
verde grossa + selo **PROX**; já tocado em cinzento; item com erro
com texto vermelho riscado + **✕**. O No Ar mostra decorrido,
restante, **hora de fim**, barra de progresso, VU L/R simples e o
próximo explícito (título + duração).

### 12.6 Pendências do redesenho

- **VU real:** o VU L/R do No Ar é indicativo (anima quando está a
  tocar) — o motor ainda não expõe nível real por canal.
- **Hora de fim no modo de exemplo:** calculada a partir dos tempos
  simulados; com backend, usa o restante real do motor.
- **Erro na fila:** o estado de erro (riscado + ✕) existe na UI, mas
  o motor ainda não assinala ficheiros em falta item a item — fica
  por ligar quando o motor expuser esse estado.
