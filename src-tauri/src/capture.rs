use std::{
    borrow::Cow,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError, TryLockError},
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewWindow, async_runtime::spawn_blocking, ipc::Response,
};
use xcap::{
    Monitor, Window,
    image::{ImageFormat, RgbaImage, imageops},
};

use crate::{
    background::{MAIN, show_main},
    record,
    settings::{self, Kind, Subject},
};

/// Tiempo para que el sistema termine de ocultar la ventana de Boopcap.
pub const HIDE_DELAY: Duration = Duration::from_millis(300);

/// Medidas máximas de una miniatura, en píxeles.
const THUMBNAIL_WIDTH: u32 = 480;
const THUMBNAIL_HEIGHT: u32 = 300;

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

    /// Espera a que termine la que está en curso, si hay una.
    pub fn wait(&self) -> MutexGuard<'_, ()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// La última captura guardada, para abrirla en el editor.
#[derive(Default)]
pub struct LastCapture(Mutex<Option<PathBuf>>);

impl LastCapture {
    pub fn get(&self) -> Option<PathBuf> {
        self.0.lock().unwrap().clone()
    }
}

#[derive(Serialize)]
pub struct Source {
    id: u32,
    title: String,
    detail: String,
}

#[derive(Serialize)]
pub struct Sources {
    monitors: Vec<Source>,
    windows: Vec<Source>,
}

/// Captura que ya está en el disco, se haya podido copiar o no.
#[derive(Debug, PartialEq)]
pub struct Saved {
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
            Some(Source {
                id: m.id().ok()?,
                title: m.friendly_name().or_else(|_| m.name()).ok()?,
                detail: format!("{} × {}", m.width().ok()?, m.height().ok()?),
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
        title: window.app_name().ok()?,
        detail: title,
    })
}

