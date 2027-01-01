use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::{capture::MAX_PIXELS, export};

mod png;

type Result<T> = std::result::Result<T, String>;
static NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub token: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    revision: u64,
    slots: Vec<Option<Entry>>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    version: u8,
    export_directory: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub slots: Vec<Option<Entry>>,
    pub revision: u64,
    pub export_directory: Option<String>,
    pub default_directory: Option<String>,
    pub warning: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ExportResult {
    pub saved: Vec<String>,
    pub failed: Vec<String>,
}

pub struct Store {
    root: PathBuf,
    config: PathBuf,
    manifest: Manifest,
    persisted: bool,
    settings: Settings,
    _lock: File,
}

fn error(e: impl std::fmt::Display) -> String {
    format!("Local storage: {e}")
}

fn directory(path: &Path) -> Result<PathBuf> {
    fs::create_dir_all(path).map_err(error)?;
    if fs::symlink_metadata(path)
        .map_err(error)?
        .file_type()
        .is_symlink()
    {
        return Err("Managed storage cannot be a symbolic link.".into());
    }
    fs::canonicalize(path).map_err(error)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(error(e)),
        Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
            Err("Managed metadata must be a regular file.".into())
        }
        Ok(meta) if meta.len() > 64 * 1024 => Err("Managed metadata is too large.".into()),
        Ok(_) => serde_json::from_slice(&fs::read(path).map_err(error)?)
            .map(Some)
            .map_err(error),
    }
}

/// tempfile uses atomic replacement on both macOS and Windows. A failed persist
/// leaves the previous destination intact; the staging file is removed on drop.
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    // tempfile's Display text can include the private staging path.
    let mut temp = tempfile::Builder::new()
        .prefix(".stage-")
        .tempfile_in(path.parent().ok_or("Missing parent directory.")?)
        .map_err(|e| error(e.kind()))?;
    temp.write_all(bytes).map_err(error)?;
    temp.as_file().sync_all().map_err(error)?;
    // Verify the staged bytes before they can become a committed generation or
    // metadata. Stream comparison bounds memory even for a large selected PNG.
    temp.as_file_mut().rewind().map_err(error)?;
    let mut buffer = [0u8; 64 * 1024];
    for expected in bytes.chunks(buffer.len()) {
        temp.as_file_mut()
            .read_exact(&mut buffer[..expected.len()])
            .map_err(error)?;
        if &buffer[..expected.len()] != expected {
            return Err(
                "Staged file verification failed; the previous assignment is unchanged.".into(),
            );
        }
    }
    temp.persist(path).map_err(|e| error(e.error.kind()))?;
    Ok(())
}

fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(path)
        .and_then(|file| file.sync_all())
        .map_err(error)?;
    #[cfg(not(unix))]
    let _ = path; // Windows replacement is provided by tempfile's MoveFileExW.
    Ok(())
}

fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 64 && token.bytes().all(|c| c.is_ascii_digit() || c == b'-')
}

fn managed_token(name: &str) -> Option<&str> {
    name.strip_prefix("image-")
        .or_else(|| name.strip_prefix("thumb-"))?
        .strip_suffix(".png")
        .filter(|token| valid_token(token))
}

impl Store {
    pub fn open(root: PathBuf, config: PathBuf) -> Result<Self> {
        let root = directory(&root)?;
        let config = directory(&config)?;
        let lock_path = root.join("store.lock");
        if fs::symlink_metadata(&lock_path)
            .is_ok_and(|m| !m.is_file() || m.file_type().is_symlink())
        {
            return Err("Managed lock must be a regular file.".into());
        }
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)
            .map_err(error)?;
        lock.try_lock().map_err(|_| {
            "Local slots are open in another Slotshot instance. Close it and retry.".to_string()
        })?;

