# Registrar — menu de contexto "Registrar no Play It!"

Como registar um áudio para o PC do ar a partir de qualquer PC da
redação, com um clique no botão direito. Fonte: `guia-design-automacao-radio.md`
§11.4.

---

## Índice

1. [O que é e para que serve](#1-o-que-é-e-para-que-serve)
2. [A ideia (referência)](#2-a-ideia-referência)
3. [Como o Play It! faz — Windows](#3-como-o-play-it-faz--windows)
4. [Como o Play It! faz — Linux](#4-como-o-play-it-faz--linux)
5. [O fluxo completo (o que acontece ao clicar)](#5-o-fluxo-completo-o-que-acontece-ao-clicar)
6. [Se o PC do ar estiver desligado](#6-se-o-pc-do-ar-estiver-desligado)
7. [Comandos](#7-comandos)
8. [Desinstalar](#8-desinstalar)
9. [Limitações conhecidas](#9-limitações-conhecidas)
10. [Tipo, código único e validade](#10-tipo-código-único-e-validade)

---

## 1. O que é e para que serve

Um spot chega à redação — por e-mail, por WhatsApp, numa pen. O
produtor não deve ter de abrir o Play It! no PC do ar, copiar o ficheiro
à mão e decorar o código: basta **botão direito no áudio →
“Registrar no Play It!”**. O ficheiro vai para a pasta de entrada do PC
do ar, recebe o próximo código numérico — pronto a entrar no mapa do
dia (`06:00 VH, 55, …`) — e fica à espera de indexação: o Play It!
importa-o quando o operador carrega o mapa do dia ou usa a importação
de sidecars no Gestor. Ainda não há vigilância automática da pasta de
entrada (Fase 1 do plano de execução, achado AU-A11).

O utilitário chama-se **Registrar** (o mesmo binário do Play It!, com
flags de linha de comando — não é um executável à parte nesta fase).
Ver `src-tauri/src/registrar.rs` e `src-tauri/src/main.rs`.

---

## 2. A ideia (referência)

A ideia é a que outros sistemas de automação de rádio usam há anos:
um pequeno utilitário, corrido uma vez, escreve no registo do Windows
um verbo de contexto. Depois, botão direito num áudio → “Registrar” →
o spot fica registado para o PC do ar.

O Play It! faz o mesmo, com duas diferenças que é preciso conhecer
(ver §9): no Windows 11 o verbo aparece no menu clássico, e no Linux
não há registo — há scripts do gestor de ficheiros.

---

## 3. Como o Play It! faz — Windows

### 3.1 Instalar (correr uma vez)

```powershell
play-it --install
```

> **Primeiro arranque (NF-A1):** já não é preciso correr este comando
> à mão depois de instalar — o Play It! regista o menu sozinho no
> primeiro arranque (e repara-o se o executável mudar de sítio). O
> comando continua a existir para o passo manual (se o menu faltar)
> e para PCs de redação onde só se quer o Registrar, sem abrir a
> janela. O instalador (`.deb`/`.msi`) não regista o menu: o
> `postinst` corre como root e escreveria na `$HOME` do root.

O que o comando faz — escreve um verbo estático **por utilizador**
(`HKEY_CURRENT_USER`, sem precisar de admin) para cada extensão de áudio
(`.mp3`, `.wav`, `.ogg`, `.opus`, `.m4a`, `.flac`):

```
HKCU\Software\Classes\SystemFileAssociations\.mp3\shell\RegistrarPlayIt
  (valor por defeito) = "Registrar no Play It!"
  \command\(valor por defeito) = "\"C:\Program Files\Play It!\play-it.exe\" --register "%1""
```

> O caminho acima é o da instalação individual (`.msi`). Com o
> instalador unificado, o executável fica em
> `C:\Program Files\Automação de Rádio\Play It!\play-it.exe`. O
> comando `play-it --install` usa sempre o caminho do executável
> atual — não é preciso editar o registo à mão.

Estrutura da chave (o verbo `RegistrarPlayIt` com o texto
“Registrar no Play It!” e a subchave `command` com o executável e o
`%1` — o caminho do ficheiro clicado):

| Chave | Valor |
|---|---|
| `…\.mp3\shell\RegistrarPlayIt` (por defeito) | `Registrar no Play It!` |
| `…\.mp3\shell\RegistrarPlayIt\command` (por defeito) | `"C:\Program Files\Play It!\play-it.exe" --register "%1"` |

O mesmo repete-se para `.wav`, `.ogg`, `.opus`, `.m4a` e `.flac`.

A implementação usa só a biblioteca padrão do Rust: chama o `reg.exe`
do sistema (`reg add <chave> /ve /d <valor> /f`) — ver
`src-tauri/src/registrar.rs`, função `instalar_windows()`.

### 3.2 Verificar no registo (opcional)

```powershell
reg query "HKCU\Software\Classes\SystemFileAssociations\.mp3\shell\RegistrarPlayIt" /s
```

Saída esperada:

```
HKEY_CURRENT_USER\Software\Classes\SystemFileAssociations\.mp3\shell\RegistrarPlayIt
    (Default)    REG_SZ    Registrar no Play It!

HKEY_CURRENT_USER\Software\Classes\SystemFileAssociations\.mp3\shell\RegistrarPlayIt\command
    (Default)    REG_SZ    "C:\Program Files\Play It!\play-it.exe" --register "%1"
```

### 3.3 Ressalva Windows 11 — menu clássico, não o menu compacto

**Verbos de registo clássicos aparecem no menu clássico (“Mostrar mais
opções”), não no menu compacto moderno do Windows 11.** Para aparecer
no menu compacto seria precisa uma extensão moderna (`IExplorerCommand` /
app empacotada) — muito mais trabalho, fora do MVP.

Na prática, no Windows 11:

1. Botão direito no áudio.
2. Clica em **“Mostrar mais opções”** (último item do menu).
3. Clica em **“Registrar no Play It!”**.

No Windows 10 o item aparece logo no primeiro menu.

---

## 4. Como o Play It! faz — Linux

Não há registo no Linux. O equivalente é a integração do gestor de
ficheiros — o instalador (`play-it --install`) cria os dois ficheiros;
o gestor usa o que existir:

### 4.1 Nautilus (GNOME / Files)

Script em `~/.local/share/nautilus/scripts/`:

```
~/.local/share/nautilus/scripts/Registrar no Play It!
```

Conteúdo (gerado pelo instalador, com o caminho real do executável):

```sh
#!/bin/sh
# Registrar no Play It!
"/usr/bin/play-it" --register "$@"
```

O script fica com permissão de execução (`chmod 755`). Depois: botão
direito num áudio → **Scripts → “Registrar no Play It!”**. Pode ser
preciso reiniciar o Nautilus (`nautilus -q`) para o script aparecer.

### 4.2 Dolphin (KDE) — ServiceMenu

Ficheiro `.desktop` em
`~/.local/share/kservices5/ServiceMenus/registrar-playit.desktop`:

```ini
[Desktop Entry]
Type=Service
MimeType=audio/mpeg;audio/x-wav;audio/ogg;audio/opus;audio/mp4;audio/flac;
Actions=registrarPlayIt

[Desktop Action registrarPlayIt]
Name=Registrar no Play It!
Icon=audio-x-generic
Exec="/usr/bin/play-it" --register %F
```

Depois: botão direito num áudio → **“Registrar no Play It!”**.

### 4.3 Nemo (Cinnamon)

O Nemo usa o mesmo mecanismo de scripts do Nautilus
(`~/.local/share/nemo/scripts/`). Se o teu ambiente usa o Nemo, copia o
script do Nautilus para essa pasta — o instalador futuro fará isso
automaticamente quando detetar o gestor de ficheiros.

---

## 5. O fluxo completo (o que acontece ao clicar)

1. O utilizador clica em **“Registrar no Play It!”** num áudio
   (ex.: `spot novo cliente.mp3` na pasta de Downloads).
2. O sistema corre: `play-it --register "C:\Users\...\spot novo cliente.mp3"`
   (o `%1` é o caminho do ficheiro clicado).
3. O Registrar copia o ficheiro para a **pasta de entrada do PC do ar**:
   - Por defeito: `~/Radio/Entrada/` (`%USERPROFILE%\Radio\Entrada\`).
   - Numa rede: define a variável de ambiente `PLAYIT_ENTRADA` com a
     partilha SMB do PC do ar — por exemplo, no Windows:

```powershell
setx PLAYIT_ENTRADA "\\PC-DO-AR\Radio\Entrada\"
```

   (Depois fecha e reabre a sessão para a variável valer.)
4. O Registrar calcula o **SHA-256** (auditoria) e o **MD5**
   (compatibilidade) do ficheiro copiado, mede a **duração** com a
   Symphonia (Opus/WMA ficam sem duração aqui — o Play It! mede-as
   com o ffmpeg ao indexar) e escreve o sidecar
   `<ficheiro>.registro.json` ao lado do áudio, com o SHA-256, o
   MD5, a duração, o tamanho, o instante do registo, o **tipo**, o
   **código** e a **validade** (ver §10). Os comerciais recebem o
   próximo código numérico livre quando não se passa `--codigo`; os
   outros tipos ficam sem código (resolvem-se pela pasta, por
   sorteio). O registo vai também para o cadastro central
   `registos.json` na pasta base da rádio — é esse ficheiro que o
   Play It! lê para verificar a validade, sem precisar de decodificar
   o áudio outra vez. O original é sempre preservado; a edição de
   pontos (início/fim, fade) é não-destrutiva (metadados em SQLite,
   nunca reescrita do ficheiro).
5. O código entra no mapa do dia como qualquer outro comercial
   (`06:00 VH, 55, …`).

Se o ficheiro já existir na entrada com o mesmo SHA-256, o Registrar
não copia outra vez (já registado); se o conteúdo for diferente,
guarda como `<nome>-2.<ext>`. Registar o mesmo ficheiro outra vez
atualiza o cadastro (tipo, código, validade) em vez de duplicar.

**Áudio do WhatsApp sem converter à mão (guia §11.2):** arrastar o
ficheiro (`.ogg`/`.opus`, `.m4a`) diretamente para o Registrar. O
sistema deteta o formato e decodifica em background (Symphonia primeiro,
FFmpeg se preciso) — sem o operador abrir conversor nenhum. Opção futura
nas configurações: `normalizar ao registar` — se ligada, guarda também
uma cópia em MP3 192 kbps / WAV na pasta do acervo.

---

## 6. Se o PC do ar estiver desligado

O ficheiro **fica na pasta de entrada** (ou na pasta local
configurada) à espera de indexação — nada se perde. Quando o PC do
ar ligar, o Play It! importa-o ao carregar o mapa do dia ou pela
importação de sidecars no Gestor. Não há reenvio automático nem
vigilância da pasta de entrada nesta fase (Fase 1 do plano de
execução, achado AU-A11).

Na prática:

- Se a `PLAYIT_ENTRADA` for a partilha `\\PC-DO-AR\Radio\Entrada\` e
  o PC do ar estiver desligado, a cópia falha — nesse caso o Registrar
  mostra o erro e o utilizador volta a tentar quando o PC ligar, ou
  configura a entrada local (`~/Radio/Entrada/`) e deixa o ficheiro
  à espera de indexação (fluxo acima).

---

## 7. Comandos

```bash
play-it --install                # regista o menu de contexto / scripts (uma vez)
play-it --uninstall              # remove o menu de contexto / scripts
play-it --register <ficheiro>    # regista um áudio (o clique no menu)
play-it --version                # mostra a versão
play-it --help                   # mostra a ajuda
```

### 7.1 `--register` com tipo, código e validade

```bash
play-it --register <ficheiro> [--tipo T] [--codigo C] [--valido-de ISO] [--valido-ate ISO]
```

As flags aceitam as duas formas, `--flag valor` e `--flag=valor`.
`ISO` é uma data e hora em ISO 8601; sem fuso, lê-se como hora da
emissora (`-03:00`).

| Flag | O que faz | Se não passar |
|---|---|---|
| `--tipo T` | Tipo do ficheiro: `comercial`, `vinheta`, `locucao`, `musica`, `trilha` ou `texto` | Inferido da pasta de origem (`Comerciais/` → comercial, …); pastas desconhecidas dão `musica` |
| `--codigo C` | Código único do ficheiro (1–10 caracteres, só `A–Z0–9`, sem colidir com `VH`/`VHC`/`HC`/`TEMP`) | Comerciais recebem o próximo código numérico livre (`0001`, `0002`, …); os outros tipos ficam sem código |
| `--valido-de ISO` | Início da validade (data e hora) | Sem limite — veicula desde o registo |
| `--valido-ate ISO` | Fim da validade (data e hora) | Sem limite — só para quando o código sai do mapa/grade |

Exemplos:

```bash
# Spot com código 55, válido só em dezembro de 2026
play-it --register spot.mp3 --tipo comercial --codigo 55 --valido-de 2026-12-01T00:00:00-03:00 --valido-ate 2026-12-31T23:59:59-03:00

# Vinheta de verão com código próprio, sem validade
play-it --register passagem1.mp3 --tipo vinheta --codigo VHTVP1

# Comercial sem código: recebe o próximo número livre
play-it --register spot-novo.mp3 --tipo comercial

# Sem flags: tipo inferido da pasta, código automático se for comercial
play-it --register spot.mp3
```

Um código já usado por outro ficheiro é recusado com erro claro
(ver §10) — exceto entre comerciais, que podem partilhar código para
o rodízio de spots do mesmo cliente. Uma data inválida, um tipo
desconhecido ou o fim da validade antes do início também recusam o
registo, sem copiar nada.

`--register` sem ficheiro, ou com ficheiro inexistente, sai com erro e
código de saída `1` (ficheiro em falta) ou `2` (uso errado):

```
Registrar: ficheiro não encontrado: C:\caminho\errado.mp3
```

---

## 8. Desinstalar

```bash
play-it --uninstall
```

- **Windows:** apaga as chaves
  `HKCU\Software\Classes\SystemFileAssociations\.<ext>\shell\RegistrarPlayIt`
  (via `reg delete <chave> /f`) para as 6 extensões.
- **Linux:** apaga o script Nautilus e o ServiceMenu Dolphin.

---

## 9. Limitações conhecidas

- **Windows 11:** o item só aparece em “Mostrar mais opções”
  (menu clássico). O menu compacto moderno exigiria `IExplorerCommand` /
  app empacotada — fora do MVP (guia §11.4).
- **Fila local automática:** o reenvio automático quando a rede volta
  ainda não existe — o ficheiro fica na pasta de entrada à espera de
  indexação (ver §6).

---

## 10. Tipo, código único e validade

Cada ficheiro registado tem um **tipo**, um **código único** e uma
**validade opcional** (ver `radio-core/docs/REGISTRO-FICHEIROS.md`).
O cadastro vive em `registos.json` na pasta base da rádio, e o sidecar
`<ficheiro>.registro.json` ao lado do áudio guarda os mesmos dados.
Sidecars antigos (só com hash, duração e `codigo: null`) continuam a
ler: o tipo é inferido da pasta e a validade fica vazia.

### 10.1 Tipo

`comercial` | `vinheta` | `locucao` | `musica` | `trilha` |
`texto`. O tipo diz ao motor como o ficheiro se resolve (comercial por
código numérico no mapa, vinheta em rodízio, …) e aparece no Gestor e
no Make It!.

### 10.2 Código único

- 1 a 10 caracteres, só letras `A–Z` e números `0–9` (maiúsculas).
- Não pode colidir com os reservados `VH` / `VHC` / `HC` / `TEMP`,
  que são códigos de pastas, não de ficheiros.
- **Um código por ficheiro** — com uma exceção: vários comerciais
  podem partilhar o mesmo código, para o **rodízio** de spots do
  mesmo cliente. Nesse caso, quando o mapa pede o código, o motor
  sorteia entre os spots **válidos nesse momento** (ver §10.3).
- Um ficheiro sem código resolve-se pela pasta, por sorteio (ex.: uma
  vinheta avulsa). Os comerciais sem `--codigo` recebem o próximo
  código numérico livre (`0001`–`9999`); os números comparam-se
  ignorando os zeros à esquerda (`055` = `55`).

### 10.3 Validade

- **Sem validade marcada**, o ficheiro veicula desde o registo e só
  para quando o código sai do mapa/grade (ou o registo é removido no
  Gestor). A UI mostra “Sem validade — veicula desde o registo”.
- **Com validade** (`--valido-de` e/ou `--valido-ate`), o motor **não
  veicula o ficheiro fora do intervalo**: salta o item, regista o
  motivo “fora da validade” no log de execução e segue para o próximo
  item do mapa — sem parar o ar. Se todos os spots do rodízio
  estiverem fora da validade, o item é saltado da mesma forma.
- Os limites são incluídos: o ficheiro veicula no instante exato de
  início e no instante exato de fim.
- A validade edita-se no **Gestor** (secção “Ficheiros registados”):
  tipo, código e datas com data e hora; a caixa “Sem validade”
  limpa as duas datas. Remover o registo tira só o cadastro — o
  ficheiro no disco fica intacto.
- O **Make It!** mostra os ficheiros registados (tipo, código,
  validade) na aba Cadastro de Códigos e avisa na validação do mapa
  quando um código do mapa está fora da validade à hora atual.