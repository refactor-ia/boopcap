//! Preferencias: dónde se guardan los archivos, cómo se llaman y el color de la barra.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// Lo que admite un nombre de archivo, dejando lugar para la extensión y el número de repetido.
const MAX_NAME_BYTES: usize = 200;

/// Un campo que falta o que ya no existe no invalida a los demás.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Sin carpeta elegida, va a la de siempre: "Boopcap" en Imágenes o en Películas.
    image_dir: Option<PathBuf>,
    video_dir: Option<PathBuf>,
    /// Nombre de los archivos, con partes como `{fecha}`.
    name: String,
    /// Color del brillo de la barra. Vacío, cambia según el estado de la grabación.
    bar_color: String,
    /// Solo los que se cambiaron. Vacío, está desactivado.
    shortcuts: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            image_dir: None,
            video_dir: None,
            name: "Boopcap {fecha} {hora}".into(),
            bar_color: String::new(),
            shortcuts: BTreeMap::new(),
        }
    }
}

#[derive(Default)]
pub struct Current(Mutex<Settings>);

/// De qué es el archivo, para armar su nombre.
#[derive(Clone, Debug, Default)]
pub struct Subject {
    pub app: String,
    pub title: String,
}

impl Subject {
    pub fn screen() -> Self {
        Self {
            app: "Pantalla".into(),
            title: String::new(),
        }
    }

    pub fn zone() -> Self {
        Self {
            app: "Zona".into(),
            title: String::new(),
        }
    }

    pub fn window(window: &xcap::Window) -> Self {
        Self {
            app: window.app_name().unwrap_or_default(),
            title: window.title().unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Image,
    Video,
}

/// Si el archivo no existe o no se entiende, se usan las de siempre.
pub fn load(app: &AppHandle) {
    let settings = file(app)
        .and_then(|path| fs::read(path).map_err(|e| e.to_string()))
        .and_then(|json| serde_json::from_slice(&json).map_err(|e| e.to_string()));
    match settings {
        Ok(settings) => *app.state::<Current>().0.lock().unwrap() = settings,
        Err(e) => eprintln!("Se usan las preferencias de siempre: {e}"),
    }
}

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join("preferencias.json"))
        .map_err(|e| e.to_string())
}

/// Escribe al lado y reemplaza: un corte a mitad de camino no deja el archivo incompleto.
fn write(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("tmp");
    fs::write(&partial, serde_json::to_vec_pretty(settings)?)?;
    fs::rename(partial, path)
}

fn update(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
    let current = app.state::<Current>();
    let mut current = current.0.lock().unwrap();
    let mut next = current.clone();
    change(&mut next);
    write(&file(app)?, &next)
        .map_err(|e| format!("No se pudieron guardar las preferencias: {e}"))?;
    *current = next.clone();
    Ok(next)
}

#[tauri::command]
pub fn settings(current: State<Current>) -> Settings {
    current.0.lock().unwrap().clone()
}

/// Dónde se guarda ahora, para mostrarlo.
#[tauri::command(async)]
pub fn current_folder(app: AppHandle, kind: Kind) -> Result<PathBuf, String> {
    folder(&app, kind)
}

pub fn folder(app: &AppHandle, kind: Kind) -> Result<PathBuf, String> {
    let chosen = {
        let settings = app.state::<Current>().0.lock().unwrap().clone();
        match kind {
            Kind::Image => settings.image_dir,
            Kind::Video => settings.video_dir,
        }
    };
    if let Some(dir) = chosen {
        // No se crea de nuevo: puede ser un disco desconectado, y se guardaría en otro lado.
        return if dir.is_dir() {
            Ok(dir)
        } else {
            Err(format!(
                "no se encontró la carpeta {}. Elegí otra en Preferencias",
                dir.display()
            ))
        };
    }
    let (base, name) = match kind {
        Kind::Image => (app.path().picture_dir(), "imágenes"),
        Kind::Video => (app.path().video_dir(), "videos"),
    };
    base.map(|dir| dir.join("Boopcap"))
        .map_err(|e| format!("no se encontró la carpeta de {name}: {e}"))
}

/// Abre el selector del sistema. Si se cancela, no cambia nada.
#[tauri::command(async)]
pub fn choose_folder(app: AppHandle, kind: Kind) -> Result<(), String> {
    let Some(chosen) = app.dialog().file().blocking_pick_folder() else {
        return Ok(());
    };
    let dir = chosen.into_path().map_err(|e| e.to_string())?;
    set_folder(&app, kind, Some(dir))
}

#[tauri::command(async)]
pub fn reset_folder(app: AppHandle, kind: Kind) -> Result<(), String> {
    set_folder(&app, kind, None)
}

fn set_folder(app: &AppHandle, kind: Kind, dir: Option<PathBuf>) -> Result<(), String> {
    update(app, |settings| match kind {
        Kind::Image => settings.image_dir = dir,
        Kind::Video => settings.video_dir = dir,
    })
    .map(drop)
}

#[tauri::command(async)]
pub fn set_file_name(app: AppHandle, name: String) -> Result<(), String> {
    update(&app, |settings| settings.name = name).map(drop)
}

#[tauri::command(async)]
pub fn set_bar_color(app: AppHandle, color: String) -> Result<(), String> {
    update(&app, |settings| settings.bar_color = color).map(drop)
}

