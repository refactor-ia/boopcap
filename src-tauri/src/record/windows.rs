//! Windows Graphics Capture entrega los cuadros y Media Foundation los guarda.

use std::{
    borrow::Cow,
    error::Error,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use windows::{
    Win32::{Media::MediaFoundation::*, System::Com::CoIncrementMTAUsage},
    core::{GUID, PCWSTR, Result as WinResult},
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

use super::{FRAME_RATE, OnInterrupted, Source, bitrate, video_size};
use crate::zone::Rect;

type AnyError = Box<dyn Error + Send + Sync>;

/// Media Foundation mide el tiempo en unidades de 100 ns.
const FRAME_TIME: i64 = 10_000_000 / FRAME_RATE as i64;

pub struct Session {
    control: CaptureControl<Capture, AnyError>,
}

struct Flags {
    path: PathBuf,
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
    encoder: Option<Encoder>,
    /// Tamaño de la pantalla o ventana al empezar.
    width: u32,
    height: u32,
    area: Area,
    /// Último cuadro. El sistema no manda cuadros nuevos si la pantalla no cambia.
    last: Option<Last>,
    on_interrupted: Arc<OnInterrupted>,
}

struct Last {
    pixels: Vec<u8>,
    time: i64,
    received: Instant,
}

impl GraphicsCaptureApiHandler for Capture {
    type Flags = Flags;
    type Error = AnyError;

    fn new(ctx: Context<Flags>) -> Result<Self, AnyError> {
        let Flags {
            path,
            width,
            height,
            area,
            on_interrupted,
        } = ctx.flags;
        let (video_width, video_height) = match area {
            Area::Part(rect) => video_size(rect.width, rect.height),
            _ => video_size(width, height),
        };
        Ok(Self {
            encoder: Some(Encoder::new(&path, video_width, video_height)?),
            width,
            height,
            area,
            last: None,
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
        let Some(encoder) = &mut self.encoder else {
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
        encoder.write(&pixels, time)?;
        self.last = Some(Last {
            pixels,
            time,
            received: Instant::now(),
        });
        Ok(())
    }

    /// `false` si no llegó ningún cuadro.
    fn finish(&mut self) -> Result<bool, String> {
        let mut encoder = self.encoder.take().ok_or("el video ya estaba cerrado")?;
        let Some(last) = self.last.take() else {
            return Ok(false);
        };
        // Se repite el último cuadro para que el video dure hasta que se detuvo.
        let idle = (last.received.elapsed().as_nanos() / 100) as i64 - FRAME_TIME;
        let repeated = if idle > 0 {
            encoder.write(&last.pixels, last.time + idle)
        } else {
            Ok(())
        };
        // Aunque falle el último cuadro, cerrar el archivo salva lo anterior.
        encoder
            .finish()
            .and(repeated)
            .map(|()| true)
            .map_err(|e| e.message())
    }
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
    first: Option<i64>,
}

// SAFETY: los objetos de Media Foundation se pueden usar desde cualquier hilo, y `Capture` está
// siempre detrás de un `Mutex`.
unsafe impl Send for Encoder {}

impl Encoder {
    fn new(path: &Path, width: u32, height: u32) -> WinResult<Self> {
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `path` termina en cero y vive durante la llamada.
        unsafe {
            start_media_foundation()?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1)?;
            let attributes = attributes.expect("Media Foundation devolvió los atributos");
            attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            let writer = MFCreateSinkWriterFromURL(PCWSTR(path.as_ptr()), None, &attributes)?;

            let output = video_type(&MFVideoFormat_H264, width, height)?;
            output.SetUINT32(&MF_MT_AVG_BITRATE, bitrate(width, height))?;
            let stream = writer.AddStream(&output)?;
            let input = video_type(&MFVideoFormat_RGB32, width, height)?;
            // Positivo: la primera fila es la de arriba.
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
            writer.SetInputMediaType(stream, &input, None)?;
            writer.BeginWriting()?;
            Ok(Self {
                writer,
                stream,
                width,
                height,
                first: None,
            })
        }
    }

    fn write(&mut self, pixels: &[u8], time: i64) -> WinResult<()> {
        assert_eq!(pixels.len(), (self.width * self.height * 4) as usize);
        let first = *self.first.get_or_insert(time);
        // SAFETY: el buffer mide lo mismo que `pixels` y se copia antes de soltarlo.
        unsafe {
            let buffer = MFCreateMemoryBuffer(pixels.len() as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            data.copy_from_nonoverlapping(pixels.as_ptr(), pixels.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(pixels.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time - first)?;
            sample.SetSampleDuration(FRAME_TIME)?;
            self.writer.WriteSample(self.stream, &sample)
        }
    }

    fn finish(self) -> WinResult<()> {
        // SAFETY: consume el codificador, así que no se escribe después.
        unsafe { self.writer.Finalize() }
    }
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

pub fn start(
    source: Source,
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
            return capture(window, Area::Resizable, path, on_interrupted);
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
    capture(monitor, area, path, on_interrupted)
}

fn capture<T>(
    item: T,
    area: Area,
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
    let settings = Settings::new(
        item,
        CursorCaptureSettings::WithCursor,
        DrawBorderSettings::Default,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Custom(Duration::from_secs(1) / FRAME_RATE),
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        Flags {
            path: path.to_owned(),
            width,
            height,
            area,
            on_interrupted: Arc::new(on_interrupted),
        },
    );
    Capture::start_free_threaded(settings)
        .map(|control| Session { control })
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
    /// `false` si no llegó a grabar nada.
    pub fn stop(self) -> Result<bool, String> {
        let capture = self.control.callback();
        // Si el sistema ya cortó la captura, detenerla da error, pero el video igual se cierra.
        let _ = self.control.stop();
        capture.lock().finish()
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
        let mut encoder = Encoder::new(&path, 320, 240).unwrap();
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
