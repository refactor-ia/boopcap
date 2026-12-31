use std::{
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent, ipc::Response,
};
use xcap::{
    Monitor,
    image::{RgbaImage, imageops},
};

use crate::{
    background::{MAIN, show_main},
    capture::{
        BUSY, Captures, HIDE_DELAY, ensure_permission, finish, from_shortcut, monitor_image,
        needs_notice, store_capture,
    },
    settings::Subject,
};

/// Si una página no carga, tampoco atiende Escape: pasado este tiempo se abandona la selección.
const LOAD_TIMEOUT: Duration = Duration::from_secs(10);

/// Si la app sale del Dock enseguida de haber vuelto, macOS puede dejar íconos repetidos.
/// tao y Electron esperan lo mismo.
const DOCK_INTERVAL: Duration = Duration::from_secs(1);

/// Un arrastre menor en ambos sentidos es un clic con temblor. En unidades de la página.
const MIN_DRAG: f64 = 4.0;

const LABEL_PREFIX: &str = "zone-";

/// Selección en curso. La consultan las ventanas que cubren cada pantalla.
#[derive(Default)]
pub struct Zone {
    session: Mutex<Option<Session>>,
    /// Última vez que la app volvió al Dock. Solo cambia en macOS.
    dock_shown: Mutex<Option<Instant>>,
    /// La última zona capturada, para repetirla. Dura hasta cerrar la app.
    last: Mutex<Option<(u32, Rect)>>,
}

struct Session {
    /// Una imagen por pantalla, tomada antes de oscurecerla.
    images: Arc<Vec<RgbaImage>>,
    events: Sender<(usize, ZoneEvent)>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ZoneEvent {
    Ready,
    Selected { selection: Selection },
    Cancelled,
    Failed { message: String },
}

/// Arrastre del mouse, en las unidades de la página que cubre la pantalla.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    start_x: f64,
    start_y: f64,
    end_x: f64,
    end_y: f64,
    view_width: f64,
    view_height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Lo que se eligió: la imagen congelada y de dónde salió.
struct Picked {
    image: RgbaImage,
    monitor: u32,
    rect: Rect,
}

/// Devuelve el aviso para mostrar, o `None` si la persona canceló.
#[tauri::command(async)]
pub fn capture_zone(app: AppHandle, captures: State<Captures>) -> Result<Option<String>, String> {
    let _turn = captures.start().ok_or(BUSY)?;
    capture(&app)
}

/// Empieza desde el atajo o el ícono. La página principal recibe el resultado como evento.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let captures = app.state::<Captures>();
        let Some(_turn) = captures.start() else {
            return;
        };
        let _ = app.emit_to(MAIN, "zone-result", capture(&app));
    });
}

fn capture(app: &AppHandle) -> Result<Option<String>, String> {
    let (picked, restored, mut shown) = pick(app)?;
    let Some(Picked {
        image,
        monitor,
        rect,
    }) = picked
    else {
        return shown.map(|()| None).map_err(|e| e.to_string());
    };
    *app.state::<Zone>().last.lock().unwrap() = Some((monitor, rect));
    let saved = store_capture(app, &image, &Subject::zone());
    if !restored && needs_notice(&saved) {
        shown = show_main(app);
    }
    finish(saved, shown).map(Some)
}

/// Captura de nuevo la última zona, sin elegirla. Si todavía no hay una, se elige.
pub fn repeat(app: &AppHandle) {
    let last = *app.state::<Zone>().last.lock().unwrap();
    let Some((monitor, rect)) = last else {
        return start(app);
    };
    from_shortcut(app, true, || {
        let image = monitor_image(monitor)?;
        let fits = rect.x + rect.width <= image.width() && rect.y + rect.height <= image.height();
        if !fits {
            return Err("La pantalla cambió: elegí la zona de nuevo.".into());
        }
        let part = imageops::crop_imm(&image, rect.x, rect.y, rect.width, rect.height).to_image();
        Ok((part, Subject::zone()))
    });
}

