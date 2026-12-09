// play-it/src-tauri/src/audio.rs — Camada de áudio do Play It!.
//
// Arquitetura (guia §3.5, AGENTS.md §3):
//   * O motor (`radio-core::PlayoutEngine`) é síncrono e thread-free.
//   * Uma thread produtora chama `motor.renderizar()` em blocos e
//     empurra o PCM para um `RingBuffer` (radio-core).
//   * O callback do cpal SÓ drena o ring buffer: nunca aloca, nunca
//     faz lock, nunca lê ficheiro. Se o ring estiver vazio, o callback
//     devolve silêncio (o motor conta-o e dispara a emergência).
//   * A mesma thread produtora alimenta o `Gravador` do mix bus,
//     quando a gravação do mix estiver ligada (o Record It! reusa o
//     mesmo módulo em radio-core).
//
// Decodificação: Symphonia (radio-core) primeiro; para `.opus`/`.wma`
// (que a Symphonia não cobre bem) o fallback é o binário `ffmpeg`
// embutido no pacote (decisão D3), com fallback para o `PATH` — ver
// `DecodificadorComFallback::caminho_ffmpeg`. Nunca dentro do
// radio-core: a descoberta vive no core, a chamada vive aqui.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use radio_core::decode::{decode_file, DecodeError, DecodedAudio};
use radio_core::{
    aviso_pre_escuta, Decodificador, EstadoPreEscuta, Gravador, PlayLogEntry, PlayoutEngine,
    PreEscuta, QueueOrigin, RelogioSistema, RingBuffer,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// No Windows, os processos filhos não abrem janela de consola
/// (`CREATE_NO_WINDOW`, 0x08000000): sem isto, cada `ffmpeg` lançado
/// mostrava uma janela de CMD — o "monte de tela de prompt" do
/// arranque (itens 5 e 8 do feedback v0.1.0). Noutros sistemas
/// operativos não faz nada, para o mesmo código compilar no Linux
/// (o CI corre nos dois).
#[cfg(target_os = "windows")]
fn sem_janela(comando: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    comando.creation_flags(0x08000000)
}

#[cfg(not(target_os = "windows"))]
fn sem_janela(comando: &mut Command) -> &mut Command {
    comando
}

/// Decodificador do Play It!: Symphonia primeiro, `ffmpeg` embutido
/// como fallback para Opus/WMA. Devolve erro claro quando o `ffmpeg`
/// embutido não existe (nem no PATH).
pub struct DecodificadorComFallback;

impl DecodificadorComFallback {
    /// Descobre o binário `ffmpeg` (decisão D3): primeiro o binário
    /// embutido no pacote (ao lado do executável, `bin/` ou sidecar
    /// Tauri), com fallback para o `PATH` — ver
    /// [`radio_core::ffmpeg::descobrir_ffmpeg`]. Sem o binário
    /// embutido, cai para o PATH com um aviso em log (uma vez por
    /// processo) e nunca falha em silêncio.
    fn caminho_ffmpeg() -> Option<PathBuf> {
        let descoberto = radio_core::ffmpeg::descobrir_ffmpeg()?;
        static AVISO_PATH: AtomicBool = AtomicBool::new(false);
        let embutido = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.to_path_buf()))
            .and_then(|dir| radio_core::ffmpeg::descobrir_ffmpeg_em(None, Some(&dir), &[]));
        if embutido.is_none() && !AVISO_PATH.swap(true, Ordering::SeqCst) {
            eprintln!(
                "[play-it] aviso: ffmpeg embutido não encontrado; a usar o ffmpeg do PATH ({})",
                descoberto.display()
            );
        }
        Some(descoberto)
    }

    /// Sonda o `ffmpeg` uma só vez por processo (`ffmpeg -version`):
    /// sem esta cache, cada ficheiro Opus/WMA a decodificar lançava
    /// um processo novo só para confirmar que o binário existe (item
    /// 5b). O caminho do binário é fixo por processo (embutido ou
    /// PATH no arranque), por isso a cache não fica desatualizada.
    pub fn ffmpeg_disponivel() -> bool {
        static DISPONIVEL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *DISPONIVEL.get_or_init(|| match Self::caminho_ffmpeg() {
            Some(binario) => {
                let mut comando = Command::new(binario);
                sem_janela(&mut comando);
                comando
                    .arg("-nostdin")
                    .arg("-version")
                    .output()
                    .map(|o| o.status.success())
                    .unwrap_or(false)
            }
            None => false,
        })
    }

    /// Decodifica com o `ffmpeg` para PCM f32 intercalado, a 44100 Hz
    /// estéreo (o motor reamostra para a taxa do dispositivo, se for
    /// preciso). Lê o stdout inteiro (ficheiros de rádio são curtos);
    /// o processo corre fora do callback de áudio.
    fn decodificar_com_ffmpeg(caminho: &Path) -> Result<DecodedAudio, DecodeError> {
        let ffmpeg = Self::caminho_ffmpeg().ok_or_else(|| {
            DecodeError::Corrompido(
                "ffmpeg embutido não encontrado (nem no PATH); converta o ficheiro ou reinstale a suíte"
                    .to_string(),
            )
        })?;
        let mut comando = Command::new(ffmpeg);
        sem_janela(&mut comando);
        let saida = comando
            .arg("-nostdin")
            .arg("-v")
            .arg("error")
            .arg("-i")
            .arg(caminho)
            .arg("-f")
            .arg("f32le")
            .arg("-ac")
            .arg("2")
            .arg("-ar")
            .arg("44100")
            .arg("-")
            .output()
            .map_err(|e| {
                DecodeError::Corrompido(format!("não foi possível correr o ffmpeg: {e}"))
            })?;
        if !saida.status.success() {
            return Err(DecodeError::Corrompido(format!(
                "ffmpeg falhou em {}: {}",
                caminho.display(),
                String::from_utf8_lossy(&saida.stderr).trim()
            )));
        }
        let bytes = saida.stdout;
        if bytes.len() % 4 != 0 {
            return Err(DecodeError::Corrompido(format!(
                "saída do ffmpeg com tamanho inválido em {}",
                caminho.display()
            )));
        }
        let amostras: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        Ok(DecodedAudio {
            sample_rate: 44100,
            channels: 2,
            samples: amostras,
        })
    }
}

