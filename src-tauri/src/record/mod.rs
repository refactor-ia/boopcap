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

pub const FRAME_RATE: u32 = 30;

/// Bits por segundo del sonido. Es uno de los cuatro valores que acepta Windows.
pub const AUDIO_BITRATE: u32 = 160_000;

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

/// Un micrófono o una cámara, como los identifica el sistema.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    /// Puede repetirse. También sirve para nombrarlo cuando no está conectado.
    pub name: String,
}

/// Qué sonidos se graban.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Audio {
    pub microphone: bool,
    /// El micrófono elegido, o `None` para usar el del sistema.
    device: Option<Device>,
    /// De una ventana, en Mac solo suena su app. En Windows suena todo.
    pub system: bool,
}

impl Audio {
    /// Abre el micrófono elegido, o devuelve `None` si hay que usar el del sistema. Si no está
    /// conectado falla: usar otro sin avisar arruinaría la grabación.
    fn chosen<T>(&self, open: impl FnOnce(&str) -> Option<T>) -> Result<Option<T>, String> {
        let Some(device) = self.device.as_ref().filter(|_| self.microphone) else {
            return Ok(None);
        };
        open(&device.id).map(Some).ok_or_else(|| {
            format!(
                "No está conectado el micrófono «{}». Elegí otro o volvé a conectarlo.",
                device.name
            )
        })
    }

    fn tracks(&self) -> usize {
        usize::from(self.microphone) + usize::from(self.system)
    }

    /// El micrófono va primero. El sistema ocupa la pista que queda.
    #[cfg(target_os = "macos")]
    fn system_track(&self) -> usize {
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
    /// Lo grabado hasta la última pausa.
    recorded: Duration,
    /// Desde cuándo graba sin parar, o `None` si está en pausa.
    running: Option<Instant>,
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

/// No enciende nada ni pide permisos.
#[tauri::command(async)]
pub fn list_microphones() -> Result<Vec<Device>, String> {
    platform::microphones()
}

/// Las cámaras conectadas. No enciende nada ni pide permisos.
pub fn cameras() -> Result<Vec<Device>, String> {
    platform::cameras()
}

#[tauri::command(async)]
pub fn start_recording(
    app: AppHandle,
    recorder: State<Recorder>,
    source: Source,
    audio: Audio,
) -> Result<(), String> {
    start(&app, &recorder, source, audio)
}

/// Si se cancela la selección, no graba.
#[tauri::command(async)]
pub fn record_zone(app: AppHandle, recorder: State<Recorder>, audio: Audio) -> Result<(), String> {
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
    start(&app, &recorder, Source::Zone { monitor, rect }, audio)
}

fn start(app: &AppHandle, recorder: &Recorder, source: Source, audio: Audio) -> Result<(), String> {
    if recorder.is_recording() {
        return Err(BUSY.into());
    }
    // Va primero, para no pedir permisos ni mover la cámara si no se va a grabar.
    audio.chosen(platform::find_microphone)?;
    // Al grabar una ventana la cámara no sale.
    if !matches!(source, Source::Window { .. }) {
        camera::ensure_ready(app)?;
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
    fn stop(&self) -> Option<(PathBuf, Result<bool, String>)> {
        let _turn = self.turn.lock().unwrap();
        let active = self.active.lock().unwrap().take()?;
        let stopped = active.session.stop();
        if stopped == Ok(false) {
            let _ = fs::remove_file(&active.path);
        }
        Some((active.path, stopped))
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
    let Some((path, stopped)) = app.state::<Recorder>().stop() else {
        return;
    };
    let result = notice(&path, stopped, interrupted);
    background::update_recording(app);
    bar::sync(app);
    let _ = app.emit_to(MAIN, "recording-finished", result);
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
                device: None,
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

    fn audio(json: &str) -> Audio {
        serde_json::from_str(json).unwrap()
    }

    /// Como si solo estuviera conectado el micrófono «a».
    fn connected(id: &str) -> Option<String> {
        (id == "a").then(|| id.into())
    }

    #[test]
    fn sin_elegir_microfono_se_usa_el_del_sistema() {
        for json in [
            r#"{"microphone":true,"system":true}"#,
            r#"{"microphone":true,"system":true,"device":null}"#,
        ] {
            let audio = audio(json);
            assert_eq!(audio.tracks(), 2);
            assert_eq!(audio.chosen(connected), Ok(None));
        }
    }

    #[test]
    fn usa_el_microfono_elegido_si_esta_conectado() {
        let audio =
            audio(r#"{"microphone":true,"system":false,"device":{"id":"a","name":"Mesa"}}"#);
        assert_eq!(audio.chosen(connected), Ok(Some("a".into())));
    }

    #[test]
    fn avisa_si_el_microfono_elegido_no_esta_conectado() {
        // Otro con el mismo nombre no lo reemplaza: cuenta el identificador.
        let audio =
            audio(r#"{"microphone":true,"system":false,"device":{"id":"b","name":"Mesa"}}"#);
        assert_eq!(
            audio.chosen(connected),
            Err(
                "No está conectado el micrófono «Mesa». Elegí otro o volvé a conectarlo."
                    .to_string()
            )
        );
    }

    #[test]
    fn con_el_microfono_apagado_no_importa_cual_se_eligio() {
        let audio =
            audio(r#"{"microphone":false,"system":true,"device":{"id":"b","name":"Mesa"}}"#);
        assert_eq!(audio.chosen(connected), Ok(None));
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