/// Imagen chica de una pantalla o una ventana, en PNG. Nunca pasa por el disco.
///
/// Va en un hilo aparte porque una ventana colgada puede demorar la captura, y no tiene que frenar
/// a los demás comandos.
#[tauri::command]
pub async fn thumbnail(
    captures: State<'_, Captures>,
    source: record::Source,
) -> Result<Response, String> {
    // No toma el turno: una miniatura no tiene que impedir una captura.
    drop(captures.start().ok_or(BUSY)?);
    ensure_permission()?;
    spawn_blocking(move || {
        let image = match source {
            record::Source::Monitor { id } => monitor_image(id),
            record::Source::Window { id } => window_image(id).map(|(image, _)| image),
            record::Source::Zone { .. } => Err("Una zona no tiene miniatura.".into()),
        }?;
        thumbnail_png(&image).map(Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn thumbnail_png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let (width, height) =
        thumbnail_size(image.width(), image.height()).ok_or("La imagen está vacía.")?;
    let mut png = io::Cursor::new(Vec::new());
    imageops::thumbnail(image, width, height)
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png.into_inner())
}

/// Mantiene la proporción y nunca agranda. Devuelve `None` si no hay imagen.
fn thumbnail_size(width: u32, height: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let scale = (f64::from(THUMBNAIL_WIDTH) / f64::from(width))
        .min(f64::from(THUMBNAIL_HEIGHT) / f64::from(height))
        .min(1.0);
    let fit = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    Some((fit(width), fit(height)))
}

#[tauri::command(async)]
pub fn capture_monitor(
    app: AppHandle,
    webview: WebviewWindow,
    captures: State<Captures>,
    id: u32,
) -> Result<String, String> {
    let _turn = captures.start().ok_or(BUSY)?;
    ensure_permission()?;
    webview.hide().map_err(|e| e.to_string())?;
    thread::sleep(HIDE_DELAY);
    let image = monitor_image(id);
    // La ventana vuelve aunque la captura haya fallado.
    let shown = webview.show().and_then(|()| webview.set_focus());
    finish(store_capture(&app, &image?, &Subject::screen()), shown)
}

#[tauri::command(async)]
pub fn capture_window(
    app: AppHandle,
    captures: State<Captures>,
    id: u32,
) -> Result<String, String> {
    let _turn = captures.start().ok_or(BUSY)?;
    ensure_permission()?;
    let (image, subject) = window_image(id)?;
    let saved = store_capture(&app, &image, &subject);
    // Si la cerraron mientras tanto, la ventana vuelve para mostrar el aviso.
    let shown = if needs_notice(&saved) {
        show_main(&app)
    } else {
        Ok(())
    };
    finish(saved, shown)
}

fn window_image(id: u32) -> Result<(RgbaImage, Subject), String> {
    let window = Window::all()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|w| w.id().is_ok_and(|w| w == id))
        .ok_or("Esa ventana ya no está abierta. Actualizá la lista.")?;
    let image = window
        .capture_image()
        .map_err(|e| format!("No se pudo capturar la ventana: {e}"))?;
    Ok((image, Subject::window(&window)))
}

/// Dónde está el mouse, en las unidades que usa `xcap`.
#[cfg(target_os = "macos")]
fn mouse(_: &AppHandle) -> Result<(i32, i32), String> {
    let event = objc2_core_graphics::CGEvent::new(None);
    let at = objc2_core_graphics::CGEvent::location(event.as_deref());
    Ok((at.x.floor() as i32, at.y.floor() as i32))
}

#[cfg(not(target_os = "macos"))]
fn mouse(app: &AppHandle) -> Result<(i32, i32), String> {
    let at = app.cursor_position().map_err(|e| e.to_string())?;
    Ok((at.x.floor() as i32, at.y.floor() as i32))
}

pub fn mouse_monitor(app: &AppHandle) -> Result<Monitor, String> {
    let (x, y) = mouse(app)?;
    Monitor::from_point(x, y).map_err(|e| format!("No se encontró la pantalla del mouse: {e}"))
}

/// La ventana en uso. Si es de Boopcap, la primera que tiene detrás.
pub fn front_window() -> Result<Window, String> {
    ensure_permission()?;
    let windows = Window::all().map_err(|e| format!("No se pudieron listar las ventanas: {e}"))?;
    let mut others = windows.into_iter().filter(|w| window_source(w).is_some());
    let first = others.next().ok_or("No hay una ventana para capturar.")?;
    if first.is_focused().unwrap_or(false) {
        return Ok(first);
    }
    Ok(others
        .find(|w| w.is_focused().unwrap_or(false))
        .unwrap_or(first))
}

pub fn capture_front_window(app: &AppHandle) {
    from_shortcut(app, false, || {
        let id = front_window()?.id().map_err(|e| e.to_string())?;
        window_image(id)
    });
}

pub fn capture_mouse_screen(app: &AppHandle) {
    from_shortcut(app, true, || {
        let id = mouse_monitor(app)?.id().map_err(|e| e.to_string())?;
        Ok((monitor_image(id)?, Subject::screen()))
    });
}

/// Captura sin traer Boopcap al frente, salvo que haya algo que avisar. Con `hide`, su ventana
/// principal se corre para no salir en la imagen.
pub fn from_shortcut(
    app: &AppHandle,
    hide: bool,
    take: impl FnOnce() -> Result<(RgbaImage, Subject), String>,
) {
    let captures = app.state::<Captures>();
    let Some(_turn) = captures.start() else {
        return;
    };
    let main = app
        .get_webview_window(MAIN)
        .filter(|main| hide && main.is_visible().unwrap_or(false));
    let image = ensure_permission().and_then(|()| {
        if let Some(main) = &main {
            main.hide().map_err(|e| e.to_string())?;
            thread::sleep(HIDE_DELAY);
        }
        take()
    });
    let saved = image.and_then(|(image, subject)| store_capture(app, &image, &subject));
    let shown = if needs_notice(&saved) {
        show_main(app)
    } else {
        // Vuelve sin sacarle el foco a la app en uso.
        main.map_or(Ok(()), |main| main.show())
    };
    let _ = app.emit_to(MAIN, "zone-result", finish(saved, shown).map(Some));
}

pub fn monitor_image(id: u32) -> Result<RgbaImage, String> {
    Monitor::all()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|m| m.id().is_ok_and(|m| m == id))
        .ok_or("Esa pantalla ya no está conectada. Actualizá la lista.")?
        .capture_image()
        .map_err(|e| format!("No se pudo capturar la pantalla: {e}"))
}