impl Decodificador for DecodificadorComFallback {
    fn decodificar(&self, caminho: &Path) -> Result<DecodedAudio, DecodeError> {
        match decode_file(caminho) {
            Ok(audio) => Ok(audio),
            Err(DecodeError::PrecisaFallbackExterno { mensagem, .. }) => {
                let _ = mensagem;
                if !Self::ffmpeg_disponivel() {
                    return Err(DecodeError::PrecisaFallbackExterno {
                        extensao: caminho
                            .extension()
                            .map(|e| e.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        mensagem: "ficheiro Opus/WMA e o ffmpeg embutido não foi encontrado (nem no PATH); \
                         converta o ficheiro ou reinstale a suíte"
                            .to_string(),
                    });
                }
                Self::decodificar_com_ffmpeg(caminho)
            }
            Err(outro) => Err(outro),
        }
    }
}

/// Estado do runtime de áudio do Play It!, guardado em `EstadoApp`.
///
/// O `cpal::Stream` NÃO é `Send`, por isso vive dentro da thread de
/// áudio (é ela que o cria, o toca e o larga). Esta struct só guarda
/// o que é partilhável entre threads: o anel, a flag de paragem, o
/// gravador de mix e o nome do dispositivo. Tudo o resto (o stream,
/// o callback) fica na thread — nunca atravessa threads.
pub struct RuntimeAudio {
    /// Anel partilhado entre a thread produtora e o callback do cpal.
    pub anel: Arc<RingBuffer>,
    /// Thread de áudio (dona do stream; motor → anel [+ gravador]).
    produtor: Option<JoinHandle<()>>,
    parar_produtor: Arc<AtomicBool>,
    /// Gravador do mix bus, partilhado com a thread de áudio.
    gravador_mix: Arc<Mutex<Option<Gravador>>>,
    /// Erro persistente da gravação do mix (AU-A4): quando a escrita
    /// falha (disco cheio, …), o erro fica aqui até o operador o
    /// dispensar — nunca se descarta em silêncio. A UI lê-o com
    /// `motor_erro_gravacao` e mostra um banner vermelho.
    erro_gravacao: Arc<Mutex<Option<String>>>,
    pub dispositivo: Option<String>,
}

impl RuntimeAudio {
    pub fn novo() -> Self {
        Self {
            anel: Arc::new(RingBuffer::novo(1 << 18)),
            produtor: None,
            parar_produtor: Arc::new(AtomicBool::new(false)),
            gravador_mix: Arc::new(Mutex::new(None)),
            erro_gravacao: Arc::new(Mutex::new(None)),
            dispositivo: None,
        }
    }

