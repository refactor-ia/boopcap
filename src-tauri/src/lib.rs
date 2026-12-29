mod capture;
mod zone;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(zone::Zone::default())
        .invoke_handler(tauri::generate_handler![
            capture::list_sources,
            capture::capture_monitor,
            capture::capture_window,
            zone::capture_zone,
            zone::zone_image,
            zone::zone_event,
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Boopcap");
}
