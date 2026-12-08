// Play It! — motor de áudio (ESQUELETO — Prompt 2).
//
// ⚠️ NÃO HÁ AQUI NENHUMA CHAMADA A cpal OU symphonia. Este ficheiro só
// define o `trait` que o motor vai implementar, para que a UI e os
// comandos Tauri possam ser escritos sem o motor existir. A implementação
// real (Prompt 2) TEM de confirmar cada API na documentação oficial
// (docs.rs/cpal, docs.rs/symphonia) antes de usar — nunca inventar uma
// API de áudio (guia §8.5, AGENTS.md §3).
//
// Regras duras do núcleo de áudio (guia §3.2, AGENTS.md §3):
//   1. O callback de áudio NUNCA aloca, NUNCA faz lock, NUNCA lê ficheiros
//      — só drena um ring buffer.
//   2. A decodificação corre noutra thread; pré-carregar o início da
//      próxima faixa (gapless).
//   3. O `radio-core` nunca importa Tauri nem chama API de SO diretamente
//      — tudo passa por um `trait` (`AudioSink`, `Clock`, `FileStore`).
//   4. Falha de um ficheiro nunca para o ar: salta o item, regista no
//      log, segue para o próximo.
//
// Decisões de stack já tomadas (guia §3.1, §11.2):
//   - Saída: `cpal` (WASAPI no Windows, ALSA/PulseAudio/PipeWire no Linux),
//     com um dispositivo por tipo (música / comercial / CUE / trilha).
//   - Decodificação: Symphonia primeiro (MP3, FLAC, AAC-LC, Vorbis, WAV,
//     MP4/M4A) + FFmpeg (LGPL, só decoders) ou `libopus` como fallback
//     para Opus (áudio do WhatsApp) e WMA — o Symphonia não cobre bem
//     esses dois.
//   - DSP: crossfade com curvas, fade-in/out, normalização por ReplayGain,
//     detector de silêncio e limiter no master — fora do callback.

/// Amostra de áudio em ponto flutuante (o formato interno do mixer).
pub type Amostra = f32;

/// Saída de áudio da plataforma (adaptador).
///
/// TODO(Prompt 2): implementar com `cpal` — UMA implementação por SO
/// atrás deste trait (WASAPI no Windows, ALSA/Pulse/PipeWire no Linux).
/// Confirmar os nomes na documentação do `cpal` antes de escrever.
pub trait SaidaAudio {
    /// Nome do dispositivo (ex.: "Placa 1 — Música").
    fn nome_dispositivo(&self) -> &str;
    /// Escreve amostras no dispositivo. Nunca bloqueia o callback.
    fn escrever(&mut self, amostras: &[Amostra]);
}

/// Fonte de áudio decodificada (um ficheiro a tocar).
///
/// TODO(Prompt 2): implementar com Symphonia (+ FFmpeg/libopus para
/// Opus e WMA). A decodificação corre numa thread separada e alimenta
/// um ring buffer que o callback drena.
pub trait FonteAudio {
    /// Próximo bloco de amostras decodificadas; `None` = fim do ficheiro.
    fn proximo_bloco(&mut self) -> Option<Vec<Amostra>>;
    /// Taxa de amostragem do ficheiro (Hz).
    fn taxa_amostragem(&self) -> u32;
    /// Número de canais (1 = mono, 2 = estéreo).
    fn canais(&self) -> u16;
}

/// Motor de playout (o coração — Prompt 2).
///
/// TODO(Prompt 2): implementar em `radio-core` (não aqui — o core é
/// Rust puro, sem Tauri). Este trait só documenta o que o motor tem de
/// saber fazer (guia §4.2): fila ordenada, crossfade configurável,
/// pontos não-destrutivos (`CuePoints`), pré-carregamento da próxima
/// faixa, detector de silêncio e playlist de emergência.
pub trait MotorPlayout {
    /// Coloca o motor a tocar a fila (a partir do item atual).
    fn tocar(&mut self);
    /// Pausa o ar (o silêncio NÃO conta como pausa: o detector de
    /// silêncio continua ativo).
    fn pausar(&mut self);
    /// Pula para o próximo item da fila.
    fn pular(&mut self);
    /// Para o ar e limpa a fila.
    fn parar(&mut self);
}