pub fn shortcut(app: &AppHandle, id: &str) -> Option<String> {
    let current = app.state::<Current>();
    let settings = current.0.lock().unwrap();
    settings.shortcuts.get(id).cloned()
}

pub fn set_shortcut(app: &AppHandle, id: &str, keys: Option<String>) -> Result<(), String> {
    update(app, |settings| match keys {
        Some(keys) => {
            settings.shortcuts.insert(id.into(), keys);
        }
        None => {
            settings.shortcuts.remove(id);
        }
    })
    .map(drop)
}

/// Cómo quedaría un nombre, con una ventana de ejemplo.
#[tauri::command]
pub fn preview_file_name(name: String) -> String {
    let subject = Subject {
        app: "Safari".into(),
        title: "Documentación".into(),
    };
    fill(&name, &subject, Local::now())
}

pub fn file_name(app: &AppHandle, subject: &Subject) -> String {
    let name = app.state::<Current>().0.lock().unwrap().name.clone();
    fill(&name, subject, Local::now())
}

fn fill(template: &str, subject: &Subject, now: DateTime<Local>) -> String {
    let date = |format: &str| now.format(format).to_string();
    let parts = [
        ("{fecha}", date("%Y-%m-%d")),
        ("{hora}", date("%H.%M.%S")),
        ("{año}", date("%Y")),
        ("{mes}", date("%m")),
        ("{día}", date("%d")),
        ("{app}", subject.app.clone()),
        ("{título}", subject.title.clone()),
    ];
    // De una sola pasada: un título que contenga "{hora}" queda tal cual.
    let mut name = String::new();
    let mut rest = template;
    while let Some(c) = rest.chars().next() {
        if let Some((part, value)) = parts.iter().find(|(part, _)| rest.starts_with(part)) {
            name += value;
            rest = &rest[part.len()..];
        } else {
            name.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    clean(&name)
}

/// Deja un nombre válido en Mac y en Windows. Nunca sale de la carpeta elegida.
fn clean(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    // Una parte vacía, como el título de una pantalla, deja espacios de más.
    let mut name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    while name.len() > MAX_NAME_BYTES {
        name.pop();
    }
    // Con un punto adelante quedaría oculto en Mac; Windows no acepta uno al final.
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() {
        "Boopcap".into()
    } else if is_reserved(name) {
        format!("_{name}")
    } else {
        name.into()
    }
}

/// Nombres que Windows toma como dispositivos, aunque lleven extensión.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_lowercase();
    let port = stem.strip_prefix("com").or(stem.strip_prefix("lpt"));
    matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || port.is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn named(template: &str, app: &str, title: &str) -> String {
        let subject = Subject {
            app: app.into(),
            title: title.into(),
        };
        let now = Local.with_ymd_and_hms(2026, 12, 31, 8, 5, 9).unwrap();
        fill(template, &subject, now)
    }

    #[test]
    fn el_nombre_de_siempre_no_cambia() {
        let usual = Settings::default().name;
        assert_eq!(named(&usual, "", ""), "Boopcap 2026-12-31 08.05.09");
    }

    #[test]
    fn reemplaza_cada_parte_una_sola_vez() {
        let all = "{app} {título} {año}{mes}{día} {hora} {fecha} {otra}";
        assert_eq!(
            named(all, "Safari", "Notas {hora}"),
            "Safari Notas {hora} 20261231 08.05.09 2026-12-31 {otra}"
        );
        assert_eq!(named("{app} {título} {día}", "Pantalla", ""), "Pantalla 31");
    }

    #[test]
    fn nunca_sale_de_la_carpeta_ni_queda_vacio() {
        assert_eq!(named("../../{app}", "a/b\\c", ""), "-..-a-b-c");
        assert_eq!(named("{título}", "", "a:b*c?\"<>|\n d"), "a-b-c----- d");
        for empty in ["", "   ", "...", "{título}"] {
            assert_eq!(named(empty, "", ""), "Boopcap");
        }
        for reserved in ["con", "AUX", "Com1", "nul.txt"] {
            assert_eq!(named("{app}", reserved, ""), format!("_{reserved}"));
        }
        assert_eq!(named("{app}", "Console", ""), "Console");
        assert_eq!(named("{app}", "com10", ""), "com10");
        let long = named("{título}", "", &"ñ".repeat(500));
        assert_eq!(long, "ñ".repeat(100));
    }

    #[test]
    fn un_archivo_viejo_o_incompleto_conserva_lo_que_tiene() {
        let settings: Settings =
            serde_json::from_str(r#"{"name":"{app}","ya_no_existe":1}"#).unwrap();
        let expected = Settings {
            name: "{app}".into(),
            ..Settings::default()
        };
        assert_eq!(settings, expected);
    }

    #[test]
    fn guarda_y_vuelve_a_leer() {
        let dir = std::env::temp_dir().join(format!("boopcap-preferencias-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("nueva").join("preferencias.json");
        let settings = Settings {
            image_dir: Some("/tmp/capturas".into()),
            ..Settings::default()
        };
        write(&path, &Settings::default()).unwrap();
        write(&path, &settings).unwrap();
        let read: Settings = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(read, settings);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
