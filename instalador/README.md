# Instalador unificado — Hitmo Audio Suite (Play It! + Make It! + Record It!)

Guia da suíte completa: como instalar os 3 programas de uma só vez,
para os colegas da emissora testarem e darem feedback, e como é gerado
o instalador. Os guias de cada programa (instalação a partir do código,
dependências de desenvolvimento, solução de problemas) continuam nos
`docs/INSTALACAO.md` de cada repositório.

## Onde descarregar

Na aba **Releases** do repositório do Play It! (onde vive a Release da
suíte):

**https://github.com/therobertojr/play-it/releases**

Cada versão (`v0.2.0-beta.1`, …) tem:

| Ficheiro | Para quê |
|---|---|
| `HitmoAudioSuite-0.2.0-beta.1-Windows-x64.exe` | **Instalador unificado do Windows** — instala o Play It! (obrigatório) e, por padrão, o Make It! e o Record It! (opcionais) |
| `hitmo-audio-suite-0.2.0-beta.1-linux.tar.gz` | **Pacote unificado do Linux** — os 3 `.deb` + o script de instalação |
| `Play It!_0.2.0-beta.1_x64_pt-BR.msi` | Instalador individual do Play It! (Windows) |
| `Make It!_0.2.0-beta.1_x64_pt-BR.msi` | Instalador individual do Make It! (Windows) |
| `Record It!_0.2.0-beta.1_x64_pt-BR.msi` | Instalador individual do Record It! (Windows) |

Os instaladores individuais também estão nas Releases dos seus próprios
repositórios (`make-it`, `record-it`); os `.deb` individuais estão nas
Releases de cada app e dentro do `.tar.gz` (a Release da suíte já não
os republica em separado, para não duplicar o `.deb` do CI).

## Windows 10/11 — instalação unificada

Requisitos: Windows 10 ou 11 de 64 bits. Não é preciso instalar mais
nada antes: o instalador de cada programa já traz o que precisa (o
WebView2 já vem no Windows 11; no Windows 10, o instalador traz o
bootstrapper do WebView2 embutido e descarrega o runtime da Microsoft
nessa altura — é preciso internet nesse momento; num PC sem internet e
sem WebView2, instale antes o runtime "Evergreen" da Microsoft a
partir de outro PC).

1. Descarregue `HitmoAudioSuite-0.2.0-beta.1-Windows-x64.exe` da Release.
2. Clique duas vezes no ficheiro. O Windows vai mostrar o aviso do
   **SmartScreen** ("editor desconhecido" / "o Windows protegeu o PC"):
   o instalador **não é assinado** por certificado de código (um
   certificado pago). É esperado. Clique em **"Mais informações"** e
   depois em **"Executar mesmo assim"**.
3. Escolha os componentes: o **Play It!** é obrigatório; o **Make It!**
   e o **Record It!** vêm pré-selecionados — desmarque o que não
   quiser instalar.
4. Escolha a pasta de instalação (por omissão,
   `C:\Program Files\Hitmo Audio Suite`) e avance. Os programas
   escolhidos são instalados um a seguir ao outro, com barra de
   progresso.
5. No fim fica criado, para cada programa instalado, um atalho no
   **Menu Iniciar**, dentro da pasta **Hitmo Audio Suite**. O
   instalador unificado **não** cria atalhos no Ambiente de Trabalho
   (o `.msi` de cada programa já cria o seu, e dois atalhos iguais
   por programa só confundiam).

Para abrir a automação do ar, use o **Play It!**. O **Make It!** é
opcional (editor de grade/mapa) e o **Record It!** grava a prova do
que foi ao ar.

### Desinstalação (Windows)

Painel de Controlo → Programas → **Hitmo Audio Suite** → Desinstalar.
A desinstalação remove os programas instalados (corre o desinstalador de cada
`.msi`), os atalhos, a pasta da suíte e o menu de contexto "Registrar
no Play It!". Os ficheiros de áudio, mapas e grades da rádio **não**
são apagados (estão nas pastas de trabalho, fora da pasta de
instalação), nem os dados do operador em `%APPDATA%`.

Também é possível desinstalar cada programa sozinho, pelo seu nome
(Play It!, Make It!, Record It!) no mesmo Painel de Controlo.

## Linux (Ubuntu/Debian) — instalação unificada

Requisitos: Ubuntu 22.04+ ou Debian 12+ de 64 bits.

1. Descarregue `hitmo-audio-suite-0.2.0-beta.1-linux.tar.gz` da Release e
   extraia-o (botão direito → Extrair, ou `tar -xzf ...`).