        let settings = read_json(&config.join("settings.json"))?.unwrap_or(Settings {
            version: 1,
            ..Settings::default()
        });
        if settings.version != 1 {
            return Err("Unsupported local storage version. No files were removed.".into());
        }
        let mut store = Self {
            root,
            config,
            manifest: Manifest {
                version: 1,
                revision: 0,
                slots: vec![None; 5],
            },
            persisted: false,
            settings,
            _lock: lock,
        };
        store.reload()?;
        Ok(store)
    }

    fn read_manifest(&self, pending: Option<&str>) -> Result<Option<Manifest>> {
        const MISSING: &str = "Slot information is unavailable because manifest.json is missing. \
            Files were preserved. Restore the original manifest and choose Reload.";
        const UNREADABLE: &str = "Slot information could not be read. Files were preserved. \
            Restore access or the original manifest and choose Reload.";
        let Some(manifest) =
            read_json::<Manifest>(&self.root.join("manifest.json")).map_err(|_| UNREADABLE)?
        else {
            if self.persisted {
                return Err(MISSING.into());
            }
            // Only a new store can lack metadata. At its first commit, the
            // generation just written by this assignment is already on disk.
            for entry in fs::read_dir(&self.root).map_err(|_| UNREADABLE)? {
                let name = entry.map_err(|_| UNREADABLE)?.file_name();
                if let Some(token) = managed_token(&name.to_string_lossy())
                    && Some(token) != pending
                {
                    return Err(MISSING.into());
                }
            }
            return Ok(None);
        };
        if manifest.version != 1 {
            return Err("Unsupported local storage version. No files were removed.".into());
        }
        if !(1..=10).contains(&manifest.slots.len()) {
            return Err("Invalid persisted slot count. No files were removed.".into());
        }
        let mut tokens = HashSet::new();
        for entry in manifest.slots.iter().flatten() {
            if !valid_token(&entry.token)
                || !tokens.insert(&entry.token)
                || entry.width == 0
                || entry.height == 0
                || u64::from(entry.width) * u64::from(entry.height) > MAX_PIXELS
            {
                return Err("Invalid persisted slot assignment. No files were removed.".into());
            }
        }
        Ok(Some(manifest))
    }

    pub fn reload(&mut self) -> Result<()> {
        if let Some(manifest) = self.read_manifest(None)? {
            self.manifest = manifest;
            self.persisted = true;
        }
        Ok(())
    }

    fn ensure_current(&self, pending: Option<&str>) -> Result<()> {
        if self.read_manifest(pending)?.as_ref() != self.persisted.then_some(&self.manifest) {
            return Err(
                "Slot information changed on disk. Files were preserved. Choose Reload.".into(),
            );
        }
        Ok(())
    }

    pub fn current_revision(&self) -> Result<u64> {
        self.ensure_current(None)?;
        Ok(self.manifest.revision)
    }

    fn path(&self, token: &str, thumbnail: bool) -> PathBuf {
        self.root.join(format!(
            "{}-{token}.png",
            if thumbnail { "thumb" } else { "image" }
        ))
    }

    fn trusted_file(&self, token: &str, thumbnail: bool) -> Result<PathBuf> {
        if !valid_token(token) {
            return Err("Invalid image identifier.".into());
        }
        let path = self.path(token, thumbnail);
        let meta = fs::symlink_metadata(&path).map_err(error)?;
        if meta.file_type().is_symlink()
            || !meta.is_file()
            || fs::canonicalize(&path).map_err(error)?.parent() != Some(self.root.as_path())
        {
            return Err("Screenshot must be a regular file in managed storage.".into());
        }
        Ok(path)
    }

    pub fn view(&self) -> View {
        View {
            slots: self.manifest.slots.clone(),
            revision: self.manifest.revision,
            export_directory: self
                .settings
                .export_directory
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            default_directory: None,
            warning: self.manifest.slots.iter().flatten()
                .filter_map(|entry| self.trusted_file(&entry.token, false).err())
                .next().map(|e| format!("A slot source is unavailable: {e}. Restore access or Clear the affected slot.")),
        }
    }

    pub fn reconcile(&self) -> Result<()> {
        self.ensure_current(None)?;
        let retained: HashSet<_> = self
            .manifest
            .slots
            .iter()
            .flatten()
            .flat_map(|e| [self.path(&e.token, false), self.path(&e.token, true)])
            .collect();
        let mut failures = Vec::new();
        for dir in [&self.root, &self.config] {
            for entry in fs::read_dir(dir).map_err(error)? {
                let entry = entry.map_err(error)?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if (name.starts_with(".stage-")
                    || (self.persisted && dir == &self.root && managed_token(&name).is_some()))
                    && !retained.contains(&entry.path())
                    && let Err(e) = fs::remove_file(entry.path())
                {
                    failures.push(e.to_string());
                }
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "Changes committed, but obsolete files could not be deleted: {}. Retry cleanup or restart Slotshot.",
                failures.join("; ")
            ))
        }
    }

    fn commit(&mut self, mut next: Manifest, pending: Option<&str>) -> Result<()> {
        self.ensure_current(pending)?;
        next.revision = self
            .manifest
            .revision
            .checked_add(1)
            .ok_or("Storage revision overflow.")?;
        atomic_write(
            &self.root.join("manifest.json"),
            &serde_json::to_vec(&next).map_err(error)?,
        )?;
        self.manifest = next;
        self.persisted = true;
        sync_directory(&self.root)?;
        self.reconcile()
    }

    pub fn validate_target(&self, slot: Option<usize>, revision: u64) -> Result<usize> {
        if revision != self.manifest.revision {
            return Err("Slots changed. Select a destination again.".into());
        }
        match slot {
            Some(id) if id > 0 && id <= self.manifest.slots.len() => Ok(id - 1),
            Some(_) => Err("Invalid slot number.".into()),
            None => Err("Choose a destination slot.".into()),
        }
    }

    #[cfg(test)]
    pub fn assign(
        &mut self,
        slot: Option<usize>,
        revision: u64,
        image: &RgbaImage,
    ) -> Result<usize> {
        self.assign_encoded(slot, revision, image, &export::png(image)?)
    }

    pub fn assign_encoded(
        &mut self,
        slot: Option<usize>,
        revision: u64,
        image: &RgbaImage,
        png: &[u8],
    ) -> Result<usize> {
        let index = self.validate_target(slot, revision)?;
        png::check_original(png, image.dimensions())
            .map_err(|_| "Invalid capture PNG. The previous assignment is unchanged.")?;
        self.reconcile()?;
        let token = format!(
            "{}-{}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(error)?
                .as_nanos(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        // Unique immutable generations: an interrupted write never damages the old slot.
        atomic_write(&self.path(&token, false), png)?;
        let thumbnail = png::thumbnail(image);
        atomic_write(&self.path(&token, true), &export::png(&thumbnail)?)?;
        sync_directory(&self.root)?;
        let mut next = self.manifest.clone();
        next.slots[index] = Some(Entry {
            token: token.clone(),
            width: image.width(),
            height: image.height(),
        });
        self.commit(next, Some(&token))?;
        Ok(index + 1)
    }

    pub fn selected(&self, ids: &[usize]) -> Result<Vec<&Entry>> {
        if ids.is_empty() || ids.len() > 10 {
            return Err("Select between 1 and 10 occupied slots.".into());
        }
        let mut seen = HashSet::new();
        ids.iter()
            .map(|id| {
                if !seen.insert(id) {
                    return Err("Duplicate slot number.".into());
                }
                id.checked_sub(1)
                    .and_then(|i| self.manifest.slots.get(i))
                    .and_then(Option::as_ref)
                    .ok_or_else(|| "Selection contains an empty or invalid slot.".into())
            })
            .collect()
    }

    pub fn drag_files(&self, ids: &[usize]) -> Result<Vec<PathBuf>> {
        self.ensure_current(None)?;
        ids.iter()
            .zip(self.selected(ids)?)
            .map(|(id, entry)| {
                let path = self.trusted_file(&entry.token, false)?;
                let size = (entry.width, entry.height);
                let bytes = png::read(&path, size)?;
                png::check_original(&bytes, size).map_err(|e| format!("Slot {id}: {e}"))?;
                Ok(path)
            })
            .collect()
    }

    fn original(&self, entry: &Entry) -> Result<(Vec<u8>, RgbaImage)> {
        let size = (entry.width, entry.height);
        let bytes = self
            .trusted_file(&entry.token, false)
            .and_then(|path| png::read(&path, size))
            .map_err(
                |_| "Cannot read the original PNG. Check access or restore it, then choose Reload.",
            )?;
        let image = png::decode(&bytes, size, false)?;
        Ok((bytes, image))
    }

    fn preview(&self, entry: &Entry) -> Result<(Vec<u8>, RgbaImage)> {
        let path = self.path(&entry.token, true);
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                // Never follow or replace a symlink, including a dangling one.
                self.trusted_file(&entry.token, true)?;
                if meta.len() <= png::byte_limit(png::PREVIEW)? {
                    let bytes = png::read(&path, png::PREVIEW)?;
                    if let Ok(image) = png::decode(&bytes, (entry.width, entry.height), true) {
                        return Ok((bytes, image));
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(error(e)),
        }

        let (_, original) = self.original(entry)?;
        let thumbnail = png::thumbnail(&original);
        let bytes = export::png(&thumbnail)?;
        self.ensure_current(None)?;
        atomic_write(&path, &bytes)?;
        Ok((bytes, thumbnail))
    }

    pub fn thumbnail(&self, id: usize, token: &str) -> Result<Vec<u8>> {
        let entry = self.selected(&[id])?[0];
        // A replacement may have committed between slot_view and this request.
        if entry.token != token {
            return Err("The slot changed. Choose Reload to refresh its preview.".into());
        }
        self.preview(entry).map(|(bytes, _)| bytes)
    }

    pub fn drag_icon(&self, id: usize) -> Result<Vec<u8>> {
        // Only pass freshly encoded pixels to the native image loader.
        let (_, image) = self.preview(self.selected(&[id])?[0])?;
        export::png(&image)
    }

    pub fn clear(&mut self, ids: &[usize], revision: u64) -> Result<()> {
        if revision != self.manifest.revision {
            return Err("Slots changed. Review the selection again.".into());
        }
        self.selected(ids)?;
        let mut next = self.manifest.clone();
        for id in ids {
            next.slots[id - 1] = None;
        }
        self.commit(next, None)
    }

    pub fn resize(&mut self, count: usize, revision: u64, confirmed: bool) -> Result<()> {
        if !(1..=10).contains(&count) {
            return Err("Choose 1–10 slots.".into());
        }
        if revision != self.manifest.revision {
            return Err("Slots changed. Review the count change again.".into());
        }
        if self.manifest.slots.iter().skip(count).any(Option::is_some) && !confirmed {
            return Err("Confirmation required before deleting occupied slots.".into());
        }
        let mut next = self.manifest.clone();
        next.slots.resize(count, None);
        self.commit(next, None)
    }

    // Export folders belong to the user. Never create missing mount points or
    // follow a replacement link into a different folder.
    fn check_export_folder(&self, path: &Path) -> Result<PathBuf> {
        if !fs::symlink_metadata(path)
            .map_err(export::folder_error)?
            .is_dir()
        {
            return Err(export::UNAVAILABLE.into());
        }
        let canonical = fs::canonicalize(path).map_err(export::folder_error)?;
        if canonical.starts_with(&self.root) || canonical.starts_with(&self.config) {
            return Err(
                "Choose an export folder outside Slotshot's managed storage in Settings.".into(),
            );
        }
        Ok(canonical)
    }

    pub fn configure(&mut self, destination: PathBuf) -> Result<()> {
        let destination = self.check_export_folder(&destination)?;
        let probe = tempfile::Builder::new()
            .prefix(".slotshot-check-")
            .tempfile_in(&destination)
            .map_err(export::folder_error)?;
        probe.as_file().sync_all().map_err(export::folder_error)?;
        probe.close().map_err(export::folder_error)?;
        let settings = Settings {
            version: 1,
            export_directory: Some(destination),
        };
        atomic_write(
            &self.config.join("settings.json"),
            &serde_json::to_vec(&settings).map_err(error)?,
        )?;
        self.settings = settings;
        sync_directory(&self.config)
    }

    pub fn configured_folder(&self) -> Result<&Path> {
        self.settings
            .export_directory
            .as_deref()
            .ok_or_else(|| "Choose an export folder first.".into())
    }

    pub fn export_directory(&self) -> Result<&Path> {
        let path = self.configured_folder()?;
        if self.check_export_folder(path)? != path {
            return Err(export::UNAVAILABLE.into());
        }
        Ok(path)
    }

    pub fn save_export(&self, png: &[u8]) -> Result<PathBuf> {
        export::save_bytes(self.export_directory()?, png)
    }

    pub fn export_selected(&self, ids: &[usize]) -> Result<ExportResult> {
        self.ensure_current(None)?;
        let entries = self.selected(ids)?;
        self.export_directory()
            .map_err(|e| format!("No PNGs saved. {e}"))?;
        let mut result = ExportResult {
            saved: vec![],
            failed: vec![],
        };
        for (id, entry) in ids.iter().zip(entries) {
            let save = self
                .original(entry)
                .and_then(|(bytes, _)| self.save_export(&bytes));
            match save {
                Ok(path) => result.saved.push(path.to_string_lossy().into_owned()),
                Err(e) => result.failed.push(format!("Slot {id}: {e}")),
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, ffi::OsString};

    fn try_open(temp: &tempfile::TempDir) -> Result<Store> {
        Store::open(temp.path().join("data"), temp.path().join("config"))
    }
    fn open(temp: &tempfile::TempDir) -> Store {
        try_open(temp).unwrap()
    }

    fn configure_exports(store: &mut Store, temp: &tempfile::TempDir) {
        let folder = temp.path().join("exports");
        fs::create_dir(&folder).unwrap();
        store.configure(folder).unwrap();
    }
    fn image(color: u8) -> RgbaImage {
        RgbaImage::from_pixel(640, 480, image::Rgba([color, 20, 30, 255]))
    }
    fn files(store: &Store) -> Vec<PathBuf> {
        fs::read_dir(&store.root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "png"))
            .collect()
    }

    fn snapshot(root: &Path) -> BTreeMap<OsString, Vec<u8>> {
        fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_name() != "store.lock")
            .map(|entry| (entry.file_name(), fs::read(entry.path()).unwrap()))
            .collect()
    }

    #[test]
    fn missing_manifest_preserves_every_generation_across_restarts() {
        for keep in ["", "image-", "thumb-"] {
            let temp = tempfile::tempdir().unwrap();
            let mut store = open(&temp);
            for id in [1, 3, 5] {
                store
                    .assign(Some(id), store.manifest.revision, &image(id as u8))
                    .unwrap();
            }
            for file in files(&store) {
                if !file
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(keep)
                {
                    fs::remove_file(file).unwrap();
                }
            }
            let root = store.root.clone();
            fs::remove_file(root.join("manifest.json")).unwrap();
            let before = snapshot(&root);
            assert_eq!(before.len(), if keep.is_empty() { 6 } else { 3 });
            drop(store);
            for _ in 0..2 {
                let result = try_open(&temp).and_then(|store| store.reconcile());
                let after = snapshot(&root);
                assert_eq!(after.len(), before.len());
                assert!(after == before);
                assert!(result.unwrap_err().contains("preserved"));
            }
        }
    }

    #[test]
    fn assignment_before_first_view_cannot_replace_unindexed_files() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(4), 0, &image(4)).unwrap();
        let root = store.root.clone();
        fs::remove_file(root.join("manifest.json")).unwrap();
        fs::write(root.join(".stage-interrupted"), b"keep").unwrap();
        let before = snapshot(&root);
        drop(store);
        let result = try_open(&temp).and_then(|mut store| store.assign(Some(1), 0, &image(1)));
        assert!(snapshot(&root) == before);
        assert!(result.is_err());
    }

    #[test]
    fn missing_or_malformed_manifest_blocks_live_cleanup_and_mutations() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        configure_exports(&mut store, &temp);
        store.assign(Some(5), 0, &image(5)).unwrap();
        let manifest = store.root.join("manifest.json");
        let mut saved = store.manifest.clone();
        let token = &saved.slots[4].as_ref().unwrap().token;
        let thumbnail = store.path(token, true);
        fs::remove_file(&thumbnail).unwrap();
        fs::remove_file(&manifest).unwrap();
        fs::write(store.path("987", false), b"unreferenced").unwrap();
        fs::write(store.config.join(".stage-interrupted"), b"keep").unwrap();
        for malformed in [false, true] {
            if malformed {
                fs::write(&manifest, b"{").unwrap();
            }
            let before = snapshot(&store.root);
            assert!(store.current_revision().is_err());
            assert!(store.reload().is_err());
            assert!(store.reconcile().is_err());
            assert!(store.thumbnail(5, token).is_err());
            assert!(store.drag_files(&[5]).is_err());
            assert!(store.export_selected(&[5]).is_err());
            assert!(store.clear(&[5], 1).is_err());
            assert!(store.resize(3, 1, true).is_err());
            assert!(store.assign(Some(5), 1, &image(2)).is_err());
            assert!(snapshot(&store.root) == before);
            assert!(store.config.join(".stage-interrupted").exists());
        }
        // A valid restoration can differ from the last view. Only Reload
        // may adopt it, and an earlier confirmation must still be rejected.
        saved.revision = 2;
        fs::write(manifest, serde_json::to_vec(&saved).unwrap()).unwrap();
        assert!(store.clear(&[5], 1).is_err());
        store.reload().unwrap();
        assert_eq!(store.view().revision, 2);
        assert!(store.clear(&[5], 1).is_err());
        store.reconcile().unwrap();
        store.thumbnail(5, token).unwrap();
        assert_eq!(files(&store).len(), 2);
        assert!(!store.config.join(".stage-interrupted").exists());
        store.clear(&[5], 2).unwrap();
        assert!(files(&store).is_empty());
    }

    #[test]
    fn first_run_rechecks_unindexed_files_and_directory_errors() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        let orphan = store.path("123", true);
        fs::write(&orphan, b"preserve").unwrap();
        assert!(store.resize(4, 0, false).is_err());
        assert!(store.assign(Some(1), 0, &image(1)).is_err());
        assert_eq!(fs::read(orphan).unwrap(), b"preserve");
        assert!(!store.root.join("manifest.json").exists());
        store.root.push("unavailable");
        assert!(store.reload().is_err());
    }

    #[test]
    fn staging_errors_do_not_expose_managed_paths() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("private-slot-data").join("thumb-123.png");
        let message = atomic_write(&path, b"test").unwrap_err();
        assert!(!message.contains("private-slot-data"));
        assert!(!message.contains(".stage-"));
    }

    #[test]
    fn only_a_new_store_can_start_without_a_manifest() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        let manifest = store.root.join("manifest.json");
        let unrelated = store.root.join("image-unknown.png");
        fs::write(&unrelated, b"unmanaged").unwrap();
        store.reconcile().unwrap();
        assert_eq!(store.view().slots.len(), 5);
        assert!(!manifest.exists());
        store.resize(3, 0, false).unwrap();
        drop(store);
        let mut store = open(&temp);
        fs::write(store.path("123", true), b"orphan").unwrap();
        store.reconcile().unwrap();
        assert_eq!(files(&store), vec![unrelated]);
        fs::remove_file(&manifest).unwrap();
        assert!(store.resize(5, 1, false).is_err());
        assert!(!manifest.exists());
    }

    #[test]
    fn every_occupied_destination_replaces_directly_and_rejects_stale_revision() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        for slot in 1..=5 {
            store
                .assign(Some(slot), store.view().revision, &image(slot as u8))
                .unwrap();
        }
        let revision = store.view().revision;
        let old = store.drag_files(&[3]).unwrap().remove(0);
        assert!(store.assign(Some(3), revision - 1, &image(9)).is_err());
        assert!(old.exists());
        store.assign(Some(3), revision, &image(9)).unwrap();
        assert!(!old.exists());
        assert_eq!(store.view().slots.iter().filter(|s| s.is_some()).count(), 5);
    }

    #[test]
    fn direct_capture_export_does_not_change_internal_slots_or_revision() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        configure_exports(&mut store, &temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        let before = fs::read(store.root.join("manifest.json")).unwrap();
        let sources = store.drag_files(&[1]).unwrap();
        let exported = store.save_export(&export::png(&image(2)).unwrap()).unwrap();
        assert!(exported.is_file());
        assert_eq!(fs::read(store.root.join("manifest.json")).unwrap(), before);
        assert_eq!(store.drag_files(&[1]).unwrap(), sources);
        assert_eq!(files(&store).len(), 2);
    }

    #[test]
    fn export_loss_after_preparation_preserves_sources_and_retries_the_chosen_folder() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        let folder = temp.path().join("drive").join("screenshots");
        fs::create_dir_all(&folder).unwrap();
        store.configure(folder.clone()).unwrap();
        store.assign(Some(1), 0, &image(1)).unwrap();
        let before = snapshot(&store.root);
        let settings = snapshot(&store.config);
        let png = export::png(&image(2)).unwrap();
        let prepared = store.export_directory().unwrap();
        let drive = temp.path().join("drive");
        let offline = temp.path().join("unplugged");
        fs::rename(&drive, &offline).unwrap();

        for error in [
            store.save_export(&png).unwrap_err(),
            store.export_selected(&[1]).unwrap_err(),
            export::save_bytes(prepared, &png).unwrap_err(),
        ] {
            assert!(error.contains("Settings"), "{error}");
        }
        assert!(store.configure(folder.clone()).is_err());
        assert!(!drive.exists());
        assert!(snapshot(&store.config) == settings);
        fs::rename(&offline, &drive).unwrap();
        let saved = store.save_export(&png).unwrap();
        assert_eq!(fs::read(&saved).unwrap(), png);
        let selected = store.export_selected(&[1]).unwrap();
        assert_eq!(selected.saved.len(), 1);
        assert_eq!(
            fs::read(&selected.saved[0]).unwrap(),
            export::png(&image(1)).unwrap()
        );

        fs::rename(&folder, &offline).unwrap();
        fs::write(&folder, b"keep").unwrap();
        assert!(store.save_export(&png).unwrap_err().contains("Settings"));
        assert!(store.export_selected(&[1]).is_err());
        assert_eq!(fs::read(&folder).unwrap(), b"keep");
        assert!(snapshot(&store.config) == settings);
        let other = temp.path().join("new folder");
        fs::create_dir(&other).unwrap();
        store.configure(other.clone()).unwrap();
        let saved = store.save_export(&png).unwrap();
        assert_eq!(saved.parent().unwrap(), fs::canonicalize(other).unwrap());
        assert_eq!(fs::read(saved).unwrap(), png);
        assert!(snapshot(&store.root) == before);
    }

    #[cfg(unix)]
    #[test]
    fn a_replaced_export_folder_cannot_redirect_screenshots() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        let folder = temp.path().join("exports");
        let other = temp.path().join("other");
        fs::create_dir(&folder).unwrap();
        fs::create_dir(&other).unwrap();
        store.configure(folder.clone()).unwrap();
        fs::remove_dir(&folder).unwrap();
        for target in [&other, &store.root, &store.config] {
            std::os::unix::fs::symlink(target, &folder).unwrap();
            let before = snapshot(target);
            assert!(store.save_export(&export::png(&image(1)).unwrap()).is_err());
            assert!(snapshot(target) == before);
            fs::remove_file(&folder).unwrap();
        }
    }

    #[test]
    fn invalid_pending_png_cannot_replace_an_existing_image() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        let before = fs::read(store.root.join("manifest.json")).unwrap();
        let files_before = files(&store);
        assert!(
            store
                .assign_encoded(Some(1), 1, &image(2), b"not a PNG")
                .is_err()
        );
        let wrong_size = export::png(&RgbaImage::new(1, 1)).unwrap();
        assert!(
            store
                .assign_encoded(Some(1), 1, &image(2), &wrong_size)
                .is_err()
        );
        let damaged = damaged_payload(&export::png(&image(2)).unwrap());
        assert!(
            store
                .assign_encoded(Some(1), 1, &image(2), &damaged)
                .is_err()
        );
        assert_eq!(fs::read(store.root.join("manifest.json")).unwrap(), before);
        assert_eq!(files(&store), files_before);
        assert_eq!(
            image::open(&store.drag_files(&[1]).unwrap()[0])
                .unwrap()
                .into_rgba8(),
            image(1)
        );
    }

    fn damaged_payload(png: &[u8]) -> Vec<u8> {
        let mut damaged = png.to_vec();
        let idat = damaged.windows(4).position(|w| w == b"IDAT").unwrap();
        damaged[idat + 8] ^= 1;
        // Header-only probes still report plausible dimensions.
        image::ImageReader::with_format(std::io::Cursor::new(&damaged), image::ImageFormat::Png)
            .into_dimensions()
            .unwrap();
        damaged
    }

    #[test]
    fn stale_thumbnail_requests_cannot_read_or_repair_a_replacement() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        let old = store.selected(&[1]).unwrap()[0].token.clone();
        store.assign(Some(1), 1, &image(2)).unwrap();
        let current = &store.selected(&[1]).unwrap()[0].token;
        let path = store.path(current, true);
        assert!(store.thumbnail(1, &old).is_err());
        fs::remove_file(&path).unwrap();
        assert!(store.thumbnail(1, &old).is_err());
        assert!(!path.exists());
        let repaired = store.thumbnail(1, current).unwrap();
        assert_eq!(fs::read(path).unwrap(), repaired);
        store.clear(&[1], 2).unwrap();
        assert!(store.thumbnail(1, &old).is_err());
    }

    #[test]
    fn wide_thumbnails_match_after_repair_and_legacy_previews_stay_usable() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store
            .assign(Some(1), 0, &RgbaImage::new(1920, 1080))
            .unwrap();
        let entry = store.selected(&[1]).unwrap()[0];
        let path = store.path(&entry.token, true);
        let preview = fs::read(&path).unwrap();
        let decoded = image::load_from_memory(&preview).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (320, 180));
        fs::remove_file(&path).unwrap();
        assert_eq!(store.thumbnail(1, &entry.token).unwrap(), preview);
        assert_eq!(fs::read(&path).unwrap(), preview);

        let legacy = export::png(&image::imageops::thumbnail(&image(42), 320, 240)).unwrap();
        fs::write(&path, &legacy).unwrap();
        fs::write(store.path(&entry.token, false), b"unreadable original").unwrap();
        assert_eq!(store.thumbnail(1, &entry.token).unwrap(), legacy);
        assert_eq!(fs::read(path).unwrap(), legacy);
    }

    #[test]
    fn invalid_previews_are_replaced_only_from_a_valid_original() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        store.assign(Some(2), 1, &image(2)).unwrap();
        let entry = store.selected(&[1]).unwrap()[0];
        let path = store.path(&entry.token, true);
        let source = store.path(&entry.token, false);
        let preview = fs::read(&path).unwrap();
        let original = fs::read(&source).unwrap();
        for invalid in [
            b"not a PNG".to_vec(),
            preview[..preview.len() - 1].to_vec(),
            damaged_payload(&preview),
            export::png(&RgbaImage::new(321, 240)).unwrap(),
            export::png(&RgbaImage::new(10, 10)).unwrap(),
            vec![0; 512 * 1024],
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(store.thumbnail(1, &entry.token).unwrap() == preview);
            assert!(fs::read(&path).unwrap() == preview);
        }
        assert!(fs::read(&source).unwrap() == original);
        fs::write(&source, damaged_payload(&original)).unwrap();
        fs::write(&path, b"broken").unwrap();
        let before = snapshot(&store.root);
        let error = store.thumbnail(1, &entry.token).unwrap_err();
        assert!(!error.contains(&entry.token));
        let other = store.selected(&[2]).unwrap()[0];
        assert!(store.thumbnail(2, &other.token).is_ok());
        assert!(snapshot(&store.root) == before);
        fs::write(&source, original).unwrap();
        assert_eq!(store.thumbnail(1, &entry.token).unwrap(), preview);
    }

    #[test]
    fn invalid_originals_block_drag_and_only_their_own_export() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        configure_exports(&mut store, &temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        store.assign(Some(2), 1, &image(2)).unwrap();
        let entry = store.selected(&[1]).unwrap()[0];
        let source = store.path(&entry.token, false);
        let original = fs::read(&source).unwrap();
        let healthy = fs::read(&store.drag_files(&[2]).unwrap()[0]).unwrap();
        for invalid in [
            original[..40].to_vec(),
            original[..original.len() - 1].to_vec(),
            damaged_payload(&original),
            export::png(&RgbaImage::new(639, 480)).unwrap(),
            vec![0; 2 * 1024 * 1024],
        ] {
            fs::write(&source, &invalid).unwrap();
            let result = store.export_selected(&[1, 2]).unwrap();
            assert_eq!(result.saved.len(), 1);
            assert!(fs::read(&result.saved[0]).unwrap() == healthy);
            assert_eq!(result.failed.len(), 1);
            assert!(result.failed[0].starts_with("Slot 1"));
            assert!(!result.failed[0].contains(&entry.token));
            let error = store.drag_files(&[2, 1]).unwrap_err();
            assert!(!error.contains(&entry.token));
            assert!(fs::read(&source).unwrap() == invalid);
        }
        fs::write(&source, original).unwrap();
        assert_eq!(store.drag_files(&[2, 1]).unwrap().len(), 2);
        assert_eq!(store.export_selected(&[1, 2]).unwrap().saved.len(), 2);
    }

    #[test]
    fn assignment_replacement_restart_and_derivative_regeneration() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        assert_eq!(store.assign(Some(1), 0, &image(10)).unwrap(), 1);
        let old = store.drag_files(&[1]).unwrap().remove(0);
        let entry = store.selected(&[1]).unwrap()[0];
        let thumb = image::load_from_memory(&store.thumbnail(1, &entry.token).unwrap()).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (320, 240));
        assert_eq!(store.assign(Some(1), 1, &image(50)).unwrap(), 1);
        assert!(!old.exists());
        assert_eq!(files(&store).len(), 2);
        let token = store.view().slots[0].as_ref().unwrap().token.clone();
        fs::remove_file(store.path(&token, true)).unwrap();
        assert!(!store.thumbnail(1, &token).unwrap().is_empty());
        drop(store);
        let store = open(&temp);
        assert_eq!(store.view().revision, 2);
        assert_eq!(store.view().slots.len(), 5);
        assert_eq!(
            image::open(&store.drag_files(&[1]).unwrap()[0])
                .unwrap()
                .into_rgba8(),
            image(50)
        );
    }

    #[test]
    fn destination_is_required_and_stale_replacement_preserves_files() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.resize(1, 0, false).unwrap();
        assert!(store.assign(Some(0), 1, &image(1)).is_err());
        assert!(store.assign(Some(2), 1, &image(1)).is_err());
        assert_eq!(store.assign(Some(1), 1, &image(1)).unwrap(), 1);
        let source = store.drag_files(&[1]).unwrap();
        assert!(
            store
                .assign(None, 2, &image(2))
                .unwrap_err()
                .contains("Choose a destination")
        );
        assert!(store.assign(Some(1), 1, &image(2)).is_err());
        assert_eq!(store.drag_files(&[1]).unwrap(), source);
        assert_eq!(files(&store).len(), 2);
    }

    #[test]
    fn count_confirmation_cancellation_and_stale_revision_preserve_files() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(5), 0, &image(1)).unwrap();
        let original = store.drag_files(&[5]).unwrap();
        assert!(
            store
                .resize(3, 1, false)
                .unwrap_err()
                .contains("Confirmation")
        );
        assert_eq!(store.view().slots.len(), 5);
        assert!(original[0].exists());
        assert!(store.resize(3, 0, true).is_err());
        store.resize(3, 1, true).unwrap();
        assert!(!original[0].exists());
        assert!(files(&store).is_empty());
        store.resize(10, 2, false).unwrap();
        assert!(store.view().slots.iter().all(Option::is_none));
        assert!(store.resize(0, 3, true).is_err());
        assert!(store.resize(11, 3, true).is_err());
        drop(store);
        assert_eq!(open(&temp).view().slots.len(), 10);
    }

    #[test]
    fn mixed_and_failed_exports_report_each_source_and_keep_completed_files() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        configure_exports(&mut store, &temp);
        for id in 1..=3 {
            store
                .assign(Some(id), store.manifest.revision, &image(id as u8))
                .unwrap();
        }
        let paths = store.drag_files(&[1, 2, 3]).unwrap();
        let originals = paths
            .iter()
            .map(|p| fs::read(p).unwrap())
            .collect::<Vec<_>>();
        fs::remove_file(&paths[1]).unwrap();
        let mixed = store.export_selected(&[1, 2, 3]).unwrap();
        assert_eq!(mixed.saved.len(), 2);
        assert_eq!(mixed.failed.len(), 1);
        assert!(mixed.failed[0].starts_with("Slot 2"));
        assert!(mixed.failed[0].contains("Reload"));
        assert!(fs::read(&mixed.saved[0]).unwrap() == originals[0]);
        assert!(fs::read(&mixed.saved[1]).unwrap() == originals[2]);

        fs::write(&paths[0], b"damaged").unwrap();
        let before = snapshot(store.export_directory().unwrap());
        let failed = store.export_selected(&[1, 2]).unwrap();
        assert!(failed.saved.is_empty());
        assert_eq!(failed.failed.len(), 2);
        assert!(failed.failed[0].starts_with("Slot 1"));
        assert!(failed.failed[1].starts_with("Slot 2"));
        assert!(failed.failed.iter().all(|e| e.contains("Reload")));
        assert!(snapshot(store.export_directory().unwrap()) == before);

        for i in [0, 1] {
            fs::write(&paths[i], &originals[i]).unwrap();
        }
        let retry = store.export_selected(&[1, 2, 3]).unwrap();
        assert!(retry.failed.is_empty());
        assert_eq!(retry.saved.len(), 3);
        assert_eq!(snapshot(store.export_directory().unwrap()).len(), 5);
    }

    #[test]
    fn exports_are_independent_collision_safe_and_not_removed_by_slot_changes() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        configure_exports(&mut store, &temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        store.assign(Some(2), 1, &image(2)).unwrap();
        let result = store.export_selected(&[1, 2]).unwrap();
        assert_eq!(result.saved.len(), 2);
        assert!(result.failed.is_empty());
        let pixels: Vec<_> = result.saved.iter().map(|p| fs::read(p).unwrap()).collect();
        store.assign(Some(1), 2, &image(3)).unwrap();
        store.clear(&[1], 3).unwrap();
        store.resize(1, 4, true).unwrap();
        for (path, expected) in result.saved.iter().zip(pixels) {
            assert_eq!(fs::read(path).unwrap(), expected);
        }
        assert!(store.configure(store.root.clone()).is_err());
        drop(store);
        assert!(
            open(&temp)
                .view()
                .export_directory
                .unwrap()
                .ends_with("exports")
        );
    }

    #[test]
    fn recovery_removes_only_owned_orphans_and_interrupted_writes() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        let orphan = store.path("999-1", false);
        let stage = store.root.join(".stage-interrupted");
        let unrelated = store.root.join("keep.txt");
        for path in [&orphan, &stage, &unrelated] {
            fs::write(path, b"test").unwrap();
        }
        drop(store);
        let store = open(&temp);
        store.reconcile().unwrap();
        assert!(!orphan.exists());
        assert!(!stage.exists());
        assert!(unrelated.exists());
        assert_eq!(files(&store).len(), 2);
    }

    #[test]
    fn failed_replacement_keeps_previous_assignment_and_cleanup_failure_is_retryable() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        let old = store.drag_files(&[1]).unwrap();
        // Force metadata replacement to fail without relying on root/OS permissions.
        fs::remove_file(store.root.join("manifest.json")).unwrap();
        fs::create_dir(store.root.join("manifest.json")).unwrap();
        assert!(store.assign(Some(1), 1, &image(2)).is_err());
        assert!(store.drag_files(&[1]).is_err());
        assert!(old[0].exists());
        fs::remove_dir(store.root.join("manifest.json")).unwrap();
        atomic_write(
            &store.root.join("manifest.json"),
            &serde_json::to_vec(&store.manifest).unwrap(),
        )
        .unwrap();
        assert_eq!(store.drag_files(&[1]).unwrap(), old);
        store.reconcile().unwrap();
        assert_eq!(files(&store).len(), 2);
        let blocked = store.path("888", false);
        fs::create_dir(&blocked).unwrap();
        let error = store.clear(&[1], 1).unwrap_err();
        assert!(error.contains("obsolete files could not be deleted"));
        assert!(store.view().slots[0].is_none());
        fs::remove_dir(blocked).unwrap();
        store.reconcile().unwrap();
        assert!(files(&store).is_empty());
    }

    #[test]
    fn drag_validation_rejects_empty_duplicate_out_of_range_and_missing_sources() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        store.assign(Some(3), 1, &image(3)).unwrap();
        for ids in [
            vec![],
            vec![0],
            vec![11],
            vec![2],
            vec![1, 1],
            vec![1, 2],
            vec![usize::MAX],
        ] {
            assert!(store.drag_files(&ids).is_err(), "{ids:?}");
        }
        let sources = store.drag_files(&[3, 1]).unwrap();
        assert_eq!(sources.len(), 2);
        assert!(sources.iter().all(|p| p.is_absolute() && p.exists()));
        fs::remove_file(&sources[0]).unwrap();
        assert!(store.drag_files(&[1, 3]).is_err());
        let result = store.export_selected(&[1, 3]);
        assert!(result.is_err()); // Initial setup is required.
        configure_exports(&mut store, &temp);
        let partial = store.export_selected(&[1, 3]).unwrap();
        assert_eq!(partial.saved.len(), 1);
        assert_eq!(partial.failed.len(), 1);
    }

    #[test]
    fn rejects_untrusted_metadata_and_parallel_instances_without_cleanup() {
        let temp = tempfile::tempdir().unwrap();
        let store = open(&temp);
        assert!(try_open(&temp).is_err());
        let mut invalid = store.manifest.clone();
        invalid.slots[0] = Some(Entry {
            token: "../../outside".into(),
            width: 1,
            height: 1,
        });
        atomic_write(
            &store.root.join("manifest.json"),
            &serde_json::to_vec(&invalid).unwrap(),
        )
        .unwrap();
        let orphan = store.path("777", false);
        fs::write(&orphan, b"keep until metadata can be read").unwrap();
        drop(store);
        assert!(try_open(&temp).is_err());
        assert!(orphan.exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_never_followed_for_drag_export_or_cleanup() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let mut store = open(&temp);
        store.assign(Some(1), 0, &image(1)).unwrap();
        let path = store.drag_files(&[1]).unwrap().remove(0);
        let outside = temp.path().join("outside.png");
        let token = &store.selected(&[1]).unwrap()[0].token;
        let thumb = store.path(token, true);
        fs::remove_file(&thumb).unwrap();
        symlink(&outside, &thumb).unwrap();
        assert!(store.thumbnail(1, token).is_err());
        assert!(thumb.is_symlink());
        fs::write(&outside, b"private").unwrap();
        assert!(store.drag_icon(1).is_err());
        assert!(thumb.is_symlink());
        fs::remove_file(&path).unwrap();
        symlink(&outside, &path).unwrap();
        assert!(store.drag_files(&[1]).is_err());
        store.clear(&[1], 1).unwrap();
        assert_eq!(fs::read(outside).unwrap(), b"private");
        assert!(!path.exists());
    }
}
