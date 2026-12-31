//! ScreenCaptureKit entrega los cuadros y AVAssetWriter los guarda.

use std::{
    path::Path,
    ptr::NonNull,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, DefinedClass, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_av_foundation::*;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGDisplayBounds;
use objc2_core_media::{CMClock, CMSampleBuffer, CMSampleTimingInfo, CMTime, kCMTimeInvalid};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString, NSURL,
};
use objc2_screen_capture_kit::*;

use super::{
    AUDIO_BITRATE, Audio, Clicks, FRAME_RATE, OnInterrupted, Source, bitrate,
    mixer::{CHANNELS, Mixer, SAMPLE_RATE},
    timeline::Timeline,
    video_size,
    zoom::Area,
};
use crate::{camera, zone::Rect};

#[path = "macos_audio.rs"]
mod audio;
pub use audio::ensure_microphone;
#[path = "macos_zoom.rs"]
mod zoom;
pub use zoom::compose;

/// Si el sistema no contesta en este tiempo, se abandona en vez de colgar la app.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Cada cuántos segundos queda a salvo lo grabado. Si la app se cierra de golpe, el video se abre
/// hasta ahí.
const FRAGMENT: i64 = 2;

/// Un cuadro, en la unidad de `ticks`.
const FRAME_TIME: i64 = SAMPLE_RATE as i64 / FRAME_RATE as i64;

/// Lo que puede tardar en llegar un cuadro, en la unidad de `ticks`.
const LATE: i64 = SAMPLE_RATE as i64 / 10;

/// Lo que puede tardar en figurar una ventana recién abierta.
const CAMERA_WAIT: Duration = Duration::from_secs(2);

pub struct Session {
    stream: Retained<SCStream>,
    /// Vacío si se graba una ventana.
    display: Option<u32>,
    /// Dónde cuentan los clics. Vacío si se graba una ventana, que se puede mover.
    area: Option<Area>,
    output: Retained<Output>,
    microphone: Option<audio::Microphone>,
}

// SAFETY: ScreenCaptureKit y AVAssetWriter se pueden usar desde cualquier hilo. El estado que
// comparten los avisos del sistema y `stop` está en un `Mutex`.
unsafe impl Send for Session {}

struct Ivars {
    writer: Arc<Mutex<Writer>>,
    on_interrupted: Arc<OnInterrupted>,
    system_track: usize,
}

struct Writer {
    writer: Retained<AVAssetWriter>,
    video: Retained<AVAssetWriterInput>,
    sound: Option<Sound>,
    timeline: Timeline,
    /// Momento del primer cuadro, en el tiempo del video.
    start: Option<i64>,
    /// Cuadros escritos.
    frames: i64,
    /// Última imagen que llegó. El sistema no manda otra si la pantalla no cambia.
    image: Option<CFRetained<CMSampleBuffer>>,
    /// Ya no recibe nada: se detuvo o falló.
    finished: bool,
}

define_class!(
    // SAFETY: NSObject no pide nada especial a sus subclases y `Output` no implementa `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "BoopcapRecordingOutput"]
    #[ivars = Ivars]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn output(
            &self,
            _stream: &SCStream,
            sample: &CMSampleBuffer,
            kind: SCStreamOutputType,
        ) {
            let mut writer = self.ivars().writer.lock().unwrap();
            let added = if kind == SCStreamOutputType::Screen {
                writer.add_frame(sample)
            } else {
                writer.add_audio(
                    self.ivars().system_track,
                    sample,
                    // SAFETY: el audio es válido durante la llamada.
                    unsafe { sample.presentation_time_stamp() },
                )
            };
            drop(writer);
            if let Err(reason) = added {
                (self.ivars().on_interrupted)(reason);
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn stopped(&self, _stream: &SCStream, error: &NSError) {
            (self.ivars().on_interrupted)(error.localizedDescription().to_string());
        }
    }
);

// SAFETY: AVAssetWriter y sus entradas admiten llamadas desde cualquier hilo, y `Mutex` las ordena.
unsafe impl Send for Writer {}

struct Sound {
    input: Retained<AVAssetWriterInput>,
    mixer: Mixer,
}