2. Na pasta extraída, corra:
   ```bash
   chmod +x instalar-suite.sh
   ./instalar-suite.sh
   ```
   O script instala os 3 `.deb` com o `apt` (que resolve as
   dependências de sistema do Tauri) e confirma no fim que os 3
   programas ficaram instalados.
3. Os programas aparecem no menu de aplicações (Play It!, Make It!,
   Record It!) e podem ser abertos pelos comandos `play-it`,
   `make-it` e `record-it` no terminal.

### Desinstalação (Linux)

```bash
sudo apt remove play-it make-it record-it
```

Os ficheiros de áudio, mapas e grades da rádio não são apagados.

## Licenças de terceiros

A suíte é MIT (ver `LICENSE` em cada repositório). O aviso de
licenças de terceiros (`THIRD-PARTY-LICENSES.md` — ffmpeg GPLv3,
Symphonia MPL-2.0, cpal Apache-2.0) é instalado na pasta da suíte
(`THIRD-PARTY-LICENSES.md`, com atalho no Menu Iniciar) e acompanha
cada pacote `.msi`/`.deb` como recurso. Ver também
`docs/EMPACOTAMENTO.md` em cada app.

## Instalação individual

Se só quiser um programa (por exemplo, só o Play It! no PC do ar),
descarregue só o `.msi` (Windows) ou o `.deb` (Linux) dele na tabela
acima e instale-o diretamente. No Linux: `sudo apt install -y
./play-it_0.2.0-beta.1_amd64.deb`.

## Como o instalador unificado é gerado (para quem mantém o projeto)

O instalador vive neste repositório (`instalador/`), porque o Play It!
é a app principal da suíte e o seu repo já tem o CI com o passo de
autenticação ao núcleo. Ficheiros:

| Ficheiro | Para quê |
|---|---|
| `instalador/windows/automacao-radio.nsi` | Script NSIS do instalador do Windows |
| `instalador/linux/instalar-suite.sh` | Script de instalação do Linux |
| `.github/workflows/release.yml` | Workflow que monta a Release da suíte |
| `instalador/README.md` | Este documento |

Fluxo de uma versão nova (`v0.2.0-beta.1`):

1. Criar a tag `v0.2.0-beta.1` nos 3 repositórios das apps (`play-it`,
   `make-it`, `record-it`) e enviá-la para o GitHub. O CI de cada app
   compila os instaladores e publica-os na sua própria Release.
2. O workflow `Release — Instalador unificado` (neste repositório)
   dispara pela tag (ou manualmente, em Actions → Run workflow) e:
   - descarrega os 3 `.msi` e os 3 `.deb` das Releases das 3 apps
     (com novas tentativas, porque os builds das outras apps podem
     ainda estar a correr);
   - gera o `.exe` unificado com o NSIS (`makensis`);
   - empacota o `.tar.gz` do Linux (3 `.deb` + script);
   - publica tudo na Release da suíte, neste repositório.

Limitações conhecidas:

- **Os repositórios precisam de estar públicos** (ou o workflow de
  release precisa de um token com acesso aos 3 repos) para o workflow
  descarregar os instaladores das outras apps: o `GITHUB_TOKEN` de um
  workflow só tem acesso ao repositório onde corre. Enquanto os repos
  forem privados, a alternativa é gerar o instalador à mão: descarregar
  os 3 `.msi` para `instalador/windows/` e correr o `makensis` local.
- **Instalador não assinado:** sem certificado de código, o Windows
  mostra o aviso do SmartScreen (ver acima). Assinar o instalador é
  trabalho futuro e precisa de um certificado pago.
- **Não há meta-pacote `.deb` da suíte:** um meta-pacote com
  `Depends: play-it, make-it, record-it` só funciona com um
  repositório apt próprio, que não existe. O script `instalar-suite.sh`
  é o equivalente fiável. Criar um repositório apt é trabalho futuro.
- **A pasta de instalação escolhida no Windows** aplica-se aos
  programas escolhidos através da propriedade `INSTALLDIR` dos `.msi`; se um
  `.msi` a ignorar, esse programa instala-se na sua pasta por omissão
  e os atalhos apontam para onde ele realmente ficou.
- **Validação do NSIS:** não há `makensis` neste VM de Linux, por
  isso a sintaxe do `.nsi` só é validada no CI (job Windows do
  workflow de release). Antes de anunciar uma versão, confirme que
  esse job passou e teste o `.exe` num Windows real.