    /// Erro persistente da gravação do mix (AU-A4), se houver.
    pub fn erro_gravacao(&self) -> Option<String> {
        self.erro_gravacao.lock().ok().and_then(|erro| erro.clone())
    }

    /// Limpa o erro persistente (o operador dispensou o banner).
    pub fn limpar_erro_gravacao(&self) {
        if let Ok(mut erro) = self.erro_gravacao.lock() {
            *erro = None;
        }
    }

    pub fn a_tocar(&self) -> bool {
        self.produtor.is_some()
    }

    /// Arranca a thread de áudio: ela cria o stream de saída do cpal
    /// (e é dona dele até parar), arranca o callback e produz o PCM
    /// do motor para o anel.
    ///
    /// O callback só drena o anel. O formato usado é o formato
    /// nativo do dispositivo (f32, i16 ou u16); o buffer temporário
    /// da conversão vive no fecho do callback, sem alocação por
    /// chamada.
    pub fn iniciar(&mut self, motor: Arc<Mutex<PlayoutEngine>>) -> Result<String, String> {
        if self.produtor.is_some() {
            return Ok("o áudio já está a correr".to_string());
        }
        let (tx, rx) = std::sync::mpsc::channel::<Result<(String, u32, u16), String>>();
        let anel = Arc::clone(&self.anel);
        let parar = Arc::clone(&self.parar_produtor);
        let gravador_prod = Arc::clone(&self.gravador_mix);
        let erro_gravacao_prod = Arc::clone(&self.erro_gravacao);
        let motor_prod = Arc::clone(&motor);
        let handle = std::thread::Builder::new()
            .name("play-it-audio".to_string())
            .spawn(move || {
                let resultado = iniciar_stream_e_produzir(
                    anel,
                    parar,
                    gravador_prod,
                    erro_gravacao_prod,
                    motor_prod,
                    tx,
                );
                if let Err(e) = resultado {
                    eprintln!("[play-it] thread de áudio terminou com erro: {e}");
                }
            })
            .map_err(|e| format!("não foi possível arrancar a thread de áudio: {e}"))?;

        // A thread informa o dispositivo/taxa/canais (ou o erro) em
        // poucos segundos; sem resposta, desistir.
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok((nome, taxa, canais))) => {
                // Sincronizar a taxa do motor com a do dispositivo,
                // para o renderizado sair à taxa certa sem
                // reamostragem no callback.
                if let Ok(mut m) = motor.lock() {
                    m.definir_saida(taxa, canais);
                }
                self.produtor = Some(handle);
                self.dispositivo = Some(nome.clone());
                Ok(format!(
                    "áudio a correr em {nome} ({taxa} Hz, {canais} canais)"
                ))
            }
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                self.parar_produtor.store(true, Ordering::Relaxed);
                let _ = handle.join();
                self.parar_produtor.store(false, Ordering::Relaxed);
                Err("tempo esgotado a abrir o dispositivo de áudio".to_string())
            }
        }
    }

    /// Para a thread de áudio (o stream é largado dentro dela). O
    /// motor fica intacto (a fila e o log não se perdem).
    pub fn parar(&mut self) {
        self.parar_produtor.store(true, Ordering::Relaxed);
        if let Some(handle) = self.produtor.take() {
            let _ = handle.join();
        }
        self.parar_produtor.store(false, Ordering::Relaxed);
        self.dispositivo = None;
    }

    /// Liga/desliga a gravação do mix bus (o PCM que sai do motor).
    /// A gravação só corre com o áudio ligado.
    pub fn gravar_mix(
        &mut self,
        ligar: bool,
        pasta: PathBuf,
        corte_ms: u64,
    ) -> Result<String, String> {
        if ligar {
            if self.produtor.is_none() {
                return Err(
                    "ligue o áudio primeiro (motor_iniciar_audio) para gravar o mix".to_string(),
                );
            }
            let gravador = Gravador::novo(
                radio_core::ConfigGravacao {
                    fonte: "mix".to_string(),
                    corte_ms,
                    pasta,
                    ..Default::default()
                },
                Box::new(RelogioSistema::default()),
            );
            if let Ok(mut g) = self.gravador_mix.lock() {
                *g = Some(gravador);
            }
            Ok("gravação do mix ligada".to_string())
        } else {
            let agora_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let mut resumo = String::from("gravação do mix desligada (nenhum segmento)");
            if let Ok(mut g) = self.gravador_mix.lock() {
                if let Some(mut grav) = g.take() {
                    match grav.fechar(agora_ms) {
                        Ok(Some(seg)) => {
                            resumo = format!(
                                "gravação do mix desligada; segmento {} ({} ms, sha256 {})",
                                seg.caminho.display(),
                                seg.duracao_ms,
                                seg.sha256
                            );
                        }
                        Ok(None) => {}
                        Err(e) => {
                            // AU-A4: o erro ao fechar também é erro
                            // de escrita — regista-se e mostra-se.
                            let mensagem = format!("Erro a fechar a gravação do mix: {e}");
                            eprintln!("[play-it] {mensagem}");
                            if let Ok(mut erro) = self.erro_gravacao.lock() {
                                if erro.is_none() {
                                    *erro = Some(mensagem);
                                }
                            }
                            resumo = format!("gravação do mix desligada com erro: {e}");
                        }
                    }
                }
            }
            Ok(resumo)
        }
    }
}

