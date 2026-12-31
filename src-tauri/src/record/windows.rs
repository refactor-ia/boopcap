//! Windows Graphics Capture entrega los cuadros y Media Foundation los guarda.

use std::{
    borrow::Cow,
    error::Error,
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::{Arc, Mutex, Once},
    time::Duration,
};

use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::{
            Com::{CoIncrementMTAUsage, CoTaskMemFree},
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        },
    },
    core::{GUID, PCWSTR, PWSTR, Result as WinResult},
};
use windows_capture::{
    capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        GraphicsCaptureItemType, MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};
use xcap::image::{
    ImageBuffer, Rgba, RgbaImage,
    imageops::{replace, thumbnail},
};

use super::{
    AUDIO_BITRATE, Audio, Device, FRAME_RATE, OnInterrupted, Source, bitrate,
    mixer::{CHANNELS, Mixer, SAMPLE_RATE},
    timeline::Timeline,
    video_size,
};
use crate::zone::Rect;

#[path = "windows_audio.rs"]
mod audio;
pub use audio::{find_microphone, microphones};

type AnyError = Box<dyn Error + Send + Sync>;

/// Media Foundation mide el tiempo en unidades de 100 ns.
const SECOND: i64 = 10_000_000;
const FRAME_TIME: i64 = SECOND / FRAME_RATE as i64;

/// Cada cuánto queda a salvo lo grabado. Si la app se cierra de golpe, el video se abre hasta ahí.
const FRAGMENT: i64 = 2 * SECOND;

/// Margen para que lleguen todos los sonidos antes de mezclarlos.
const AUDIO_DELAY: i64 = SECOND / 2;

pub struct Session {
    control: CaptureControl<Capture, AnyError>,
    recording: Arc<Mutex<Recording>>,
    sounds: Option<audio::Sounds>,
}

struct Flags {
    recording: Arc<Mutex<Recording>>,
    width: u32,
    height: u32,
    area: Area,
    on_interrupted: Arc<OnInterrupted>,
}

/// Qué parte de cada cuadro va al video.
#[derive(Clone, Copy)]
enum Area {
    Full,
    /// Todo el cuadro, aunque cambie de tamaño.
    Resizable,
    Part(Rect),
}

struct Capture {
    recording: Arc<Mutex<Recording>>,
    /// Tamaño de la pantalla o ventana al empezar.
    width: u32,
    height: u32,
    area: Area,
    on_interrupted: Arc<OnInterrupted>,
}

/// Lo que comparten la captura de imagen y la de sonido.
struct Recording {
    /// `None` cuando ya se cerró el video.
    encoder: Option<Encoder>,
    /// Último cuadro escrito. El sistema no manda cuadros nuevos si la pantalla no cambia.
    last: Option<Vec<u8>>,
    /// Último cuadro que llegó durante la pausa: es lo que se ve al reanudar.
    waiting: Option<Vec<u8>>,
    mixer: Option<Mixer>,
    timeline: Timeline,
}

impl GraphicsCaptureApiHandler for Capture {
    type Flags = Flags;
    type Error = AnyError;