/// Deja elegir una zona para grabarla. Devuelve la pantalla y el recorte en píxeles.
pub fn pick_region(app: &AppHandle) -> Result<Option<(u32, Rect)>, String> {
    let captures = app.state::<Captures>();
    let _turn = captures.start().ok_or(BUSY)?;
    let (picked, _, shown) = pick(app)?;
    shown.map_err(|e| e.to_string())?;
    Ok(picked.map(|p| (p.monitor, p.rect)))
}

/// Devuelve lo elegido, si la ventana principal volvió y si hubo un error al mostrarla.
fn pick(app: &AppHandle) -> Result<(Option<Picked>, bool, tauri::Result<()>), String> {
    if let Err(error) = ensure_permission() {
        let _ = show_main(app);
        return Err(error);
    }
    let main = app
        .get_webview_window(MAIN)
        .ok_or("No se encontró la ventana de Boopcap.")?;
    let zone = app.state::<Zone>();
    // Minimizada no estorba, y ocultarla la sacaría del Dock o de la barra de tareas.
    let minimized = main.is_minimized().map_err(|e| e.to_string())?;
    let was_visible = !minimized && main.is_visible().map_err(|e| e.to_string())?;

    let picked = select_without(&main, minimized, app, &zone);
    // Pase lo que pase, se destapan las pantallas.
    close_overlays(app);
    *zone.session.lock().unwrap() = None;
    #[cfg(target_os = "macos")]
    leave_other_spaces(app, &zone);

    let restored = restores_window(was_visible, picked.is_err());
    let shown = if restored { show_main(app) } else { Ok(()) };
    Ok((picked?, restored, shown))
}

/// Si estaba oculta, la ventana solo aparece si hay algo que avisar.
fn restores_window(was_visible: bool, failed: bool) -> bool {
    was_visible || failed
}

/// Espera a que la ventana se oculte y, si hace falta, a que la app pueda volver a salir del Dock.
fn hide_delay(since_dock_shown: Option<Duration>) -> Duration {
    since_dock_shown.map_or(HIDE_DELAY, |elapsed| {
        HIDE_DELAY.max(DOCK_INTERVAL.saturating_sub(elapsed))
    })
}

fn select_without(
    main: &WebviewWindow,
    minimized: bool,
    app: &AppHandle,
    zone: &Zone,
) -> Result<Option<Picked>, String> {
    if !minimized {
        main.hide().map_err(|e| e.to_string())?;
    }
    let dock_shown = *zone.dock_shown.lock().unwrap();
    thread::sleep(hide_delay(dock_shown.map(|shown| shown.elapsed())));
    select(app, zone)
}

/// Píxeles RGBA de la pantalla que cubre la ventana que llama.
#[tauri::command(async)]
pub fn zone_image(webview: WebviewWindow, zone: State<Zone>) -> Result<Response, String> {
    let images = zone
        .session
        .lock()
        .unwrap()
        .as_ref()
        .map(|s| s.images.clone());
    let pixels = images
        .zip(overlay_index(&webview))
        .and_then(|(images, index)| Some(images.get(index)?.as_raw().clone()))
        .ok_or("No hay una selección de zona en curso.")?;
    Ok(Response::new(pixels))
}

#[tauri::command]
pub fn zone_event(webview: WebviewWindow, zone: State<Zone>, event: ZoneEvent) {
    if let (Some(session), Some(index)) = (&*zone.session.lock().unwrap(), overlay_index(&webview))
    {
        // Si nadie escucha, la selección ya terminó.
        let _ = session.events.send((index, event));
    }
}

fn overlay_index(webview: &WebviewWindow) -> Option<usize> {
    webview.label().strip_prefix(LABEL_PREFIX)?.parse().ok()
}