/// Abre o stream de saída do cpal num dispositivo dado e devolve o
/// stream, a taxa e os canais. O do ar usa o dispositivo por omissão;
/// a pré-escuta usa o dispositivo escolhido nas configurações de
/// áudio — é o mesmo caminho de áudio, noutro dispositivo.
///
/// O callback só drena o anel — nunca aloca, nunca faz lock, nunca
/// lê ficheiro (a regra do callback, guia §3.2). O `cpal::Stream`
/// não é `Send`: é criado e largado dentro da thread que o usa.
fn abrir_stream_saida(
    dispositivo: &cpal::Device,
    anel: Arc<RingBuffer>,
) -> Result<(cpal::Stream, u32, u16), String> {
    let config_suportada = dispositivo
        .default_output_config()
        .map_err(|e| format!("não foi possível obter a configuração de saída: {e}"))?;
    let taxa = config_suportada.sample_rate().0;
    let canais = config_suportada.channels();
    let formato = config_suportada.sample_format();
    let stream_config = config_suportada.config();
    let erro_cb = |err| eprintln!("[play-it] erro no stream de áudio: {err}");

    // O stream vive na função que o pediu (e é largado no fim dela).
    // O callback só drena o anel — nunca aloca, nunca faz lock,
    // nunca lê ficheiro.
    let stream = match formato {
        cpal::SampleFormat::F32 => {
            let anel_cb = Arc::clone(&anel);
            dispositivo
                .build_output_stream(
                    &stream_config,
                    move |dados: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        anel_cb.drenar(dados);
                    },
                    erro_cb,
                    None,
                )
                .map_err(|e| format!("não foi possível abrir o stream de áudio: {e}"))?
        }
        cpal::SampleFormat::I16 => {
            let anel_cb = Arc::clone(&anel);
            let mut temp: Vec<f32> = Vec::new();
            dispositivo
                .build_output_stream(
                    &stream_config,
                    move |dados: &mut [i16], _: &cpal::OutputCallbackInfo| {
                        if temp.len() != dados.len() {
                            temp.resize(dados.len(), 0.0);
                        }
                        anel_cb.drenar(&mut temp);
                        for (saida, entrada) in dados.iter_mut().zip(temp.iter()) {
                            *saida = (entrada.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        }
                    },
                    erro_cb,
                    None,
                )
                .map_err(|e| format!("não foi possível abrir o stream de áudio: {e}"))?
        }
        cpal::SampleFormat::U16 => {
            let anel_cb = Arc::clone(&anel);
            let mut temp: Vec<f32> = Vec::new();
            dispositivo
                .build_output_stream(
                    &stream_config,
                    move |dados: &mut [u16], _: &cpal::OutputCallbackInfo| {
                        if temp.len() != dados.len() {
                            temp.resize(dados.len(), 0.0);
                        }
                        anel_cb.drenar(&mut temp);
                        for (saida, entrada) in dados.iter_mut().zip(temp.iter()) {
                            *saida =
                                ((entrada.clamp(-1.0, 1.0) + 1.0) * 0.5 * u16::MAX as f32) as u16;
                        }
                    },
                    erro_cb,
                    None,
                )
                .map_err(|e| format!("não foi possível abrir o stream de áudio: {e}"))?
        }
        outro => {
            return Err(format!(
                "formato de amostra não suportado pelo Play It!: {outro:?}"
            ));
        }
    };
    Ok((stream, taxa, canais))
}

