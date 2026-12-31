//! La barra con el tiempo y los botones que reemplaza a la ventana principal mientras se graba.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::{
    background::{self, MAIN},
    record::Recorder,
};

const LABEL: &str = "bar";
/// En unidades lógicas.
const WIDTH: f64 = 520.0 + 2.0 * GLOW;
const HEIGHT: f64 = 72.0 + 2.0 * GLOW;
/// Lugar para el brillo alrededor de la barra. Es el `--space` de su página.
const GLOW: f64 = 28.0;
/// Entre el brillo y el borde de la pantalla.
const MARGIN: f64 = 12.0;

/// Hace que los cambios de ventanas vayan de a uno.
#[derive(Default)]
pub struct Bar(Mutex<()>);

/// Muestra la barra si se está grabando; si no, la cierra y trae la ventana principal. Mira el estado de ese momento: aunque
/// una grabación termine mientras la barra se abre, la última llamada deja todo como corresponde.
///
/// Espera al hilo principal: no se puede llamar desde ahí ni con el turno de la grabación tomado.
pub fn sync(app: &AppHandle) {
    let bar = app.state::<Bar>();
    let _turn = bar.0.lock().unwrap_or_else(PoisonError::into_inner);
    let window = app.get_webview_window(LABEL);
    match (app.state::<Recorder>().is_recording(), window) {
        (true, None) => match open(app) {
            Ok(bar) => {
                if let Some(main) = app.get_webview_window(MAIN) {
                    let focused = main.is_focused().unwrap_or(false);
                    let _ = main.hide();
                    // Quien venía usando el teclado sigue en la barra.
                    if focused {
                        let _ = bar.set_focus();
                    }
                }
            }
            // La grabación se controla desde la ventana principal, que sigue a la vista.
            Err(e) => eprintln!("No se pudo abrir la barra: {e}"),
        },
        (false, window) => {
            if let Some(window) = window {
                let _ = window.destroy();
            }
            background::open_after_capture(app);
        }
        (true, Some(_)) => {}
    }
}

fn open(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("barra".into()))
        .title("Controles de Boopcap")
        .inner_size(WIDTH, HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .accept_first_mouse(true)
        // Para que en Windows no salga en el video. En Mac ya la excluye el filtro de la grabación.
        .content_protected(true);
    if let Some((x, y)) = position(app) {
        builder = builder.position(x, y);
    }
    let window = builder.build()?;
    let handle = app.clone();
    window.on_window_event(move |event| {
        // Cerrarla con el teclado no puede dejar la grabación sin controles.
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            background::open(&handle);
        }
    });
    #[cfg(target_os = "macos")]
    if let Err(e) = crate::camera::stay_visible(&window) {
        eprintln!("La barra puede no verse en otros escritorios: {e}");
    }
    Ok(window)
}

/// Abajo al centro de la pantalla donde está Boopcap.
fn position(app: &AppHandle) -> Option<(f64, f64)> {
    let monitor = app.get_webview_window(MAIN)?.current_monitor().ok()??;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let origin = area.position.to_logical::<f64>(scale);
    let size = area.size.to_logical::<f64>(scale);
    Some(bottom_center(
        (origin.x, origin.y),
        (size.width, size.height),
    ))
}

/// Si la pantalla es más angosta que la barra, el comienzo queda a la vista.
fn bottom_center(origin: (f64, f64), size: (f64, f64)) -> (f64, f64) {
    (
        origin.0 + ((size.0 - WIDTH) / 2.0).max(0.0),
        origin.1 + (size.1 - HEIGHT - MARGIN).max(0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn va_abajo_al_centro_y_nunca_empieza_fuera_de_la_pantalla() {
        assert_eq!(
            bottom_center((-1400.0, 25.0), (1400.0, 900.0)),
            (-988.0, 785.0)
        );
        assert_eq!(bottom_center((10.0, 20.0), (300.0, 60.0)), (10.0, 20.0));
    }
}
