//! Grabación de la pantalla a MP4. Cada sistema aporta su propia sesión.

use std::{
    fs::{self, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    background::{self, MAIN},
    bar, camera,
    capture::ensure_permission,
    settings::{self, Kind, Subject},
    zone::{self, Rect},
};

mod mixer;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
mod timeline;
#[cfg(any(target_os = "macos", test))]
mod zoom;

pub const FRAME_RATE: u32 = 30;

/// Bits por segundo del sonido. Es uno de los cuatro valores que acepta Windows.
pub const AUDIO_BITRATE: u32 = 160_000;

/// Los clics de la grabación en curso. Quedan solo en memoria.
#[cfg(target_os = "macos")]
type Clicks = std::sync::Arc<Mutex<Vec<zoom::Click>>>;

const BUSY: &str = "Ya hay una grabación en curso.";

/// Lo que se graba.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Source {
    Monitor {
        id: u32,
    },
    Window {
        id: u32,
    },
    /// Parte de una pantalla, en píxeles. Se elige con `record_zone`.
    #[serde(skip)]
    Zone {
        monitor: u32,
        rect: Rect,
    },
}

impl Source {
    fn subject(self) -> Subject {
        match self {
            Source::Monitor { .. } => Subject::screen(),
            Source::Zone { .. } => Subject::zone(),
            Source::Window { id } => xcap::Window::all()
                .unwrap_or_default()
                .iter()
                .find(|w| w.id().is_ok_and(|w| w == id))
                .map(Subject::window)
                .unwrap_or_default(),
        }
    }

    /// La pantalla que se graba, entera o en parte.
    #[cfg(target_os = "macos")]
    fn display(self) -> Option<u32> {
        match self {
            Source::Monitor { id } | Source::Zone { monitor: id, .. } => Some(id),
            Source::Window { .. } => None,
        }
    }
}

/// Qué sonidos se graban.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct Audio {
    pub microphone: bool,
    /// De una ventana, en Mac solo suena su app. En Windows suena todo.
    pub system: bool,
}

impl Audio {
    fn tracks(self) -> usize {
        usize::from(self.microphone) + usize::from(self.system)
    }

    /// El micrófono va primero. El sistema ocupa la pista que queda.
    #[cfg(target_os = "macos")]
    fn system_track(self) -> usize {
        usize::from(self.microphone)
    }
}

/// Avisa que el sistema cortó la grabación, por ejemplo al desconectar la pantalla.
type OnInterrupted = Box<dyn Fn(String) + Send + Sync>;

/// Grabación en curso, si hay una.
#[derive(Default)]
pub struct Recorder {
    /// Lo tiene quien esté empezando o terminando, así no se cruzan.
    turn: Mutex<()>,
    active: Mutex<Option<Active>>,
}

struct Active {
    source: Source,
    session: platform::Session,
    path: PathBuf,
    /// `None` si no se pidió el video que se acerca a los clics, o si se graba una ventana.
    #[cfg(target_os = "macos")]
    clicks: Option<Clicks>,
    /// Lo grabado hasta la última pausa.
    recorded: Duration,
    /// Desde cuándo graba sin parar, o `None` si está en pausa.
    running: Option<Instant>,
}

/// Una grabación que ya se cerró.
struct Stopped {
    path: PathBuf,
    /// `false` si no llegó a grabar nada.
    result: Result<bool, String>,
    #[cfg(target_os = "macos")]
    clicks: Option<Vec<zoom::Click>>,
}

