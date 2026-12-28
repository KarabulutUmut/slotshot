use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use image::{ImageFormat, RgbaImage};

pub const UNAVAILABLE: &str =
    "Export folder unavailable. Reconnect the drive or choose another folder in Settings.";

pub fn folder_error(error: io::Error) -> String {
    // tempfile errors can include the private staging path.
    match error.kind() {
        io::ErrorKind::AlreadyExists => {
            "Could not find an unused PNG name. Retry or choose another folder in Settings.".into()
        }
        io::ErrorKind::StorageFull => {
            "The export drive is full. Free up space or choose another folder in Settings.".into()
        }
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            "Cannot write to the export folder. Check access or choose another folder in Settings."
                .into()
        }
        _ => UNAVAILABLE.into(),
    }
}

pub fn png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|e| format!("Could not encode the PNG: {e}"))?;
    Ok(bytes.into_inner())
}

/// Only publish a complete, synced file. On collision, retry the same file
/// under the next name. Drop attempts to remove only our temporary file.
fn write_unique(
    directory: &Path,
    stem: &str,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let mut staged = tempfile::Builder::new()
        .prefix(".slotshot-export-")
        .suffix(".tmp")
        .tempfile_in(directory)?;
    write(staged.as_file_mut())?;
    staged.as_file().sync_all()?;

    for suffix in 0..10_000 {
        let path = directory.join(format!("{stem}-{suffix}.png"));
        match staged.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => staged = e.file,
            Err(e) => return Err(e.error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

pub fn save_bytes(directory: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("Could not read the system clock: {e}"))?
        .as_millis();
    write_unique(directory, &format!("Slotshot-{timestamp}"), |file| {
        file.write_all(bytes)
    })
    .map_err(folder_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command, sync::Barrier, thread};

    #[test]
    fn png_roundtrips_exact_pixels_and_collisions_preserve_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let image = RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]));
        let bytes = png(&image).unwrap();
        let save = || write_unique(dir.path(), "capture", |file| file.write_all(&bytes)).unwrap();
        let first = save();
        let second = save();
        assert_eq!(first, dir.path().join("capture-0.png"));
        assert_eq!(second, dir.path().join("capture-1.png"));
        assert_eq!(fs::read(&first).unwrap(), bytes);
        assert_eq!(image::open(&second).unwrap().into_rgba8(), image);
    }

    #[test]
    fn reports_unwritable_destination_without_creating_an_export() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let error = save_bytes(file.path(), &png(&RgbaImage::new(1, 1)).unwrap()).unwrap_err();
        assert!(error.contains("Settings"));
        assert_eq!(file.as_file().metadata().unwrap().len(), 0);
    }

    #[test]
    fn interrupted_export_has_no_partial_final_name() {
        const CHILD: &str = "SLOTSHOT_TEST_INTERRUPT_EXPORT";
        let bytes = png(&RgbaImage::from_fn(128, 128, |x, y| {
            image::Rgba([(x * y) as u8, (x ^ y) as u8, x as u8, 255])
        }))
        .unwrap();
        let partial = &bytes[..4096];
        if let Some(dir) = std::env::var_os(CHILD) {
            // Exit this test subprocess mid-write, without running destructors.
            write_unique(Path::new(&dir), "Slotshot-123", |file| {
                file.write_all(partial)?;
                file.sync_all()?;
                std::process::exit(73);
            })
            .unwrap();
            unreachable!();
        }

        let dir = tempfile::tempdir().unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "export::tests::interrupted_export_has_no_partial_final_name",
            ])
            .env(CHILD, dir.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(73), "{output:?}");
        let mut files = fs::read_dir(dir.path()).unwrap();
        let leftover = files.next().unwrap().unwrap().path();
        assert!(files.next().is_none());
        assert_eq!(fs::read(&leftover).unwrap(), partial);
        assert_eq!(leftover.extension().unwrap(), "tmp", "{leftover:?}");

        let saved = save_bytes(dir.path(), &bytes).unwrap();
        assert_eq!(fs::read(saved).unwrap(), bytes);
        assert_eq!(fs::read(leftover).unwrap(), partial);
    }

    #[test]
    fn failed_write_cleans_only_its_own_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let unrelated = dir.path().join(".slotshot-export-keep.tmp");
        fs::write(&unrelated, b"keep").unwrap();
        let bytes = png(&RgbaImage::new(4, 4)).unwrap();
        for (kind, guidance) in [
            (io::ErrorKind::StorageFull, "Free up space"),
            (io::ErrorKind::PermissionDenied, "Check access"),
        ] {
            let error = write_unique(dir.path(), "capture", |file| {
                file.write_all(&bytes[..16])?;
                assert!(!dir.path().join("capture-0.png").exists());
                Err(kind.into())
            })
            .unwrap_err();
            assert_eq!(error.kind(), kind);
            assert!(folder_error(error).contains(guidance));
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            assert_eq!(fs::read(&unrelated).unwrap(), b"keep");
        }
        // A missing parent at publication must also discard the synced stage.
        assert!(
            write_unique(dir.path(), "missing/capture", |file| file.write_all(&bytes)).is_err()
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(fs::read(&unrelated).unwrap(), b"keep");
        let saved = write_unique(dir.path(), "capture", |file| file.write_all(&bytes)).unwrap();
        assert_eq!(fs::read(saved).unwrap(), bytes);
    }

    #[test]
    fn competing_writers_keep_every_png_and_the_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let directory = dir.path();
        let existing = directory.join("Slotshot-123-0.png");
        let earlier = png(&RgbaImage::new(8, 8)).unwrap();
        fs::write(&existing, &earlier).unwrap();
        let start = &Barrier::new(8);
        thread::scope(|scope| {
            let writers: Vec<_> = (0..8)
                .map(|id| {
                    scope.spawn(move || {
                        let bytes =
                            png(&RgbaImage::from_pixel(16, 8, image::Rgba([id, 1, 2, 255])))
                                .unwrap();
                        start.wait();
                        let path =
                            write_unique(directory, "Slotshot-123", |file| file.write_all(&bytes))
                                .unwrap();
                        (path, bytes)
                    })
                })
                .collect();
            for writer in writers {
                let (path, bytes) = writer.join().unwrap();
                assert_eq!(fs::read(path).unwrap(), bytes);
            }
        });
        assert_eq!(fs::read(existing).unwrap(), earlier);
        assert_eq!(fs::read_dir(directory).unwrap().count(), 9);
    }
}
