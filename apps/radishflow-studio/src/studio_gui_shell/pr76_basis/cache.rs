//! A per-user, per-profile cache. Nothing is read from the preferences file or
//! the project to decide which local files are trusted.
use super::Record;
use rf_store::{FileOverwritePolicy, sha256_hex, write_text_file};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[cfg(test)]
mod tests;

const VERSION: u32 = 1;

#[derive(Debug, Clone)]
pub(super) struct Cache {
    profile: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry<T> {
    version: u32,
    project: PathBuf,
    local_checksum: String,
    record: T,
}

impl Cache {
    pub(super) fn new(preferences: &Path) -> Self {
        let profile = std::path::absolute(preferences).ok().and_then(|path| {
            let base = if cfg!(test) || path.starts_with(std::env::temp_dir()) {
                // Temporary profiles must never exercise the user's real cache.
                path.parent()?.to_owned()
            } else {
                user_cache_dir()?
            };
            let profile_id = sha256_hex(path.as_os_str().as_encoded_bytes());
            Some(base.join("RadishFlow-Studio-PR76").join(profile_id))
        });
        Self { profile }
    }

    pub(super) fn load(&self, project: &Path) -> Result<Option<Record>, String> {
        self.read(project)
    }

    pub(super) fn save(&self, project: &Path, record: &Record) -> Result<(), String> {
        self.write(project, record)
    }

    pub(super) fn forget(&self, project: &Path) -> Result<(), String> {
        // Forgetting needs neither a valid record nor a working local identity.
        let path = self.record_path(project)?;
        if !check_directories(&path, false)? {
            return Ok(());
        }
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("forget PR76 binding: {e}")),
        }
    }

    pub(super) fn record_path(&self, project: &Path) -> Result<PathBuf, String> {
        if !project.is_absolute() {
            return Err("PR76 binding requires an absolute project path".into());
        }
        let profile = self
            .profile
            .as_ref()
            .ok_or("local Studio cache unavailable")?;
        let key = sha256_hex(project.as_os_str().as_encoded_bytes());
        Ok(profile.join(format!("{key}.json")))
    }

    fn read<T: Serialize + DeserializeOwned>(&self, project: &Path) -> Result<Option<T>, String> {
        let path = self.record_path(project)?;
        if !check_directories(&path, false)? || !regular_file(&path)? {
            return Ok(None);
        }
        let bytes = fs::read(&path).map_err(|e| format!("read PR76 binding: {e}"))?;
        rf_store::strict_json::validate(&bytes).map_err(invalid_json)?;
        let entry: Entry<T> = serde_json::from_slice(&bytes).map_err(invalid_json)?;
        if entry.version != VERSION || entry.project != project {
            return Err("PR76 binding version or project mismatch".into());
        }
        if entry.local_checksum != local_checksum(&path, project, &entry.record)? {
            return Err("PR76 binding changed or belongs to another local profile".into());
        }
        Ok(Some(entry.record))
    }

    fn write<T: Serialize>(&self, project: &Path, record: &T) -> Result<(), String> {
        let path = self.record_path(project)?;
        check_directories(&path, true)?;
        regular_file(&path)?;
        let entry = Entry {
            version: VERSION,
            project: project.to_owned(),
            local_checksum: local_checksum(&path, project, record)?,
            record,
        };
        let text = serde_json::to_string(&entry).map_err(invalid_json)?;
        write_text_file(path, &text, FileOverwritePolicy::Allow).map_err(|e| e.to_string())
    }
}

fn invalid_json(e: serde_json::Error) -> String {
    format!("PR76 binding JSON: {e}")
}

fn user_cache_dir() -> Option<PathBuf> {
    let absolute_env = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(target_os = "macos") {
        Some(absolute_env("HOME")?.join("Library/Caches"))
    } else if cfg!(windows) {
        absolute_env("LOCALAPPDATA")
    } else {
        absolute_env("XDG_CACHE_HOME").or_else(|| Some(absolute_env("HOME")?.join(".cache")))
    }
}

// Check the two directories owned by this cache. In particular, do not follow
// a link in the application namespace when forgetting a damaged record.
fn check_directories(path: &Path, create: bool) -> Result<bool, String> {
    let profile = path.parent().expect("record has profile");
    for directory in [profile.parent().expect("profile has cache root"), profile] {
        if create {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder
                .recursive(true)
                .create(directory)
                .map_err(|e| format!("create PR76 binding directory: {e}"))?;
        }
        match fs::symlink_metadata(directory) {
            Ok(m) if m.is_dir() => (),
            Ok(_) => return Err("PR76 binding directory is not a local directory".into()),
            Err(e) if !create && e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(format!("inspect PR76 binding directory: {e}")),
        }
    }
    Ok(true)
}

fn regular_file(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err("PR76 binding must be a regular file".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("inspect PR76 binding: {e}")),
    }
}

// Birth time survives changes to other entries. A copied profile or a different
// system directory requires confirmation. This is a cache consistency check,
// not authentication against a malicious user with write access.
fn directory_identity(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("inspect local PR76 directory: {e}"))?;
    let created = meta
        .created()
        .map_err(|e| format!("local PR76 directory identity unavailable: {e}"))?
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("invalid PR76 directory timestamp: {e}"))?;
    if !meta.is_dir() || created.is_zero() {
        return Err("local PR76 directory identity unavailable".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(format!(
            "{}-{}-{}-{}",
            meta.dev(),
            meta.ino(),
            meta.uid(),
            created.as_nanos()
        ))
    }
    #[cfg(not(unix))]
    Ok(created.as_nanos().to_string())
}

fn local_checksum<T: Serialize>(path: &Path, project: &Path, record: &T) -> Result<String, String> {
    let system = if cfg!(windows) {
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("local system directory unavailable")?
    } else if cfg!(target_os = "macos") {
        PathBuf::from("/private/var")
    } else {
        PathBuf::from("/var")
    };
    let profile = path.parent().expect("record has profile");
    let identity = (directory_identity(&system)?, directory_identity(profile)?);
    let bytes =
        serde_json::to_vec(&(VERSION, profile, identity, project, record)).map_err(invalid_json)?;
    Ok(sha256_hex(&bytes))
}
