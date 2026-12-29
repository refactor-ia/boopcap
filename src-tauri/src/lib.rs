mod capture;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            capture::list_sources,
            capture::capture_monitor,
            capture::capture_window,
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Boopcap");
}