impl Active {
    fn elapsed(&self) -> Duration {
        self.recorded + self.running.map_or(Duration::ZERO, |since| since.elapsed())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Idle,
    Recording,
    Paused,
}

#[derive(Serialize)]
pub struct Progress {
    pub status: Status,
    /// Milisegundos grabados, sin contar las pausas.
    elapsed: u64,
}

#[tauri::command(async)]
pub fn start_recording(
    app: AppHandle,
    recorder: State<Recorder>,
    source: Source,
    audio: Audio,
    zoom: bool,
) -> Result<(), String> {
    start(&app, &recorder, source, audio, zoom)
}

/// Si se cancela la selección, no graba.
#[tauri::command(async)]
pub fn record_zone(
    app: AppHandle,
    recorder: State<Recorder>,
    audio: Audio,
    zoom: bool,
) -> Result<(), String> {
    if recorder.is_recording() {
        return Err(BUSY.into());
    }
    let Some((monitor, rect)) = zone::pick_region(&app)? else {
        return Ok(());
    };
    // H.264 necesita medidas pares: se pierde un píxel en vez de deformar la imagen.
    let rect = Rect {
        width: rect.width & !1,
        height: rect.height & !1,
        ..rect
    };
    if rect.width == 0 || rect.height == 0 {
        return Err("La zona es demasiado chica para grabarla.".into());
    }
    start(&app, &recorder, Source::Zone { monitor, rect }, audio, zoom)
}

/// `zoom` pide además el video que se acerca a los clics. Por ahora, solo en Mac.
fn start(
    app: &AppHandle,
    recorder: &Recorder,
    source: Source,
    audio: Audio,
    #[cfg_attr(not(target_os = "macos"), allow(unused_variables))] zoom: bool,
) -> Result<(), String> {
    if recorder.is_recording() {
        return Err(BUSY.into());
    }
    ensure_permission()?;
    // Puede esperar a que la persona responda: va antes de tomar el turno, para no trabar la salida.
    if audio.microphone {
        platform::ensure_microphone()?;
    }
    // Mover una ventana espera al hilo principal, que al salir espera el turno: también va antes.
    match source {
        Source::Monitor { id } => camera::bring_into(app, id, None),
        Source::Zone { monitor, rect } => camera::bring_into(app, monitor, Some(rect)),
        Source::Window { .. } => Ok(()),
    }?;
    let turn = recorder.turn.lock().unwrap();
    if recorder.is_recording() {
        return Err(BUSY.into());
    }
    let dir = settings::folder(app, Kind::Video)
        .map_err(|e| format!("No se pudo empezar a grabar: {e}."))?;
    let name = settings::file_name(app, &source.subject());
    let path = reserve(&dir, &name).map_err(|e| format!("No se pudo crear el video: {e}"))?;
    let interrupted: OnInterrupted = {
        let app = app.clone();
        Box::new(move |reason| {
            // Terminar espera al sistema, que ahora está esperando a que vuelva esta función.
            let app = app.clone();
            thread::spawn(move || finish(&app, Some(reason)));
        })
    };
    let session = platform::start(source, audio, &path, interrupted).inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    *recorder.active.lock().unwrap() = Some(Active {
        source,
        #[cfg(target_os = "macos")]
        clicks: zoom.then(|| session.watch_clicks()).flatten(),
        session,
        path,
        recorded: Duration::ZERO,
        running: Some(Instant::now()),
    });
    // Al salir, el hilo principal espera el turno: no se lo puede retener mientras se lo usa.
    drop(turn);
    background::update_recording(app);
    bar::sync(app);
    let _ = app.emit_to(MAIN, "recording-changed", ());
    Ok(())
}

impl Recorder {
    pub fn is_recording(&self) -> bool {
        self.active.lock().unwrap().is_some()
    }

    /// El video que se está grabando: todavía no se puede reproducir.
    pub fn path(&self) -> Option<PathBuf> {
        let active = self.active.lock().unwrap();
        active.as_ref().map(|active| active.path.clone())
    }

    /// Lo que se está grabando.
    pub fn source(&self) -> Option<Source> {
        self.active.lock().unwrap().as_ref().map(|a| a.source)
    }

    pub fn progress(&self) -> Progress {
        let active = self.active.lock().unwrap();
        let status = match &*active {
            None => Status::Idle,
            Some(active) if active.running.is_none() => Status::Paused,
            Some(_) => Status::Recording,
        };
        let elapsed = active.as_ref().map_or(Duration::ZERO, Active::elapsed);
        Progress {
            status,
            elapsed: elapsed.as_millis() as u64,
        }
    }

    /// Cierra el video. Devuelve `None` si no se estaba grabando.
    fn stop(&self) -> Option<Stopped> {
        let _turn = self.turn.lock().unwrap();
        let active = self.active.lock().unwrap().take()?;
        let result = active.session.stop();
        if result == Ok(false) {
            let _ = fs::remove_file(&active.path);
        }
        Some(Stopped {
            path: active.path,
            result,
            #[cfg(target_os = "macos")]
            clicks: active
                .clicks
                .map(|clicks| std::mem::take(&mut *clicks.lock().unwrap())),
        })
    }

