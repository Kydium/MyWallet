//! My Wallet como app instalable.
//!
//! La interfaz es la misma web (carpeta dist/). Rust se encarga de lo que
//! una página no puede hacer sola dentro de la app:
//! - abrir el navegador del sistema (para iniciar sesión con Google y para
//!   compartir por WhatsApp),
//! - recibir el enlace `mywallet://...` con el que el navegador vuelve a la app,
//! - en Windows, que solo haya una ventana abierta a la vez,
//! - guardar el Excel exportado en Descargas,
//! - programar los recordatorios de pagos (notificaciones del celular),
//! - la huella para desbloquear (plugin biometric, se usa directo desde la página).

use std::sync::Mutex;

use base64::Engine;
use serde::Deserialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_opener::OpenerExt;

/// Enlaces `mywallet://` que llegaron y la página todavía no recogió.
#[derive(Default)]
struct PendingLinks(Mutex<Vec<String>>);

/// Guarda los enlaces y avisa a la página para que los recoja.
fn deliver(app: &AppHandle, urls: Vec<String>) {
    let urls: Vec<String> = urls.into_iter().filter(|u| u.starts_with("mywallet:")).collect();
    if urls.is_empty() {
        return;
    }
    if let Some(state) = app.try_state::<PendingLinks>() {
        state.0.lock().unwrap().extend(urls);
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.eval("window.__mwPullLinks && window.__mwPullLinks()");
        #[cfg(desktop)]
        {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

/// La página pide los enlaces pendientes (al abrir y cada vez que Rust le avisa).
#[tauri::command]
fn take_links(state: State<PendingLinks>) -> Vec<String> {
    std::mem::take(&mut *state.0.lock().unwrap())
}

/// Abre una dirección https en el navegador del sistema.
#[tauri::command]
fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Solo se pueden abrir direcciones https".into());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Guarda un archivo (en base64) en la carpeta Descargas y devuelve dónde quedó.
#[tauri::command]
fn save_file(app: AppHandle, name: String, data: String) -> Result<String, String> {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' })
        .collect();
    if safe.is_empty() || safe.starts_with('.') {
        return Err("Nombre de archivo inválido".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| e.to_string())?;

    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    #[cfg(target_os = "android")]
    dirs.push(std::path::PathBuf::from("/storage/emulated/0/Download"));
    if let Ok(d) = app.path().download_dir() {
        dirs.push(d);
    }
    if let Ok(d) = app.path().document_dir() {
        dirs.push(d);
    }
    if let Ok(d) = app.path().app_data_dir() {
        dirs.push(d);
    }
    let mut last_err = String::from("No hay carpeta para guardar");
    for dir in dirs {
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(&safe);
        match std::fs::write(&path, &bytes) {
            Ok(()) => return Ok(path.to_string_lossy().into_owned()),
            Err(e) => last_err = format!("{}: {}", dir.display(), e),
        }
    }
    Err(last_err)
}

/// Un recordatorio que la página quiere programar.
#[derive(Deserialize)]
#[allow(dead_code)]
struct Reminder {
    id: i32,
    title: String,
    body: String,
    /// Fecha y hora en milisegundos desde 1970.
    at: i64,
}

/// Programa los recordatorios (reemplaza los anteriores). Devuelve cuántos quedaron.
/// En el celular quedan programados aunque la app esté cerrada.
/// En Windows no se pueden programar: la página muestra los del día al abrir.
#[tauri::command]
fn set_reminders(app: AppHandle, items: Vec<Reminder>) -> Result<usize, String> {
    #[cfg(mobile)]
    {
        use tauri::plugin::PermissionState;
        use tauri_plugin_notification::Schedule;
        let n = app.notification();
        let mut state = n.permission_state().map_err(|e| e.to_string())?;
        if state != PermissionState::Granted && !items.is_empty() {
            state = n.request_permission().map_err(|e| e.to_string())?;
        }
        let _ = n.cancel_all();
        if state != PermissionState::Granted {
            return Err("Sin permiso para notificaciones".into());
        }
        let now = time::OffsetDateTime::now_utc();
        let mut count = 0;
        for it in items {
            let Ok(date) = time::OffsetDateTime::from_unix_timestamp(it.at / 1000) else { continue };
            if date <= now {
                continue;
            }
            n.builder()
                .id(it.id)
                .title(it.title)
                .body(it.body)
                .schedule(Schedule::At { date, repeating: false, allow_while_idle: true })
                .show()
                .map_err(|e| e.to_string())?;
            count += 1;
        }
        Ok(count)
    }
    #[cfg(desktop)]
    {
        let _ = (&app, &items);
        Ok(0)
    }
}

/// Muestra una notificación ahora mismo.
#[tauri::command]
fn notify_now(app: AppHandle, title: String, body: String) -> Result<(), String> {
    #[cfg(mobile)]
    {
        use tauri::plugin::PermissionState;
        let n = app.notification();
        if n.permission_state().map_err(|e| e.to_string())? != PermissionState::Granted {
            n.request_permission().map_err(|e| e.to_string())?;
        }
    }
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    // En Windows, si la app ya está abierta, el enlace llega a esa misma ventana.
    // Tiene que ser el primer plugin.
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }));
    }

    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(PendingLinks::default())
        .invoke_handler(tauri::generate_handler![take_links, open_external, save_file, set_reminders, notify_now])
        .setup(|app| {
            #[cfg(mobile)]
            app.handle().plugin(tauri_plugin_biometric::init())?;
            // Registra mywallet:// en Windows aunque la app no se haya instalado con el instalador.
            #[cfg(windows)]
            {
                let _ = app.deep_link().register_all();
            }
            // La app se abrió desde un enlace.
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                deliver(app.handle(), urls.into_iter().map(|u| u.to_string()).collect());
            }
            // Llegó un enlace con la app ya abierta.
            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                deliver(&handle, event.urls().into_iter().map(|u| u.to_string()).collect());
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("No se pudo iniciar My Wallet");
}
