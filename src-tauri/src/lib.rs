mod background;
mod capture;
mod zone;

use tauri::WindowEvent;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(capture::Captures::default())
        .manage(zone::Zone::default())
        .setup(background::setup)
        .on_window_event(|window, event| {
            // Cerrar la ventana principal no cierra la app: sigue en la barra.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == background::MAIN
                && window.hide().is_ok()
            {
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            capture::list_sources,
            capture::capture_monitor,
            capture::capture_window,
            zone::capture_zone,
            zone::zone_image,
            zone::zone_event,
            background::shortcut_status,
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar Boopcap")
        .run(|_app, _event| {
            // Clic en el ícono del Dock.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = _event
            {
                background::open(_app);
            }
        });
}
