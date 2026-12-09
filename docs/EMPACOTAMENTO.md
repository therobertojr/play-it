# Empacotamento — Play It!

Como o Play It! é empacotado (Windows `.msi` e Linux `.deb`), que
dependências acompanham o pacote e como reproduzir o build. Configuração
em `src-tauri/tauri.conf.json`; automação em `.github/workflows/ci.yml`
(build) e `.github/workflows/release.yml` (instalador unificado).

## ffmpeg embutido (sidecar)

O Play It! precisa do `ffmpeg` em runtime para decodificar Opus/WMA
(áudio de WhatsApp) e para o Registrar medir durações. O binário é
**embutido no pacote como sidecar** (decisão D3) — o operador não
instala nada à parte.

- Configuração: `tauri.conf.json > bundle.externalBin:
  ["binaries/play-it-ffmpeg"]`. O Tauri procura o binário em
  `src-tauri/binaries/play-it-ffmpeg-<target>` em build-time e
  instala-o **no mesmo diretório do executável da app**:
  - Windows: `<pasta de instalação>\Play It!\play-it-ffmpeg.exe`
    (ao lado de `play-it.exe`);
  - Linux: `/usr/bin/play-it-ffmpeg` (ao lado de `play-it`, no `.deb`).
  O nome é único por app: o Play It! e o Record It! instalariam
  ambos o mesmo `/usr/bin/ffmpeg` e o `dpkg` recusaria instalar a
  suíte junta (conflito de ficheiro).
- O binário **nunca é commitado** (`.gitignore`:
  `src-tauri/binaries/`). O CI descarrega-o em build-time, com
  verificação de checksum, **antes do `cargo test`** (NF-C1 — o build
  script do Tauri exige o sidecar e o teste falha sem ele) e antes
  do `tauri build`:
  - Windows: gyan.dev, build "release essentials" **9.1**
    (`ffmpeg-9.1-essentials_build.zip`), SHA-256 fixado no workflow e
    conferido com o `.sha256` publicado pelo fornecedor;
  - Linux: John Van Sickle, build "release" **7.0.2**
    (`ffmpeg-7.0.2-amd64-static.tar.xz` — URL versionada, NF-M1).
    O fornecedor não publica `.md5` para o ficheiro versionado (só
    para o flutuante); a verificação é a versão `7.0.2-static` após
    o download (o binário extraído tem de se identificar como tal).
- **Divergência de versão por plataforma (documentada, não é erro):**
  o ffmpeg embutido **não** tem a mesma versão no Windows e no
  Linux — Windows usa **9.1** (gyan.dev) e Linux usa **7.0.2**
  (John Van Sickle). Cada plataforma usa o fornecedor de builds
  estáticos disponível para ela; as versões são fixadas por
  plataforma no workflow e verificadas após o download. Não tente
  igualar as versões à mão.
- **Desenvolvimento local:** o build script do Tauri EXIGE o binário em
  `src-tauri/binaries/play-it-ffmpeg-<target>` — sem ele, o `cargo test` falha
  (`resource path 'binaries/play-it-ffmpeg-...' doesn't exist`) e o
  `cargo build` / `tauri build` também. Corre-se uma vez por clone:
  `./scripts/baixar-ffmpeg-dev.sh` — descarrega o mesmo build fixado do
  CI, com a mesma verificação de checksum, para `src-tauri/binaries/`
  (nunca commitado). Se o binário já existir e responder a `-version`,
  o script não volta a descarregar. Em alternativa, descarregue
  manualmente o mesmo build e copie o `ffmpeg` para
  `src-tauri/binaries/play-it-ffmpeg-x86_64-unknown-linux-gnu` (Linux) ou
  `play-it-ffmpeg-x86_64-pc-windows-msvc.exe` (Windows).
- **Contrato de descoberta (runtime):** o motor procura primeiro o
  sidecar com o nome da app ao lado do executável
  (`play-it-ffmpeg.exe`/`play-it-ffmpeg`), depois o genérico
  (`ffmpeg.exe`/`ffmpeg`), e só depois no `PATH`. É o contrato que o
  `radio-core` implementa — ver a seção
  "Contrato de layout do ffmpeg" em
  `~/workspace/radio-automacao/decisoes-execucao.md`.
