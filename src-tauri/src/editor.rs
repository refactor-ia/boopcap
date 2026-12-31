//! El editor de capturas. Cada captura abre su ventana; la página compone la imagen y acá se guarda.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
    ipc::{InvokeBody, Request, Response},
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};
use xcap::image::{self, ImageFormat, RgbaImage};

use crate::capture::{LastCapture, finish, store};

/// Qué captura muestra cada ventana.
#[derive(Default)]
pub struct Editors {
    opened: AtomicU32,
    paths: Mutex<HashMap<String, PathBuf>>,
    /// Las ventanas con marcas que todavía no se guardaron.
    unsaved: Mutex<HashSet<String>>,
    /// Las ventanas con la pregunta a la vista.
    asking: Mutex<HashSet<String>>,
    /// Se pidió salir: cuando no quede nada pendiente, la app se cierra.
    quitting: AtomicBool,
}

const SAVE: &str = "Guardar y cerrar";
const DISCARD: &str = "Cerrar sin guardar";

/// Abre la última captura guardada. Es async porque crea una ventana.
#[tauri::command(async)]
pub fn edit_last_capture(app: AppHandle, last: State<LastCapture>) -> Result<(), String> {
    let path = last
        .get()
        .ok_or("Todavía no hay una captura para editar.")?;
    open(&app, path).map_err(|e| format!("No se pudo abrir el editor: {e}"))
}

pub fn open(app: &AppHandle, path: PathBuf) -> tauri::Result<()> {
    let editors = app.state::<Editors>();
    let label = format!("editor-{}", editors.opened.fetch_add(1, Ordering::Relaxed));
    let title = path.file_stem().map_or_else(
        || "Editor".into(),
        |name| name.to_string_lossy().into_owned(),
    );
    editors.paths.lock().unwrap().insert(label.clone(), path);
    // Con la app oculta, macOS no muestra la ventana nueva.
    #[cfg(target_os = "macos")]
    app.show()?;
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("editor".into()))
        .title(title)
        .inner_size(1100.0, 760.0)
        .min_inner_size(640.0, 560.0)
        .build()
        .inspect_err(|_| {
            editors.paths.lock().unwrap().remove(&label);
        })?;
    let editor = window.clone();
    window.on_window_event(move |event| {
        let editors = editor.state::<Editors>();
        match event {
            WindowEvent::CloseRequested { api, .. }
                if editors.unsaved.lock().unwrap().contains(&label) =>
            {
                api.prevent_close();
                ask_to_save(&editor);
            }
            WindowEvent::Destroyed => {
                editors.paths.lock().unwrap().remove(&label);
                editors.unsaved.lock().unwrap().remove(&label);
                let app = editor.app_handle();
                if editors.quitting.load(Ordering::Relaxed) && can_quit(app) {
                    app.exit(0);
                }
            }
            _ => {}
        }
    });
    Ok(())
}

/// Con Escape, o si el diálogo se va sin elegir nada, se sigue editando.
fn ask_to_save(window: &WebviewWindow) {
    let editors = window.state::<Editors>();
    if !editors.asking.lock().unwrap().insert(window.label().into()) {
        return;
    }
    let editor = window.clone();
    window
        .dialog()
        .message("Las anotaciones que no guardes se pierden.")
        .title("¿Guardar los cambios de esta captura?")
        .parent(window)
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            SAVE.into(),
            DISCARD.into(),
            "Seguir editando".into(),
        ))
        .show_with_result(move |answer| {
            let editors = editor.state::<Editors>();
            editors.asking.lock().unwrap().remove(editor.label());
            match answer {
                MessageDialogResult::Custom(chosen) if chosen == SAVE => {
                    let _ = editor.emit_to(editor.label(), "editor-save", ());
                }
                MessageDialogResult::Custom(chosen) if chosen == DISCARD => {
                    let _ = editor.destroy();
                }
                _ => editors.quitting.store(false, Ordering::Relaxed),
            }
        });
}

/// Si queda algo sin guardar, muestra esa captura y pregunta en vez de dejar salir.
pub fn can_quit(app: &AppHandle) -> bool {
    let editors = app.state::<Editors>();
    let pending = editors.unsaved.lock().unwrap().clone();
    let Some(window) = pending
        .iter()
        .find_map(|label| app.get_webview_window(label))
    else {
        return true;
    };
    editors.quitting.store(true, Ordering::Relaxed);
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    ask_to_save(&window);
    false
}

#[tauri::command]
pub fn editor_unsaved(window: WebviewWindow, editors: State<Editors>, unsaved: bool) {
    let mut all = editors.unsaved.lock().unwrap();
    if unsaved {
        all.insert(window.label().into());
    } else {
        all.remove(window.label());
    }
}

/// La respuesta a «Guardar y cerrar». Si no se pudo guardar, sigue abierta y ya no se sale.
#[tauri::command]
pub fn close_editor(
    window: WebviewWindow,
    editors: State<Editors>,
    saved: bool,
) -> Result<(), String> {
    if !saved {
        editors.quitting.store(false, Ordering::Relaxed);
        return Ok(());
    }
    window.destroy().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn editor_image(window: WebviewWindow, editors: State<Editors>) -> Result<Response, String> {
    let path = editors.paths.lock().unwrap().get(window.label()).cloned();
    let path = path.ok_or("Esta ventana no tiene una captura.")?;
    fs::read(&path)
        .map(Response::new)
        .map_err(|e| format!("No se pudo abrir {}: {e}", path.display()))
}

/// Copia y guarda el resultado como una captura más: la original no se toca.
#[tauri::command(async)]
pub fn save_edited(
    app: AppHandle,
    window: WebviewWindow,
    editors: State<Editors>,
    request: Request,
) -> Result<String, String> {
    let InvokeBody::Raw(png) = request.body() else {
        return Err("No llegó la imagen.".into());
    };
    let original = editors.paths.lock().unwrap().get(window.label()).cloned();
    let original = original.unwrap_or_default();
    let name = original.file_stem().unwrap_or_default().to_string_lossy();
    finish(
        store(&app, &decode(png)?, &format!("{name} editada")),
        Ok(()),
    )
}

fn decode(png: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory_with_format(png, ImageFormat::Png)
        .map(|image| image.to_rgba8())
        .map_err(|e| format!("No se pudo leer la imagen editada: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use xcap::image::Rgba;

    #[test]
    fn lee_el_png_con_su_transparencia_y_rechaza_otra_cosa() {
        let image = RgbaImage::from_fn(3, 2, |x, y| Rgba([x as u8 * 80, 7, 9, y as u8 * 255]));
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, ImageFormat::Png).unwrap();
        assert_eq!(decode(png.get_ref()).unwrap(), image);
        assert!(decode(b"no es una imagen").is_err());
        assert!(decode(&png.get_ref()[..20]).is_err());
    }
}
