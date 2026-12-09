# Licenças de terceiros

A suíte de automação de rádio é distribuída sob a licença MIT (ver
`LICENSE`, copyright Roberto Oliveira de Lima Junior). Os componentes
abaixo são incluídos no pacote ou usados em runtime e têm licenças
próprias que exigem atribuição. Este arquivo acompanha o pacote
instalado (recurso `THIRD-PARTY-LICENSES.md`) e o instalador unificado
(ver `instalador/README.md`).

## ffmpeg — GNU General Public License v3.0 (GPLv3)

Binário estático embutido como sidecar (`binaries/ffmpeg`; ver
`docs/EMPACOTAMENTO.md`): decodificação de Opus/WMA (áudio de
WhatsApp) e conversão WAV → MP3/AAC/Opus. O ffmpeg é um programa
separado, invocado por linha de comando; o código da suíte não
incorpora código do ffmpeg.

- Windows: build "release essentials" 9.1 de gyan.dev
  <https://www.gyan.dev/ffmpeg/builds/> (64-bit, estático).
- Linux: build estático "release" 7.0.2 de John Van Sickle
  <https://johnvansickle.com/ffmpeg/>.
- Os builds do ffmpeg são licenciados como **GPLv3** (não LGPL):
  a decisão D3 fala em "ffmpeg estático LGPL", mas os builds
  estáticos usados (gyan.dev e johnvansickle.com) são GPLv3 —
  ver `docs/EMPACOTAMENTO.md`.
- Código-fonte do ffmpeg: <https://github.com/FFmpeg/FFmpeg>.
- Texto completo da GPLv3: <https://www.gnu.org/licenses/gpl-3.0.html>.

## Symphonia 0.5.5 — Mozilla Public License 2.0 (MPL-2.0)

Biblioteca Rust de decodificação de áudio (MP3, FLAC, AAC-LC, Vorbis,
WAV, MP4/M4A), usada pelo `radio-core`. A MPL-2.0 exige preservar os
avisos de copyright e da licença nos arquivos da Symphonia; o código
da suíte não modifica a Symphonia.

- Origem: <https://github.com/pdeljanov/Symphonia>
- Texto completo da MPL-2.0: <https://www.mozilla.org/en-US/MPL/2.0/>

## cpal 0.15.3 — Apache License 2.0

Biblioteca Rust de captura e reprodução de áudio (WASAPI no Windows,
ALSA no Linux), usada pelo `radio-core` e pelo Record It!.

- Origem: <https://github.com/RustAudio/cpal>
- Texto completo da Apache-2.0: <https://www.apache.org/licenses/LICENSE-2.0>
