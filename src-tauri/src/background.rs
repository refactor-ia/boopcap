//! Lo que mantiene a Boopcap a mano sin su ventana: el ícono de la barra.

use std::{error::Error, thread};

use tauri::{
    App, AppHandle, Manager, Wry,
    menu::{MenuBuilder, MenuEvent, MenuItem, MenuItemBuilder},
    tray::{TrayIcon, TrayIconBuilder},
};
use tauri_plugin_global_shortcut::Builder;
#[cfg(target_os = "macos")]
use {objc2::MainThreadMarker, objc2_app_kit::NSApplication, std::sync::OnceLock};

use crate::{
    capture::Captures,
    editor,
    record::{self, Status},
    settings, shortcuts, zone,
};

pub const MAIN: &str = "main";

const PAUSE: &str = "Pausar grabación";

/// Lo que cambia en la barra mientras se graba.
struct Tray {
    icon: TrayIcon,
    pause: MenuItem<Wry>,
    stop: MenuItem<Wry>,
}

pub fn setup(app: &mut App) -> Result<(), Box<dyn Error>> {
    settings::load(app.handle());
    // Si una combinación está ocupada, Boopcap funciona igual y Preferencias lo avisa.
    app.handle().plugin(Builder::new().build())?;
    shortcuts::apply(app.handle());

    #[cfg(target_os = "macos")]
    if let Err(e) = ask_before_quit(app.handle()) {
        // La app anda igual: al salir no preguntaría por lo que falta guardar.
        eprintln!("No se pudo preguntar al salir: {e}");
    }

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

/// Cmd+Q, el menú del Dock y apagar la Mac no pasan por Tauri: sin esto cerrarían la app sin poder
/// preguntar por lo que falta guardar.
#[cfg(target_os = "macos")]
fn ask_before_quit(app: &AppHandle) -> Result<(), &'static str> {
    use objc2::{
        ffi::class_addMethod,
        runtime::{AnyObject, Imp, Sel},
        sel,
    };

    type ShouldTerminate = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize;
    static APP: OnceLock<AppHandle> = OnceLock::new();

    /// Los valores de `NSApplicationTerminateReply`: 1 deja salir y 0 no.
    extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &AnyObject) -> usize {
        APP.get().is_none_or(editor::can_quit).into()
    }

    let _ = APP.set(app.clone());
    let main = MainThreadMarker::new().ok_or("no es el hilo principal")?;
    let delegate = NSApplication::sharedApplication(main)
        .delegate()
        .ok_or("la app no tiene delegate")?;
    let class: *const _ = AsRef::<AnyObject>::as_ref(&*delegate).class();
    // SAFETY: la firma es la que documenta AppKit. Si el método ya existiera, no se reemplaza.
    let added = unsafe {
        class_addMethod(
            class.cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<ShouldTerminate, Imp>(should_terminate),
            c"Q@:@".as_ptr(),
        )
    };
    added
        .as_bool()
        .then_some(())
        .ok_or("ya había una pregunta al salir")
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
    shortcuts::apply(app);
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

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        "capture_zone" => zone::start(app),
        "stop_recording" => stop_recording(app),
        "toggle_pause" => toggle_pause(app),
        "open" => open(app),
        "quit" if editor::can_quit(app) => app.exit(0),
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

/// Para que la página se muestre si algo que empezó con un atajo necesita atención.
#[tauri::command(async)]
pub fn open_main(app: AppHandle) {
    open_after_capture(&app);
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
