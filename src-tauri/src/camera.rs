//! La cámara en una burbuja. Es una ventana más de la pantalla: las grabaciones de pantalla y de
//! zona la toman porque está ahí.

use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    webview::{PermissionKind, PermissionResponse},
};

use crate::background::MAIN;

pub const TITLE: &str = "Cámara de Boopcap";
const LABEL: &str = "camera";
/// En unidades lógicas.
const SIZE: f64 = 220.0;
const MARGIN: f64 = 40.0;

#[tauri::command]
pub fn camera_visible(app: AppHandle) -> bool {
    app.get_webview_window(LABEL).is_some()
}

/// Es async porque crear una ventana desde un comando común traba la app en Windows.
#[tauri::command(async)]
pub fn show_camera(app: AppHandle, visible: bool) -> Result<(), String> {
    match (app.get_webview_window(LABEL), visible) {
        (None, true) => {
            open(&app).map_err(|e| format!("No se pudo mostrar la cámara: {e}"))?;
            #[cfg(target_os = "macos")]
            app.state::<crate::record::Recorder>()
                .camera_shown()
                .map_err(|e| format!("La cámara no va a salir en la grabación en curso: {e}"))?;
            Ok(())
        }
        (Some(window), false) => window
            .destroy()
            .map_err(|e| format!("No se pudo cerrar la cámara: {e}")),
        _ => Ok(()),
    }
}

fn open(app: &AppHandle) -> tauri::Result<()> {
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("camara".into()))
        .title(TITLE)
        .inner_size(SIZE, SIZE)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .accept_first_mouse(true)
        // Solo evita la pregunta de la página. El permiso del sistema se pide igual.
        .on_permission_request(|_, kind| match kind {
            PermissionKind::Camera => PermissionResponse::Allow,
            _ => PermissionResponse::Deny,
        });
    if let Some((x, y)) = corner(app) {
        builder = builder.position(x, y);
    }
    let window = builder.build()?;
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            let _ = handle.emit("camera-closed", ());
        }
    });
    #[cfg(target_os = "macos")]
    stay_visible(&window)?;
    Ok(())
}

/// Abajo a la izquierda de la pantalla donde está Boopcap.
fn corner(app: &AppHandle) -> Option<(f64, f64)> {
    let monitor = app.get_webview_window(MAIN)?.current_monitor().ok()??;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let position = area.position.to_logical::<f64>(scale);
    let size = area.size.to_logical::<f64>(scale);
    Some((
        position.x + MARGIN,
        position.y + size.height - SIZE - MARGIN,
    ))
}

/// Elegir una zona oculta la app: la cámara tiene que seguir ahí. También acompaña a los otros
/// escritorios.
#[cfg(target_os = "macos")]
fn stay_visible(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
    window.with_webview(|webview| {
        // SAFETY: Tauri ejecuta esto en el hilo principal y con la ventana viva.
        let window = unsafe { &*webview.ns_window().cast::<NSWindow>() };
        window.setCanHide(false);
        window.setCollectionBehavior(
            window.collectionBehavior()
                | NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
    })
}