    /// Pausa, o reanuda si ya estaba en pausa. Si no se está grabando, no hace nada.
    fn toggle_pause(&self) -> Result<(), String> {
        let mut active = self.active.lock().unwrap();
        let Some(active) = &mut *active else {
            return Ok(());
        };
        if active.running.is_some() {
            active.recorded = active.elapsed();
            active.running = None;
            active.session.pause()
        } else {
            active.running = Some(Instant::now());
            active.session.resume()
        }
    }

    /// Suma a la grabación en curso la cámara que se acaba de mostrar.
    #[cfg(target_os = "macos")]
    pub fn camera_shown(&self) -> Result<(), String> {
        // Sin permiso no se puede estar grabando, y consultar las ventanas haría que macOS lo pida.
        if !objc2_core_graphics::CGPreflightScreenCaptureAccess() {
            return Ok(());
        }
        // Va antes de tomar el turno, para no demorar la salida. Se espera aunque no se esté
        // grabando: la grabación puede empezar mientras tanto, sin conocer la ventana.
        let listed = platform::wait_for_camera();
        let _turn = self.turn.lock().unwrap();
        let update = {
            let active = self.active.lock().unwrap();
            active.as_ref().and_then(|a| a.session.camera_update())
        };
        update.map_or(Ok(()), |update| listed.and_then(|()| update()))
    }
}

#[tauri::command(async)]
pub fn recording_progress(recorder: State<Recorder>) -> Progress {
    recorder.progress()
}

#[tauri::command(async)]
pub fn toggle_pause(app: AppHandle) {
    pause_or_resume(&app);
}

pub fn pause_or_resume(app: &AppHandle) {
    let changed = app.state::<Recorder>().toggle_pause();
    background::update_recording(app);
    let _ = app.emit_to(MAIN, "recording-changed", ());
    if let Err(reason) = changed {
        finish(app, Some(reason));
    }
}

/// El resultado llega a la página como evento, porque también se detiene desde el atajo y el ícono.
#[tauri::command(async)]
pub fn stop_recording(app: AppHandle) {
    finish(&app, None);
}

/// Espera a que el archivo quede cerrado. Si no se está grabando, no hace nada.
pub fn finish(app: &AppHandle, interrupted: Option<String>) {
    let Some(stopped) = app.state::<Recorder>().stop() else {
        return;
    };
    #[cfg(target_os = "macos")]
    let complete = stopped.result == Ok(true);
    let result = notice(&stopped.path, stopped.result, interrupted);
    #[cfg(target_os = "macos")]
    let result = match &stopped.clicks {
        Some(clicks) if clicks.is_empty() => result.map(|saved| {
            format!("{saved}. No se detectaron clics, así que no hay video con acercamientos")
        }),
        _ => result,
    };
    background::update_recording(app);
    bar::sync(app);
    let _ = app.emit_to(MAIN, "recording-finished", result);
    // Aparte, porque puede tardar: mientras tanto se puede empezar otra grabación.
    #[cfg(target_os = "macos")]
    if let Some(clicks) = stopped
        .clicks
        .filter(|clicks| complete && !clicks.is_empty())
    {
        let app = app.clone();
        thread::spawn(move || {
            let result = add_zoom(&stopped.path, &clicks)
                .map(|path| format!("Video con acercamientos guardado en {}", path.display()))
                .map_err(|e| {
                    format!(
                        "No se pudo armar el video con acercamientos: {e}. La grabación original \
                         quedó bien."
                    )
                });
            let _ = app.emit_to(MAIN, "zoom-finished", result);
        });
    }
}

/// Arma, al lado de la grabación, el video que se acerca a los clics. Devuelve dónde quedó.
#[cfg(target_os = "macos")]
fn add_zoom(original: &Path, clicks: &[zoom::Click]) -> Result<PathBuf, String> {
    // De a uno: es pesado, y varios juntos frenarían la grabación que siga.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap();
    // Mientras se arma no termina en `.mp4`, así la galería no lo muestra.
    let partial = original.with_extension("zoom-parcial");
    // Puede quedar de una vez que se cerró la app: con ese archivo ahí, no se podría armar.
    let _ = fs::remove_file(&partial);
    let made = platform::compose(original, clicks, &partial).and_then(|()| {
        let dir = original.parent().unwrap_or(Path::new(""));
        let name = original.file_stem().unwrap_or_default().to_string_lossy();
        let path = reserve(dir, &format!("{name} zoom")).map_err(|e| e.to_string())?;
        fs::rename(&partial, &path)
            .inspect_err(|_| {
                let _ = fs::remove_file(&path);
            })
            .map_err(|e| e.to_string())?;
        Ok(path)
    });
    if made.is_err() {
        let _ = fs::remove_file(&partial);
    }
    made
}

/// Al salir no se tocan las ventanas: el hilo principal está acá y no podría atenderlas.
pub fn finish_on_exit(app: &AppHandle) {
    app.state::<Recorder>().stop();
}

fn notice(
    path: &Path,
    stopped: Result<bool, String>,
    interrupted: Option<String>,
) -> Result<String, String> {
    let path = path.display();
    match (stopped, interrupted) {
        (Ok(false), None) => {
            Err("Se detuvo antes de que llegara la primera imagen: no hay video.".into())
        }
        (Ok(false), Some(reason)) => Err(format!("No se pudo grabar: {reason}")),
        (Ok(true), None) => Ok(format!("Grabación guardada en {path}")),
        (Ok(true), Some(reason)) => Err(format!(
            "La grabación se cortó: {reason}. Lo grabado hasta ahí quedó en {path}"
        )),
        (Err(e), _) => Err(format!(
            "No se pudo terminar la grabación: {e}. Puede que {path} no se abra."
        )),
    }
}

/// Crea el archivo vacío para no pisar nunca uno existente.
fn reserve(dir: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let mut file_name = format!("{name}.mp4");
    for n in 2.. {
        let path = dir.join(&file_name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                file_name = format!("{name} ({n}).mp4");
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// Reduce lo que supere 4K, el máximo que H.264 codifica bien en cualquier equipo.
/// H.264 necesita medidas pares.
fn video_size(width: u32, height: u32) -> (u32, u32) {
    let (long, short) = (width.max(height), width.min(height));
    let scale = (3840.0 / f64::from(long))
        .min(2160.0 / f64::from(short))
        .min(1.0);
    let even = |side: u32| (((f64::from(side) * scale).round() as u32) & !1).max(2);
    (even(width), even(height))
}

/// Bits por segundo: unos 6 Mbps en 1080p y 25 en 4K.
fn bitrate(width: u32, height: u32) -> u32 {
    (width * height * FRAME_RATE / 10).max(1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduce_lo_que_supera_4k_sin_deformar() {
        assert_eq!(video_size(1920, 1080), (1920, 1080));
        assert_eq!(video_size(7680, 4320), (3840, 2160));
        assert_eq!(video_size(2160, 5120), (1620, 3840));
        assert_eq!(video_size(5120, 5120), (2160, 2160));
    }

    #[test]
    fn el_video_siempre_tiene_medidas_pares() {
        assert_eq!(video_size(301, 201), (300, 200));
        assert_eq!(video_size(1, 1), (2, 2));
    }

    #[test]
    fn no_pisa_una_grabacion_del_mismo_segundo() {
        let dir = std::env::temp_dir().join(format!("boopcap-grabar-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(reserve(&dir, "a").unwrap(), dir.join("a.mp4"));
        assert_eq!(reserve(&dir, "a").unwrap(), dir.join("a (2).mp4"));
        assert_eq!(reserve(&dir, "a").unwrap(), dir.join("a (3).mp4"));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Graba de verdad: necesita el permiso y deja el video para revisarlo.
    /// Con `BOOPCAP_MIC=1` y `BOOPCAP_SYSTEM=1` suma los sonidos.
    /// Con `BOOPCAP_RECT=x,y,ancho,alto` graba esa zona de la pantalla.
    /// Con `BOOPCAP_PAUSE=2,3` pausa a los 2 segundos y reanuda 3 después.
    /// `BOOPCAP_SOURCE='{"type":"monitor","id":1}' BOOPCAP_SECONDS=5 BOOPCAP_OUT=a.mp4 cargo test -- --ignored graba`
    #[test]
    #[ignore = "necesita una pantalla y permiso de grabación"]
    fn graba_una_pantalla_real() {
        let var = |name| std::env::var(name).unwrap();
        let path = PathBuf::from(var("BOOPCAP_OUT"));
        fs::write(&path, "").unwrap();
        // Inicia el servicio gráfico de Mac, que en la app ya inició Tauri.
        xcap::Monitor::all().unwrap();
        let mut source = serde_json::from_str(&var("BOOPCAP_SOURCE")).unwrap();
        if let (Ok(rect), Source::Monitor { id }) = (std::env::var("BOOPCAP_RECT"), source) {
            let side: Vec<u32> = rect.split(',').map(|n| n.parse().unwrap()).collect();
            source = Source::Zone {
                monitor: id,
                rect: Rect {
                    x: side[0],
                    y: side[1],
                    width: side[2],
                    height: side[3],
                },
            };
        }
        let session = platform::start(
            source,
            Audio {
                microphone: std::env::var("BOOPCAP_MIC").is_ok(),
                system: std::env::var("BOOPCAP_SYSTEM").is_ok(),
            },
            &path,
            Box::new(|reason| eprintln!("cortada: {reason}")),
        )
        .unwrap();
        if let Ok(pause) = std::env::var("BOOPCAP_PAUSE") {
            let (from, length) = pause.split_once(',').unwrap();
            thread::sleep(Duration::from_secs(from.parse().unwrap()));
            session.pause().unwrap();
            thread::sleep(Duration::from_secs(length.parse().unwrap()));
            session.resume().unwrap();
        }
        thread::sleep(Duration::from_secs(var("BOOPCAP_SECONDS").parse().unwrap()));
        assert!(session.stop().unwrap());
        assert!(fs::metadata(&path).unwrap().len() > 1000);
    }

    /// Usa un video ya hecho: no graba nada. Los clics van en segundos y píxeles.
    /// `BOOPCAP_IN=a.mp4 BOOPCAP_CLICKS='3,320,180;6,960,540' cargo test -- --ignored acerca`
    #[test]
    #[cfg(target_os = "macos")]
    #[ignore = "necesita un video"]
    fn acerca_un_video_real() {
        let var = |name| std::env::var(name).unwrap();
        let clicks: Vec<_> = var("BOOPCAP_CLICKS")
            .split(';')
            .map(|click| {
                let part: Vec<f64> = click.split(',').map(|n| n.parse().unwrap()).collect();
                zoom::Click {
                    time: part[0],
                    x: part[1],
                    y: part[2],
                }
            })
            .collect();
        let original = PathBuf::from(var("BOOPCAP_IN"));
        let path = add_zoom(&original, &clicks).unwrap();
        println!("{}", path.display());
        assert!(!original.with_extension("zoom-parcial").exists());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn si_no_se_puede_acercar_no_deja_restos() {
        let dir = std::env::temp_dir().join(format!("boopcap-zoom-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let original = dir.join("a.mp4");
        fs::write(&original, "esto no es un video").unwrap();
        fs::write(dir.join("a.zoom-parcial"), "de antes").unwrap();
        let click = zoom::Click {
            time: 1.0,
            x: 1.0,
            y: 1.0,
        };
        assert!(add_zoom(&original, &[click]).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"esto no es un video");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn avisa_si_se_corto_o_si_no_se_pudo_cerrar() {
        let path = Path::new("a.mp4");
        assert!(notice(path, Ok(true), None).is_ok());
        let cut = notice(path, Ok(true), Some("se desconectó".into())).unwrap_err();
        assert!(cut.contains("se desconectó") && cut.contains("quedó en a.mp4"));
        let failed = notice(path, Err("disco lleno".into()), None).unwrap_err();
        assert!(failed.contains("disco lleno"));
        let empty = notice(path, Ok(false), None).unwrap_err();
        assert!(empty.contains("no hay video") && !empty.contains("a.mp4"));
    }
}