/// Pré-carga do próximo item em duas fases (H25): preparar (barato,
/// com o lock do motor) → largar o lock → decodificar fora do lock
/// → voltar a pegar no lock para instalar (ou rejeitar, se o decode
/// falhar). O decode de um Opus inteiro (spawn de `ffmpeg`, ~500 ms)
/// já não corre com o lock retido — as polls de 1 Hz, o Pular e o
/// FIXO deixam de ficar bloqueados atrás dele — e o crossfade
/// continua a funcionar porque o próximo item já está decodificado
/// quando o actual acaba. Se a fila mudou entretanto (o operador
/// pulou ou removeu o item), `instalar_precarga` recusa o buffer e
/// descarta-se, sem tocar na fila; se o decode falhou,
/// `rejeitar_precarga` remove o item e regista o salto, como a
/// pré-carga síncrona fazia.
pub(crate) fn precarregar_em_duas_fases(motor: &Arc<Mutex<PlayoutEngine>>) {
    let item = {
        let Ok(m) = motor.lock() else {
            return;
        };
        m.preparar_precarga()
    };
    let Some(item) = item else {
        return;
    };
    let Some(caminho) = item.caminho.clone() else {
        // A selecção só devolve itens com caminho; se isto acontecer,
        // é um invariante quebrado — rejeitar com registo no log, como
        // a pré-carga síncrona fazia.
        if let Ok(mut m) = motor.lock() {
            m.rejeitar_precarga(&item, "item sem ficheiro de áudio");
        }
        return;
    };
    match DecodificadorComFallback.decodificar(&caminho) {
        Ok(audio) => {
            if let Ok(mut m) = motor.lock() {
                m.instalar_precarga(item, audio);
            }
        }
        Err(erro) => {
            if let Ok(mut m) = motor.lock() {
                m.rejeitar_precarga(&item, &format!("falha ao decodificar: {erro}"));
            }
        }
    }
}

