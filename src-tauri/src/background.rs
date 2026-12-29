//! Lo que mantiene a Boopcap a mano sin su ventana: el atajo global y el ícono de la barra.

use std::error::Error;

use serde::Serialize;
use tauri::{
    App, AppHandle, Manager, State,
    menu::{MenuBuilder, MenuEvent},
    tray::TrayIconBuilder,
};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, ShortcutState};

use crate::{capture::Captures, zone};

pub const MAIN: &str = "main";

/// Se registra y se muestra con el mismo texto.
#[cfg(target_os = "macos")]
const SHORTCUT: &str = "Cmd+Shift+2";
#[cfg(not(target_os = "macos"))]
const SHORTCUT: &str = "Ctrl+Shift+2";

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
    // Sin atajo, Boopcap funciona igual: la página principal lo avisa.
    let available = register_shortcut(app)
        .inspect_err(|e| eprintln!("No se pudo registrar {SHORTCUT}: {e}"))
        .is_ok();
    app.manage(ShortcutStatus {
        keys: SHORTCUT,
        available,
    });

    let menu = MenuBuilder::new(app)
        .text("capture_zone", "Capturar zona")
        .text("open", "Abrir Boopcap")
        .separator()
        .text("quit", "Salir")
        .build()?;
    let icon = app.default_window_icon().ok_or("Falta el ícono.")?.clone();
    TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Boopcap")
        .menu(&menu)
        .on_menu_event(on_menu_event)
        .build(app)?;
    Ok(())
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