fn select(app: &AppHandle, zone: &Zone) -> Result<Option<Picked>, String> {
    let monitors =
        Monitor::all().map_err(|e| format!("No se pudieron listar las pantallas: {e}"))?;
    if monitors.is_empty() {
        return Err("No se encontró ninguna pantalla.".into());
    }
    let images = monitors
        .iter()
        .map(Monitor::capture_image)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("No se pudo capturar la pantalla: {e}"))?;
    let images = Arc::new(images);
    let (events, received) = channel();
    *zone.session.lock().unwrap() = Some(Session {
        images: images.clone(),
        events: events.clone(),
    });
    // macOS no deja que una app con ícono en el Dock ponga ventanas comunes sobre otra en pantalla
    // completa. Se lo saca mientras dura la selección; `leave_other_spaces` lo devuelve.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory)
        .map_err(|e| format!("No se pudo abrir la selección de zona: {e}"))?;
    let overlays = monitors
        .iter()
        .zip(images.iter())
        .enumerate()
        .map(|(index, (monitor, image))| open_overlay(app, index, monitor, image, &events))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("No se pudo abrir la selección de zona: {e}"))?;
    let Some((index, rect)) = wait_selection(&overlays, &images, &received)? else {
        return Ok(None);
    };
    let image = imageops::crop_imm(&images[index], rect.x, rect.y, rect.width, rect.height);
    Ok(Some(Picked {
        image: image.to_image(),
        monitor: monitors[index].id().map_err(|e| e.to_string())?,
        rect,
    }))
}

/// La ventana nace oculta: se muestra cuando su página ya dibujó la pantalla.
fn open_overlay(
    app: &AppHandle,
    index: usize,
    monitor: &Monitor,
    image: &RgbaImage,
    events: &Sender<(usize, ZoneEvent)>,
) -> Result<WebviewWindow, Box<dyn std::error::Error>> {
    // Tauri recibe unidades lógicas. xcap ya las da así en macOS; en Windows da píxeles.
    #[cfg(target_os = "macos")]
    let scale = 1.0;
    #[cfg(not(target_os = "macos"))]
    let scale = f64::from(monitor.scale_factor()?);

    let url = format!("zona?width={}", image.width());
    let overlay = WebviewWindowBuilder::new(
        app,
        format!("{LABEL_PREFIX}{index}"),
        WebviewUrl::App(url.into()),
    )
    .title("Boopcap")
    .position(
        f64::from(monitor.x()?) / scale,
        f64::from(monitor.y()?) / scale,
    )
    .inner_size(
        f64::from(monitor.width()?) / scale,
        f64::from(monitor.height()?) / scale,
    )
    .decorations(false)
    .shadow(false)
    .resizable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    // Sin esto, en macOS el primer clic en otra pantalla solo activa la ventana.
    .accept_first_mouse(true)
    .visible(false)
    .build()?;

    // Cerrarla por fuera (Alt+F4, por ejemplo) equivale a cancelar.
    let events = events.clone();
    overlay.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            let _ = events.send((index, ZoneEvent::Cancelled));
        }
    });

    #[cfg(target_os = "macos")]
    cover_screen(&overlay)?;
    Ok(overlay)
}

/// Ocultar la app le devuelve el foco a la que se estaba usando. Va antes de recuperar el Dock:
/// volver con la app activa puede dejar la barra de menú sin responder.
#[cfg(target_os = "macos")]
fn leave_other_spaces(app: &AppHandle, zone: &Zone) {
    let _ = app.hide();
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    *zone.dock_shown.lock().unwrap() = Some(Instant::now());
}

