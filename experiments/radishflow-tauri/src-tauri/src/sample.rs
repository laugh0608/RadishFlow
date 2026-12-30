use radishflow_studio::{PropertyPackageCacheRoot, pr76_edit_session::binding::Files};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use tauri_plugin_dialog::FilePath;

const MANIFEST: &str = "full-manifest.json";
const PAYLOAD: &str = "full-payload.json";

/// Keep the lease alive until the last Workbench worker has drained.
pub fn prepare(
    base: Option<PathBuf>,
) -> Result<PropertyPackageCacheRoot, Box<dyn std::error::Error>> {
    let root = match base {
        Some(base) => {
            fs::create_dir_all(&base)?;
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let path = base.join(format!("sample-{stamp}"));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder.create(&path)?;
            PropertyPackageCacheRoot::persistent(path.canonicalize()?)
        }
        None => PropertyPackageCacheRoot::temporary("pr76-window")?,
    };
    macro_rules! stage {
        ($name:literal) => {{
            let data = include_bytes!(concat!(
                "../../../../examples/automation/pr76-v17-synthetic/",
                $name
            ));
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(root.path().join($name))?;
            file.write_all(data)?;
        }};
    }
    stage!("acyclic.rfproj.json");
    stage!("full-manifest.json");
    stage!("full-payload.json");
    Ok(root)
}

// URL-to-path conversion alone does not require the file scheme.
fn local_path(file: FilePath) -> Result<PathBuf, &'static str> {
    if let FilePath::Url(url) = &file
        && (url.scheme() != "file" || url.host().is_some())
    {
        return Err("仅限本地样例文件。");
    }
    file.into_path().map_err(|_| "仅限本地样例文件。")
}

/// The worker checks the grant, directory and all three files before import.
pub fn saved_from_dialog(file: Option<FilePath>) -> Result<Option<PathBuf>, &'static str> {
    let Some(file) = file else { return Ok(None) };
    let path = local_path(file)?;
    if !path.is_absolute()
        || path.file_name().and_then(|n| n.to_str()) != Some("acyclic.rfproj.json")
    {
        return Err("请选择本地样例目录内的 acyclic.rfproj.json。");
    }
    Ok(Some(path))
}

pub fn bundled(root: &Path) -> Result<Option<Files>, &'static str> {
    package_selection(
        root,
        Some(vec![root.join(MANIFEST).into(), root.join(PAYLOAD).into()]),
    )
}

/// Only an explicit cancellation has no selection. Invalid paths must be
/// reported to the user, not treated as an empty or partial selection.
fn package_selection(
    root: &Path,
    files: Option<Vec<FilePath>>,
) -> Result<Option<Files>, &'static str> {
    let Some(files) = files else { return Ok(None) };
    let paths = files
        .into_iter()
        .map(local_path)
        .collect::<Result<_, _>>()?;
    selection(root, paths).map(Some)
}

fn selection(root: &Path, mut paths: Vec<PathBuf>) -> Result<Files, &'static str> {
    paths.sort();
    if paths != [root.join(MANIFEST), root.join(PAYLOAD)] {
        return Err("请同时选择当前样例的 full-manifest.json 和 full-payload.json。");
    }
    Ok(Files {
        payload: paths.pop().expect("payload checked"),
        manifest: paths.pop().expect("manifest checked"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_project_picker_keeps_cancellation_distinct_from_invalid_paths() {
        let root = prepare(None).unwrap();
        let path = root.path().join("acyclic.rfproj.json");
        assert_eq!(saved_from_dialog(None), Ok(None));
        for file in [
            FilePath::Path(path.clone()),
            FilePath::Url(tauri::Url::from_file_path(&path).unwrap()),
        ] {
            assert_eq!(saved_from_dialog(Some(file)), Ok(Some(path.clone())));
        }
        for file in [
            FilePath::Path("acyclic.rfproj.json".into()),
            FilePath::Path(root.path().join(PAYLOAD)),
            FilePath::Url("https://localhost/acyclic.rfproj.json".parse().unwrap()),
            FilePath::Url(
                "https://example.invalid/acyclic.rfproj.json"
                    .parse()
                    .unwrap(),
            ),
        ] {
            let message = saved_from_dialog(Some(file)).unwrap_err();
            assert!(!message.contains(root.path().to_str().unwrap()));
            assert!(!message.contains("example.invalid"));
        }
    }

    #[test]
    fn dialog_distinguishes_cancel_invalid_input_and_a_local_pair() {
        let root = prepare(None).unwrap();
        let dir = root.path();
        assert_eq!(package_selection(dir, None), Ok(None));
        assert!(package_selection(dir, Some(vec![])).is_err());
        let manifest = FilePath::Path(dir.join(MANIFEST));
        let project = FilePath::Path(dir.join("acyclic.rfproj.json"));
        let non_local = FilePath::Url("https://example.invalid/full-payload.json".parse().unwrap());
        for invalid in [project, non_local] {
            let error = package_selection(dir, Some(vec![manifest.clone(), invalid])).unwrap_err();
            assert!(!error.contains(dir.to_str().unwrap()));
        }
        let payload = FilePath::Url(tauri::Url::from_file_path(dir.join(PAYLOAD)).unwrap());
        let selection = package_selection(dir, Some(vec![payload, manifest]))
            .unwrap()
            .unwrap();
        assert_eq!(selection.manifest, dir.join(MANIFEST));
        assert_eq!(selection.payload, dir.join(PAYLOAD));
    }

    #[test]
    fn bundled_pair_uses_the_requested_copy_even_after_reopening() {
        let original = prepare(None).unwrap();
        let reopened = prepare(None).unwrap();
        let first = bundled(original.path()).unwrap().unwrap();
        let other = bundled(reopened.path()).unwrap().unwrap();
        assert_ne!(first, other);
        assert_eq!(other.manifest, reopened.path().join(MANIFEST));
        assert_eq!(other.payload, reopened.path().join(PAYLOAD));
        assert_eq!(
            first.load().unwrap().identity(),
            other.load().unwrap().identity()
        );
    }

    #[test]
    fn only_the_two_files_of_this_copy_are_accepted() {
        let root = prepare(None).unwrap();
        let dir = root.path();
        let payload = dir.join(PAYLOAD);
        let manifest = dir.join(MANIFEST);
        let files = selection(dir, vec![payload.clone(), manifest.clone()]).unwrap();
        assert_eq!(files.manifest, manifest);
        assert_eq!(files.payload, payload);
        assert!(files.load().is_ok());
        assert!(selection(dir, vec![payload.clone()]).is_err());
        assert!(selection(dir, vec![payload.clone(), payload.clone()]).is_err());
        assert!(selection(dir, vec![dir.join("other").join(MANIFEST), payload]).is_err());
    }
}