    fn new(ctx: Context<Flags>) -> Result<Self, AnyError> {
        let Flags {
            recording,
            width,
            height,
            area,
            on_interrupted,
        } = ctx.flags;
        Ok(Self {
            recording,
            width,
            height,
            area,
            on_interrupted,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<(), AnyError> {
        if let Err(e) = self.add_frame(frame) {
            (self.on_interrupted)(e.to_string());
            control.stop();
        }
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), AnyError> {
        (self.on_interrupted)("lo que se grababa dejó de estar disponible".into());
        Ok(())
    }
}

impl Capture {
    fn add_frame(&mut self, frame: &mut Frame) -> Result<(), AnyError> {
        let mut recording = self.recording.lock().unwrap();
        let Some(encoder) = &mut recording.encoder else {
            return Ok(());
        };
        let (width, height) = (frame.width(), frame.height());
        let resizable = matches!(self.area, Area::Resizable);
        if !resizable && (width, height) != (self.width, self.height) {
            return Err("cambió la resolución de la pantalla".into());
        }
        let rect = match self.area {
            Area::Part(rect) => rect,
            // Con medidas pares no hace falta reescalar.
            _ => Rect {
                x: 0,
                y: 0,
                width: width & !1,
                height: height & !1,
            },
        };
        if rect.width == 0 || rect.height == 0 {
            return Ok(());
        }
        let time = frame.timestamp()?.Duration;
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        let buffer = frame.buffer_crop(rect.x, rect.y, right, bottom)?;
        let mut packed = Vec::new();
        let pixels = fit(
            buffer.as_nopadding_buffer(&mut packed),
            (rect.width, rect.height),
            (encoder.width, encoder.height),
        )
        .into_owned();
        recording.add_frame(pixels, time)?;
        Ok(())
    }
}

impl Recording {
    fn new(encoder: Encoder, tracks: usize) -> Self {
        Self {
            encoder: Some(encoder),
            last: None,
            waiting: None,
            mixer: (tracks > 0).then(|| Mixer::new(tracks)),
            timeline: Timeline::new(SECOND),
        }
    }

    /// `time` es el momento en que se vio, en el reloj del sistema.
    fn add_frame(&mut self, pixels: Vec<u8>, time: i64) -> WinResult<()> {
        if self.timeline.is_paused() {
            self.waiting = Some(pixels);
            return Ok(());
        }
        self.waiting = None;
        if let Some(encoder) = &mut self.encoder {
            encoder.write(&pixels, self.timeline.at(time))?;
            self.last = Some(pixels);
        }
        Ok(())
    }

    fn resume(&mut self, now: i64) -> WinResult<()> {
        self.timeline.resume(now);
        match self.waiting.take() {
            Some(pixels) => self.add_frame(pixels, now),
            None => Ok(()),
        }
    }

    /// `time` es `None` si el sistema no sabe cuándo sonó: se asume que sigue a lo anterior.
    /// Lo que suena antes del primer cuadro no entra en el video.
    fn add_audio(&mut self, track: usize, time: Option<i64>, samples: &[f32]) {
        let start = self.encoder.as_ref().and_then(|e| e.first);
        if let (Some(start), Some(mixer)) = (start, &mut self.mixer) {
            let Some(time) = time else {
                if !self.timeline.is_paused() {
                    mixer.push(track, mixer.end(track), samples);
                }
                return;
            };
            for (time, piece) in self.timeline.pieces(time, samples.len() / CHANNELS) {
                let piece = piece.start * CHANNELS..piece.end * CHANNELS;
                mixer.push(track, to_samples(time - start), &samples[piece]);
            }
        }
    }

    /// Escribe el audio que ya está completo.
    fn write_audio(&mut self) -> WinResult<()> {
        let (Some(encoder), Some(last)) = (&mut self.encoder, &self.last) else {
            return Ok(());
        };
        let now = self.timeline.at(now());
        // Media Foundation puede frenar una pista si la otra no avanza. Con la pantalla quieta se
        // repite el cuadro para que el video vaya siempre delante del sonido.
        if now - encoder.latest > AUDIO_DELAY / 2 {
            encoder.write(last, now)?;
        }
        self.mix(now - AUDIO_DELAY)
    }

    fn mix(&mut self, until: i64) -> WinResult<()> {
        let (Some(encoder), Some(mixer)) = (&mut self.encoder, &mut self.mixer) else {
            return Ok(());
        };
        let Some(first) = encoder.first else {
            return Ok(());
        };
        let until = to_samples(until - first);
        while mixer.position() < until {
            let position = mixer.position();
            encoder.write_audio(&mixer.take(until), position)?;
        }
        Ok(())
    }

    /// `false` si no llegó ningún cuadro.
    fn finish(&mut self) -> Result<bool, String> {
        let Some(last) = self.last.take() else {
            self.encoder = None;
            return Ok(false);
        };
        let end = self.timeline.at(now());
        let mixed = self.mix(end);
        let mut encoder = self.encoder.take().ok_or("el video ya estaba cerrado")?;
        // Se repite el último cuadro para que el video dure hasta que se detuvo.
        let time = end - FRAME_TIME;
        let repeated = if time > encoder.latest {
            encoder.write(&last, time)
        } else {
            Ok(())
        };
        // Aunque falle el último cuadro, cerrar el archivo salva lo anterior.
        encoder
            .finish()
            .and(repeated)
            .and(mixed)
            .map(|()| true)
            .map_err(|e| e.message())
    }
}

/// El reloj que usan los cuadros y los sonidos, en unidades de 100 ns.
fn now() -> i64 {
    let (mut count, mut frequency) = (0, 0);
    // SAFETY: solo escriben en las dos variables. No fallan desde Windows XP.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (i128::from(count) * i128::from(SECOND) / i128::from(frequency.max(1))) as i64
}

fn to_samples(time: i64) -> i64 {
    time * i64::from(SAMPLE_RATE) / SECOND
}

/// Lleva la imagen al tamaño del video sin deformarla: lo que sobra queda negro. Son 4 bytes por
/// píxel.
fn fit(pixels: &[u8], from: (u32, u32), to: (u32, u32)) -> Cow<'_, [u8]> {
    if from == to {
        return Cow::Borrowed(pixels);
    }
    // El orden de los colores no importa para achicar.
    let image = ImageBuffer::<Rgba<u8>, _>::from_raw(from.0, from.1, pixels)
        .expect("la imagen mide lo que dice el sistema");
    let scale = (f64::from(to.0) / f64::from(from.0))
        .min(f64::from(to.1) / f64::from(from.1))
        .min(1.0);
    let side = |from: u32, to: u32| ((f64::from(from) * scale).round() as u32).clamp(1, to);
    let small = thumbnail(&image, side(from.0, to.0), side(from.1, to.1));
    if small.dimensions() == to {
        return Cow::Owned(small.into_raw());
    }
    let mut full = RgbaImage::from_pixel(to.0, to.1, Rgba([0, 0, 0, 255]));
    let left = (to.0 - small.width()) / 2;
    let top = (to.1 - small.height()) / 2;
    replace(&mut full, &small, left.into(), top.into());
    Cow::Owned(full.into_raw())
}

/// Codifica H.264 en un MP4. `write` espera si el codificador no da abasto, así que los cuadros
/// no se acumulan en memoria.
struct Encoder {
    writer: IMFSinkWriter,
    stream: u32,
    width: u32,
    height: u32,
    sound: Option<u32>,
    /// Momentos del primer cuadro y del último.
    first: Option<i64>,
    latest: i64,
}

// SAFETY: los objetos de Media Foundation se pueden usar desde cualquier hilo, y `Recording` está
// siempre detrás de un `Mutex`.
unsafe impl Send for Encoder {}

impl Encoder {
    fn new(path: &Path, width: u32, height: u32, sound: bool) -> WinResult<Self> {
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `path` termina en cero y vive durante la llamada.
        unsafe {
            start_media_foundation()?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 3)?;
            let attributes = attributes.expect("Media Foundation devolvió los atributos");
            attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            attributes.SetGUID(
                &MF_TRANSCODE_CONTAINERTYPE,
                &MFTranscodeContainerType_FMPEG4,
            )?;
            attributes.SetUINT64(&MF_MPEG4SINK_MIN_FRAGMENT_DURATION, FRAGMENT as u64)?;
            let writer = MFCreateSinkWriterFromURL(PCWSTR(path.as_ptr()), None, &attributes)?;

            let output = video_type(&MFVideoFormat_H264, width, height)?;
            output.SetUINT32(&MF_MT_AVG_BITRATE, bitrate(width, height))?;
            let stream = writer.AddStream(&output)?;
            let input = video_type(&MFVideoFormat_RGB32, width, height)?;
            // Positivo: la primera fila es la de arriba.
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
            writer.SetInputMediaType(stream, &input, None)?;
            let sound = if sound {
                let output = audio_type(&MFAudioFormat_AAC)?;
                output.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AUDIO_BITRATE / 8)?;
                let sound = writer.AddStream(&output)?;
                writer.SetInputMediaType(sound, &audio_type(&MFAudioFormat_PCM)?, None)?;
                Some(sound)
            } else {
                None
            };
            writer.BeginWriting()?;
            Ok(Self {
                writer,
                stream,
                width,
                height,
                sound,
                first: None,
                latest: i64::MIN,
            })
        }
    }

