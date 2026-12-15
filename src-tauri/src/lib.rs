//! My Wallet como app instalable.
//!
//! La interfaz es la misma web (carpeta dist/). Rust se encarga de lo que
//! una página no puede hacer sola dentro de la app:
//! - abrir el navegador del sistema (para iniciar sesión con Google y para
//!   compartir por WhatsApp),
//! - recibir el enlace `mywallet://...` con el que el navegador vuelve a la app,
//! - en Windows, que solo haya una ventana abierta a la vez.

use std::sync::Mutex;

use tauri::{AppHandle, Manager, State};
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
        .manage(PendingLinks::default())
        .invoke_handler(tauri::generate_handler![take_links, open_external])
        .setup(|app| {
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
