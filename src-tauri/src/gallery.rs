//! La galería: las grabaciones y capturas que están en las carpetas de Boopcap.
//!
//! La página nunca manda una ruta, solo el nombre: no se puede salir de esas carpetas.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

use serde::Serialize;
use tauri::{
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, async_runtime::spawn_blocking,
    ipc::Response,
};
use xcap::image;

use crate::{
    capture::thumbnail_png,
    editor,
    record::Recorder,
    settings::{self, Kind},
};

const LABEL: &str = "gallery";

#[derive(Debug, PartialEq, Serialize)]
pub struct Item {
    kind: Kind,
    name: String,
    /// Milisegundos desde 1970, para ordenar y mostrar la fecha.
    modified: u64,
    size: u64,
    /// Solo en los videos: la página los reproduce directo del disco.
    path: Option<PathBuf>,
}

/// Es async porque crea una ventana.
#[tauri::command(async)]
pub fn open_gallery(app: AppHandle) -> Result<(), String> {
    show(&app).map_err(|e| format!("No se pudo abrir la galería: {e}"))
}

fn show(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("galeria".into()))
        .title("Galería de Boopcap")
        .inner_size(1000.0, 720.0)
        .min_inner_size(480.0, 480.0)
        .build()?;
    Ok(())
}

#[tauri::command(async)]
pub fn gallery_items(app: AppHandle, kind: Kind) -> Result<Vec<Item>, String> {
    let dir = settings::folder(&app, kind)?;
    let mut items = match list(&dir, kind, app.state::<Recorder>().path()) {
        // La carpeta de siempre se crea con la primera captura.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        found => found.map_err(|e| format!("No se pudo leer {}: {e}", dir.display()))?,
    };
    if let Kind::Video = kind {
        for item in &mut items {
            let path = dir.join(&item.name);
            // La página puede leer estos videos y ningún otro archivo.
            app.asset_protocol_scope()
                .allow_file(&path)
                .map_err(|e| e.to_string())?;
            item.path = Some(path);
        }
    }
    Ok(items)
}

fn extension(kind: Kind) -> &'static str {
    match kind {
        Kind::Image => "png",
        Kind::Video => "mp4",
    }
}

fn is_kind(path: &Path, kind: Kind) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension(kind)))
}

/// De la más nueva a la más vieja, sin la que se está grabando.
fn list(dir: &Path, kind: Kind, recording: Option<PathBuf>) -> io::Result<Vec<Item>> {
    let mut items: Vec<Item> = fs::read_dir(dir)?
        .flatten()
        .filter(|entry| is_kind(&entry.path(), kind) && recording.as_ref() != Some(&entry.path()))
        .filter_map(|entry| {
            let data = entry.metadata().ok()?;
            // Vacío está el video que recién empieza a grabarse.
            if !data.is_file() || data.len() == 0 {
                return None;
            }
            let modified = data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some(Item {
                kind,
                name: entry.file_name().into_string().ok()?,
                modified: modified.as_millis() as u64,
                size: data.len(),
                path: None,
            })
        })
        .collect();
    items.sort_by(|a, b| b.modified.cmp(&a.modified).then(b.name.cmp(&a.name)));
    Ok(items)
}

/// Rechaza todo lo que no sea el nombre de un archivo de esa carpeta.
fn find(dir: &Path, kind: Kind, name: &str) -> Result<PathBuf, String> {
    let path = dir.join(name);
    let inside = Path::new(name).file_name().is_some_and(|n| n == name) && !name.contains('\\');
    if !inside || !is_kind(&path, kind) {
        return Err("Ese archivo no es de la galería.".into());
    }
    // Un enlace podría llevar afuera: solo valen archivos de verdad.
    if path.symlink_metadata().is_ok_and(|data| data.is_file()) {
        Ok(path)
    } else {
        Err(format!("{name} ya no está en la carpeta."))
    }
}

#[tauri::command]
pub async fn gallery_thumbnail(app: AppHandle, name: String) -> Result<Response, String> {
    // En un hilo aparte: abrir una captura grande no puede frenar a los demás comandos.
    spawn_blocking(move || {
        let path = find(&settings::folder(&app, Kind::Image)?, Kind::Image, &name)?;
        let image = image::open(path).map_err(|e| e.to_string())?;
        thumbnail_png(&image.to_rgba8()).map(Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(async)]
pub fn edit_from_gallery(app: AppHandle, name: String) -> Result<(), String> {
    let path = find(&settings::folder(&app, Kind::Image)?, Kind::Image, &name)?;
    editor::open(&app, path).map_err(|e| format!("No se pudo abrir el editor: {e}"))
}

/// Muestra el archivo en el Finder o en el Explorador.
#[tauri::command(async)]
pub fn reveal_from_gallery(app: AppHandle, kind: Kind, name: String) -> Result<(), String> {
    let path = find(&settings::folder(&app, kind)?, kind, &name)?;
    #[cfg(target_os = "macos")]
    let shown = Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let shown = {
        use std::os::windows::process::CommandExt;
        // El Explorador necesita las comillas solo alrededor de la ruta. Un nombre no puede tenerlas.
        Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
    };
    shown
        .map(drop)
        .map_err(|e| format!("No se pudo mostrar la carpeta: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, time::Duration};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boopcap-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lista_solo_lo_suyo_y_lo_mas_nuevo_primero() {
        let dir = folder("galeria");
        for (name, seconds) in [("a.mp4", 10), ("b.MP4", 30), ("c.mp4", 20), ("d.png", 40)] {
            fs::write(dir.join(name), "x").unwrap();
            let time = UNIX_EPOCH + Duration::from_secs(seconds);
            let file = File::options().write(true).open(dir.join(name)).unwrap();
            file.set_modified(time).unwrap();
        }
        fs::write(dir.join("vacio.mp4"), "").unwrap();
        fs::create_dir(dir.join("carpeta.mp4")).unwrap();
        let names = |kind| -> Vec<String> {
            let items = list(&dir, kind, None).unwrap();
            items.into_iter().map(|item| item.name).collect()
        };
        assert_eq!(names(Kind::Video), ["b.MP4", "c.mp4", "a.mp4"]);
        assert_eq!(names(Kind::Image), ["d.png"]);
        let recording = Some(dir.join("c.mp4"));
        let finished = list(&dir, Kind::Video, recording).unwrap();
        assert_eq!(finished.len(), 2);
        assert!(finished.iter().all(|item| item.name != "c.mp4"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_sale_de_la_carpeta() {
        let dir = folder("galeria-afuera");
        let inner = dir.join("capturas");
        fs::create_dir(&inner).unwrap();
        fs::write(dir.join("secreto.png"), "x").unwrap();
        fs::write(inner.join("bien.png"), "x").unwrap();
        fs::write(inner.join("nota.txt"), "x").unwrap();
        assert_eq!(
            find(&inner, Kind::Image, "bien.png"),
            Ok(inner.join("bien.png"))
        );
        let outside = dir.join("secreto.png");
        for name in [
            "../secreto.png",
            "..\\secreto.png",
            "./bien.png",
            outside.to_str().unwrap(),
            "nota.txt",
            "no-existe.png",
            "",
            "..",
        ] {
            assert!(find(&inner, Kind::Image, name).is_err(), "{name}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, inner.join("enlace.png")).unwrap();
            assert!(find(&inner, Kind::Image, "enlace.png").is_err());
            assert_eq!(list(&inner, Kind::Image, None).unwrap().len(), 1);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
