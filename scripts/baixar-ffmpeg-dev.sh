#!/usr/bin/env bash
# baixar-ffmpeg-dev.sh — ffmpeg estático para desenvolvimento local.
#
# O `tauri.conf.json` declara o ffmpeg como sidecar
# (`bundle.externalBin: ["binaries/play-it-ffmpeg"]`) e o build script do Tauri
# EXIGE o binário em `src-tauri/binaries/play-it-ffmpeg-<target>`:
# sem ele, o `cargo test` falha ("resource path
# `binaries/play-it-ffmpeg-...` doesn't exist") e o `cargo build` / `tauri build` também. O binário NUNCA é
# commitado (`.gitignore`: `src-tauri/binaries/`); o CI descarrega-o em
# build-time (ver `.github/workflows/ci.yml`). Este script faz o mesmo
# download localmente — os mesmos builds fixados e a mesma verificação
# de checksum do CI — para validar builds e correr a bateria de testes.
#
# Uso (a partir da raiz do repo, uma vez por clone):
#   ./scripts/baixar-ffmpeg-dev.sh
# Idempotente: se o build estático esperado já existir, não volta a
# descarregar (apague-o para forçar um novo download). Um ficheiro
# existente que não seja esse build — um atalho local que delegue para
# o ffmpeg do sistema, ou uma cópia dinâmica dele — é substituído.
#
# Nota: o binário aqui é o build ESTÁTICO fixado (John Van Sickle 7.0.2
# no Linux, gyan.dev 9.1 essentials no Windows) — não confundir com o
# `ffmpeg` do gestor de pacotes do sistema, que é dinâmico e só serve
# para testar o mecanismo de empacotamento.

set -euo pipefail

cd "$(dirname "$0")/.."
RAIZ="$PWD"
DESTINO="src-tauri/binaries"

case "$(uname -s)" in
  Linux*)
    ALVO="x86_64-unknown-linux-gnu"
    NOME_BIN="play-it-ffmpeg-$ALVO"
    URL="https://johnvansickle.com/ffmpeg/releases/ffmpeg-7.0.2-amd64-static.tar.xz"
    ;;
  MINGW*|MSYS*|CYGWIN*)
    ALVO="x86_64-pc-windows-msvc"
    NOME_BIN="play-it-ffmpeg-$ALVO.exe"
    URL="https://www.gyan.dev/ffmpeg/builds/packages/ffmpeg-9.1-essentials_build.zip"
    SHA256="b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd"
    ;;
  *)
    echo "ERRO: sistema não suportado: $(uname -s) (só Linux e Windows)." >&2
    exit 1
    ;;
esac

BINARIO="$DESTINO/$NOME_BIN"

# Verdadeiro se $BINARIO já for o build estático esperado (ELF estático
# no Linux; PE no Windows). Um atalho local ou uma cópia dinâmica do
# ffmpeg do sistema não conta — o script substitui-os pelo build fixado.
binario_ok() {
  [ -x "$BINARIO" ] || return 1
  case "$ALVO" in
    x86_64-unknown-linux-gnu)
      [ "$(head -c 4 "$BINARIO")" = "$(printf '\177ELF')" ] || return 1
      if command -v ldd >/dev/null; then
        # NF-B1: `ldd` sai com código 1 em binários estáticos; com
        # `set -o pipefail`, o pipeline `ldd | grep -q` devolvia 1
        # mesmo quando o grep encontrava "not a dynamic executable"
        # — o script voltava sempre a descarregar. Ler a saída para
        # uma variável evita o pipeline.
        saida_ldd="$(ldd "$BINARIO" 2>&1 || true)"
        case "$saida_ldd" in
          *"not a dynamic executable"*) ;;
          *) return 1 ;;
        esac
      fi
      ;;
    *)
      [ "$(head -c 2 "$BINARIO")" = "MZ" ] || return 1
      ;;
  esac
  return 0
}

if binario_ok; then
  echo "ffmpeg de desenvolvimento já existe: $BINARIO"
  "$BINARIO" -version | head -n 1
  exit 0
elif [ -e "$BINARIO" ]; then
  echo "AVISO: $BINARIO existe mas não é o build estático esperado (atalho local ou cópia dinâmica); a substituir pelo build fixado."
fi

command -v curl >/dev/null || { echo "ERRO: 'curl' não encontrado." >&2; exit 1; }

mkdir -p "$DESTINO"
TMP="$RAIZ/$DESTINO/.baixar-ffmpeg-dev"
rm -rf "$TMP"; mkdir -p "$TMP"
trap 'rm -rf "$TMP"' EXIT
cd "$TMP"

if [ "$ALVO" = "x86_64-unknown-linux-gnu" ]; then
  # John Van Sickle, build "release" 7.0.2 (versão FIXADA na URL —
  # NF-M1; antes era a URL flutuante `ffmpeg-release-...`). O
  # fornecedor NÃO publica `.md5` para o ficheiro versionado (só para
  # o flutuante) — a verificação é a versão após o download (abaixo).
  ARQUIVO="ffmpeg-7.0.2-amd64-static.tar.xz"
  curl -fsSLO "$URL"
  # O `-f` tem de vir imediatamente antes do nome do arquivo: a ordem é
  # `tar --no-same-owner -xf` (o `--no-same-owner` é preciso porque o
  # tarball preserva dono uid 1000/gid 1000 e, correndo como root, o tar
  # tenta restaurar a posse e falha).
  tar --no-same-owner -xf "$ARQUIVO"
  # Verificação da versão após o download (não há .md5 publicado
  # para o ficheiro versionado): o binário tem de ser o 7.0.2.
  ./ffmpeg-7.0.2-amd64-static/ffmpeg -version | grep -q "7.0.2-static" || { echo "ERRO: o ffmpeg descarregado não é o 7.0.2 esperado." >&2; exit 1; }
  cp ffmpeg-7.0.2-amd64-static/ffmpeg "$RAIZ/$BINARIO"
else
  # gyan.dev, build "release essentials" 9.1 — verificação SHA-256 fixada
  # + conferência com o .sha256 publicado pelo fornecedor.
  ARQUIVO="ffmpeg-9.1-essentials_build.zip"
  curl -fsSLO "$URL"
  echo "$SHA256  $ARQUIVO" | sha256sum -c -
  if publicado=$(curl -fsSL "$URL.sha256" 2>/dev/null | awk '{print tolower($1)}'); then
    if [ "$publicado" != "$SHA256" ]; then
      echo "ERRO: SHA-256 publicado pelo fornecedor diverge do fixado: $publicado" >&2
      exit 1
    fi
  else
    echo "AVISO: não foi possível ler o .sha256 publicado; fica a verificação do valor fixado."
  fi
  command -v unzip >/dev/null || { echo "ERRO: 'unzip' não encontrado." >&2; exit 1; }
  unzip -qo "$ARQUIVO"
  EXE=$(find . -path "*/bin/ffmpeg.exe" | head -n 1)
  [ -n "$EXE" ] || { echo "ERRO: ffmpeg.exe não encontrado no zip descarregado." >&2; exit 1; }
  cp "$EXE" "$RAIZ/$BINARIO"
fi

chmod +x "$RAIZ/$BINARIO"
echo "ffmpeg de desenvolvimento instalado em: $BINARIO"
"$RAIZ/$BINARIO" -version | head -n 1
