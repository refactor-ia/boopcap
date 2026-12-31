//! Lo que mantiene a Boopcap a mano sin su ventana: el atajo global y el ícono de la barra.

use std::{error::Error, thread};

use serde::Serialize;
use tauri::{
    App, AppHandle, Manager, State, Wry,
    menu::{MenuBuilder, MenuEvent, MenuItem, MenuItemBuilder},
    tray::{TrayIcon, TrayIconBuilder},
};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, ShortcutState};

use crate::{
    capture::Captures,
    record::{self, Status},
    settings, zone,
};

pub const MAIN: &str = "main";

/// Se registra y se muestra con el mismo texto.
#[cfg(target_os = "macos")]
const SHORTCUT: &str = "Cmd+Shift+2";
#[cfg(not(target_os = "macos"))]
const SHORTCUT: &str = "Ctrl+Shift+2";

/// Detiene la grabación. Solo se registra mientras se graba.
#[cfg(target_os = "macos")]
const STOP_SHORTCUT: &str = "Cmd+Shift+1";
#[cfg(not(target_os = "macos"))]
const STOP_SHORTCUT: &str = "Ctrl+Shift+1";

/// Pausa y reanuda. También solo mientras se graba. Los números del 3 al 6 los usa macOS.
#[cfg(target_os = "macos")]
const PAUSE_SHORTCUT: &str = "Cmd+Shift+9";
#[cfg(not(target_os = "macos"))]
const PAUSE_SHORTCUT: &str = "Ctrl+Shift+9";

const PAUSE: &str = "Pausar grabación";

/// Lo que cambia en la barra mientras se graba.
struct Tray {
    icon: TrayIcon,
    pause: MenuItem<Wry>,
    stop: MenuItem<Wry>,
}

#[derive(Clone, Copy, Serialize)]
pub struct ShortcutStatus {
    keys: &'static str,
    available: bool,
}

#[tauri::command]
pub fn shortcut_status(status: State<ShortcutStatus>) -> ShortcutStatus {
    *status
}

pub fn setup(app: &mut App) -> Result<(), Box<dyn Error>> {
    settings::load(app.handle());
    // Sin atajo, Boopcap funciona igual: la página principal lo avisa.
    let available = register_shortcut(app)
        .inspect_err(|e| eprintln!("No se pudo registrar {SHORTCUT}: {e}"))
        .is_ok();
    app.manage(ShortcutStatus {
        keys: SHORTCUT,
        available,
    });

    let pause = MenuItemBuilder::with_id("toggle_pause", PAUSE)
        .enabled(false)
        .build(app)?;
    let stop = MenuItemBuilder::with_id("stop_recording", "Detener grabación")
        .enabled(false)
        .build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&pause)
        .item(&stop)
        .separator()
        .text("capture_zone", "Capturar zona")
        .text("open", "Abrir Boopcap")
        .separator()
        .text("quit", "Salir")
        .build()?;
    let icon = app.default_window_icon().ok_or("Falta el ícono.")?.clone();
    let icon = TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Boopcap")
        .menu(&menu)
        .on_menu_event(on_menu_event)
        .build(app)?;
    app.manage(Tray { icon, pause, stop });
    Ok(())
}

/// Actualiza el ícono y el atajo. Corre en el hilo principal y lee el estado ahí, así dos cambios
/// seguidos no se pisan.
pub fn update_recording(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let progress = handle.state::<record::Recorder>().progress();
        show_recording(&handle, progress.status);
    });
}

/// Aviso visible mientras se graba, aunque la ventana esté cerrada.
fn show_recording(app: &AppHandle, status: Status) {
    let recording = status != Status::Idle;
    let paused = status == Status::Paused;
    if let Some(tray) = app.try_state::<Tray>() {
        let _ = tray.stop.set_enabled(recording);
        let _ = tray.pause.set_enabled(recording);
        let _ = tray
            .pause
            .set_text(if paused { "Reanudar grabación" } else { PAUSE });
        // En Windows el ícono no lleva texto al lado.
        let _ = tray.icon.set_title(match status {
            Status::Idle => None,
            Status::Recording => Some("● Grabando"),
            Status::Paused => Some("En pausa"),
        });
        let _ = tray.icon.set_tooltip(Some(match status {
            Status::Idle => "Boopcap",
            Status::Recording => "Boopcap está grabando",
            Status::Paused => "Grabación en pausa",
        }));
    }
    use_shortcut(app, STOP_SHORTCUT, recording, stop_recording);
    use_shortcut(app, PAUSE_SHORTCUT, recording, toggle_pause);
}

fn use_shortcut(app: &AppHandle, keys: &'static str, active: bool, action: fn(&AppHandle)) {
    let shortcuts = app.global_shortcut();
    if shortcuts.is_registered(keys) == active {
        return;
    }
    let changed = if active {
        shortcuts.on_shortcut(keys, move |app, _, event| {
            if event.state == ShortcutState::Pressed {
                action(app);
            }
        })
    } else {
        shortcuts.unregister(keys)
    };
    // Sin atajo se hace igual desde la app o el ícono.
    if let Err(e) = changed {
        eprintln!("No se pudo cambiar {keys}: {e}");
    }
}

fn toggle_pause(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || record::pause_or_resume(&app));
}

/// Cerrar el video lleva un momento: no puede frenar a la app.
fn stop_recording(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || record::finish(&app, None));
}

fn register_shortcut(app: &App) -> Result<(), Box<dyn Error>> {
    app.handle().plugin(Builder::new().build())?;
    app.global_shortcut()
        .on_shortcut(SHORTCUT, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                zone::start(app);
            }
        })?;
    Ok(())
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "capture_zone" => zone::start(app),
        "stop_recording" => stop_recording(app),
        "toggle_pause" => toggle_pause(app),
        "open" => open(app),
        "quit" => app.exit(0),
        _ => {}
    }
}

/// Durante una captura no hace nada: la ventana saldría en la imagen o le sacaría el foco,
/// y con él Escape, a la selección de zona.
pub fn open(app: &AppHandle) {
    if let Some(_turn) = app.state::<Captures>().start() {
        let _ = show_main(app);
    }
}

/// Igual que `open`, pero si hay una captura espera a que termine. No va en el hilo principal: una
/// elección de zona lo necesita para terminar.
pub fn open_after_capture(app: &AppHandle) {
    let captures = app.state::<Captures>();
    let _turn = captures.wait();
    let _ = show_main(app);
}

pub fn show_main(app: &AppHandle) -> tauri::Result<()> {
    // Con la app oculta, macOS no le da el foco a la ventana.
    #[cfg(target_os = "macos")]
    app.show()?;
    if let Some(main) = app.get_webview_window(MAIN) {
        main.unminimize()?;
        main.show()?;
        main.set_focus()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

    #[test]
    fn el_atajo_es_el_de_cada_sistema() {
        let modifier = if cfg!(target_os = "macos") {
            Modifiers::SUPER
        } else {
            Modifiers::CONTROL
        };
        assert_eq!(
            SHORTCUT.parse::<Shortcut>().unwrap(),
            Shortcut::new(Some(modifier | Modifiers::SHIFT), Code::Digit2)
        );
    }
}
