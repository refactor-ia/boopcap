mod background;
mod bar;
mod camera;
mod capture;
mod editor;
mod gallery;
mod record;
mod settings;
mod shortcuts;
mod zone;

use tauri::WindowEvent;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(settings::Current::default())
        .manage(shortcuts::Shortcuts::default())
        .manage(capture::Captures::default())
        .manage(capture::LastCapture::default())
        .manage(editor::Editors::default())
        .manage(zone::Zone::default())
        .manage(record::Recorder::default())
        .manage(bar::Bar::default())
        .manage(camera::CurrentLook::default())
        .manage(camera::CurrentLut::default())
        .manage(camera::CurrentCamera::default())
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
            capture::thumbnail,
            capture::capture_monitor,
            capture::capture_window,
            settings::settings,
            settings::current_folder,
            settings::choose_folder,
            settings::reset_folder,
            settings::set_file_name,
            settings::set_bar_color,
            settings::preview_file_name,
            gallery::open_gallery,
            gallery::gallery_items,
            gallery::gallery_thumbnail,
            gallery::edit_from_gallery,
            gallery::reveal_from_gallery,
            editor::edit_last_capture,
            editor::editor_image,
            editor::save_edited,
            editor::editor_unsaved,
            editor::close_editor,
            camera::camera_visible,
            camera::show_camera,
            camera::camera_look,
            camera::set_camera_look,
            camera::set_camera_lut,
            camera::camera_lut,
            camera::list_cameras,
            camera::camera_device,
            camera::set_camera_device,
            camera::match_camera,
            camera::camera_opened,
            zone::capture_zone,
            zone::zone_image,
            zone::zone_event,
            background::open_main,
            shortcuts::shortcuts,
            shortcuts::listen_shortcuts,
            shortcuts::set_shortcut,
            record::list_microphones,
            record::start_recording,
            record::record_zone,
            record::stop_recording,
            record::toggle_pause,
            record::recording_progress,
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar Boopcap")
        .run(|app, event| {
            // Salir a mitad de una grabación la termina y la guarda.
            if let tauri::RunEvent::Exit = event {
                record::finish_on_exit(app);
            }
            // Clic en el ícono del Dock. No alcanza con mirar si hay ventanas: la cámara puede ser la
            // única.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                background::open(app);
            }
        });
}