    fn write(&mut self, pixels: &[u8], time: i64) -> WinResult<()> {
        assert_eq!(pixels.len(), (self.width * self.height * 4) as usize);
        // Después de repetir un cuadro puede llegar uno apenas anterior.
        let time = time.max(self.latest.saturating_add(1));
        self.latest = time;
        let first = *self.first.get_or_insert(time);
        self.write_sample(self.stream, pixels, time - first, FRAME_TIME)
    }

    /// `position` se cuenta en muestras desde el comienzo del video.
    fn write_audio(&mut self, samples: &[f32], position: i64) -> WinResult<()> {
        let Some(sound) = self.sound.filter(|_| !samples.is_empty()) else {
            return Ok(());
        };
        // El codificador AAC de Windows solo acepta 16 bits.
        let bytes: Vec<u8> = samples
            .iter()
            .flat_map(|s| ((s * f32::from(i16::MAX)) as i16).to_le_bytes())
            .collect();
        let time = |samples: i64| samples * SECOND / i64::from(SAMPLE_RATE);
        let duration = time((samples.len() / CHANNELS) as i64);
        self.write_sample(sound, &bytes, time(position), duration)
    }

    fn write_sample(&self, stream: u32, data: &[u8], time: i64, duration: i64) -> WinResult<()> {
        // SAFETY: el buffer mide lo mismo que `data` y se copia antes de soltarlo.
        unsafe {
            let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut target = std::ptr::null_mut();
            buffer.Lock(&mut target, None, None)?;
            target.copy_from_nonoverlapping(data.as_ptr(), data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(duration)?;
            self.writer.WriteSample(stream, &sample)
        }
    }

    fn finish(self) -> WinResult<()> {
        // SAFETY: consume el codificador, así que no se escribe después.
        unsafe { self.writer.Finalize() }
    }
}

/// Las cámaras conectadas.
pub fn cameras() -> Result<Vec<Device>, String> {
    // Alcanza con una vez, y la ventana pide la lista todo el tiempo.
    static STARTED: Once = Once::new();
    // SAFETY: las llamadas siguen la documentación de Media Foundation. La lista y los textos los
    // reserva el sistema y se liberan después de copiarlos.
    let list = || unsafe {
        // Si falla, falla también lo que sigue.
        STARTED.call_once(|| drop(start_media_foundation()));
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.expect("Media Foundation devolvió los atributos");
        attributes.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        let mut found = std::ptr::null_mut();
        let mut count = 0;
        MFEnumDeviceSources(&attributes, &mut found, &mut count)?;
        let sources: Vec<Option<IMFActivate>> =
            (0..count as usize).map(|i| found.add(i).read()).collect();
        CoTaskMemFree(Some(found.cast()));
        let text = |source: &IMFActivate, key| -> WinResult<String> {
            let (mut text, mut length) = (PWSTR::null(), 0);
            source.GetAllocatedString(key, &mut text, &mut length)?;
            let copy = String::from_utf16_lossy(text.as_wide());
            CoTaskMemFree(Some(text.as_ptr().cast()));
            Ok(copy)
        };
        sources
            .iter()
            .flatten()
            .map(|source| {
                Ok(Device {
                    id: text(
                        source,
                        &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                    )?,
                    name: text(source, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)?,
                })
            })
            .collect::<WinResult<Vec<_>>>()
    };
    list().map_err(|e| format!("No se pudieron listar las cámaras: {}", e.message()))
}

/// Queda iniciado hasta que se cierra la app: el sistema cuenta los usos.
unsafe fn start_media_foundation() -> WinResult<()> {
    unsafe {
        CoIncrementMTAUsage()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
    }
}

unsafe fn video_type(format: &GUID, width: u32, height: u32) -> WinResult<IMFMediaType> {
    let pair = |high: u32, low: u32| (u64::from(high) << 32) | u64::from(low);
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, format)?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, pair(FRAME_RATE, 1))?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        Ok(kind)
    }
}

