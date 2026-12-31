//! La cámara en una burbuja. Es una ventana más de la pantalla: las grabaciones de pantalla y de
//! zona la toman porque está ahí.

use std::{error::Error, sync::Mutex};

use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use tauri::LogicalPosition;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
    ipc::{InvokeBody, Request, Response},
    webview::{PermissionKind, PermissionResponse},
};

use crate::{
    background::MAIN,
    record::{Recorder, Source},
    zone::Rect,
};

pub const TITLE: &str = "Cámara de Boopcap";
const LABEL: &str = "camera";
/// En unidades lógicas.
const MARGIN: f64 = 40.0;
/// Lugar para el brillo alrededor de la cámara.
const GLOW: f64 = 24.0;

/// Cómo se ve la cámara. Lo elige y lo recuerda la página principal.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    shape: Shape,
    size: Size,
    halo: Halo,
    color: Color,
    filter: Filter,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Shape {
    Circle,
    Square,
    Wide,
    Tall,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Size {
    Small,
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Halo {
    None,
    Border,
    Glow,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Color {
    Violet,
    Amber,
    Green,
    White,
}

/// Filtro de color. Lo aplica la página de la cámara.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Filter {
    None,
    Warm,
    Cool,
    Film,
    Vintage,
    Vivid,
    Mono,
    Custom,
}

impl Look {
    /// Medidas de la ventana, en unidades lógicas.
    fn window_size(self) -> (f64, f64) {
        // El lado corto de los rectángulos es menor, para que ocupen parecido a las otras formas.
        let (side, short) = match self.size {
            Size::Small => (160.0, 126.0),
            Size::Medium => (220.0, 180.0),
            Size::Large => (320.0, 261.0),
        };
        let long = short * 16.0 / 9.0;
        let (width, height) = match self.shape {
            Shape::Circle | Shape::Square => (side, side),
            Shape::Wide => (long, short),
            Shape::Tall => (short, long),
        };
        let glow = if self.halo == Halo::Glow {
            2.0 * GLOW
        } else {
            0.0
        };
        (width + glow, height + glow)
    }
}

/// Lo último que pidió la página principal. La cámara lo lee al abrirse.
#[derive(Default)]
pub struct CurrentLook(Mutex<Option<Look>>);

/// El filtro propio de la persona: el tamaño por canal y tres bytes por color.
#[derive(Default)]
pub struct CurrentLut(Mutex<Vec<u8>>);

#[tauri::command(async)]
pub fn set_camera_lut(current: State<CurrentLut>, request: Request) -> Result<(), String> {
    match request.body() {
        InvokeBody::Raw(lut) if is_lut(lut) => {
            *current.0.lock().unwrap() = lut.clone();
            Ok(())
        }
        _ => Err("Ese filtro no sirve.".into()),
    }
}

fn is_lut(lut: &[u8]) -> bool {
    lut.split_first().is_some_and(|(&size, colors)| {
        (2..=64).contains(&size) && colors.len() == usize::from(size).pow(3) * 3
    })
}

#[tauri::command(async)]
pub fn camera_lut(current: State<CurrentLut>) -> Response {
    Response::new(current.0.lock().unwrap().clone())
}

#[tauri::command]
pub fn camera_visible(app: AppHandle) -> bool {
    app.get_webview_window(LABEL).is_some()
}

/// Es async porque crear una ventana desde un comando común traba la app en Windows.
#[tauri::command(async)]
pub fn show_camera(app: AppHandle, visible: bool, look: Look) -> Result<(), String> {
    *app.state::<CurrentLook>().0.lock().unwrap() = Some(look);
    match (app.get_webview_window(LABEL), visible) {
        (None, true) => {
            open(&app, look).map_err(|e| format!("No se pudo mostrar la cámara: {e}"))?;
            #[cfg(target_os = "macos")]
            app.state::<Recorder>()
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

#[tauri::command]
pub fn camera_look(current: State<CurrentLook>) -> Option<Look> {
    *current.0.lock().unwrap()
}

/// Cambia el estilo de la cámara que está abierta.
#[tauri::command(async)]
pub fn set_camera_look(app: AppHandle, look: Look) -> Result<(), String> {
    *app.state::<CurrentLook>().0.lock().unwrap() = Some(look);
    let Some(window) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    resize(&app, &window, look).map_err(|e| format!("No se pudo cambiar la cámara: {e}"))?;
    app.emit_to(LABEL, "camera-look", look)
        .map_err(|e| format!("No se pudo cambiar la cámara: {e}"))
}

/// Conserva el centro y no la deja salir de la pantalla ni, si estaba adentro, de lo que se graba.
fn resize(app: &AppHandle, window: &WebviewWindow, look: Look) -> Result<(), Box<dyn Error>> {
    let (width, height) = look.window_size();
    let scale = window.scale_factor()?;
    let before = area(window.outer_position()?, window.outer_size()?, scale);
    let unit = if cfg!(target_os = "macos") {
        1.0
    } else {
        scale
    };
    let mut after = Area {
        x: before.x + (before.width - width * unit) / 2.0,
        y: before.y + (before.height - height * unit) / 2.0,
        width: width * unit,
        height: height * unit,
    };
    if let Some(monitor) = window.current_monitor()? {
        let work = monitor.work_area();
        after = keep_inside(
            after,
            &area(work.position, work.size, monitor.scale_factor()),
        );
    }
    // Si no se puede saber qué se graba, el estilo cambia igual.
    let recorded = match app.state::<Recorder>().source() {
        Some(Source::Monitor { id }) => recorded_area(app, id, None).ok(),
        Some(Source::Zone { monitor, rect }) => recorded_area(app, monitor, Some(rect)).ok(),
        _ => None,
    };
    if let Some(recorded) = recorded.filter(|r| r.whole.contains(&before)) {
        after = keep_inside(after, &recorded.free);
    }
    window.set_size(LogicalSize::new(width, height))?;
    place(window, after.x, after.y)?;
    Ok(())
}

/// En las unidades de `Area`.
fn place(window: &WebviewWindow, x: f64, y: f64) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    return window.set_position(LogicalPosition::new(x, y));
    #[cfg(not(target_os = "macos"))]
    return window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

fn keep_inside(window: Area, screen: &Area) -> Area {
    let fit = |start: f64, length: f64, from: f64, available: f64| {
        start.min(from + available - length).max(from)
    };
    Area {
        x: fit(window.x, window.width, screen.x, screen.width),
        y: fit(window.y, window.height, screen.y, screen.height),
        ..window
    }
}

fn open(app: &AppHandle, look: Look) -> tauri::Result<()> {
    let (width, height) = look.window_size();
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("camara".into()))
        .title(TITLE)
        .inner_size(width, height)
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
    if let Some((x, y)) = corner(app, height) {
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
fn corner(app: &AppHandle, height: f64) -> Option<(f64, f64)> {
    let monitor = app.get_webview_window(MAIN)?.current_monitor().ok()??;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let position = area.position.to_logical::<f64>(scale);
    let size = area.size.to_logical::<f64>(scale);
    Some((
        position.x + MARGIN,
        position.y + size.height - height - MARGIN,
    ))
}

/// En puntos en Mac y en píxeles en Windows, como las posiciones que da cada sistema.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Area {
    fn contains(&self, other: &Area) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.x + other.width <= self.x + self.width
            && other.y + other.height <= self.y + self.height
    }
}

/// Si la burbuja está abierta y no entra entera en lo que se va a grabar, la lleva ahí.
/// `zone` está en píxeles de esa pantalla.
pub fn bring_into(app: &AppHandle, monitor: u32, zone: Option<Rect>) -> Result<(), String> {
    let Some(window) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    move_into(app, &window, monitor, zone)
        .map_err(|e| format!("No se pudo llevar la cámara a lo que se graba: {e}"))
}

fn move_into(
    app: &AppHandle,
    window: &WebviewWindow,
    monitor: u32,
    zone: Option<Rect>,
) -> Result<(), Box<dyn Error>> {
    let recorded = recorded_area(app, monitor, zone)?;
    let bubble = area(
        window.outer_position()?,
        window.outer_size()?,
        window.scale_factor()?,
    );
    if recorded.whole.contains(&bubble) {
        return Ok(());
    }
    // En Windows la burbuja cambia de tamaño al pasar a una pantalla con otra escala.
    let unit = if cfg!(target_os = "macos") {
        1.0
    } else {
        recorded.scale
    };
    let own = window.scale_factor()?;
    let size = window.outer_size()?.to_logical::<f64>(own);
    let (x, y) = bottom_left(
        &recorded.free,
        (size.width * unit, size.height * unit),
        MARGIN * unit,
    );
    place(window, x, y)?;
    Ok(())
}

/// Lo que se graba y la parte donde conviene poner la cámara.
struct Recorded {
    whole: Area,
    free: Area,
    scale: f64,
}

fn recorded_area(
    app: &AppHandle,
    monitor: u32,
    zone: Option<Rect>,
) -> Result<Recorded, Box<dyn Error>> {
    let origin = xcap::Monitor::all()?
        .into_iter()
        .find(|m| m.id().is_ok_and(|id| id == monitor))
        .map(|m| Ok::<_, xcap::XCapError>((f64::from(m.x()?), f64::from(m.y()?))))
        .ok_or("no se encontró la pantalla")??;
    let monitor = app
        .available_monitors()?
        .into_iter()
        .find(|m| {
            let screen = area(*m.position(), *m.size(), m.scale_factor());
            (screen.x, screen.y) == origin
        })
        .ok_or("no se encontró la pantalla")?;
    let scale = monitor.scale_factor();
    let screen = area(*monitor.position(), *monitor.size(), scale);
    // En la pantalla completa, lejos del Dock o de la barra de tareas, que la taparían.
    let work = monitor.work_area();
    let (whole, free) = match zone {
        None => (screen, area(work.position, work.size, scale)),
        Some(rect) => {
            let zone = area(
                PhysicalPosition::new(rect.x as i32, rect.y as i32),
                PhysicalSize::new(rect.width, rect.height),
                scale,
            );
            let zone = Area {
                x: screen.x + zone.x,
                y: screen.y + zone.y,
                ..zone
            };
            (zone, zone)
        }
    };
    Ok(Recorded { whole, free, scale })
}

fn area(position: PhysicalPosition<i32>, size: PhysicalSize<u32>, scale: f64) -> Area {
    let unit = if cfg!(target_os = "macos") {
        scale
    } else {
        1.0
    };
    Area {
        x: f64::from(position.x) / unit,
        y: f64::from(position.y) / unit,
        width: f64::from(size.width) / unit,
        height: f64::from(size.height) / unit,
    }
}

/// Abajo a la izquierda. Si no hay lugar para el margen, lo achica hasta centrarla.
fn bottom_left(area: &Area, (width, height): (f64, f64), margin: f64) -> (f64, f64) {
    let x = margin.min((area.width - width) / 2.0);
    let y = margin.min((area.height - height) / 2.0);
    (area.x + x, area.y + area.height - height - y)
}

/// Elegir una zona oculta la app: la cámara y la barra tienen que seguir ahí. También acompaña a los otros
/// escritorios.
#[cfg(target_os = "macos")]
pub fn stay_visible(window: &tauri::WebviewWindow) -> tauri::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn solo_esta_adentro_si_entra_entera() {
        let screen = area(-100.0, 0.0, 1000.0, 800.0);
        assert!(screen.contains(&area(-100.0, 580.0, 220.0, 220.0)));
        assert!(!screen.contains(&area(-101.0, 580.0, 220.0, 220.0)));
        assert!(!screen.contains(&area(-100.0, 581.0, 220.0, 220.0)));
        assert!(!screen.contains(&area(2155.0, -448.0, 220.0, 220.0)));
    }

    #[test]
    fn va_abajo_a_la_izquierda_y_se_centra_si_no_hay_lugar() {
        let place = |a| bottom_left(&a, (220.0, 220.0), 40.0);
        assert_eq!(place(area(-100.0, 50.0, 1000.0, 800.0)), (-60.0, 590.0));
        assert_eq!(place(area(0.0, 0.0, 240.0, 800.0)), (10.0, 540.0));
        assert_eq!(place(area(0.0, 0.0, 100.0, 100.0)), (-60.0, -60.0));
        let wide = bottom_left(&area(0.0, 0.0, 1000.0, 800.0), (320.0, 180.0), 40.0);
        assert_eq!(wide, (40.0, 580.0));
    }

    fn look(shape: Shape, size: Size, halo: Halo) -> Look {
        Look {
            shape,
            size,
            halo,
            color: Color::Violet,
            filter: Filter::None,
        }
    }

    #[test]
    fn cada_forma_tiene_su_proporcion_y_el_brillo_suma_lugar() {
        for size in [Size::Small, Size::Medium, Size::Large] {
            for shape in [Shape::Circle, Shape::Square] {
                let (width, height) = look(shape, size, Halo::None).window_size();
                assert_eq!(width, height);
            }
            let (width, height) = look(Shape::Wide, size, Halo::Border).window_size();
            assert_eq!((width * 9.0, true), (height * 16.0, width > height));
            let (width, height) = look(Shape::Tall, size, Halo::Border).window_size();
            assert_eq!((width * 16.0, true), (height * 9.0, width < height));
        }
        // La de siempre.
        let usual = look(Shape::Circle, Size::Medium, Halo::None);
        assert_eq!(usual.window_size(), (220.0, 220.0));
        let glowing = look(Shape::Wide, Size::Medium, Halo::Glow);
        assert_eq!(glowing.window_size(), (368.0, 228.0));
    }

    #[test]
    fn al_crecer_no_sale_de_la_pantalla() {
        let screen = area(-100.0, 0.0, 1000.0, 800.0);
        let inside = |x, y| {
            let a = keep_inside(area(x, y, 320.0, 180.0), &screen);
            (a.x, a.y)
        };
        assert_eq!(inside(100.0, 100.0), (100.0, 100.0));
        assert_eq!(inside(-150.0, 700.0), (-100.0, 620.0));
        assert_eq!(inside(700.0, -20.0), (580.0, 0.0));
    }

    #[test]
    fn solo_acepta_un_filtro_completo() {
        let lut = |size: u8, colors: usize| [vec![size], vec![0; colors]].concat();
        assert!(is_lut(&lut(2, 24)));
        assert!(is_lut(&lut(64, 64 * 64 * 64 * 3)));
        for wrong in [vec![], lut(0, 0), lut(1, 3), lut(2, 23), lut(2, 25)] {
            assert!(!is_lut(&wrong));
        }
        assert!(!is_lut(&lut(65, 65 * 65 * 65 * 3)));
    }

    #[test]
    fn entiende_lo_que_manda_la_pagina() {
        let json =
            r#"{"shape":"tall","size":"large","halo":"glow","color":"amber","filter":"film"}"#;
        let expected = Look {
            shape: Shape::Tall,
            size: Size::Large,
            halo: Halo::Glow,
            color: Color::Amber,
            filter: Filter::Film,
        };
        assert_eq!(serde_json::from_str::<Look>(json).unwrap(), expected);
    }
}
