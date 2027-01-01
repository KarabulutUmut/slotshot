use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use crate::storage::{ExportResult, Store, View};
use tauri::{AppHandle, Manager, WebviewWindow};

#[derive(Default)]
pub struct SlotState {
    store: Mutex<Option<Store>>,
    active: Arc<AtomicBool>,
}

pub struct Operation(Arc<AtomicBool>);
impl Drop for Operation {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl SlotState {
    pub fn begin(&self) -> Result<Operation, String> {
        if self.active.swap(true, Ordering::AcqRel) {
            return Err("Finish the current capture, folder dialog, or native drag first.".into());
        }
        Ok(Operation(self.active.clone()))
    }
}

pub fn with_store<T>(
    app: &AppHandle,
    action: impl FnOnce(&mut Store) -> Result<T, String>,
) -> Result<T, String> {
    let state = app.state::<SlotState>();
    let mut guard = state
        .store
        .lock()
        .map_err(|_| "Storage is unavailable. Restart Slotshot.")?;
    // Open here so a load failure reaches Activity and Reload can retry it
    // without aborting Tauri setup.
    if guard.is_none() {
        *guard = Some(Store::open(
            app.path()
                .app_local_data_dir()
                .map_err(|e| e.to_string())?
                .join("slots-v1"),
            app.path().app_config_dir().map_err(|e| e.to_string())?,
        )?);
    }
    action(guard.as_mut().ok_or("Storage is unavailable.")?)
}

pub fn main_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("This operation requires the picker window.".into())
    }
}