unsafe fn audio_type(format: &GUID) -> WinResult<IMFMediaType> {
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        kind.SetGUID(&MF_MT_SUBTYPE, format)?;
        kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE)?;
        kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32)?;
        Ok(kind)
    }
}

/// Windows no deja consultar el permiso antes: si falta, falla al empezar.
pub fn ensure_microphone() -> Result<(), String> {
    Ok(())
}

pub fn start(
    source: Source,
    sounds: Audio,
    path: &Path,
    on_interrupted: OnInterrupted,
) -> Result<Session, String> {
    let (id, area) = match source {
        Source::Window { id } => {
            // `xcap` usa como identificador los 32 bits bajos del `HWND`.
            let window = Window::enumerate()
                .map_err(|e| format!("No se pudieron listar las ventanas: {e}"))?
                .into_iter()
                .find(|w| w.as_raw_hwnd() as usize as u32 == id)
                .ok_or("Esa ventana ya no está abierta. Actualizá la lista.")?;
            return capture(window, Area::Resizable, sounds, path, on_interrupted);
        }
        Source::Monitor { id } => (id, Area::Full),
        Source::Zone { monitor, rect } => (monitor, Area::Part(rect)),
    };
    let monitor = Monitor::enumerate()
        .map_err(|e| format!("No se pudieron listar las pantallas: {e}"))?
        .into_iter()
        // `xcap` usa como identificador los 32 bits bajos del `HMONITOR`.
        .find(|m| m.as_raw_hmonitor() as usize as u32 == id)
        .ok_or("Esa pantalla ya no está conectada. Actualizá la lista.")?;
    capture(monitor, area, sounds, path, on_interrupted)
}