/// Corpo da thread de áudio: cria o stream do cpal (e é dona dele),
/// informa o dispositivo/taxa/canais pelo canal e produz o PCM do
/// motor para o anel até receber a ordem de paragem.
///
/// O `cpal::Stream` não é `Send` — por isso é criado e largado
/// dentro desta thread, nunca noutra.
fn iniciar_stream_e_produzir(
    anel: Arc<RingBuffer>,
    parar: Arc<AtomicBool>,
    gravador_mix: Arc<Mutex<Option<Gravador>>>,
    erro_gravacao: Arc<Mutex<Option<String>>>,
    motor: Arc<Mutex<PlayoutEngine>>,
    tx: std::sync::mpsc::Sender<Result<(String, u32, u16), String>>,
) -> Result<(), String> {
    let host = cpal::default_host();
    let dispositivo = host
        .default_output_device()
        .ok_or_else(|| "nenhum dispositivo de saída de áudio encontrado".to_string())?;
    let nome_dispositivo = dispositivo
        .name()
        .unwrap_or_else(|_| "dispositivo de saída".to_string());
    let (stream, taxa, canais) = match abrir_stream_saida(&dispositivo, Arc::clone(&anel)) {
        Ok(aberto) => aberto,
        Err(e) => {
            let _ = tx.send(Err(e.clone()));
            return Err(e);
        }
    };
    stream
        .play()
        .map_err(|e| format!("não foi possível iniciar o stream de áudio: {e}"))?;
    let _ = tx.send(Ok((nome_dispositivo, taxa, canais)));

    // Produção: renderiza o motor em blocos e empurra para o anel;
    // quando o anel está cheio, dorme. Também alimenta o gravador
    // de mix, quando ligado.
    let bloco_frames = 4096usize;
    loop {
        if parar.load(Ordering::Relaxed) {
            break;
        }
        if anel.livre() > bloco_frames * 2 {
            // H25: a pré-carga corre em duas fases fora do caminho do
            // render — ver `precarregar_em_duas_fases`: o decode já
            // não bloqueia o lock do motor.
            precarregar_em_duas_fases(&motor);
            let amostras = {
                let mut m = match motor.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                m.renderizar(bloco_frames)
            };
            if let Ok(mut g) = gravador_mix.lock() {
                if let Some(grav) = g.as_mut() {
                    let agora_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    // AU-A4: um erro de escrita (disco cheio, …)
                    // nunca se descarta em silêncio — regista-se o
                    // erro persistente (banner na UI + log) e pára-se
                    // a gravação do mix, para não perder a prova sem
                    // ninguém saber. O áudio continua no ar.
                    if let Err(e) = grav.escrever(&amostras, agora_ms) {
                        let mensagem = format!("Erro a gravar o mix: {e}");
                        eprintln!("[play-it] {mensagem}");
                        if let Ok(mut erro) = erro_gravacao.lock() {
                            if erro.is_none() {
                                *erro = Some(mensagem);
                            }
                        }
                        *g = None;
                    }
                }
            }
            anel.empurrar(&amostras);
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(())
}

/// Procura um dispositivo de saída pelo nome (tal como o `cpal` o
/// lista). A pré-escuta abre o stream pelo nome escolhido nas
/// configurações — nunca pelo dispositivo por omissão, que é o do ar.
fn dispositivo_por_nome(nome: &str) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    let dispositivos = host
        .output_devices()
        .map_err(|e| format!("não foi possível listar os dispositivos de saída: {e}"))?;
    dispositivos
        .into_iter()
        .find(|d| d.name().map(|n| n == nome).unwrap_or(false))
        .ok_or_else(|| {
            format!(
                "dispositivo de pré-escuta \"{nome}\" não encontrado — escolha outro nas configurações de áudio"
            )
        })
}

/// Estado do runtime da pré-escuta (CUE) do Play It!, guardado em
/// `EstadoApp`.
///
/// Canal separado do ar: outro anel, outro stream do cpal (no
/// dispositivo escolhido nas configurações de áudio) e outra thread
/// produtora. A pré-escuta nunca toca no motor nem no anel do ar —
/// ouvir um ficheiro antes de ir ao ar não é uma veiculação (não
/// vai para o log de execução). O `cpal::Stream` não é `Send` e vive
/// dentro da thread CUE, como o do ar.
pub struct RuntimePreEscuta {
    /// Anel partilhado entre a thread produtora CUE e o callback.
    anel: Arc<RingBuffer>,
    /// Thread CUE (dona do stream; pré-escuta → anel).
    produtor: Option<JoinHandle<()>>,
    parar_produtor: Arc<AtomicBool>,
    /// Estado da pré-escuta (radio-core): ficheiro, posição,
    /// dispositivo configurado. Partilhado com a thread CUE.
    pre_escuta: Arc<Mutex<PreEscuta>>,
}

impl RuntimePreEscuta {
    pub fn novo() -> Self {
        Self {
            anel: Arc::new(RingBuffer::novo(1 << 18)),
            produtor: None,
            parar_produtor: Arc::new(AtomicBool::new(false)),
            pre_escuta: Arc::new(Mutex::new(PreEscuta::novo(Box::new(
                DecodificadorComFallback,
            )))),
        }
    }

    /// Dispositivo de pré-escuta configurado (`None` = por configurar).
    pub fn dispositivo(&self) -> Option<String> {
        self.pre_escuta
            .lock()
            .ok()
            .and_then(|cue| cue.dispositivo().map(|d| d.to_string()))
    }

    /// Define o dispositivo de pré-escuta. Trocar de dispositivo
    /// para a escuta em curso (o stream CUE tem de reabrir).
    pub fn definir_dispositivo(&mut self, dispositivo: Option<String>) {
        self.parar();
        if let Ok(mut cue) = self.pre_escuta.lock() {
            cue.definir_dispositivo(dispositivo);
        }
    }

    /// Estado actual da pré-escuta, para a UI.
    pub fn estado(&self) -> EstadoPreEscuta {
        match self.pre_escuta.lock() {
            Ok(cue) => cue.estado(),
            Err(_) => EstadoPreEscuta {
                a_tocar: false,
                titulo: None,
                caminho: None,
                duracao_ms: None,
                posicao_ms: 0,
                dispositivo: None,
                origem: "ficheiro".to_string(),
                indice_fila: None,
            },
        }
    }

    /// Começa a pré-escuta de um ficheiro no dispositivo configurado.
    ///
    /// A pré-escuta **não arranca** sem dispositivo configurado nem
    /// no dispositivo do ar (o aviso vem do radio-core e a UI
    /// mostra-o antes de tentar). Uma escuta anterior é parada
    /// primeiro. O ficheiro é descodificado aqui (fora do callback)
    /// e reamostrado uma só vez, à taxa/canais do dispositivo CUE.
    pub fn iniciar(
        &mut self,
        caminho: &Path,
        titulo: &str,
        origem: &str,
        indice_fila: Option<usize>,
        dispositivo_ar: Option<&str>,
    ) -> Result<EstadoPreEscuta, String> {
        let dispositivo = self.dispositivo();
        if let Some(aviso) = aviso_pre_escuta(dispositivo.as_deref(), dispositivo_ar) {
            return Err(aviso.to_string());
        }
        let dispositivo = dispositivo.expect("o aviso já recusou a falta de dispositivo");
        // Parar uma escuta anterior (se houver) antes de carregar a nova.
        self.parar();
        // Taxa/canais do dispositivo CUE antes de descodificar, para
        // o ficheiro ser reamostrado uma só vez, à taxa certa.
        let dispositivo_cpal = dispositivo_por_nome(&dispositivo)?;
        let (taxa, canais) = {
            let config = dispositivo_cpal
                .default_output_config()
                .map_err(|e| format!("não foi possível obter a configuração de saída: {e}"))?;
            (config.sample_rate().0, config.channels())
        };
        {
            let mut cue = self
                .pre_escuta
                .lock()
                .map_err(|e| format!("Pré-escuta bloqueada: {e}"))?;
            cue.definir_saida(taxa, canais);
            cue.carregar(caminho, titulo, origem, indice_fila)
                .map_err(|e| e.to_string())?;
        }
        let (tx, rx) = std::sync::mpsc::channel::<Result<(String, u32, u16), String>>();
        let anel = Arc::clone(&self.anel);
        let parar = Arc::clone(&self.parar_produtor);
        let pre_escuta = Arc::clone(&self.pre_escuta);
        let nome_dispositivo = dispositivo.clone();
        let handle = std::thread::Builder::new()
            .name("play-it-pre-escuta".to_string())
            .spawn(move || {
                let resultado =
                    iniciar_stream_cue_e_produzir(nome_dispositivo, anel, parar, pre_escuta, tx);
                if let Err(e) = resultado {
                    eprintln!("[play-it] thread de pré-escuta terminou com erro: {e}");
                }
            })
            .map_err(|e| format!("não foi possível arrancar a thread de pré-escuta: {e}"))?;

        // A thread informa o dispositivo/taxa/canais (ou o erro) em
        // poucos segundos; sem resposta, desistir — e limpar o
        // ficheiro carregado, para o estado não fingir que toca.
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok((_nome, _taxa, _canais))) => {
                self.produtor = Some(handle);
                Ok(self.estado())
            }
            Ok(Err(e)) => {
                let _ = handle.join();
                self.parar();
                Err(e)
            }
            Err(_) => {
                self.parar_produtor.store(true, Ordering::Relaxed);
                let _ = handle.join();
                self.parar_produtor.store(false, Ordering::Relaxed);
                self.parar();
                Err("tempo esgotado a abrir o dispositivo de pré-escuta".to_string())
            }
        }
    }

    /// Para a escuta (a thread CUE é largada dentro dela) e limpa o
    /// ficheiro carregado. O motor e o ar ficam intactos.
    pub fn parar(&mut self) {
        self.parar_produtor.store(true, Ordering::Relaxed);
        if let Some(handle) = self.produtor.take() {
            let _ = handle.join();
        }
        self.parar_produtor.store(false, Ordering::Relaxed);
        if let Ok(mut cue) = self.pre_escuta.lock() {
            cue.parar();
        }
    }
}