/// Guarda una captura nueva y la deja lista para editar.
pub fn store_capture(
    app: &AppHandle,
    image: &RgbaImage,
    subject: &Subject,
) -> Result<Saved, String> {
    let saved = store(app, image, &settings::file_name(app, subject))?;
    *app.state::<LastCapture>().0.lock().unwrap() = Some(saved.path.clone());
    Ok(saved)
}

pub fn store(app: &AppHandle, image: &RgbaImage, name: &str) -> Result<Saved, String> {
    let dir = settings::folder(app, Kind::Image);
    store_in(dir, name, image, |image| copy(image).is_ok())
}

fn store_in(
    dir: Result<PathBuf, String>,
    name: &str,
    image: &RgbaImage,
    copy: impl FnOnce(&RgbaImage) -> bool,
) -> Result<Saved, String> {
    let path =
        dir.and_then(|dir| save_png(&dir, name, image, write_file).map_err(|e| e.to_string()));
    // Se copia aunque no se haya podido guardar. Con una imagen vacía, arboard puede cerrar la app.
    let copied = !is_empty(image) && copy(image);
    match path {
        Ok(path) => Ok(Saved { path, copied }),
        Err(e) => {
            let clipboard = if copied {
                "La imagen sí se copió al portapapeles."
            } else {
                "Tampoco se pudo copiar al portapapeles, que puede tener contenido anterior."
            };
            Err(format!("No se pudo guardar la captura: {e}. {clipboard}"))
        }
    }
}

fn is_empty(image: &RgbaImage) -> bool {
    image.width() == 0 || image.height() == 0
}

/// Indica si hay algo que contar aunque Boopcap estuviera oculto.
pub fn needs_notice(saved: &Result<Saved, String>) -> bool {
    !matches!(saved, Ok(Saved { copied: true, .. }))
}

/// Arma el aviso para la página principal.
pub fn finish(saved: Result<Saved, String>, shown: tauri::Result<()>) -> Result<String, String> {
    let Saved { path, copied } = saved?;
    let path = path.display();
    let mut notice = if copied {
        format!("Copiada al portapapeles y guardada en {path}")
    } else {
        format!(
            "Guardada en {path}, pero no se pudo copiar al portapapeles, que puede tener contenido anterior"
        )
    };
    if let Err(e) = shown {
        notice += &format!(". No se pudo volver a mostrar Boopcap: {e}");
    }
    Ok(notice)
}

