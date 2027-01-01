//! Picker geometry only. Screenshot storage and capture never use this file.
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{LogicalSize, Manager, PhysicalPosition, WebviewWindow};

const MIN_WIDTH: f64 = 320.0;
const MIN_HEIGHT: f64 = 128.0;

#[derive(Default)]
pub struct WindowState(Mutex<Memory>);

#[derive(Default)]
struct Memory {
    picker: Option<Geometry>,
    panel: Option<Panel>,
    count: Option<u8>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Panel {
    Setup,
    Settings,
    Activity,
}

// The main webview can request a presentation, never arbitrary coordinates or sizes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    slots: u8,
    panel: Option<Panel>,
}

fn shelf_size(slots: u8) -> (f64, f64) {
    let rows = if slots > 5 { 2 } else { 1 };
    let columns = slots.div_ceil(rows).max(3);
    // 108 × 90 tiles, 8 between them, 10 on each side and a single action row.
    (
        12.0 + 116.0 * f64::from(columns),
        48.0 + 98.0 * f64::from(rows),
    )
}

impl Memory {
    fn present(&mut self, layout: Layout) -> Option<Geometry> {
        let picker = self.picker.as_mut()?;
        let previous = self.count.replace(layout.slots).unwrap_or(5);
        let (width, height) = shelf_size(previous);
        // Allow one logical pixel for fractional DPI rounding. Preserve custom sizes.
        let fit = previous != layout.slots
            && (picker.width - width).abs() <= 1.0
            && (picker.height - height).abs() <= 1.0;
        if fit {
            (picker.width, picker.height) = shelf_size(layout.slots);
        }
        let switched = self.panel != layout.panel;
        self.panel = layout.panel;
        if !switched && (!fit || self.panel.is_some()) {
            return None;
        }
        let Some(panel) = self.panel else {
            return Some(*picker);
        };
        Some(Geometry {
            width: if panel == Panel::Activity {
                picker.width.min(420.0)
            } else {
                420.0
            },
            height: match panel {
                Panel::Setup => 248.0,
                Panel::Settings => 343.0,
                Panel::Activity => 220.0,
            },
            ..*picker
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
struct Geometry {
    x: i32,
    y: i32,
    width: f64,
    height: f64,
    // Absent in older picker-window.json files.
    scale: Option<f64>,
}

type WorkArea = (i32, i32, u32, u32);

fn work_area(monitor: &tauri::Monitor) -> WorkArea {
    let area = monitor.work_area();
    (
        area.position.x,
        area.position.y,
        area.size.width,
        area.size.height,
    )
}

// AppKit desktop points are converted at each screen's own backing scale.
// Two adjacent screens can therefore contain the same physical position.
fn display_index(
    saved: Geometry,
    displays: impl Iterator<Item = (WorkArea, f64)>,
) -> Option<usize> {
    let mut fallback = None;
    for (index, ((x, y, width, height), scale)) in displays.enumerate() {
        let dx = i64::from(saved.x) - i64::from(x);
        let dy = i64::from(saved.y) - i64::from(y);
        if (0..i64::from(width)).contains(&dx) && (0..i64::from(height)).contains(&dy) {
            if saved.scale.is_none() || saved.scale == Some(scale) {
                return Some(index);
            }
            fallback.get_or_insert(index);
        }
    }
    fallback
}

// Positions are physical desktop coordinates (including negative origins); sizes
// are logical so moving between Retina and standard displays keeps UI proportions.
fn bounded(saved: Geometry, area: WorkArea, scale: f64) -> Option<Geometry> {
    if !saved.width.is_finite() || !saved.height.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let (x, y, width, height) = area;
    // Leave room for native borders/title bars, including Windows decorations.
    let width = (f64::from(width) / scale - 16.0).clamp(1.0, 1280.0);
    let height = (f64::from(height) / scale - 40.0).clamp(1.0, 720.0);
    let width = saved.width.max(MIN_WIDTH).min(width);
    let height = saved.height.max(MIN_HEIGHT).min(height);
    let right = f64::from(x) + f64::from(area.2) - width * scale - 16.0 * scale;
    let bottom = f64::from(y) + f64::from(area.3) - height * scale - 40.0 * scale;
    Some(Geometry {
        x: f64::from(saved.x)
            .clamp(f64::from(x), right.max(f64::from(x)))
            .floor() as i32,
        y: f64::from(saved.y)
            .clamp(f64::from(y), bottom.max(f64::from(y)))
            .floor() as i32,
        width,
        height,
        scale: Some(scale),
    })
}

pub fn restore(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(path) = app.path().app_config_dir() else {
        return;
    };
    let saved = std::fs::read(path.join("picker-window.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Geometry>(&bytes).ok());
    place(
        &window,
        saved.map(|mut geometry| {
            // Only migrate the old factory size.
            if (geometry.width, geometry.height) == (660.0, 252.0) {
                (geometry.width, geometry.height) = shelf_size(5);
            }
            geometry
        }),
    );
}

pub fn present(window: &WebviewWindow, layout: Layout) -> Result<(), String> {
    if !(1..=10).contains(&layout.slots) {
        return Err("Invalid picker slot count.".into());
    }
    let target = window
        .state::<WindowState>()
        .0
        .lock()
        .map_err(|_| "Picker window state is unavailable.")?
        .present(layout);
    // Never hold the mutex across native calls, which can dispatch move/resize.
    if let Some(target) = target
        && !window.is_maximized().unwrap_or(false)
        && !window.is_fullscreen().unwrap_or(false)
    {
        place(window, Some(target));
    }
    Ok(())
}

fn place(window: &WebviewWindow, saved: Option<Geometry>) {
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let monitor = saved.and_then(|saved| {
        let displays = monitors.iter().map(|m| (work_area(m), m.scale_factor()));
        monitors.get(display_index(saved, displays)?)
    });
    let primary = window.primary_monitor().ok().flatten();
    let Some(monitor) = monitor.or(primary.as_ref()).or(monitors.first()) else {
        return;
    };
    let area = monitor.work_area();
    let (width, height) = shelf_size(5);
    let initial = saved.unwrap_or(Geometry {
        x: area.position.x
            + ((f64::from(area.size.width) - width * monitor.scale_factor()) / 2.0) as i32,
        y: area.position.y
            + ((f64::from(area.size.height) - height * monitor.scale_factor()) / 2.0) as i32,
        width,
        height,
        scale: Some(monitor.scale_factor()),
    });
    if let Some(geometry) = bounded(initial, work_area(monitor), monitor.scale_factor()) {
        let position = PhysicalPosition::new(geometry.x, geometry.y);
        // AppKit takes points relative to the target display. On Windows move
        // before sizing so WM_DPICHANGED runs at the target scale first.
        #[cfg(target_os = "macos")]
        let position = position.to_logical::<f64>(monitor.scale_factor());
        let _ = window.set_position(position);
        let _ = window.set_min_size(Some(LogicalSize::new(
            MIN_WIDTH.min(geometry.width),
            MIN_HEIGHT.min(geometry.height),
        )));
        let _ = window.set_size(LogicalSize::new(geometry.width, geometry.height));
    }
}

// Resize/move events only update memory; no disk writes or native size changes.
pub fn remember(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_maximized().unwrap_or(false)
        || window.is_minimized().unwrap_or(false)
        || window.is_fullscreen().unwrap_or(false)
    {
        return;
    }
    let (Ok(position), Ok(size), Ok(scale)) = (
        window.outer_position(),
        window.inner_size(),
        window.scale_factor(),
    ) else {
        return;
    };
    let size = size.to_logical::<f64>(scale);
    let geometry = Geometry {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        scale: Some(scale),
    };
    if let Ok(mut saved) = app.state::<WindowState>().0.lock()
        && saved.panel.is_none()
    {
        saved.picker = Some(geometry);
    }
}

// The window can already be destroyed by Exit. Keep the last normal geometry
// in memory so Cmd+Q and NSRunningApplication termination also preserve it.
pub fn save(app: &tauri::AppHandle) {
    remember(app);
    let state = app.state::<WindowState>();
    let Ok(saved) = state.0.lock() else { return };
    let Some(geometry) = saved.picker else { return };
    let Ok(directory) = app.path().app_config_dir() else {
        return;
    };
    let Ok(bytes) = serde_json::to_vec(&geometry) else {
        return;
    };
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(&directory)?;
        let mut file = tempfile::NamedTempFile::new_in(&directory)?;
        file.write_all(&bytes)?;
        file.persist(directory.join("picker-window.json"))?;
        Ok(())
    };
    if let Err(error) = write() {
        eprintln!("Could not remember picker geometry: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_physical_origins_prefer_the_saved_scale_and_accept_old_geometry() {
        let mut saved: Geometry =
            serde_json::from_str(r#"{"x":1700,"y":100,"width":592,"height":146}"#).unwrap();
        let retina = ((0, 50, 2880, 1750), 2.0);
        let external = ((1440, 25, 1920, 1055), 1.0);
        let displays = [retina, external];
        assert_eq!(display_index(saved, displays.into_iter()), Some(0));
        saved.scale = Some(1.0);
        assert_eq!(display_index(saved, displays.into_iter()), Some(1));
        assert_eq!(display_index(saved, [retina].into_iter()), Some(0));
        saved.x = -1000;
        assert_eq!(display_index(saved, displays.into_iter()), None);
    }

    #[test]
    fn shelf_and_panel_sizes_follow_count_without_overwriting_custom_geometry() {
        assert_eq!(shelf_size(1), (360.0, 146.0));
        assert_eq!(shelf_size(5), (592.0, 146.0));
        assert_eq!(shelf_size(7), (476.0, 244.0));
        assert_eq!(shelf_size(10), (592.0, 244.0));
        for width in [592.0, 592.4, 800.0] {
            let mut state = Memory {
                picker: Some(Geometry {
                    x: -850,
                    y: 30,
                    width,
                    height: 146.0,
                    scale: None,
                }),
                ..Default::default()
            };
            let panel = state
                .present(Layout {
                    slots: 5,
                    panel: Some(Panel::Settings),
                })
                .unwrap();
            assert_eq!((panel.width, panel.height), (420.0, 343.0));
            assert_eq!(state.picker.unwrap().width, width);
            assert!(
                state
                    .present(Layout {
                        slots: 10,
                        panel: Some(Panel::Settings)
                    })
                    .is_none()
            );
            let picker = state
                .present(Layout {
                    slots: 10,
                    panel: None,
                })
                .unwrap();
            assert_eq!((picker.x, picker.y), (-850, 30));
            assert_eq!(
                (picker.width, picker.height),
                if width == 800.0 {
                    (800.0, 146.0)
                } else {
                    shelf_size(10)
                }
            );
            assert!(
                state
                    .present(Layout {
                        slots: 10,
                        panel: None
                    })
                    .is_none()
            );
        }
    }

    #[test]
    fn small_fractional_work_area_limits_even_the_minimum_and_an_open_panel() {
        let panel = Geometry {
            x: -4,
            y: -3,
            width: 420.0,
            height: 343.0,
            scale: None,
        };
        let fitted = bounded(panel, (-400, -200, 400, 200), 1.25).unwrap();
        assert_eq!((fitted.width, fitted.height), (304.0, 120.0));
        assert_eq!((fitted.x, fitted.y), (-400, -200));
        let larger = bounded(panel, (-1280, -900, 1280, 900), 1.5).unwrap();
        assert!(f64::from(larger.x) + 436.0 * 1.5 <= 0.0);
        assert!(f64::from(larger.y) + 383.0 * 1.5 <= 0.0);
    }

    #[test]
    fn activity_never_widens_a_narrow_picker_and_panels_do_not_accumulate() {
        let mut state = Memory {
            picker: Some(Geometry {
                x: 10,
                y: 20,
                width: 335.0,
                height: 160.0,
                scale: None,
            }),
            ..Default::default()
        };
        for (panel, expected) in [
            (Some(Panel::Setup), (420.0, 248.0)),
            (Some(Panel::Settings), (420.0, 343.0)),
            (Some(Panel::Activity), (335.0, 220.0)),
            (None, (335.0, 160.0)),
        ] {
            let size = state.present(Layout { slots: 5, panel }).unwrap();
            assert_eq!((size.width, size.height), expected);
        }
        assert!(serde_json::from_str::<Layout>(r#"{"slots":5,"width":2000}"#).is_err());
        assert!(serde_json::from_str::<Layout>(r#"{"slots":5,"panel":"other"}"#).is_err());
    }

    #[test]
    fn removed_display_and_oversized_preferences_stay_in_work_area() {
        let saved = Geometry {
            x: 9000,
            y: -8000,
            width: 3000.0,
            height: 2000.0,
            scale: None,
        };
        let restored = bounded(saved, (0, 50, 1440, 850), 2.0).unwrap();
        assert_eq!(restored.width, 704.0);
        assert_eq!(restored.height, 385.0);
        assert_eq!(restored.x, 0);
        assert_eq!(restored.y, 50);
    }
    #[test]
    fn negative_display_origin_and_deliberate_resize_survive() {
        let saved = Geometry {
            x: -1500,
            y: 100,
            width: 840.0,
            height: 380.0,
            scale: None,
        };
        let restored = bounded(saved, (-1920, 0, 1920, 1080), 1.0).unwrap();
        assert_eq!(restored.x, saved.x);
        assert_eq!(restored.y, saved.y);
        assert_eq!(restored.width, saved.width);
        assert_eq!(restored.height, saved.height);
    }
    #[test]
    fn invalid_or_tiny_sizes_are_rejected_or_clamped() {
        let saved = Geometry {
            x: 0,
            y: 0,
            width: 1.0,
            height: 1.0,
            scale: None,
        };
        let restored = bounded(saved, (0, 0, 1920, 1080), 1.0).unwrap();
        assert_eq!((restored.width, restored.height), (320.0, 128.0));
        assert!(
            bounded(
                Geometry {
                    width: f64::NAN,
                    ..saved
                },
                (0, 0, 1920, 1080),
                1.0
            )
            .is_none()
        );
    }
}
