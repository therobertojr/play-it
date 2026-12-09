#!/bin/sh
# postinst do pacote .deb — ver tauri.conf.json >
# bundle.linux.deb.postInstallScript.
#
# Atualiza a base de dados de aplicações e a cache de ícones para que o
# atalho e o ícone apareçam no menu sem ser preciso reiniciar a sessão
# (AU-M6). Nunca falha a instalação: cada comando é tolerante à ausência
# da ferramenta (ambientes mínimos sem desktop-file-utils ou GTK).
#
# NF-A1: o menu "Registrar no Play It!" NÃO é registado aqui — o
# postinst corre como root e escreveria na $HOME do root, não na do
# operador. O Play It! regista-o sozinho no primeiro arranque de cada
# operador (e repara-o se o executável mudar de sítio). Passo manual
# (como operador, se o menu faltar): play-it --install
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
echo "Play It!: o menu 'Registrar no Play It!' é registado no primeiro arranque da app; se faltar, corre 'play-it --install' como operador."
exit 0