/// `always_on_top` queda por debajo de la barra de menú y del Dock, y solo en el escritorio propio.
#[cfg(target_os = "macos")]
fn cover_screen(overlay: &WebviewWindow) -> tauri::Result<()> {
    use objc2_app_kit::{NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior};
    overlay.with_webview(|webview| {
        // SAFETY: Tauri ejecuta esto en el hilo principal y con la ventana viva.
        let window = unsafe { &*webview.ns_window().cast::<NSWindow>() };
        window.setLevel(NSScreenSaverWindowLevel);
        window.setCollectionBehavior(
            window.collectionBehavior()
                | NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        // Al salir del Dock, macOS puede ocultar las ventanas de la app.
        window.setCanHide(false);
    })
}

fn wait_selection(
    overlays: &[WebviewWindow],
    images: &[RgbaImage],
    events: &Receiver<(usize, ZoneEvent)>,
) -> Result<Option<(usize, Rect)>, String> {
    let mut loading = overlays.len();
    loop {
        let (index, event) = if loading > 0 {
            events
                .recv_timeout(LOAD_TIMEOUT)
                .map_err(|_| "La selección de zona tardó demasiado en abrir. Probá de nuevo.")?
        } else {
            events.recv().map_err(|e| e.to_string())?
        };
        match event {
            ZoneEvent::Ready => {
                loading = loading.saturating_sub(1);
                if loading == 0 {
                    show_overlays(overlays)
                        .map_err(|e| format!("No se pudo abrir la selección de zona: {e}"))?;
                }
            }
            ZoneEvent::Selected { selection } => {
                let image = &images[index];
                // Un clic sin arrastre no elige nada: la selección sigue abierta.
                if let Some(rect) = to_pixels(&selection, image.width(), image.height()) {
                    return Ok(Some((index, rect)));
                }
            }
            ZoneEvent::Cancelled => return Ok(None),
            ZoneEvent::Failed { message } => {
                return Err(format!("No se pudo abrir la selección de zona: {message}"));
            }
        }
    }
}

fn show_overlays(overlays: &[WebviewWindow]) -> tauri::Result<()> {
    // Con la app oculta, macOS no les da el foco.
    #[cfg(target_os = "macos")]
    overlays[0].app_handle().show()?;
    for overlay in overlays {
        overlay.show()?;
    }
    // Una tiene que tener el foco para recibir Escape.
    overlays[0].set_focus()
}

fn close_overlays(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with(LABEL_PREFIX) && window.destroy().is_err() {
            let _ = window.hide();
        }
    }
}

