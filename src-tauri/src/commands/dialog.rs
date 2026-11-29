use serde::Deserialize;
use tauri::{Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::FsExt;

#[derive(Debug, Deserialize)]
pub struct DialogFilter {
    name: String,
    extensions: Vec<String>,
}

/// Open a file picker parented to the calling window.
///
/// The dialog plugin only parents `open` on Windows and macOS; on Linux the
/// parentless XDG-portal dialog is titled after the portal process and is not
/// modal to the app window.
#[tauri::command]
pub async fn open_dialog(window: WebviewWindow, title: String, filters: Option<Vec<DialogFilter>>) -> Option<String> {
    let mut builder = window.dialog().file().set_parent(&window).set_title(title);
    for filter in filters.unwrap_or_default() {
        let extensions: Vec<&str> = filter.extensions.iter().map(String::as_str).collect();
        builder = builder.add_filter(filter.name, &extensions);
    }
    let path = builder.blocking_pick_file()?;
    if let Ok(path_buf) = path.clone().into_path() {
        if let Some(scope) = window.try_fs_scope()
            && let Err(error) = scope.allow_file(&path_buf)
        {
            log::warn!("Failed to add dialog path to the FS scope: {error}");
        }
        if let Err(error) = window.state::<tauri::scope::Scopes>().allow_file(&path_buf) {
            log::warn!("Failed to add dialog path to the Tauri scope: {error}");
        }
    }
    Some(path.to_string())
}
