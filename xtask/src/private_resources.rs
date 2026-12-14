//! Guard the public Git index without opening private repository files.
use std::{fs, io, path::Path, process::Command};

// Protect older local checkouts as well as the current repository names.
const PRIVATE_DIRECTORIES: [&str; 4] = [
    "RadishFlowResearch",
    "RadishFlowCommercial",
    "private-resources",
    "private-commercial",
];

pub(crate) fn check_private_resources(repo_root: &Path) -> io::Result<()> {
    let root = fs::canonicalize(repo_root)?;
    let private_roots = PRIVATE_DIRECTORIES.map(|directory| root.join(directory));
    let tracked = git(repo_root, &["ls-files", "--stage", "-z"])?;
    for record in tracked.split(|byte| *byte == 0).filter(|v| !v.is_empty()) {
        let record = std::str::from_utf8(record)
            .map_err(|_| io::Error::other("Git index contains a non-UTF-8 path"))?;
        let (metadata, path) = record
            .split_once('\t')
            .ok_or_else(|| io::Error::other("invalid Git index record"))?;
        if contains_private_component(path) {
            return Err(io::Error::other(
                "private repository paths must not be tracked in the public repository (including gitlinks)",
            ));
        }
        if metadata.starts_with("120000 ") {
            let object = metadata
                .split_whitespace()
                .nth(1)
                .ok_or_else(|| io::Error::other("missing symlink object"))?;
            let target = git(repo_root, &["cat-file", "blob", object])?;
            let target = std::str::from_utf8(&target)
                .map_err(|_| io::Error::other("non-UTF-8 symlink target"))?;
            let resolved = repo_root.join(path).parent().unwrap().join(target);
            if contains_private_component(target)
                || fs::canonicalize(&resolved)
                    .is_ok_and(|p| private_roots.iter().any(|root| p.starts_with(root)))
            {
                return Err(io::Error::other(
                    "public index contains a symlink into a private repository",
                ));
            }
        }
    }

    // The check also runs in public clones without either private checkout.
    for directory in PRIVATE_DIRECTORIES {
        let ignored = Command::new("git")
            .arg("-C")
            .arg(repo_root)
            .args(["check-ignore", "--quiet", "--no-index"])
            .arg(format!("{directory}/privacy-probe"))
            .status()?;
        if !ignored.success() {
            return Err(io::Error::other(format!(
                "{directory} must be ignored by the public repository"
            )));
        }
    }
    println!("Private repository boundary checks passed.");
    Ok(())
}

fn contains_private_component(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| {
        PRIVATE_DIRECTORIES
            .iter()
            .any(|dir| part.eq_ignore_ascii_case(dir))
    })
}

fn git(repo_root: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let result = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()?;
    if !result.status.success() {
        return Err(io::Error::other("private resource Git check failed"));
    }
    Ok(result.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Repository(PathBuf);

    impl Repository {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "radishflow-private-boundary-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            git(&path, &["init", "--quiet"]).unwrap();
            fs::write(path.join(".gitignore"), include_str!("../../.gitignore")).unwrap();
            git(&path, &["add", ".gitignore"]).unwrap();
            Self(path)
        }
    }

    impl Drop for Repository {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn allows_public_clone_and_ignored_nested_repository() {
        let repo = Repository::new();
        check_private_resources(&repo.0).unwrap();
        for dir in PRIVATE_DIRECTORIES {
            let private = repo.0.join(dir);
            fs::create_dir(&private).unwrap();
            git(&private, &["init", "--quiet"]).unwrap();
            fs::write(private.join("fixture.txt"), b"private fixture").unwrap();
        }
        check_private_resources(&repo.0).unwrap();
    }

    #[test]
    fn rejects_forced_private_file_and_gitlink_even_without_worktree_file() {
        for dir in PRIVATE_DIRECTORIES {
            let repo = Repository::new();
            let path = format!("{dir}/fixture.txt");
            fs::create_dir(repo.0.join(dir)).unwrap();
            fs::write(repo.0.join(&path), b"private fixture").unwrap();
            git(&repo.0, &["add", "-f", &path]).unwrap();
            fs::remove_file(repo.0.join(&path)).unwrap();
            assert!(check_private_resources(&repo.0).is_err());
            git(&repo.0, &["update-index", "--force-remove", &path]).unwrap();
            let gitlink = format!("160000,1111111111111111111111111111111111111111,{dir}");
            git(&repo.0, &["update-index", "--add", "--cacheinfo", &gitlink]).unwrap();
            assert!(check_private_resources(&repo.0).is_err());
        }
    }

    #[test]
    fn requires_each_private_directory_to_be_ignored() {
        let repo = Repository::new();
        for missing in PRIVATE_DIRECTORIES {
            let rules: String = PRIVATE_DIRECTORIES
                .iter()
                .filter(|&&dir| dir != missing)
                .map(|dir| format!("/{dir}/\n"))
                .collect();
            fs::write(repo.0.join(".gitignore"), rules).unwrap();
            let err = check_private_resources(&repo.0).unwrap_err();
            assert!(err.to_string().contains(missing));
        }
    }

    #[test]
    fn source_archive_excludes_even_forced_private_files() {
        let repo = Repository::new();
        fs::write(
            repo.0.join(".gitattributes"),
            include_str!("../../.gitattributes"),
        )
        .unwrap();
        fs::write(repo.0.join("README.md"), "PUBLIC_ARCHIVE_SENTINEL").unwrap();
        git(&repo.0, &["add", ".gitattributes", "README.md"]).unwrap();
        for dir in PRIVATE_DIRECTORIES {
            let path = format!("{dir}/fixture.txt");
            fs::create_dir(repo.0.join(dir)).unwrap();
            fs::write(repo.0.join(&path), "PRIVATE_ARCHIVE_SENTINEL").unwrap();
            git(&repo.0, &["add", "-f", &path]).unwrap();
        }
        let tree = git(&repo.0, &["write-tree"]).unwrap();
        let tree = std::str::from_utf8(&tree).unwrap().trim();
        let archive = git(&repo.0, &["archive", "--format=tar", tree]).unwrap();
        let archive = String::from_utf8_lossy(&archive);
        assert!(archive.contains("PUBLIC_ARCHIVE_SENTINEL"));
        assert!(!archive.contains("PRIVATE_ARCHIVE_SENTINEL"));
        for dir in PRIVATE_DIRECTORIES {
            assert!(!archive.contains(&format!("{dir}/fixture.txt")));
        }
    }

    #[cfg(unix)]
    #[test]
    fn rejects_staged_symlink_to_private_file() {
        for dir in PRIVATE_DIRECTORIES {
            let repo = Repository::new();
            let link = repo.0.join("public.txt");
            std::os::unix::fs::symlink(format!("{dir}/fixture.txt"), &link).unwrap();
            git(&repo.0, &["add", "public.txt"]).unwrap();
            fs::remove_file(link).unwrap();
            assert!(check_private_resources(&repo.0).is_err());
        }
    }
}