#[tauri::command]
pub async fn slot_view(app: AppHandle, window: WebviewWindow) -> Result<View, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        with_store(&app, |s| {
            s.reload()?;
            let mut view = s.view();
            // Pictures may itself be redirected to a disconnected drive.
            if view.export_directory.is_none() {
                view.default_directory = app
                    .path()
                    .picture_dir()
                    .ok()
                    .map(|p| p.to_string_lossy().into_owned());
            }
            // No cleanup while a drag/capture owns immutable source generations.
            if !app.state::<SlotState>().active.load(Ordering::Acquire)
                && let Err(error) = s.reconcile()
            {
                view.warning = Some(match view.warning {
                    Some(warning) => format!("{warning} {error}"),
                    None => error,
                });
            }
            Ok(view)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn slot_thumbnail(
    app: AppHandle,
    window: WebviewWindow,
    id: usize,
    token: String,
) -> Result<tauri::ipc::Response, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        with_store(&app, |s| {
            s.thumbnail(id, &token).map(tauri::ipc::Response::new)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn clear_slots(
    app: AppHandle,
    window: WebviewWindow,
    ids: Vec<usize>,
    revision: u64,
) -> Result<(), String> {
    main_only(&window)?;
    let operation = app.state::<SlotState>().begin()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = operation;
        with_store(&app, |s| s.clear(&ids, revision))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn resize_slots(
    app: AppHandle,
    window: WebviewWindow,
    count: usize,
    revision: u64,
    confirmed: bool,
) -> Result<(), String> {
    main_only(&window)?;
    let operation = app.state::<SlotState>().begin()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = operation;
        with_store(&app, |s| s.resize(count, revision, confirmed))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_slots(
    app: AppHandle,
    window: WebviewWindow,
    ids: Vec<usize>,
) -> Result<ExportResult, String> {
    main_only(&window)?;
    let operation = app.state::<SlotState>().begin()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = operation;
        with_store(&app, |s| s.export_selected(&ids))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn configure_exports(
    app: AppHandle,
    window: WebviewWindow,
    use_default: bool,
) -> Result<bool, String> {
    main_only(&window)?;
    let _operation = app.state::<SlotState>().begin()?;
    let destination = if use_default {
        Some(
            app.path()
                .picture_dir()
                .map_err(|_| "Pictures is unavailable. Choose another folder.")?,
        )
    } else {
        rfd::AsyncFileDialog::new()
            .set_title("Choose Slotshot export folder")
            .pick_folder()
            .await
            .map(|file| file.path().to_path_buf())
    };
    if let Some(destination) = destination {
        tauri::async_runtime::spawn_blocking(move || {
            with_store(&app, |s| s.configure(destination))
        })
        .await
        .map_err(|e| e.to_string())??;
        Ok(true)
    } else {
        Ok(false)
    }
}

// Keep the lease in the worker until all sources and the icon are ready.
// Either failure drops it before the native drag is scheduled.
fn prepare_drag(
    store: &Store,
    ids: &[usize],
    operation: Operation,
) -> Result<(Vec<PathBuf>, Vec<u8>, Operation), String> {
    let paths = store.drag_files(ids)?;
    let icon = store.drag_icon(ids[0])?;
    Ok((paths, icon, operation))
}

fn finish_drag(
    lease: &Mutex<Option<Operation>>,
    sender: &tauri::async_runtime::Sender<Result<bool, String>>,
    result: drag::Result<drag::DragResult>,
) {
    if let Ok(mut guard) = lease.lock() {
        guard.take();
    }
    let dropped = match result {
        Ok(drag::DragResult::Dropped) => Ok(true),
        Ok(drag::DragResult::Cancel) => Ok(false),
        // drag 2.2 includes the managed source path in this error's display text.
        #[cfg(windows)]
        Err(drag::Error::InvalidShellPath(_)) => {
            Err("Windows could not resolve a selected screenshot for dragging.".into())
        }
        Err(error) => Err(format!("Could not start native file drag: {error}")),
    };
    let _ = sender.try_send(dropped);
}

#[tauri::command]
pub async fn drag_slots(
    app: AppHandle,
    window: WebviewWindow,
    ids: Vec<usize>,
) -> Result<bool, String> {
    main_only(&window)?;
    let operation = app.state::<SlotState>().begin()?;
    let app_for_files = app.clone();
    let (paths, icon, operation) = tauri::async_runtime::spawn_blocking(move || {
        with_store(&app_for_files, |s| prepare_drag(s, &ids, operation))
    })
    .await
    .map_err(|e| e.to_string())??;
    let (sender, mut receiver) = tauri::async_runtime::channel(1);
    let native_window = window.clone();
    window
        .run_on_main_thread(move || {
            // Keep the lease until the OS completion callback (async on macOS).
            // The callback can be retained by AppKit, so explicitly take/drop it.
            let lease = Arc::new(Mutex::new(Some(operation)));
            let callback_lease = lease.clone();
            let result_sender = sender.clone();
            let result = drag::start_drag(
                &native_window,
                drag::DragItem::Files(paths),
                drag::Image::Raw(icon),
                move |result, _| {
                    finish_drag(&callback_lease, &result_sender, Ok(result));
                },
                drag::Options {
                    mode: drag::DragMode::Copy,
                    ..Default::default()
                },
            );
            if let Err(e) = result {
                finish_drag(&lease, &sender, Err(e));
            }
        })
        .map_err(|e| format!("Could not schedule native file drag: {e}"))?;
    receiver
        .recv()
        .await
        .ok_or("Native drag ended without a result.")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_preparation_releases_the_lease_on_bad_files_and_recovers() {
        use std::fs;

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("slots");
        let mut store = Store::open(root.clone(), temp.path().join("config")).unwrap();
        store
            .assign(Some(1), 0, &image::RgbaImage::new(32, 18))
            .unwrap();
        let view = store.view();
        let token = &view.slots[0].as_ref().unwrap().token;
        let original = root.join(format!("image-{token}.png"));
        let thumb = root.join(format!("thumb-{token}.png"));
        let bytes = fs::read(&original).unwrap();
        let state = SlotState::default();
        let prepare = || prepare_drag(&store, &[1], state.begin().unwrap());

        fs::write(&original, b"broken").unwrap();
        assert!(prepare().is_err());
        fs::write(&original, &bytes).unwrap();
        fs::remove_file(&thumb).unwrap();
        fs::create_dir(&thumb).unwrap();
        assert!(prepare().is_err());
        fs::remove_dir(&thumb).unwrap();
        fs::write(&thumb, b"broken").unwrap();
        let (paths, icon, lease) = prepare().unwrap();
        assert!(state.begin().is_err());
        assert_eq!(fs::read(&paths[0]).unwrap(), bytes);
        let icon = image::load_from_memory(&icon).unwrap();
        assert_eq!((icon.width(), icon.height()), (320, 180));
        drop(lease);
        assert!(state.begin().is_ok());
    }

    #[test]
    fn native_drag_error_and_cancellation_release_sources_and_reach_caller() {
        for result in [
            Err(drag::Error::UnsupportedWindowHandle),
            Ok(drag::DragResult::Cancel),
            Ok(drag::DragResult::Dropped),
        ] {
            let state = SlotState::default();
            let lease = Mutex::new(Some(state.begin().unwrap()));
            let (sender, mut receiver) = tauri::async_runtime::channel(1);
            assert!(state.begin().is_err());
            let dropped = result
                .as_ref()
                .ok()
                .map(|r| matches!(r, drag::DragResult::Dropped));
            finish_drag(&lease, &sender, result);
            let delivered = receiver.try_recv().unwrap();
            assert_eq!(delivered.ok(), dropped);
            assert!(lease.lock().unwrap().is_none());
            assert!(state.begin().is_ok());
        }
    }

    #[cfg(windows)]
    #[test]
    fn invalid_shell_path_releases_drag_without_exposing_the_source() {
        let state = SlotState::default();
        let lease = Mutex::new(Some(state.begin().unwrap()));
        let (sender, mut receiver) = tauri::async_runtime::channel(1);
        let error =
            drag::Error::InvalidShellPath(r"C:\test-profile\slots-v1\image-test.png".into());
        finish_drag(&lease, &sender, Err(error));

        let message = receiver.try_recv().unwrap().unwrap_err();
        assert!(message.contains("Windows"));
        assert!(!message.contains("test-profile"));
        assert!(!message.contains("image-test.png"));
        assert!(state.begin().is_ok());
    }

    #[test]
    fn operation_guard_blocks_mutation_until_completion_or_error() {
        let state = SlotState::default();
        let lease = state.begin().unwrap();
        assert!(state.begin().is_err());
        drop(lease); // Both cancelled and completed drags release the same guard.
        assert!(state.begin().is_ok());
    }
}
