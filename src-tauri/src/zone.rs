use std::{
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

use serde::Deserialize;
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    ipc::Response,
};
use xcap::{
    Monitor,
    image::{RgbaImage, imageops},
};

use crate::capture::{Capture, HIDE_DELAY, ensure_permission, store};

/// Si una página no carga, tampoco atiende Escape: pasado este tiempo se abandona la selección.
const LOAD_TIMEOUT: Duration = Duration::from_secs(10);

const LABEL_PREFIX: &str = "zone-";

/// Selección en curso. La consultan las ventanas que cubren cada pantalla.
#[derive(Default)]
pub struct Zone(Mutex<Option<Session>>);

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

#[derive(Debug, PartialEq)]
struct Rect {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// Devuelve `None` si la persona canceló.
#[tauri::command(async)]
pub fn capture_zone(
    app: AppHandle,
    webview: WebviewWindow,
    zone: State<Zone>,
) -> Result<Option<Capture>, String> {
    ensure_permission()?;
    webview.hide().map_err(|e| e.to_string())?;
    thread::sleep(HIDE_DELAY);
    let image = select(&app, &zone);
    // Pase lo que pase, se destapan las pantallas y vuelve la ventana.
    close_overlays(&app);
    *zone.0.lock().unwrap() = None;
    let shown = webview.show().and_then(|()| webview.set_focus());
    let capture = image?.map(|image| store(&app, &image)).transpose()?;
    shown.map_err(|e| e.to_string())?;
    Ok(capture)
}

/// Píxeles RGBA de la pantalla que cubre la ventana que llama.
#[tauri::command(async)]
pub fn zone_image(webview: WebviewWindow, zone: State<Zone>) -> Result<Response, String> {
    let images = zone.0.lock().unwrap().as_ref().map(|s| s.images.clone());
    let pixels = images
        .zip(overlay_index(&webview))
        .and_then(|(images, index)| Some(images.get(index)?.as_raw().clone()))
        .ok_or("No hay una selección de zona en curso.")?;
    Ok(Response::new(pixels))
}

#[tauri::command]
pub fn zone_event(webview: WebviewWindow, zone: State<Zone>, event: ZoneEvent) {
    if let (Some(session), Some(index)) = (&*zone.0.lock().unwrap(), overlay_index(&webview)) {
        // Si nadie escucha, la selección ya terminó.
        let _ = session.events.send((index, event));
    }
}

fn overlay_index(webview: &WebviewWindow) -> Option<usize> {
    webview.label().strip_prefix(LABEL_PREFIX)?.parse().ok()
}

fn select(app: &AppHandle, zone: &Zone) -> Result<Option<RgbaImage>, String> {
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
    *zone.0.lock().unwrap() = Some(Session {
        images: images.clone(),
        events: events.clone(),
    });
    let overlays = monitors
        .iter()
        .zip(images.iter())
        .enumerate()
        .map(|(index, (monitor, image))| open_overlay(app, index, monitor, image, &events))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("No se pudo abrir la selección de zona: {e}"))?;
    wait_selection(&overlays, &images, &received)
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
    cover_menu_bar(&overlay)?;
    Ok(overlay)
}

/// `always_on_top` queda por debajo de la barra de menú y del Dock.
#[cfg(target_os = "macos")]
fn cover_menu_bar(overlay: &WebviewWindow) -> tauri::Result<()> {
    use objc2_app_kit::{NSScreenSaverWindowLevel, NSWindow};
    overlay.with_webview(|webview| {
        // SAFETY: Tauri ejecuta esto en el hilo principal y con la ventana viva.
        let window = unsafe { &*webview.ns_window().cast::<NSWindow>() };
        window.setLevel(NSScreenSaverWindowLevel);
    })
}

fn wait_selection(
    overlays: &[WebviewWindow],
    images: &[RgbaImage],
    events: &Receiver<(usize, ZoneEvent)>,
) -> Result<Option<RgbaImage>, String> {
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
                    let zone = imageops::crop_imm(image, rect.x, rect.y, rect.width, rect.height);
                    return Ok(Some(zone.to_image()));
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
    fn ignora_un_arrastre_sin_ancho_o_sin_alto() {
        for end in [(10.0, 20.0), (10.0, 300.0), (300.0, 20.0)] {
            assert_eq!(to_pixels(&drag((10.0, 20.0), end), 2000, 1600), None);
        }
    }
}
