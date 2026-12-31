//! Atajos que funcionan desde cualquier app. Se eligen en Preferencias.

use std::{
    collections::HashSet,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::{
    background::{self, MAIN},
    capture::{self, front_window, mouse_monitor},
    editor, gallery,
    record::{self, Recorder},
    settings, zone,
};

struct Action {
    id: &'static str,
    label: &'static str,
    /// Las de siempre en Mac. En Windows, `Cmd` pasa a ser `Ctrl` o `Shift`.
    keys: &'static str,
    run: fn(&AppHandle),
}

pub const ZONE: &str = "capture_zone";
const STOP: &str = "stop";
const PAUSE: &str = "pause";

/// Los números del 3 al 6 con Cmd+Shift los usa macOS.
const ACTIONS: &[Action] = &[
    action(ZONE, "Capturar una zona", "Cmd+Shift+2", zone::start),
    action(
        "capture_screen",
        "Capturar la pantalla donde está el mouse",
        "Ctrl+Alt+Cmd+P",
        capture::capture_mouse_screen,
    ),
    action(
        "capture_window",
        "Capturar la ventana del frente",
        "Ctrl+Alt+Cmd+V",
        capture::capture_front_window,
    ),
    action(
        "repeat_zone",
        "Repetir la última zona",
        "Ctrl+Alt+Cmd+Z",
        zone::repeat,
    ),
    action(
        "edit",
        "Editar la última captura",
        "Ctrl+Alt+Cmd+E",
        |app| report(app, editor::edit_last_capture(app.clone(), app.state())),
    ),
    action(
        "record_screen",
        "Grabar la pantalla donde está el mouse, o detener",
        "Ctrl+Alt+Cmd+R",
        |app| {
            if app.state::<Recorder>().is_recording() {
                return record::finish(app, None);
            }
            let source = mouse_monitor(app).and_then(|m| m.id().map_err(|e| e.to_string()));
            record_source(app, "monitor", source);
        },
    ),
    action("record_zone", "Grabar una zona", "Ctrl+Alt+Cmd+A", |app| {
        ask_page(app, "record_zone")
    }),
    action(
        "record_window",
        "Grabar la ventana del frente",
        "Ctrl+Alt+Cmd+W",
        |app| {
            let source = front_window().and_then(|w| w.id().map_err(|e| e.to_string()));
            record_source(app, "window", source);
        },
    ),
    action(STOP, "Detener la grabación", "Cmd+Shift+1", |app| {
        record::finish(app, None)
    }),
    action(
        PAUSE,
        "Pausar o reanudar",
        "Cmd+Shift+9",
        record::pause_or_resume,
    ),
    action(
        "camera",
        "Prender o apagar la cámara",
        "Ctrl+Alt+Cmd+C",
        |app| ask_page(app, "camera"),
    ),
    action(
        "filter",
        "Filtro de cámara siguiente",
        "Ctrl+Alt+Cmd+F",
        |app| ask_page(app, "filter"),
    ),
    action(
        "shape",
        "Forma de cámara siguiente",
        "Ctrl+Alt+Cmd+S",
        |app| ask_page(app, "shape"),
    ),
    action(
        "size",
        "Tamaño de cámara siguiente",
        "Ctrl+Alt+Cmd+T",
        |app| ask_page(app, "size"),
    ),
    action(
        "microphone",
        "Micrófono sí o no, para la próxima grabación",
        "Ctrl+Alt+Cmd+M",
        |app| ask_page(app, "microphone"),
    ),
    action(
        "system",
        "Audio del sistema sí o no, para la próxima grabación",
        "Ctrl+Alt+Cmd+U",
        |app| ask_page(app, "system"),
    ),
    action("open", "Abrir Boopcap", "Ctrl+Alt+Cmd+B", background::open),
    action("gallery", "Abrir la galería", "Ctrl+Alt+Cmd+G", |app| {
        report(app, gallery::open_gallery(app.clone()))
    }),
];

const fn action(
    id: &'static str,
    label: &'static str,
    keys: &'static str,
    run: fn(&AppHandle),
) -> Action {
    Action {
        id,
        label,
        keys,
        run,
    }
}

#[derive(Serialize)]
pub struct Item {
    id: &'static str,
    label: &'static str,
    /// Vacío si está desactivado.
    keys: String,
    available: bool,
}

#[derive(Default)]
pub struct Shortcuts {
    /// Los que el sistema no dejó usar.
    failed: Mutex<HashSet<&'static str>>,
    /// Se está eligiendo una combinación: apretar una ya usada no tiene que dispararla.
    choosing: AtomicBool,
}

fn usual(action: &Action) -> String {
    usual_in(action.keys, cfg!(target_os = "macos"))
}

fn usual_in(keys: &str, mac: bool) -> String {
    if mac {
        keys.into()
    } else if keys.starts_with("Ctrl+Alt+Cmd") {
        keys.replace("Cmd", "Shift")
    } else {
        keys.replace("Cmd", "Ctrl")
    }
}

fn keys_of(app: &AppHandle, action: &Action) -> String {
    settings::shortcut(app, action.id).unwrap_or_else(|| usual(action))
}

/// Detener y pausar solo ocupan sus teclas mientras se graba, y ahí no se apagan nunca.
fn wanted(app: &AppHandle, action: &Action) -> bool {
    if [STOP, PAUSE].contains(&action.id) {
        app.state::<Recorder>().is_recording()
    } else {
        !app.state::<Shortcuts>().choosing.load(Ordering::Relaxed)
    }
}

/// Deja registrados los que corresponden ahora y espera a que termine. No va en el hilo principal.
fn sync(app: &AppHandle) {
    let (done, wait) = mpsc::channel();
    let handle = app.clone();
    let queued = app.run_on_main_thread(move || {
        apply(&handle);
        let _ = done.send(());
    });
    if queued.is_ok() {
        let _ = wait.recv();
    }
}

/// Va en el hilo principal: registrar un atajo desde otro lo espera, y con el candado tomado los
/// dos podrían quedar esperándose.
pub fn apply(app: &AppHandle) {
    let state = app.state::<Shortcuts>();
    let mut failed = state.failed.lock().unwrap();
    for action in ACTIONS {
        let keys = keys_of(app, action);
        if keys.is_empty() {
            failed.remove(action.id);
            continue;
        }
        if !wanted(app, action) {
            let _ = app.global_shortcut().unregister(keys.as_str());
        } else if app.global_shortcut().is_registered(keys.as_str()) {
            failed.remove(action.id);
        } else if let Err(e) = register(app, action, &keys) {
            eprintln!("No se pudo registrar {keys}: {e}");
            failed.insert(action.id);
        } else {
            failed.remove(action.id);
        }
    }
}

fn register(app: &AppHandle, action: &'static Action, keys: &str) -> Result<(), String> {
    app.global_shortcut()
        .on_shortcut(keys, move |app, _, event| {
            if event.state == ShortcutState::Pressed {
                let app = app.clone();
                // Capturar o cerrar un video lleva un momento: no puede frenar a la app.
                thread::spawn(move || (action.run)(&app));
            }
        })
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn shortcuts(app: AppHandle, state: State<Shortcuts>) -> Vec<Item> {
    let failed = state.failed.lock().unwrap();
    ACTIONS
        .iter()
        .map(|action| Item {
            id: action.id,
            label: action.label,
            keys: keys_of(&app, action),
            available: !failed.contains(action.id),
        })
        .collect()
}

/// Mientras se elige una combinación, apretarla no tiene que hacer nada.
#[tauri::command(async)]
pub fn listen_shortcuts(app: AppHandle, state: State<Shortcuts>, active: bool) {
    state.choosing.store(!active, Ordering::Relaxed);
    sync(&app);
}

/// Con `keys` vacío lo desactiva; sin `keys`, vuelve al de siempre.
#[tauri::command(async)]
pub fn set_shortcut(
    app: AppHandle,
    state: State<Shortcuts>,
    id: String,
    keys: Option<String>,
) -> Result<(), String> {
    let action = ACTIONS
        .iter()
        .find(|action| action.id == id)
        .ok_or("Esa acción no existe.")?;
    let before = keys_of(&app, action);
    let next = keys.clone().unwrap_or_else(|| usual(action));
    if !next.is_empty() {
        let parsed = parse(&next)?;
        let taken = ACTIONS.iter().find(|other| {
            other.id != action.id && parse(&keys_of(&app, other)).is_ok_and(|k| k == parsed)
        });
        if let Some(other) = taken {
            return Err(format!("Ya lo usa «{}».", other.label));
        }
        // Se prueba antes de guardarlo.
        let _ = app.global_shortcut().unregister(parsed);
        register(&app, action, &next)
            .map_err(|_| "Esa combinación no está disponible: puede que la use otra app.")?;
        let _ = app.global_shortcut().unregister(parsed);
        state.failed.lock().unwrap().remove(action.id);
    }
    let _ = app.global_shortcut().unregister(before.as_str());
    let saved = settings::set_shortcut(&app, action.id, keys);
    sync(&app);
    let _ = app.emit_to(MAIN, "shortcuts-changed", ());
    saved
}

fn parse(keys: &str) -> Result<Shortcut, String> {
    let shortcut: Shortcut = keys
        .parse()
        .map_err(|_| "Esa tecla no se puede usar.".to_string())?;
    // Una letra sola dejaría de escribirse en todas las apps. Las F sirven solas, y son las que
    // un Stream Deck puede mandar sin chocar con nada.
    let function = keys
        .rsplit('+')
        .next()
        .and_then(|key| key.strip_prefix(['F', 'f']))
        .is_some_and(|n| n.parse::<u8>().is_ok());
    let modifiers = shortcut.mods;
    if function || !(modifiers - tauri_plugin_global_shortcut::Modifiers::SHIFT).is_empty() {
        Ok(shortcut)
    } else {
        Err("Sumale Cmd, Ctrl u Opción.".into())
    }
}

#[derive(Clone, Serialize)]
struct Request {
    action: &'static str,
    source: Option<(&'static str, u32)>,
}

/// La página principal sabe el estilo de la cámara y qué sonido se graba, aunque esté oculta.
fn ask_page(app: &AppHandle, action: &'static str) {
    let source = None;
    let _ = app.emit_to(MAIN, "shortcut", Request { action, source });
}

fn record_source(app: &AppHandle, kind: &'static str, id: Result<u32, String>) {
    match id {
        Ok(id) => {
            let source = Some((kind, id));
            let action = "record";
            let _ = app.emit_to(MAIN, "shortcut", Request { action, source });
        }
        Err(e) => report(app, Err(e)),
    }
}

/// Un error sin ventana a la vista no lo vería nadie.
fn report(app: &AppHandle, result: Result<(), String>) {
    if let Err(e) = result {
        background::open_after_capture(app);
        let _ = app.emit_to(MAIN, "zone-result", Err::<Option<String>, _>(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_de_siempre_son_validos_y_no_se_repiten() {
        for mac in [true, false] {
            let mut seen = HashSet::new();
            for action in ACTIONS {
                let shortcut = parse(&usual_in(action.keys, mac)).expect(action.id);
                assert!(seen.insert(shortcut.id()), "{} repetido", action.id);
            }
        }
        assert_eq!(usual_in("Cmd+Shift+2", false), "Ctrl+Shift+2");
        assert_eq!(usual_in("Ctrl+Alt+Cmd+P", false), "Ctrl+Alt+Shift+P");
    }

    #[test]
    fn pide_un_modificador_salvo_en_las_teclas_f() {
        for good in ["Cmd+K", "Ctrl+Alt+1", "F13", "Shift+F18", "Cmd+Shift+Up"] {
            assert!(parse(good).is_ok(), "{good}");
        }
        for wrong in ["K", "Shift+K", "", "Cmd", "Cmd+Ñ", "hola"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }
}
