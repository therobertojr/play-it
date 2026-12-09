#!/usr/bin/env bash
# instalar-suite.sh — Instala os 3 programas da suíte de automação de
# rádio no Linux (Ubuntu/Debian), a partir dos 3 ficheiros .deb que vêm
# no mesmo pacote da Release (ver instalador/README.md).
#
# Uso (na pasta com os ficheiros descarregados):
#   chmod +x instalar-suite.sh
#   ./instalar-suite.sh            # instala a versão 0.2.0-beta.1
#   ./instalar-suite.sh 0.2.0-beta.1  # o mesmo, com a versão explícita
#
# O que faz: instala os 3 .deb com o `apt` (que resolve as dependências
# de sistema do Tauri) e confirma que os 3 programas ficaram instalados.
# Os atalhos no menu de aplicações são criados pelos próprios .deb de
# cada programa. Para desinstalar tudo: `sudo apt remove play-it make-it
# record-it` (ver instalador/README.md).
#
# Nota de desenho: não há um meta-pacote .deb da suíte, porque um
# meta-pacote com `Depends: play-it, make-it, record-it` só funciona se
# os pacotes estiverem num repositório apt — e não há repositório apt
# da suíte. Este script é o equivalente fiável: instala os .deb locais
# com o apt. Se um dia houver repositório próprio, o meta-pacote passa
# a fazer sentido.

set -euo pipefail

VERSAO="${1:-0.2.0-beta.1}"
PASTA="$(cd "$(dirname "$0")" && pwd)"

DEBS=(
  "play-it_${VERSAO}_amd64.deb"
  "make-it_${VERSAO}_amd64.deb"
  "record-it_${VERSAO}_amd64.deb"
)

echo "Hitmo Audio Suite ${VERSAO} — instalação no Linux"
echo

for deb in "${DEBS[@]}"; do
  if [ ! -f "$PASTA/$deb" ]; then
    echo "ERRO: falta o ficheiro $deb nesta pasta ($PASTA)."
    echo "Descarregue o pacote completo da suíte na aba Releases do GitHub:"
    echo "  https://github.com/therobertojr/play-it/releases"
    exit 1
  fi
done

echo "A instalar os 3 programas (pode pedir a palavra-passe de sudo)..."
if sudo apt-get install -y "$PASTA/play-it_${VERSAO}_amd64.deb" \
                          "$PASTA/make-it_${VERSAO}_amd64.deb" \
                          "$PASTA/record-it_${VERSAO}_amd64.deb"; then
  echo "Instalação com o apt concluída."
else
  echo "O apt falhou; a tentar com dpkg + correção de dependências..."
  sudo dpkg -i "$PASTA/play-it_${VERSAO}_amd64.deb" \
              "$PASTA/make-it_${VERSAO}_amd64.deb" \
              "$PASTA/record-it_${VERSAO}_amd64.deb" || true
  sudo apt-get install -f -y
fi

echo
echo "A confirmar a instalação..."
for pacote in play-it make-it record-it; do
  if dpkg -l "$pacote" 2>/dev/null | grep -q "^ii"; then
    echo "  OK: $pacote instalado ($(dpkg-query -W -f='${Version}' "$pacote"))"
  else
    echo "  ERRO: $pacote NÃO ficou instalado."
    exit 1
  fi
done

echo
echo "Concluído. Os programas estão no menu de aplicações:"
echo "  Play It!   — automação/playout  (comando: play-it)"
echo "  Make It!   — grade e mapa comercial  (comando: make-it)"
echo "  Record It! — gravação de censura e relatórios  (comando: record-it)"
echo "Para desinstalar tudo: sudo apt remove play-it make-it record-it"