/// Corpo da thread CUE: abre o stream no dispositivo de pré-escuta
/// escolhido (nunca o dispositivo por omissão), informa o
/// dispositivo/taxa/canais pelo canal e produz o PCM da pré-escuta
/// para o anel até ao fim do ficheiro ou à ordem de paragem.
///
/// Quando o ficheiro acaba, a escuta pára sozinha (a thread termina
/// e o stream é largado) — o fim não é silêncio: é o fim.
fn iniciar_stream_cue_e_produzir(
    nome_dispositivo: String,
    anel: Arc<RingBuffer>,
    parar: Arc<AtomicBool>,
    pre_escuta: Arc<Mutex<PreEscuta>>,
    tx: std::sync::mpsc::Sender<Result<(String, u32, u16), String>>,
) -> Result<(), String> {
    let dispositivo = dispositivo_por_nome(&nome_dispositivo)?;
    let nome = dispositivo
        .name()
        .unwrap_or_else(|_| nome_dispositivo.clone());
    let (stream, taxa, canais) = match abrir_stream_saida(&dispositivo, Arc::clone(&anel)) {
        Ok(aberto) => aberto,
        Err(e) => {
            let _ = tx.send(Err(e.clone()));
            return Err(e);
        }
    };
    stream
        .play()
        .map_err(|e| format!("não foi possível iniciar o stream de pré-escuta: {e}"))?;
    let _ = tx.send(Ok((nome, taxa, canais)));

    // Produção: renderiza a pré-escuta em blocos e empurra para o
    // anel; quando o anel está cheio, dorme. Um bloco vazio é o fim
    // do ficheiro — a thread termina e o stream é largado.
    let bloco_frames = 4096usize;
    loop {
        if parar.load(Ordering::Relaxed) {
            break;
        }
        if anel.livre() > bloco_frames * 2 {
            let bloco = {
                let mut cue = match pre_escuta.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                cue.renderizar(bloco_frames)
            };
            if bloco.is_empty() {
                break;
            }
            anel.empurrar(&bloco);
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(())
}

/// Renderiza o motor, sem hardware, para um ficheiro WAV — útil
/// para testar o motor e o mapa do dia neste VM sem som.
///
/// Devolve o caminho do segmento gravado, o seu SHA-256 e a duração.
pub fn renderizar_offline(
    motor: &mut PlayoutEngine,
    segundos: u64,
    pasta_saida: &Path,
) -> Result<(PathBuf, String, u64), String> {
    let taxa = motor.taxa_amostragem() as u64;
    let canais = motor.canais().max(1) as u64;
    let frames_por_bloco = 4096usize;
    let total_frames = (segundos * taxa) as usize;
    let mut gravador = Gravador::novo(
        radio_core::ConfigGravacao {
            fonte: "offline".to_string(),
            corte_ms: u64::MAX,
            pasta: pasta_saida.to_path_buf(),
            ..Default::default()
        },
        Box::new(RelogioSistema::default()),
    );
    let mut escritos = 0usize;
    while escritos < total_frames {
        let resto = total_frames - escritos;
        let bloco = motor.renderizar(frames_por_bloco.min(resto));
        // O relógio do Gravador é monotónico e vem de quem escreve:
        // calcular a partir dos frames escritos (não acumular ms por
        // bloco, que perde ~0,9 ms por bloco na divisão inteira).
        let relogio_ms = (escritos as u64 * 1000) / taxa;
        gravador
            .escrever(&bloco, relogio_ms)
            .map_err(|e| format!("erro a gravar o render offline: {e}"))?;
        escritos += bloco.len() / canais as usize;
    }
    let relogio_final_ms = (escritos as u64 * 1000) / taxa;
    let segmento = gravador
        .fechar(relogio_final_ms)
        .map_err(|e| format!("erro a fechar o render offline: {e}"))?
        .ok_or_else(|| "o render offline não produziu nenhum segmento".to_string())?;
    Ok((segmento.caminho, segmento.sha256, segmento.duracao_ms))
}

/// Uma entrada de log para registar execuções manuais.
pub fn entrada_manual(
    titulo: &str,
    hora_iso: &str,
    origem: QueueOrigin,
    operador: &str,
) -> PlayLogEntry {
    PlayLogEntry {
        started_at: hora_iso.to_string(),
        ended_at: None,
        track_code: None,
        title_snapshot: titulo.to_string(),
        artist_snapshot: String::new(),
        sha256_snapshot: None,
        item_type: "manual".to_string(),
        origin: origem,
        operator: operador.to_string(),
        aired: true,
        cut_reason: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_descoberto_e_o_mesmo_do_core() {
        // A descoberta da app é a do radio-core (D3): sem binário
        // embutido neste ambiente, cai para o ffmpeg do PATH — e o
        // aviso de fallback vai para o log, sem falhar em silêncio.
        assert_eq!(
            DecodificadorComFallback::ffmpeg_disponivel(),
            radio_core::ffmpeg::ffmpeg_disponivel()
        );
        assert!(
            DecodificadorComFallback::caminho_ffmpeg().is_some(),
            "o ffmpeg do PATH devia ser encontrado"
        );
    }
}
