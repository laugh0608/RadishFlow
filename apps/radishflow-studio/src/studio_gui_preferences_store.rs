use std::path::{Path, PathBuf};

use rf_store::{
    STORED_STUDIO_PREFERENCES_FILE_NAME, StoredStudioPreferencesFile, read_studio_preferences_file,
    write_studio_preferences_file,
};
use rf_types::{RfError, RfResult};

pub fn default_studio_preferences_path() -> PathBuf {
    if let Some(path) = std::env::var_os("RADISHFLOW_STUDIO_PREFERENCES_PATH") {
        return PathBuf::from(path);
    }

    platform_config_root()
        .join("RadishFlow")
        .join("Studio")
        .join(STORED_STUDIO_PREFERENCES_FILE_NAME)
}

pub fn load_recent_project_paths(preferences_path: &Path) -> RfResult<Vec<PathBuf>> {
    if !preferences_path.exists() {
        return Ok(Vec::new());
    }

    let preferences = read_studio_preferences_file(preferences_path)?;
    Ok(preferences
        .recent_project_paths
        .into_iter()
        .map(PathBuf::from)
        .collect())
}

pub fn save_recent_project_paths(
    preferences_path: &Path,
    recent_projects: &[PathBuf],
) -> RfResult<()> {
    let paths = recent_projects
        .iter()
        .map(|path| {
            path.to_str().map(str::to_owned).ok_or_else(|| {
                RfError::invalid_input("studio preferences v1 requires Unicode project paths")
            })
        })
        .collect::<RfResult<_>>()?;
    let preferences = StoredStudioPreferencesFile::new(paths);
    write_studio_preferences_file(preferences_path, &preferences)
}

#[cfg(target_os = "windows")]
fn platform_config_root() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir)
}

#[cfg(not(target_os = "windows"))]
fn platform_config_root() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(std::env::temp_dir)
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{load_recent_project_paths, save_recent_project_paths};

    #[cfg(any(unix, windows))]
    #[test]
    fn unsupported_paths_reject_the_entire_preferences_write_without_touching_v1() {
        use std::ffi::OsString;
        #[cfg(unix)]
        let name = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![0x80])
        };
        #[cfg(windows)]
        let name = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[0xd800])
        };
        let temp =
            radishflow_studio::PropertyPackageCacheRoot::temporary("preferences-native").unwrap();
        let preferences = temp.path().join("preferences.json");
        let original = vec![temp.path().join("进料 �.rfproj.json")];
        let native = temp.path().join(name).join("case.rfproj.json");
        assert!(save_recent_project_paths(&preferences, std::slice::from_ref(&native)).is_err());
        assert!(!preferences.exists());
        save_recent_project_paths(&preferences, &original).unwrap();
        let before = fs::read(&preferences).unwrap();
        assert!(save_recent_project_paths(&preferences, &[temp.path().join("a"), native]).is_err());
        assert_eq!(fs::read(&preferences).unwrap(), before);
        assert_eq!(load_recent_project_paths(&preferences).unwrap(), original);
    }

    #[test]
    fn preferences_store_round_trips_recent_project_paths() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("expected current timestamp")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("radishflow-preferences-store-{unique}"));
        let preferences_path = root
            .join("RadishFlow")
            .join("Studio")
            .join("preferences.rfstudio-preferences.json");
        let recent_projects = vec![
            root.join("demo-a.rfproj.json"),
            root.join("demo-b.rfproj.json"),
        ];

        save_recent_project_paths(&preferences_path, &recent_projects)
            .expect("expected preferences save");
        let loaded =
            load_recent_project_paths(&preferences_path).expect("expected preferences load");

        assert_eq!(loaded, recent_projects);
        fs::remove_dir_all(root).expect("expected temp cleanup");
    }
}