/// Guarda sin pisar nunca un archivo existente.
fn save_png(
    dir: &Path,
    name: &str,
    image: &RgbaImage,
    write: impl Fn(&mut File, &[u8]) -> io::Result<()>,
) -> io::Result<PathBuf> {
    if is_empty(image) {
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
            Ok(mut file) => {
                let written = write(&mut file, png.get_ref());
                // Windows no borra un archivo abierto.
                drop(file);
                if let Err(e) = written {
                    let _ = fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

fn write_file(file: &mut File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)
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
    fn la_miniatura_entra_en_el_maximo_y_mantiene_la_proporcion() {
        for (size, expected) in [
            // Limita el ancho, limita el alto y las dos a la vez.
            ((3840, 2160), (480, 270)),
            ((1080, 1920), (169, 300)),
            ((960, 600), (480, 300)),
            // Lo que ya entra no se agranda.
            ((480, 300), (480, 300)),
            ((1, 1), (1, 1)),
            // Una franja no se queda sin alto ni sin ancho.
            ((5000, 1), (480, 1)),
            ((1, 5000), (1, 300)),
        ] {
            assert_eq!(thumbnail_size(size.0, size.1), Some(expected), "{size:?}");
        }
    }

    #[test]
    fn una_imagen_vacia_no_tiene_miniatura() {
        for (width, height) in [(0, 0), (0, 5), (5, 0)] {
            assert_eq!(thumbnail_size(width, height), None);
            assert!(thumbnail_png(&RgbaImage::new(width, height)).is_err());
        }
    }

    #[test]
    fn la_miniatura_es_un_png_con_los_colores_de_la_imagen() {
        let blue = Rgba([0, 0, 255, 255]);
        for (size, expected) in [((960, 540), (480, 270)), ((1, 1), (1, 1))] {
            let png = thumbnail_png(&RgbaImage::from_pixel(size.0, size.1, blue)).unwrap();
            assert_eq!(image::guess_format(&png).unwrap(), ImageFormat::Png);
            let small = image::load_from_memory(&png).unwrap().to_rgba8();
            assert_eq!(small, RgbaImage::from_pixel(expected.0, expected.1, blue));
        }
    }

    #[test]
    fn guarda_los_mismos_pixeles() {
        let dir = temp_dir("pixeles");
        let image = RgbaImage::from_fn(3, 2, |x, y| Rgba([x as u8 * 80, y as u8 * 90, 7, 255]));
        let path = save_png(&dir, "a", &image, write_file).unwrap();
        assert_eq!(image::open(path).unwrap().to_rgba8(), image);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_pisa_una_captura_del_mismo_segundo() {
        let dir = temp_dir("repetida");
        let red = RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 255]));
        let blue = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 255, 255]));
        let first = save_png(&dir, "a", &red, write_file).unwrap();
        let second = save_png(&dir, "a", &blue, write_file).unwrap();
        assert_ne!(first, second);
        assert_eq!(image::open(first).unwrap().to_rgba8(), red);
        assert_eq!(image::open(second).unwrap().to_rgba8(), blue);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rechaza_una_imagen_vacia() {
        let dir = temp_dir("vacia");
        assert!(save_png(&dir, "a", &RgbaImage::new(0, 0), write_file).is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn una_escritura_fallida_no_deja_un_archivo_incompleto() {
        let dir = temp_dir("incompleta");
        let image = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 255, 255]));
        let existing = save_png(&dir, "a", &image, write_file).unwrap();
        let before = fs::read(&existing).unwrap();

        let error = save_png(&dir, "a", &image, |file, bytes| {
            file.write_all(&bytes[..10])?;
            Err(io::Error::other("disco lleno"))
        })
        .unwrap_err();

        assert_eq!(error.to_string(), "disco lleno");
        let files: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(files, std::slice::from_ref(&existing));
        assert_eq!(fs::read(existing).unwrap(), before);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn si_no_se_puede_guardar_igual_se_copia() {
        let image = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 255, 255]));
        for (copied, notice) in [
            (true, "La imagen sí se copió al portapapeles."),
            (
                false,
                "Tampoco se pudo copiar al portapapeles, que puede tener contenido anterior.",
            ),
        ] {
            let mut received = None;
            let saved = store_in(Err("sin carpeta".into()), "a", &image, |image| {
                received = Some(image.clone());
                copied
            });
            assert_eq!(received.as_ref(), Some(&image));
            assert!(needs_notice(&saved));
            assert_eq!(
                finish(saved, Ok(())),
                Err(format!(
                    "No se pudo guardar la captura: sin carpeta. {notice}"
                ))
            );
        }
    }

    #[test]
    fn una_imagen_vacia_no_llega_al_portapapeles() {
        let saved = store_in(
            Err("sin carpeta".into()),
            "a",
            &RgbaImage::new(0, 0),
            |_| panic!("no se tiene que copiar"),
        );
        assert!(saved.is_err());
    }

    fn saved(copied: bool) -> Result<Saved, String> {
        Ok(Saved {
            path: "a.png".into(),
            copied,
        })
    }

    #[test]
    fn avisa_si_se_guardo_pero_no_se_copio() {
        assert!(needs_notice(&saved(false)));
        assert_eq!(
            finish(saved(false), Ok(())).unwrap(),
            "Guardada en a.png, pero no se pudo copiar al portapapeles, que puede tener contenido anterior"
        );
    }

    #[test]
    fn una_captura_sin_fallas_no_trae_la_ventana() {
        assert!(!needs_notice(&saved(true)));
        assert_eq!(
            finish(saved(true), Ok(())).unwrap(),
            "Copiada al portapapeles y guardada en a.png"
        );
    }

    #[test]
    fn si_la_ventana_no_vuelve_la_captura_figura_guardada() {
        let failed = || Err(io::Error::other("sin foco").into());
        assert_eq!(
            finish(saved(true), failed()).unwrap(),
            "Copiada al portapapeles y guardada en a.png. No se pudo volver a mostrar Boopcap: sin foco"
        );
        assert_eq!(
            finish(saved(false), failed()).unwrap(),
            "Guardada en a.png, pero no se pudo copiar al portapapeles, que puede tener contenido anterior. No se pudo volver a mostrar Boopcap: sin foco"
        );
    }
}
