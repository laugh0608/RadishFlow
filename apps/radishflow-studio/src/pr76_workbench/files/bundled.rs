//! An authoring session owns a private pair of the two bundled resources.
//! It never acquires the sample's workspace or a picker grant.
use super::*;
use crate::PropertyPackageCacheRoot;
use std::io::Write;

#[derive(Clone)]
pub(in crate::pr76_workbench) struct Bundle {
    root: PropertyPackageCacheRoot,
    directory: FileId,
    manifest: FileId,
    payload: FileId,
}

impl Bundle {
    fn create() -> Result<Self, Diagnostic> {
        let failed = || Diagnostic::new("studio.pr76.bundled", "无法准备内置合成物性包。");
        let root = PropertyPackageCacheRoot::temporary("pr76-basis").map_err(|_| failed())?;
        let stage = |name: &str, bytes: &[u8]| {
            let path = root.path().join(name);
            fs::File::create_new(&path)
                .and_then(|mut f| f.write_all(bytes))
                .map_err(|_| failed())?;
            identity(&path, false).ok_or_else(failed)
        };
        Ok(Self {
            directory: identity(root.path(), true).ok_or_else(failed)?,
            manifest: stage(MANIFEST, library::PACKAGE_MANIFEST)?,
            payload: stage(PAYLOAD, library::PACKAGE_PAYLOAD)?,
            root,
        })
    }

    pub(in crate::pr76_workbench) fn load(
        existing: Option<Self>,
    ) -> Result<(Self, Box<Package>), Diagnostic> {
        let this = match existing {
            Some(lease) => lease,
            None => Self::create()?,
        };
        let package = SampleCopy::checked_package(this.check_package_files()?)?;
        Ok((this, Box::new(package)))
    }

    pub(in crate::pr76_workbench) fn owns(&self, files: &Files) -> bool {
        files.manifest == self.root.path().join(MANIFEST)
            && files.payload == self.root.path().join(PAYLOAD)
    }

    pub(in crate::pr76_workbench) fn check_package_files(&self) -> Result<Files, Diagnostic> {
        let root = self.root.path();
        let verify = |name: &str, original: FileId, bytes: &[u8]| {
            let path = root.join(name);
            if identity(&path, false) != Some(original)
                || fs::metadata(&path).map(|m| m.len()).ok() != Some(bytes.len() as u64)
                || fs::read(&path).ok().as_deref() != Some(bytes)
            {
                return Err(package_changed());
            }
            Ok(path)
        };
        if identity(root, true) != Some(self.directory) {
            return Err(package_changed());
        }
        Ok(Files {
            manifest: verify(MANIFEST, self.manifest, library::PACKAGE_MANIFEST)?,
            payload: verify(PAYLOAD, self.payload, library::PACKAGE_PAYLOAD)?,
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn changed_or_replaced_bundled_files_cannot_confirm_a_candidate() {
        for name in [MANIFEST, PAYLOAD] {
            let (bundle, _) = Bundle::load(None).unwrap();
            let file = bundle.root.path().join(name);
            let original = fs::read(&file).unwrap();
            let mut changed = original.clone();
            changed[0] ^= 1;
            fs::write(&file, changed).unwrap();
            assert!(Bundle::load(Some(bundle.clone())).is_err());
            fs::rename(&file, file.with_extension("previous")).unwrap();
            fs::write(&file, original).unwrap();
            assert!(Bundle::load(Some(bundle)).is_err());
        }
    }
}