fn capture<T>(
    item: T,
    area: Area,
    sounds: Audio,
    path: &Path,
    on_interrupted: OnInterrupted,
) -> Result<Session, String>
where
    T: TryInto<GraphicsCaptureItemType, Error = windows::core::Error> + Copy + Send + 'static,
{
    let failed = |e: windows::core::Error| format!("No se pudo empezar a grabar: {e}");
    // El tamaño que informa la captura, que en una ventana no siempre es el de su borde.
    let size = match item.try_into().map_err(failed)? {
        GraphicsCaptureItemType::Monitor((item, _)) => item.Size(),
        GraphicsCaptureItemType::Window((item, _)) => item.Size(),
        GraphicsCaptureItemType::Unknown((item, _)) => item.Size(),
    }
    .map_err(failed)?;
    let (width, height) = (size.Width.max(0) as u32, size.Height.max(0) as u32);
    check(area, width, height)?;
    let (video_width, video_height) = match area {
        Area::Part(rect) => video_size(rect.width, rect.height),
        _ => video_size(width, height),
    };
    let tracks = sounds.tracks();
    let encoder = Encoder::new(path, video_width, video_height, tracks > 0).map_err(failed)?;
    let recording = Arc::new(Mutex::new(Recording::new(encoder, tracks)));
    let on_interrupted = Arc::new(on_interrupted);
    let sounds = if tracks > 0 {
        Some(audio::Sounds::start(
            sounds,
            recording.clone(),
            on_interrupted.clone(),
        )?)
    } else {
        None
    };
    let settings = Settings::new(
        item,
        CursorCaptureSettings::WithCursor,
        DrawBorderSettings::Default,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Custom(Duration::from_secs(1) / FRAME_RATE),
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        Flags {
            recording: recording.clone(),
            width,
            height,
            area,
            on_interrupted,
        },
    );
    Capture::start_free_threaded(settings)
        .map(|control| Session {
            control,
            recording,
            sounds,
        })
        .map_err(|e| format!("No se pudo empezar a grabar: {e}"))
}

