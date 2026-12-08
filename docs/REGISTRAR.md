# Registrar — o equivalente ao Ligacao.exe

Como registar um áudio para o PC do ar a partir de qualquer PC da
redação, com um clique no botão direito — exatamente como o
`Ligacao.exe` do Playlist Digital. Fonte: `guia-design-automacao-radio.md`
§11.4.

---

## Índice

1. [O que é e para que serve](#1-o-que-é-e-para-que-serve)
2. [Como o Playlist faz (referência)](#2-como-o-playlist-faz-referência)
3. [Como o Play It! faz — Windows](#3-como-o-play-it-faz--windows)
4. [Como o Play It! faz — Linux](#4-como-o-play-it-faz--linux)
5. [O fluxo completo (o que acontece ao clicar)](#5-o-fluxo-completo-o-que-acontece-ao-clicar)
6. [Se o PC do ar estiver desligado](#6-se-o-pc-do-ar-estiver-desligado)
7. [Comandos](#7-comandos)
8. [Desinstalar](#8-desinstalar)
9. [Limitações conhecidas](#9-limitações-conhecidas)

---

## 1. O que é e para que serve

Um spot chega à redação — por e-mail, por WhatsApp, numa pen. O
produtor não deve ter de abrir o Play It! no PC do ar, copiar o ficheiro
à mão e decorar o código: basta **botão direito no áudio →
“Registrar no Play It!”**. O ficheiro vai para a pasta de entrada do PC
do ar, é auto-indexado e recebe o próximo código numérico — pronto a
entrar no mapa do dia (`06:00 VH, 55, …`).

O utilitário chama-se **Registrar** (o mesmo binário do Play It!, com
flags de linha de comando — não é um executável à parte nesta fase).
Ver `src-tauri/src/registrar.rs` e `src-tauri/src/main.rs`.

---

## 2. Como o Playlist faz (referência)

O `Ligacao.exe`, dentro de `Playlist\Pgm`, corrido uma vez, escreve no
registo do Windows um verbo de contexto. Depois, botão direito num áudio
→ “Registrar” → o spot fica registado para o PC do ar.

O Play It! faz exatamente o mesmo, com duas diferenças que é preciso
conhecer (ver §9): no Windows 11 o verbo aparece no menu clássico, e no
Linux não há registo — há scripts do gestor de ficheiros.

---

## 3. Como o Play It! faz — Windows

### 3.1 Instalar (correr uma vez)

```powershell
play-it --install
```

O que o comando faz — escreve um verbo estático **por utilizador**
(`HKEY_CURRENT_USER`, sem precisar de admin) para cada extensão de áudio
(`.mp3`, `.wav`, `.ogg`, `.opus`, `.m4a`, `.flac`):

```
HKCU\Software\Classes\SystemFileAssociations\.mp3\shell\RegistrarPlayIt
  (valor por defeito) = "Registrar no Play It!"
  \command\(valor por defeito) = "\"C:\Program Files\PlayIt\play-it.exe\" register "%1""
```

Estrutura da chave (o verbo `RegistrarPlayIt` com o texto
“Registrar no Play It!” e a subchave `command` com o executável e o
`%1` — o caminho do ficheiro clicado):

| Chave | Valor |
|---|---|
| `…\.mp3\shell\RegistrarPlayIt` (por defeito) | `Registrar no Play It!` |
| `…\.mp3\shell\RegistrarPlayIt\command` (por defeito) | `"C:\Program Files\PlayIt\play-it.exe" register "%1"` |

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
    (Default)    REG_SZ    "C:\Program Files\PlayIt\play-it.exe" register "%1"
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

No Windows 10 o comportamento é idêntico ao `Ligacao.exe`: o item
aparece logo no primeiro menu.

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
"/usr/bin/play-it" register "$@"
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
Exec="/usr/bin/play-it" register %F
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
2. O sistema corre: `play-it register "C:\Users\...\spot novo cliente.mp3"`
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
   MD5, a duração, o tamanho, o instante do registo e `codigo: null`.
   O Play It! (PC do ar) **vigia essa pasta e auto-indexa** o ficheiro:
   lê o sidecar (sem precisar de decodificar outra vez), lê a ID3 e
   atribui o **próximo código numérico** — mostrando depois o código
   atribuído ao utilizador. O original é sempre preservado; a edição
   de pontos (início/fim, fade) é não-destrutiva (metadados em SQLite,
   nunca reescrita do ficheiro).
5. O código entra no mapa do dia como qualquer outro comercial
   (`06:00 VH, 55, …`).

**Estado atual:** os passos 1–4 estão implementados
(`src-tauri/src/registrar.rs`, função `registar_ficheiro()` — cópia
para a pasta de entrada + SHA-256/MD5 + duração + sidecar
`<ficheiro>.registro.json`). Falta a indexação no Play It! (ler o
sidecar e atribuir o código — a leitura de ID3 e a atribuição do
código são o próximo passo; até lá, o código é atribuído pelo
operador ao dar entrada ao ficheiro, renomeando para
`0055 - Cliente X.mp3` na pasta `Comerciais/`, por exemplo).
Se o ficheiro já existir na entrada com o mesmo SHA-256, o Registrar
não copia outra vez (já registado); se o conteúdo for diferente,
guarda como `<nome>-2.<ext>`.

**Áudio do WhatsApp sem converter à mão (guia §11.2):** arrastar o
ficheiro (`.ogg`/`.opus`, `.m4a`) diretamente para o Registrar. O
sistema deteta o formato e decodifica em background (Symphonia primeiro,
FFmpeg se preciso) — sem o operador abrir conversor nenhum. Opção futura
nas configurações: `normalizar ao registar` — se ligada, guarda também
uma cópia em MP3 192 kbps / WAV na pasta do acervo.

---

## 6. Se o PC do ar estiver desligado

O ficheiro **fica em fila local** — isto é, fica na pasta de entrada
(ou na pasta local configurada) e é reenviado/indexado quando a rede
voltar e o PC do ar ligar. Nada se perde: o Registrar copia sempre
primeiro para um sítio seguro e só depois o Play It! indexa.

Na prática:

- Se a `PLAYIT_ENTRADA` for a partilha `\\PC-DO-AR\Radio\Entrada\` e
  o PC do ar estiver desligado, a cópia falha — nesse caso o Registrar
  mostra o erro e o utilizador volta a tentar quando o PC ligar, ou
  configura a entrada local (`~/Radio/Entrada/`) como fila local e
  deixa a sincronização para quando a rede voltar (fluxo a detalhar
  quando a sincronização LAN existir).

---

## 7. Comandos

```bash
play-it --install                # regista o menu de contexto / scripts (uma vez)
play-it --uninstall              # remove o menu de contexto / scripts
play-it --register <ficheiro>    # regista um áudio (o clique no menu)
play-it --version                # mostra a versão
play-it --help                   # mostra a ajuda
```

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
- **Indexação automática (passo 4 do §5):** o sidecar
  `<ficheiro>.registro.json` já é escrito pelo Registrar (SHA-256,
  MD5, duração); falta o Play It! ler o sidecar, ler a ID3 e atribuir
  o código numérico automaticamente.
- **Código atribuído:** até a indexação existir, o código é atribuído
  pelo operador ao dar entrada ao ficheiro (renomear para
  `0055 - Cliente X.mp3` na pasta `Comerciais/`, por exemplo).
- **Fila local automática:** o reenvio automático quando a rede volta
  ainda não existe — o ficheiro fica na pasta de entrada à espera de
  indexação (ver §6).
