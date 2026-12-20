fn main() {
    // rfd 0.18 links this macOS 11 framework for save filters. The folder
    // picker does not need it, so keep it optional on older Intel Macs.
    if std::env::var("TARGET").as_deref() == Ok("x86_64-apple-darwin") {
        println!("cargo::rustc-link-arg=-Wl,-weak_framework,UniformTypeIdentifiers");
    }

    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "shortcut_view",
            "shortcut_recording",
            "configure_shortcuts",
            "desktop_view",
            "slot_view",
            "slot_thumbnail",
            "clear_slots",
            "resize_slots",
            "save_slots",
            "configure_exports",
            "drag_slots",
            "capture_region",
            "choose_capture_slot",
            "region_ready",
            "region_interactive",
            "finish_region",
            "cancel_region",
        ]),
    ))
    .expect("failed to build Slotshot")
}