/// Lo elegido pudo cambiar antes de empezar.
fn check(area: Area, width: u32, height: u32) -> Result<(), String> {
    match area {
        Area::Part(rect) if rect.x + rect.width > width || rect.y + rect.height > height => {
            Err("La pantalla cambió de tamaño. Elegí la zona de nuevo.".into())
        }
        _ if width < 2 || height < 2 => {
            Err("No hay nada para grabar. Si la ventana está minimizada, abrila.".into())
        }
        _ => Ok(()),
    }
}

impl Session {
    pub fn pause(&self) -> Result<(), String> {
        self.recording.lock().unwrap().timeline.pause(now());
        Ok(())
    }

    pub fn resume(&self) -> Result<(), String> {
        let resumed = self.recording.lock().unwrap().resume(now());
        resumed.map_err(|e| e.message())
    }

    /// `false` si no llegó a grabar nada.
    pub fn stop(self) -> Result<bool, String> {
        // Si el sistema ya cortó la captura, detenerla da error, pero el video igual se cierra.
        let _ = self.control.stop();
        drop(self.sounds);
        self.recording.lock().unwrap().finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    /// Lee el brillo de una columna del primer cuadro y el tiempo del último.
    unsafe fn read(path: &Path) -> WinResult<(Vec<u8>, i64)> {
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let reader = MFCreateSourceReaderFromURL(PCWSTR(path.as_ptr()), None)?;
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            reader.SetCurrentMediaType(VIDEO, None, &kind)?;
            let (mut column, mut last) = (Vec::new(), 0);
            loop {
                let (mut flags, mut time, mut sample) = (0, 0, None);
                reader.ReadSample(
                    VIDEO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut time),
                    Some(&mut sample),
                )?;
                if let Some(sample) = sample {
                    last = time;
                    if column.is_empty() {
                        let buffer = sample.ConvertToContiguousBuffer()?;
                        let (mut data, mut len) = (std::ptr::null_mut(), 0);
                        buffer.Lock(&mut data, None, Some(&mut len))?;
                        let bytes = std::slice::from_raw_parts(data, len as usize);
                        column = bytes
                            .iter()
                            .skip(160)
                            .step_by(320)
                            .take(240)
                            .copied()
                            .collect();
                        buffer.Unlock()?;
                    }
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return Ok((column, last));
                }
            }
        }
    }

    #[test]
    fn el_mp4_conserva_la_orientacion_y_los_tiempos() {
        let path = std::env::temp_dir().join(format!("boopcap-{}.mp4", std::process::id()));
        // Mitad de arriba blanca y mitad de abajo negra.
        let mut pixels = vec![255; 320 * 240 * 4];
        pixels[320 * 120 * 4..].fill(0);
        let mut encoder = Encoder::new(&path, 320, 240, false).unwrap();
        // El reloj del sistema no arranca en cero y los cuadros no llegan parejos.
        for time in [70_000_000, 75_000_000, 100_000_000] {
            encoder.write(&pixels, time).unwrap();
        }
        encoder.finish().unwrap();

        let (column, last) = unsafe { read(&path) }.unwrap();
        assert!(column[60] > 200, "arriba: {}", column[60]);
        assert!(column[180] < 50, "abajo: {}", column[180]);
        assert!((last - 30_000_000).abs() < FRAME_TIME, "último: {last}");
        std::fs::remove_file(&path).unwrap();
    }

    /// Lee el momento, en muestras, en que empieza a sonar.
    unsafe fn first_sound(path: &Path) -> WinResult<Option<usize>> {
        const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let reader = MFCreateSourceReaderFromURL(PCWSTR(path.as_ptr()), None)?;
            reader.SetCurrentMediaType(AUDIO, None, &audio_type(&MFAudioFormat_PCM)?)?;
            loop {
                let (mut flags, mut time, mut sample) = (0, 0, None);
                reader.ReadSample(
                    AUDIO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut time),
                    Some(&mut sample),
                )?;
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer()?;
                    let (mut data, mut len) = (std::ptr::null_mut(), 0);
                    buffer.Lock(&mut data, None, Some(&mut len))?;
                    let bytes = std::slice::from_raw_parts(data, len as usize);
                    let loud = bytes
                        .as_chunks::<{ 2 * CHANNELS }>()
                        .0
                        .iter()
                        .position(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 3000);
                    buffer.Unlock()?;
                    if let Some(loud) = loud {
                        return Ok(Some(to_samples(time) as usize + loud));
                    }
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return Ok(None);
                }
            }
        }
    }

    #[test]
    fn el_sonido_cae_en_su_momento() {
        let path = std::env::temp_dir().join(format!("boopcap-a-{}.mp4", std::process::id()));
        let start = 70_000_000;
        let mut recording = Recording::new(Encoder::new(&path, 320, 240, true).unwrap(), 1);
        // Tres segundos de video, con el sonido siempre medio segundo atrás. Suena desde el segundo 2.
        for frame in 0..90 {
            let time = start + frame * FRAME_TIME;
            let encoder = recording.encoder.as_mut().unwrap();
            encoder.write(&[128; 320 * 240 * 4], time).unwrap();
            if frame == 60 {
                let tone: Vec<f32> = (0..SAMPLE_RATE)
                    .flat_map(|i| [(i as f32 * 0.06).sin() * 0.5; CHANNELS])
                    .collect();
                recording.add_audio(0, Some(start + 2 * SECOND), &tone);
            }
            recording.mix(time - AUDIO_DELAY).unwrap();
        }
        recording.mix(start + 3 * SECOND).unwrap();
        recording.encoder.take().unwrap().finish().unwrap();

        let sound = unsafe { first_sound(&path) }.unwrap().unwrap() as i64;
        let off = sound - 2 * i64::from(SAMPLE_RATE);
        assert!(off.abs() < i64::from(SAMPLE_RATE) / 20, "corrido: {off}");
        std::fs::remove_file(&path).unwrap();
    }

    /// El video y el sonido comparten candado: si Media Foundation frenara al que va adelante, el
    /// otro nunca lo alcanzaría.
    #[test]
    fn el_video_puede_adelantarse_al_sonido() {
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let path = std::env::temp_dir().join(format!("boopcap-b-{}.mp4", std::process::id()));
            let mut encoder = Encoder::new(&path, 1920, 1080, true).unwrap();
            let pixels = vec![128; 1920 * 1080 * 4];
            // Cuatro veces el adelanto normal.
            for frame in 0..4 * AUDIO_DELAY / FRAME_TIME {
                encoder
                    .write(&pixels, 70_000_000 + frame * FRAME_TIME)
                    .unwrap();
            }
            encoder
                .write_audio(&[0.0; 2 * CHANNELS * SAMPLE_RATE as usize], 0)
                .unwrap();
            encoder.finish().unwrap();
            std::fs::remove_file(&path).unwrap();
            done.send(()).unwrap();
        });
        finished
            .recv_timeout(Duration::from_secs(60))
            .expect("se trabó o falló al escribir");
    }

    #[test]
    fn la_pausa_no_queda_en_el_video() {
        let path = std::env::temp_dir().join(format!("boopcap-p-{}.mp4", std::process::id()));
        let start = 70_000_000;
        let mut recording = Recording::new(Encoder::new(&path, 320, 240, true).unwrap(), 1);
        let frame = |light: u8| vec![light; 320 * 240 * 4];
        for i in 0..30 {
            recording
                .add_frame(frame(0), start + i * FRAME_TIME)
                .unwrap();
        }
        // Un segundo grabado, tres de pausa y otro grabado.
        recording.timeline.pause(start + SECOND);
        recording.add_frame(frame(255), start + 2 * SECOND).unwrap();
        let tone = vec![0.5; SAMPLE_RATE as usize * CHANNELS];
        recording.add_audio(0, Some(start + 2 * SECOND), &tone);
        recording.resume(start + 4 * SECOND).unwrap();
        // Medio segundo cae en la pausa y el otro medio, después.
        recording.add_audio(0, Some(start + 7 * SECOND / 2), &tone);
        for i in 1..30 {
            recording
                .add_frame(frame(255), start + 4 * SECOND + i * FRAME_TIME)
                .unwrap();
        }
        recording.mix(start + 2 * SECOND).unwrap();
        recording.encoder.take().unwrap().finish().unwrap();

        let (_, last) = unsafe { read(&path) }.unwrap();
        assert!((last - 2 * SECOND).abs() < 2 * FRAME_TIME, "último: {last}");
        let sound = unsafe { first_sound(&path) }.unwrap().unwrap() as i64;
        let off = sound - i64::from(SAMPLE_RATE);
        assert!(off.abs() < i64::from(SAMPLE_RATE) / 20, "corrido: {off}");
        std::fs::remove_file(&path).unwrap();
    }

    /// Una copia del archivo a medio escribir es lo que queda si la app se cierra de golpe.
    #[test]
    fn el_video_sin_cerrar_se_abre() {
        let path = std::env::temp_dir().join(format!("boopcap-s-{}.mp4", std::process::id()));
        let copy = path.with_extension("copia.mp4");
        let mut encoder = Encoder::new(&path, 320, 240, true).unwrap();
        let sound = [0.1; SAMPLE_RATE as usize * CHANNELS];
        for i in 0..10 * i64::from(FRAME_RATE) {
            encoder
                .write(&[128; 320 * 240 * 4], 70_000_000 + i * FRAME_TIME)
                .unwrap();
            if i % i64::from(FRAME_RATE) == 0 {
                encoder
                    .write_audio(&sound, i / i64::from(FRAME_RATE) * i64::from(SAMPLE_RATE))
                    .unwrap();
            }
        }
        // La escritura al disco sigue por detrás.
        std::thread::sleep(Duration::from_secs(2));
        std::fs::copy(&path, &copy).unwrap();
        let (column, last) = unsafe { read(&copy) }.unwrap();
        assert_eq!(column.len(), 240);
        assert!(last > 5 * SECOND, "se salvó hasta {last}");
        encoder.finish().unwrap();
        let (_, last) = unsafe { read(&path) }.unwrap();
        assert!(
            (last - 10 * SECOND).abs() < 2 * FRAME_TIME,
            "cerrado: {last}"
        );
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(&copy).unwrap();
    }

    #[test]
    fn una_ventana_que_cambia_de_forma_no_se_deforma() {
        let pixels = [255; 4 * 2 * 4];
        let fitted = fit(&pixels, (4, 2), (4, 4));
        let rows: Vec<u8> = fitted.chunks(16).map(|row| row[0]).collect();
        assert_eq!(rows, [0, 255, 255, 0]);
    }

    #[test]
    fn no_empieza_si_lo_elegido_ya_no_entra() {
        let rect = Rect {
            x: 100,
            y: 0,
            width: 100,
            height: 50,
        };
        assert!(check(Area::Part(rect), 200, 50).is_ok());
        assert!(check(Area::Part(rect), 199, 50).is_err());
        assert!(check(Area::Resizable, 0, 0).is_err());
    }

    #[test]
    fn achica_sin_cambiar_los_colores() {
        let pixels = [10, 20, 30, 255].repeat(16);
        assert_eq!(*fit(&pixels, (4, 4), (4, 4)), pixels);
        assert_eq!(*fit(&pixels, (4, 4), (2, 2)), [10, 20, 30, 255].repeat(4));
    }
}
