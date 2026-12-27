use radishflow_studio::{PropertyPackageCacheRoot, pr76_edit_session::binding::Files};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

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

pub fn selection(root: &Path, mut paths: Vec<PathBuf>) -> Result<Files, &'static str> {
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
