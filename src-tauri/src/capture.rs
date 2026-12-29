use std::{
    borrow::Cow,
    fs::{self, OpenOptions},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, TryLockError},
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use xcap::{
    Monitor, Window,
    image::{ImageFormat, RgbaImage},
};

/// Tiempo para que el sistema termine de ocultar la ventana de Boopcap.
pub const HIDE_DELAY: Duration = Duration::from_millis(300);

/// Se avisa solo a quien usa un botón: el atajo y el ícono no hacen nada si hay otra en curso.
pub const BUSY: &str = "Ya hay una captura en curso.";

/// Permite una sola captura por vez, venga de un botón, del atajo o del ícono.
#[derive(Default)]
pub struct Captures(Mutex<()>);

impl Captures {
    /// Devuelve `None` si hay otra en curso. El turno termina al soltar el valor.
    pub fn start(&self) -> Option<MutexGuard<'_, ()>> {
        match self.0.try_lock() {
            Ok(turn) => Some(turn),
            // Una captura que falló no tiene que bloquear las siguientes.
            Err(TryLockError::Poisoned(turn)) => Some(turn.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

#[derive(Serialize)]
pub struct Source {
    id: u32,
    name: String,
}

#[derive(Serialize)]
pub struct Sources {
    monitors: Vec<Source>,
    windows: Vec<Source>,
}

#[derive(Clone, Serialize)]
pub struct Capture {
    path: PathBuf,
    copied: bool,
}

#[tauri::command(async)]
pub fn list_sources() -> Result<Sources, String> {
    ensure_permission()?;
    let monitors = Monitor::all()
        .map_err(|e| format!("No se pudieron listar las pantallas: {e}"))?
        .iter()
        .filter_map(|m| {
            let name = m.friendly_name().or_else(|_| m.name()).ok()?;
            Some(Source {
                id: m.id().ok()?,
                name: format!("{name} ({} × {})", m.width().ok()?, m.height().ok()?),
            })
        })
        .collect();
    let windows = Window::all()
        .map_err(|e| format!("No se pudieron listar las ventanas: {e}"))?
        .iter()
        .filter_map(window_source)
        .collect();
    Ok(Sources { monitors, windows })
}

/// Descarta las ventanas propias, las minimizadas y las que no tienen título.
fn window_source(window: &Window) -> Option<Source> {
    let title = window.title().ok()?;
    if title.trim().is_empty()
        || window.pid().ok()? == std::process::id()
        || window.is_minimized().ok()?
    {
        return None;
    }
    Some(Source {
        id: window.id().ok()?,
        name: format!("{} — {title}", window.app_name().ok()?),
    })
}

#[tauri::command(async)]
pub fn capture_monitor(
    app: AppHandle,
    webview: WebviewWindow,
    captures: State<Captures>,
    id: u32,
) -> Result<Capture, String> {
    let _turn = captures.start().ok_or(BUSY)?;
    ensure_permission()?;
    webview.hide().map_err(|e| e.to_string())?;
    thread::sleep(HIDE_DELAY);
    let image = monitor_image(id);
    // La ventana vuelve aunque la captura haya fallado.
    let shown = webview.show().and_then(|()| webview.set_focus());
    let capture = store(&app, &image?)?;
    shown.map_err(|e| e.to_string())?;
    Ok(capture)
}

#[tauri::command(async)]
pub fn capture_window(
    app: AppHandle,
    captures: State<Captures>,
    id: u32,
) -> Result<Capture, String> {
    let _turn = captures.start().ok_or(BUSY)?;
    ensure_permission()?;
    let window = Window::all()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|w| w.id().is_ok_and(|w| w == id))
        .ok_or("Esa ventana ya no está abierta. Actualizá la lista.")?;
    let image = window
        .capture_image()
        .map_err(|e| format!("No se pudo capturar la ventana: {e}"))?;
    store(&app, &image)
}

fn monitor_image(id: u32) -> Result<RgbaImage, String> {
    Monitor::all()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|m| m.id().is_ok_and(|m| m == id))
        .ok_or("Esa pantalla ya no está conectada. Actualizá la lista.")?
        .capture_image()
        .map_err(|e| format!("No se pudo capturar la pantalla: {e}"))
}

pub fn store(app: &AppHandle, image: &RgbaImage) -> Result<Capture, String> {
    let dir = app
        .path()
        .picture_dir()
        .map_err(|e| format!("No se encontró la carpeta de imágenes: {e}"))?
        .join("Boopcap");
    let name = chrono::Local::now()
        .format("Boopcap %Y-%m-%d %H.%M.%S")
        .to_string();
    let path =
        save_png(&dir, &name, image).map_err(|e| format!("No se pudo guardar la captura: {e}"))?;
    Ok(Capture {
        path,
        copied: copy(image).is_ok(),
    })
}

/// Guarda sin pisar nunca un archivo existente.
fn save_png(dir: &Path, name: &str, image: &RgbaImage) -> io::Result<PathBuf> {
    if image.width() == 0 || image.height() == 0 {
        return Err(io::Error::other("la imagen está vacía"));
    }
    let mut png = io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(io::Error::other)?;
    fs::create_dir_all(dir)?;
    for n in 1.. {
        let file_name = if n == 1 {
            format!("{name}.png")
        } else {
            format!("{name} ({n}).png")
        };
        let path = dir.join(file_name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => {
                let mut writer = BufWriter::new(file);
                writer.write_all(png.get_ref())?;
                writer.flush()?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

fn copy(image: &RgbaImage) -> Result<(), arboard::Error> {
    arboard::Clipboard::new()?.set_image(arboard::ImageData {
        width: image.width() as usize,
        height: image.height() as usize,
        bytes: Cow::Borrowed(image.as_raw()),
    })
}

/// Sin este permiso, macOS puede devolver solo el fondo de pantalla en vez de un error.
#[cfg(target_os = "macos")]
pub fn ensure_permission() -> Result<(), String> {
    use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
    if CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() {
        return Ok(());
    }
    Err("Falta el permiso para capturar la pantalla. Habilitá Boopcap en Ajustes del Sistema › Privacidad y seguridad › Grabación de pantalla y audio del sistema, y volvé a abrirlo.".into())
}

#[cfg(not(target_os = "macos"))]
pub fn ensure_permission() -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use xcap::image::{self, Rgba};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boopcap-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn permite_una_sola_captura_por_vez() {
        let captures = Captures::default();
        let first = captures.start();
        assert!(first.is_some());
        assert!(captures.start().is_none());
        // Rechazar otra no libera la que está en curso.
        assert!(captures.start().is_none());
        drop(first);
        assert!(captures.start().is_some());
    }

    #[test]
    fn una_captura_que_falla_no_bloquea_las_siguientes() {
        let captures = Captures::default();
        thread::scope(|scope| {
            let failed = scope.spawn(|| {
                let _turn = captures.start().unwrap();
                panic!("falla a propósito");
            });
            assert!(failed.join().is_err());
        });
        assert!(captures.start().is_some());
    }

    #[test]
    fn guarda_los_mismos_pixeles() {
        let dir = temp_dir("pixeles");
        let image = RgbaImage::from_fn(3, 2, |x, y| Rgba([x as u8 * 80, y as u8 * 90, 7, 255]));
        let path = save_png(&dir, "a", &image).unwrap();
        assert_eq!(image::open(path).unwrap().to_rgba8(), image);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_pisa_una_captura_del_mismo_segundo() {
        let dir = temp_dir("repetida");
        let red = RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 255]));
        let blue = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 255, 255]));
        let first = save_png(&dir, "a", &red).unwrap();
        let second = save_png(&dir, "a", &blue).unwrap();
        assert_ne!(first, second);
        assert_eq!(image::open(first).unwrap().to_rgba8(), red);
        assert_eq!(image::open(second).unwrap().to_rgba8(), blue);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rechaza_una_imagen_vacia() {
        let dir = temp_dir("vacia");
        assert!(save_png(&dir, "a", &RgbaImage::new(0, 0)).is_err());
        assert!(!dir.exists());
    }
}