impl Writer {
    fn new(path: &Path, width: u32, height: u32, tracks: usize) -> Result<Self, String> {
        // AVAssetWriter exige que el archivo no exista. El nombre ya quedó reservado.
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
        let url = NSURL::from_file_path(path).ok_or("la ruta del video no es válida")?;
        // SAFETY: las constantes existen desde macOS 11 y la app pide macOS 14.
        unsafe {
            let writer =
                AVAssetWriter::assetWriterWithURL_fileType_error(&url, AVFileTypeMPEG4.unwrap())
                    .map_err(describe)?;
            let video = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                AVMediaTypeVideo.unwrap(),
                Some(&video_settings(width, height)),
            );
            video.setExpectsMediaDataInRealTime(true);
            writer.addInput(&video);
            let sound = (tracks > 0).then(|| {
                let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                    AVMediaTypeAudio.unwrap(),
                    Some(&audio::aac_settings()),
                );
                input.setExpectsMediaDataInRealTime(true);
                writer.addInput(&input);
                Sound {
                    input,
                    mixer: Mixer::new(tracks),
                }
            });
            writer.setMovieFragmentInterval(CMTime::new(FRAGMENT, 1));
            if !writer.startWriting() {
                return Err(writer_error(&writer));
            }
            Ok(Self {
                writer,
                video,
                sound,
                timeline: Timeline::new(i64::from(SAMPLE_RATE)),
                start: None,
                frames: 0,
                image: None,
                finished: false,
            })
        }
    }

    /// Falla una sola vez, por ejemplo con el disco lleno: después ignora los cuadros.
    fn add_frame(&mut self, sample: &CMSampleBuffer) -> Result<(), String> {
        // SAFETY: el cuadro es válido durante la llamada y `Mutex` evita que dos hilos escriban.
        unsafe {
            // Sin imagen, avisa que la pantalla no cambió.
            if self.finished || !sample.is_valid() || sample.image_buffer().is_none() {
                return Ok(());
            }
            let time = self.timeline.at(ticks(sample.presentation_time_stamp()));
            self.write_until(time)?;
            self.image = Some(CFRetained::retain(NonNull::from(sample)));
            if self.start.is_none() && !self.timeline.is_paused() {
                self.write_until(time + 1)?;
            }
            Ok(())
        }
    }

    /// Escribe la última imagen en todos los cuadros que faltan antes de `end`. El ritmo tiene que
    /// ser parejo: si no, AVAssetWriter corta la grabación al guardar por fragmentos (-16341).
    fn write_until(&mut self, end: i64) -> Result<(), String> {
        let Some(image) = self.image.clone() else {
            return Ok(());
        };
        // SAFETY: `Mutex` evita que dos hilos escriban.
        unsafe {
            let start = *self.start.get_or_insert_with(|| {
                self.writer.startSessionAtSourceTime(moment(end - 1));
                end - 1
            });
            while start + self.frames * FRAME_TIME < end {
                // Si el codificador no da abasto, se completan después.
                let ready = self.video.isReadyForMoreMediaData();
                if !ready && self.writer.status() != AVAssetWriterStatus::Failed {
                    return Ok(());
                }
                if !ready || !self.append(&image, start + self.frames * FRAME_TIME) {
                    self.finished = true;
                    return Err(writer_error(&self.writer));
                }
                self.frames += 1;
            }
            Ok(())
        }
    }

    /// Mantiene el ritmo con la pantalla quieta.
    fn keep_pace(&mut self) -> Result<(), String> {
        if self.start.is_none() {
            return Ok(());
        }
        self.write_until(self.timeline.at(now() - LATE))
    }

    fn pause(&mut self) -> Result<(), String> {
        let now = now();
        if !self.finished && self.start.is_some() {
            self.write_until(self.timeline.at(now))?;
        }
        self.timeline.pause(now);
        Ok(())
    }

    fn resume(&mut self) -> Result<(), String> {
        let now = now();
        self.timeline.resume(now);
        if self.finished {
            return Ok(());
        }
        // Empieza acá si la primera imagen llegó durante la pausa.
        self.write_until(self.timeline.at(now) + 1)
    }

    /// `false` si no llegó ningún cuadro.
    fn finish(&mut self) -> Result<bool, String> {
        self.finished = true;
        // SAFETY: ya no entran cuadros y se llama una sola vez, porque `stop` consume la sesión.
        unsafe {
            // Con el video fallado, AVAssetWriter cierra la app si se lo intenta terminar.
            if self.writer.status() != AVAssetWriterStatus::Writing {
                return Err(writer_error(&self.writer));
            }
            let Some(start) = self.start else {
                self.writer.cancelWriting();
                return Ok(false);
            };
            let end = self.timeline.at(now()).max(start + 1);
            let complete = self.finish_pending(start, end)?;
            self.writer.endSessionAtSourceTime(moment(end));
            let (done, finished) = mpsc::channel();
            self.writer
                .finishWritingWithCompletionHandler(&RcBlock::new(move || {
                    let _ = done.send(());
                }));
            finished
                .recv_timeout(TIMEOUT)
                .map_err(|_| "el sistema tardó demasiado en cerrar el video")?;
            if self.writer.status() != AVAssetWriterStatus::Completed {
                Err(writer_error(&self.writer))
            } else if !complete {
                Err("el final quedó incompleto".into())
            } else {
                Ok(true)
            }
        }
    }

    /// Lo que suena antes del primer cuadro no entra en el video.
    fn add_audio(
        &mut self,
        track: usize,
        sample: &CMSampleBuffer,
        time: CMTime,
    ) -> Result<(), String> {
        let (Some(start), Some(sound), false) = (self.start, &mut self.sound, self.finished) else {
            return Ok(());
        };
        // SAFETY: el audio es válido durante la llamada y el reloj solo se consulta.
        let samples = unsafe { audio::stereo(sample)? };
        let pieces = self.timeline.pieces(ticks(time), samples.len() / CHANNELS);
        for (time, piece) in pieces {
            let piece = piece.start * CHANNELS..piece.end * CHANNELS;
            sound.mixer.push(track, time - start, &samples[piece]);
        }
        // Medio segundo de margen para que lleguen todas las pistas.
        let ready = self.timeline.at(now()) - start - i64::from(SAMPLE_RATE) / 2;
        self.write_audio(ready)
    }

    fn write_audio(&mut self, until: i64) -> Result<(), String> {
        let (Some(start), Some(sound)) = (self.start, &mut self.sound) else {
            return Ok(());
        };
        // SAFETY: `Mutex` evita que dos hilos escriban.
        unsafe {
            // Si el codificador no da abasto, el audio espera en el mezclador.
            while until > sound.mixer.position() && sound.input.isReadyForMoreMediaData() {
                let from = moment(start + sound.mixer.position());
                let sample = audio::sample(&sound.mixer.take(until), from)?;
                if !sound.input.appendSampleBuffer(&sample) {
                    self.finished = true;
                    return Err(writer_error(&self.writer));
                }
            }
        }
        Ok(())
    }

    /// Al terminar, tiene que entrar lo pendiente. `false` si el codificador no dio abasto.
    fn finish_pending(&mut self, start: i64, end: i64) -> Result<bool, String> {
        let limit = Instant::now() + TIMEOUT;
        let mut video_done = false;
        loop {
            let late = Instant::now() > limit;
            // Van alternados: el codificador puede frenar uno hasta que llegue el otro.
            if !video_done {
                self.write_until(end)?;
                let complete = start + self.frames * FRAME_TIME >= end;
                if complete || late {
                    // SAFETY: ya no entran cuadros. Sin esto, el cierre podría esperar más.
                    unsafe { self.video.markAsFinished() };
                }
                video_done = complete;
            }
            self.write_audio(end - start)?;
            let audio_done = self
                .sound
                .as_ref()
                .is_none_or(|s| s.mixer.position() >= end - start);
            if video_done && audio_done {
                return Ok(true);
            }
            if late {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Escribe el cuadro en ese momento del video. Los tiempos cambian, la imagen no se copia.
    unsafe fn append(&self, sample: &CMSampleBuffer, time: i64) -> bool {
        let timing = CMSampleTimingInfo {
            duration: moment(FRAME_TIME),
            presentationTimeStamp: moment(time),
            decodeTimeStamp: unsafe { kCMTimeInvalid },
        };
        let mut copy = std::ptr::null_mut();
        unsafe {
            CMSampleBuffer::create_copy_with_new_timing(
                None,
                sample,
                1,
                &timing,
                NonNull::from(&mut copy),
            );
            NonNull::new(copy)
                .is_some_and(|copy| self.video.appendSampleBuffer(&CFRetained::from_raw(copy)))
        }
    }
}

pub fn start(
    source: Source,
    sounds: Audio,
    path: &Path,
    on_interrupted: OnInterrupted,
) -> Result<Session, String> {
    // SAFETY: las llamadas siguen la documentación de ScreenCaptureKit; los objetos viven en `Session`.
    unsafe {
        let content = shareable_content()?;
        let filter = match source {
            Source::Window { id } => window_filter(&content, id)?,
            Source::Monitor { id } | Source::Zone { monitor: id, .. } => {
                display_filter(&content, id)?
            }
        };
        let scale = f64::from(filter.pointPixelScale());
        let config = SCStreamConfiguration::new();
        let (width, height) = if let Source::Zone { rect, .. } = source {
            config.setSourceRect(to_points(rect, scale));
            video_size(rect.width, rect.height)
        } else {
            let size = filter.contentRect().size;
            video_size((size.width * scale) as u32, (size.height * scale) as u32)
        };
        config.setWidth(width as usize);
        config.setHeight(height as usize);
        // Si la ventana cambia de tamaño, entra completa en el mismo video.
        config.setScalesToFit(true);
        config.setIgnoreShadowsSingleWindow(true);
        config.setMinimumFrameInterval(CMTime::new(1, FRAME_RATE as i32));
        // '420v', el formato que usa H.264: evita una conversión.
        config.setPixelFormat(u32::from_be_bytes(*b"420v"));
        config.setQueueDepth(6);
        config.setCapturesAudio(sounds.system);
        config.setSampleRate(SAMPLE_RATE as isize);
        config.setChannelCount(CHANNELS as isize);
        config.setExcludesCurrentProcessAudio(true);

        let writer = Writer::new(path, width, height, sounds.tracks())
            .map_err(|e| format!("No se pudo crear el video: {e}"))?;
        let writer = Arc::new(Mutex::new(writer));
        let on_interrupted = Arc::new(on_interrupted);
        let microphone = if sounds.microphone {
            Some(audio::Microphone::start(&writer, &on_interrupted)?)
        } else {
            None
        };
        keep_pace(&writer, &on_interrupted);
        let output = Output::alloc().set_ivars(Ivars {
            writer,
            on_interrupted,
            system_track: sounds.system_track(),
        });
        let output: Retained<Output> = msg_send![super(output), init];
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(),
            &filter,
            &config,
            Some(ProtocolObject::from_ref(&*output)),
        );
        let queue = DispatchQueue::new("com.refactoria.boopcap.recording", None);
        stream
            .addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*output),
                SCStreamOutputType::Screen,
                Some(&queue),
            )
            .map_err(describe)?;
        if sounds.system {
            let queue = DispatchQueue::new("com.refactoria.boopcap.audio", None);
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*output),
                    SCStreamOutputType::Audio,
                    Some(&queue),
                )
                .map_err(describe)?;
        }
        wait(|done| stream.startCaptureWithCompletionHandler(Some(done)))
            .map_err(|e| format!("No se pudo empezar a grabar: {e}"))?;
        Ok(Session {
            stream,
            display: source.display(),
            area: area(source, scale, (width, height)),
            output,
            microphone,
        })
    }
}