/// Usa la proporción entre la imagen y la página, así no depende de las unidades de cada sistema.
fn to_pixels(selection: &Selection, image_width: u32, image_height: u32) -> Option<Rect> {
    let too_short = |start: f64, end: f64| (end - start).abs() < MIN_DRAG;
    if too_short(selection.start_x, selection.end_x)
        && too_short(selection.start_y, selection.end_y)
    {
        return None;
    }
    let edge = |value: f64, view: f64, pixels: u32| {
        ((value / view).clamp(0.0, 1.0) * f64::from(pixels)).round() as u32
    };
    let x1 = edge(selection.start_x, selection.view_width, image_width);
    let x2 = edge(selection.end_x, selection.view_width, image_width);
    let y1 = edge(selection.start_y, selection.view_height, image_height);
    let y2 = edge(selection.end_y, selection.view_height, image_height);
    let rect = Rect {
        x: x1.min(x2),
        y: y1.min(y2),
        width: x1.abs_diff(x2),
        height: y1.abs_diff(y2),
    };
    (rect.width > 0 && rect.height > 0).then_some(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arrastre sobre una página de 1000 × 800.
    fn drag(start: (f64, f64), end: (f64, f64)) -> Selection {
        Selection {
            start_x: start.0,
            start_y: start.1,
            end_x: end.0,
            end_y: end.1,
            view_width: 1000.0,
            view_height: 800.0,
        }
    }

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Option<Rect> {
        Some(Rect {
            x,
            y,
            width,
            height,
        })
    }

    #[test]
    fn la_ventana_vuelve_si_estaba_visible_o_si_hay_un_error() {
        assert!(restores_window(true, false));
        assert!(restores_window(true, true));
        assert!(restores_window(false, true));
        assert!(!restores_window(false, false));
    }

    #[test]
    fn espera_antes_de_volver_a_salir_del_dock() {
        assert_eq!(hide_delay(None), HIDE_DELAY);
        assert_eq!(hide_delay(Some(Duration::ZERO)), DOCK_INTERVAL);
        assert_eq!(
            hide_delay(Some(Duration::from_millis(400))),
            Duration::from_millis(600)
        );
        assert_eq!(hide_delay(Some(Duration::from_millis(900))), HIDE_DELAY);
        assert_eq!(hide_delay(Some(Duration::from_secs(60))), HIDE_DELAY);
    }

    #[test]
    fn convierte_segun_la_escala() {
        let selection = drag((10.0, 20.0), (111.0, 220.0));
        assert_eq!(to_pixels(&selection, 1000, 800), rect(10, 20, 101, 200));
        assert_eq!(to_pixels(&selection, 2000, 1600), rect(20, 40, 202, 400));
        // 111 × 1,5 = 166,5: el borde se redondea al píxel más cercano.
        assert_eq!(to_pixels(&selection, 1500, 1200), rect(15, 30, 152, 300));
    }

    #[test]
    fn acepta_cualquier_direccion() {
        let expected = rect(20, 40, 200, 400);
        for (start, end) in [
            ((10.0, 20.0), (110.0, 220.0)),
            ((110.0, 220.0), (10.0, 20.0)),
            ((110.0, 20.0), (10.0, 220.0)),
            ((10.0, 220.0), (110.0, 20.0)),
        ] {
            assert_eq!(to_pixels(&drag(start, end), 2000, 1600), expected);
        }
    }

    #[test]
    fn no_sale_de_la_pantalla() {
        assert_eq!(
            to_pixels(&drag((900.0, 700.0), (1500.0, 900.0)), 2000, 1600),
            rect(1800, 1400, 200, 200)
        );
        assert_eq!(
            to_pixels(&drag((100.0, 50.0), (-300.0, -1.0)), 2000, 1600),
            rect(0, 0, 200, 100)
        );
    }

    #[test]
    fn entiende_los_mensajes_de_la_pagina() {
        let selected = r#"{"type":"selected","selection":{"startX":1,"startY":2,"endX":3,"endY":4,"viewWidth":1000,"viewHeight":800}}"#;
        assert_eq!(
            serde_json::from_str::<ZoneEvent>(selected).unwrap(),
            ZoneEvent::Selected {
                selection: drag((1.0, 2.0), (3.0, 4.0))
            }
        );
        for (json, event) in [
            (r#"{"type":"ready"}"#, ZoneEvent::Ready),
            (r#"{"type":"cancelled"}"#, ZoneEvent::Cancelled),
        ] {
            assert_eq!(serde_json::from_str::<ZoneEvent>(json).unwrap(), event);
        }
    }

    #[test]
    fn ignora_un_clic_con_temblor() {
        for end in [(11.0, 21.0), (13.9, 16.1)] {
            assert_eq!(to_pixels(&drag((10.0, 20.0), end), 2000, 1600), None);
        }
        // Una franja fina pero larga sí es una zona elegida.
        assert_eq!(
            to_pixels(&drag((10.0, 20.0), (300.0, 21.0)), 2000, 1600),
            rect(20, 40, 580, 2)
        );
        assert_eq!(
            to_pixels(&drag((10.0, 20.0), (14.0, 20.5)), 2000, 1600),
            rect(20, 40, 8, 1)
        );
    }

    #[test]
    fn ignora_un_arrastre_sin_ancho_o_sin_alto() {
        for end in [(10.0, 20.0), (10.0, 300.0), (300.0, 20.0)] {
            assert_eq!(to_pixels(&drag((10.0, 20.0), end), 2000, 1600), None);
        }
    }
}