- **Licença — ler com atenção:** a decisão D3 fala em "ffmpeg
  estático LGPL", mas os builds estáticos usados (gyan.dev e
  John Van Sickle) são **GPLv3**, não LGPL — ver
  `THIRD-PARTY-LICENSES.md` (o ffmpeg é um programa separado,
  invocado por linha de comando). Se um dia se quiser mesmo LGPL,
  é preciso trocar de fornecedor (ex.: builds LGPL do BtbN) e
  atualizar este documento e o workflow.

## WebView2 (Windows)

`tauri.conf.json > bundle.windows.webviewInstallMode:
{"type": "embedBootstrapper", "silent": true}` — o `.msi` traz o
bootstrapper do WebView2 embutido (+~1,8 MB). Atenção: o bootstrapper
**ainda descarrega o runtime da Microsoft na instalação** (precisa de
internet nessa hora). Num PC sem internet e sem WebView2, instale
antes o runtime "Evergreen" a partir de outro PC (ver
`docs/INSTALACAO.md`). O modo totalmente offline (`offlineInstaller`,
+~127 MB) não foi adotado.

## Pacote .deb

- `bundle.linux.deb.depends`: só `libasound2` (áudio ALSA — o Play It! não arranca sem ele).
  `libwebkit2gtk-4.1-0` e `libgtk-3-0` **não** se declaram aqui: o
  Tauri já os acrescenta por omissão, e declará-los duplicava o
  `Depends` do `.deb` (NF-B1).
  `libsoup-3.0` e `libjavascriptcoregtk-4.1` vêm por transitividade e
  não foram declarados (a confirmar num Ubuntu mínimo).
- `postInstallScript` / `postRemoveScript`
  (`src-tauri/deb/postinst.sh` / `postrm.sh`): correm
  `update-desktop-database` e `gtk-update-icon-cache` para o atalho e
  o ícone aparecerem sem reiniciar a sessão. Nunca falham a
  instalação/remoção (cada comando tolera a ausência da ferramenta).
  Em ambientes com `desktop-file-utils` / `hicolor-icon-theme`, os
  triggers do dpkg já fazem o mesmo; o postinst cobre os mínimos.
- Ícones: vêm de `bundle.icon` (`src-tauri/icons/`) e são instalados
  em `/usr/share/icons/hicolor/`; o `.desktop` declara
  `Icon=play-it`.

## CSP e capacidades

- CSP (igual nas 3 apps): `default-src 'self'; img-src 'self' asset:
  https://asset.localhost; style-src 'self' 'unsafe-inline'`. Não há
  `connect-src`: o frontend não faz nenhuma chamada de rede (runtime
  100% offline). O `'unsafe-inline'` nos estilos existe porque o React
  usa estilos inline; não há scripts inline.
- `src-tauri/capabilities/default.json`: só o núcleo do Tauri
  (`core:default` + `core:window:default`) na janela `main`. A leitura
  de arquivos é feita no lado Rust (comandos Tauri) — sem plugin `fs`
  no frontend. `withGlobalTauri: true` (igual nas 3 apps).
- `$schema` remoto (`https://schema.tauri.app/config/2`) e `version`
  em `tauri.conf.json`, iguais nas 3 apps.

## Build reprodutível

- `cargo --locked` nos testes do CI e `npm ci` (nunca `npm install`).
- `src-tauri/Cargo.lock` é commitado, mas **referencia o radio-core
  por path local**; no push para o GitHub o `Cargo.toml` passa a usar
  a dependência git e o lock tem de ser **regenerado no staging**
  antes do push (ver o manifesto de push). Sem isso, o `--locked` do
  CI falha.
- Lista base de dependências de build do Linux é a mesma nos 3 apps
  (ver o passo "Dependências Tauri (Linux)" do `ci.yml`).

## Licenças de terceiros

Ver `THIRD-PARTY-LICENSES.md` na raiz do repositório (ffmpeg GPLv3,
Symphonia MPL-2.0, cpal Apache-2.0). O arquivo acompanha o pacote
instalado (recurso do Tauri) e o instalador unificado.