fn area(source: Source, scale: f64, video: (u32, u32)) -> Option<Area> {
    let screen = CGDisplayBounds(source.display()?);
    let part = match source {
        Source::Zone { rect, .. } => to_points(rect, scale),
        _ => CGRect::new(CGPoint::ZERO, screen.size),
    };
    Some(Area {
        x: screen.origin.x + part.origin.x,
        y: screen.origin.y + part.origin.y,
        width: part.size.width,
        height: part.size.height,
        video: (video.0.into(), video.1.into()),
    })
}

/// Termina solo cuando se cierra el video.
fn keep_pace(writer: &Arc<Mutex<Writer>>, on_interrupted: &Arc<OnInterrupted>) {
    let writer = Arc::downgrade(writer);
    let on_interrupted = on_interrupted.clone();
    std::thread::spawn(move || {
        while let Some(writer) = writer.upgrade() {
            let mut writer = writer.lock().unwrap();
            if writer.finished {
                return;
            }
            let kept = writer.keep_pace();
            drop(writer);
            if let Err(reason) = kept {
                on_interrupted(reason);
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}

unsafe fn display_filter(
    content: &SCShareableContent,
    id: u32,
) -> Result<Retained<SCContentFilter>, String> {
    unsafe {
        let display = content
            .displays()
            .iter()
            .find(|d| d.displayID() == id)
            .ok_or("Esa pantalla ya no está conectada. Actualizá la lista.")?;
        // De Boopcap solo sale la cámara.
        let own = content
            .applications()
            .iter()
            .filter(|a| a.processID() == std::process::id() as i32)
            .collect::<Vec<_>>();
        let camera = camera_windows(content);
        Ok(
            SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::from_retained_slice(&own),
                &NSArray::from_retained_slice(&camera),
            ),
        )
    }
}

unsafe fn camera_windows(content: &SCShareableContent) -> Vec<Retained<SCWindow>> {
    unsafe {
        content
            .windows()
            .iter()
            .filter(|w| {
                w.owningApplication()
                    .is_some_and(|a| a.processID() == std::process::id() as i32)
                    && w.title().is_some_and(|t| t.to_string() == camera::TITLE)
            })
            .collect()
    }
}

unsafe fn window_filter(
    content: &SCShareableContent,
    id: u32,
) -> Result<Retained<SCContentFilter>, String> {
    unsafe {
        let window = content
            .windows()
            .iter()
            .find(|w| w.windowID() == id)
            .ok_or("Esa ventana ya no está abierta. Actualizá la lista.")?;
        Ok(SCContentFilter::initWithDesktopIndependentWindow(
            SCContentFilter::alloc(),
            &window,
        ))
    }
}

fn to_points(rect: Rect, scale: f64) -> CGRect {
    let points = |pixels: u32| f64::from(pixels) / scale;
    CGRect::new(
        CGPoint::new(points(rect.x), points(rect.y)),
        CGSize::new(points(rect.width), points(rect.height)),
    )
}

impl Session {
    /// El filtro solo conoce las ventanas que había al empezar: si la cámara se muestra después,
    /// hay que sumarla. Devuelve la tarea para poder hacerla sin retener la sesión. De una ventana
    /// no hay nada que actualizar.
    pub fn camera_update(&self) -> Option<impl FnOnce() -> Result<(), String> + use<>> {
        let stream = self.stream.clone();
        let display = self.display?;
        Some(move || {
            // SAFETY: el aviso vive hasta que el sistema lo llama.
            unsafe {
                let content = shareable_content()?;
                let filter = display_filter(&content, display)?;
                wait(|done| stream.updateContentFilter_completionHandler(&filter, Some(done)))
            }
        })
    }

    /// Los clics que se hagan de ahora en más. De una ventana, ninguno.
    pub fn watch_clicks(&self) -> Clicks {
        let writer = Arc::downgrade(&self.output.ivars().writer);
        self.area
            .map_or_else(Clicks::default, |area| zoom::watch(writer, area))
    }

    pub fn pause(&self) -> Result<(), String> {
        self.output.ivars().writer.lock().unwrap().pause()
    }

    pub fn resume(&self) -> Result<(), String> {
        self.output.ivars().writer.lock().unwrap().resume()
    }

    /// `false` si no llegó a grabar nada.
    pub fn stop(self) -> Result<bool, String> {
        // Si el sistema ya cortó la captura, detenerla da error, pero el video igual se cierra.
        // SAFETY: el aviso vive hasta que el sistema lo llama.
        let _ = wait(|done| unsafe { self.stream.stopCaptureWithCompletionHandler(Some(done)) });
        drop(self.microphone);
        self.output.ivars().writer.lock().unwrap().finish()
    }
}

/// Una ventana recién abierta tarda un momento en figurar en la lista del sistema.
pub fn wait_for_camera() -> Result<(), String> {
    let limit = Instant::now() + CAMERA_WAIT;
    loop {
        let content = shareable_content()?;
        // SAFETY: la lista no cambia después de creada.
        if !unsafe { camera_windows(&content) }.is_empty() {
            return Ok(());
        }
        if Instant::now() > limit {
            return Err("macOS no encontró la ventana de la cámara".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn shareable_content() -> Result<Retained<SCShareableContent>, String> {
    struct Content(Retained<SCShareableContent>);
    // SAFETY: es una lista que no cambia después de creada.
    unsafe impl Send for Content {}

    let (sender, content) = mpsc::channel();
    let done = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: el sistema pasa punteros válidos o nulos.
            let result = unsafe {
                Retained::retain(content)
                    .map(Content)
                    .ok_or_else(|| error_text(error))
            };
            let _ = sender.send(result);
        },
    );
    // SAFETY: el bloque vive hasta que el sistema lo llama.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            false, false, &done,
        );
    }
    content
        .recv_timeout(TIMEOUT)
        .map_err(|_| "El sistema tardó demasiado en listar las pantallas.".to_string())?
        .map(|content| content.0)
        .map_err(|e| format!("No se pudieron listar las pantallas: {e}"))
}

fn wait(call: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>)) -> Result<(), String> {
    let (sender, result) = mpsc::channel();
    call(&RcBlock::new(move |error: *mut NSError| {
        let result = if error.is_null() {
            Ok(())
        } else {
            // SAFETY: el sistema pasa un error válido.
            Err(unsafe { error_text(error) })
        };
        let _ = sender.send(result);
    }));
    result
        .recv_timeout(TIMEOUT)
        .map_err(|_| "el sistema tardó demasiado en contestar".to_string())?
}

unsafe fn error_text(error: *mut NSError) -> String {
    match unsafe { error.as_ref() } {
        Some(error) => error.localizedDescription().to_string(),
        None => "error desconocido".into(),
    }
}

fn describe(error: Retained<NSError>) -> String {
    error.localizedDescription().to_string()
}

fn writer_error(writer: &AVAssetWriter) -> String {
    // SAFETY: solo lee una propiedad.
    unsafe { writer.error() }.map_or_else(|| "error desconocido".into(), describe)
}

/// Los tiempos se cuentan en muestras de audio, para que imagen y sonido usen la misma unidad.
fn ticks(time: CMTime) -> i64 {
    // SAFETY: solo hace una cuenta.
    (unsafe { time.seconds() } * f64::from(SAMPLE_RATE)).round() as i64
}

fn moment(ticks: i64) -> CMTime {
    // SAFETY: ídem.
    unsafe { CMTime::new(ticks, SAMPLE_RATE as i32) }
}

fn now() -> i64 {
    // SAFETY: solo consulta el reloj.
    ticks(unsafe { CMClock::host_time_clock().time() })
}

fn video_settings(width: u32, height: u32) -> Retained<NSDictionary<NSString, AnyObject>> {
    let number = |n: u32| -> Retained<AnyObject> { NSNumber::new_u32(n).into() };
    let dictionary = |entries: &[(&'static NSString, Retained<AnyObject>)]| {
        let (keys, values): (Vec<_>, Vec<_>) = entries.iter().cloned().unzip();
        NSDictionary::from_retained_objects(&keys, &values)
    };
    // SAFETY: las constantes existen desde macOS 11 y la app pide macOS 14.
    unsafe {
        let compression = dictionary(&[
            (
                AVVideoAverageBitRateKey.unwrap(),
                number(bitrate(width, height)),
            ),
            // Un fragmento solo puede empezar en un cuadro completo.
            (AVVideoMaxKeyFrameIntervalDurationKey.unwrap(), number(1)),
            (
                AVVideoExpectedSourceFrameRateKey.unwrap(),
                number(FRAME_RATE),
            ),
        ]);
        let text = |s: &'static NSString| -> Retained<AnyObject> { s.retain().into() };
        let color = dictionary(&[
            (
                AVVideoColorPrimariesKey.unwrap(),
                text(AVVideoColorPrimaries_ITU_R_709_2.unwrap()),
            ),
            (
                AVVideoTransferFunctionKey.unwrap(),
                text(AVVideoTransferFunction_ITU_R_709_2.unwrap()),
            ),
            (
                AVVideoYCbCrMatrixKey.unwrap(),
                text(AVVideoYCbCrMatrix_ITU_R_709_2.unwrap()),
            ),
        ]);
        dictionary(&[
            (
                AVVideoCodecKey.unwrap(),
                text(AVVideoCodecTypeH264.unwrap()),
            ),
            (AVVideoWidthKey.unwrap(), number(width)),
            (AVVideoHeightKey.unwrap(), number(height)),
            (AVVideoCompressionPropertiesKey.unwrap(), compression.into()),
            (AVVideoColorPropertiesKey.unwrap(), color.into()),
        ])
    }
}
