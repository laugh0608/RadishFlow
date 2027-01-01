//! A user-selected snapshot is read-only. Only a newly created sibling gets
//! write authority, and only after its opening worker is accepted by the view.
use super::*;
use serde_json::Value;
use std::{
    io::{Read, Write},
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) const INITIAL: &[u8] =
    include_bytes!("../../../../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json");
const NAMES: [&str; 3] = [PROJECT, MANIFEST, PAYLOAD];
// The three fixed fixtures are each under 10 KiB. Bound reads before parsing.
pub(super) const MAX_BYTES: u64 = 1024 * 1024;

pub(in crate::pr76_workbench) fn copy_name(root: &Path) -> Option<&str> {
    let name = root.file_name()?.to_str()?;
    let stamp = name.strip_prefix("sample-")?;
    (!stamp.is_empty() && stamp.bytes().all(|c| c.is_ascii_digit())).then_some(name)
}

fn unsupported() -> Diagnostic {
    Diagnostic::new(
        "studio.pr76.saved_copy_mismatch",
        "该文件不符合工作台四组分样例的保存范围，请选择原样例的保存副本。",
    )
}

fn staging_error() -> Diagnostic {
    Diagnostic::new(
        "studio.pr76.copy_failed",
        "无法创建工作副本，请检查本机目录和可用空间。",
    )
}

// Legacy copies and v1 deliveries keep the original two-control template.
pub(super) fn check_project(bytes: &[u8]) -> Result<(), Diagnostic> {
    let saved: Value = serde_json::from_slice(bytes).map_err(|_| unsupported())?;
    if saved != expected_project(&saved)? {
        return Err(unsupported());
    }
    Ok(())
}

// Only a managed case may change the rest of the feed. Validate the same
// typed input as Apply, then match all remaining fields against the fixture.
pub(super) fn check_managed_project(
    saved: &Value,
    flow: &rf_model::Flowsheet,
) -> Result<(), Diagnostic> {
    rf_ui::pr76_feed::FeedInput::read(flow, &"u-feed".into())
        .and_then(|input| input.validate(flow))
        .map_err(|_| unsupported())?;
    let mut expected = expected_project(saved)?;
    let actual = &saved["document"]["flowsheet"];
    let template = &mut expected["document"]["flowsheet"];
    // Inherited pressure must keep the template value. A changed pressure
    // requires a matching explicit override on F-101 and its outlet.
    if let Some(p) = actual["units"]["u-feed"]["parameters"].get("outlet_pressure_pa") {
        if !p.as_f64().is_some_and(|pa| pa > 0.0) {
            return Err(unsupported());
        }
        template["units"]["u-feed"]["parameters"]["outlet_pressure_pa"] = p.clone();
        template["streams"]["s-feed"]["pressure_pa"] = p.clone();
    }
    for field in ["total_molar_flow_mol_s", "overall_mole_fractions"] {
        template["streams"]["s-feed"][field] = actual["streams"]["s-feed"][field].clone();
    }
    if *saved != expected {
        return Err(unsupported());
    }
    Ok(())
}

fn expected_project(saved: &Value) -> Result<Value, Diagnostic> {
    if rf_store::sha256_hex(INITIAL) != PROJECT_SHA256 {
        return Err(unsupported());
    }
    let mut expected: Value = serde_json::from_slice(INITIAL).map_err(|_| unsupported())?;
    let plan = &saved["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"];
    let duty = &plan["u-heater"];
    let doc = &saved["document"];
    if !duty.is_number()
        || doc["revision"].as_u64().is_none_or(|r| r == 0)
        || !doc["metadata"]["updatedAt"].is_string()
    {
        return Err(unsupported());
    }
    expected["simulation"]["steadyStatePlan"]["pr76"]["heatDutiesW"]["u-heater"] = duty.clone();
    expected["document"]["revision"] = doc["revision"].clone();
    expected["document"]["metadata"]["updatedAt"] = doc["metadata"]["updatedAt"].clone();
    let flow = &doc["flowsheet"];
    let template = &mut expected["document"]["flowsheet"];
    if flow.get("thermo").is_some() {
        template["thermo"] = serde_json::json!({"property_package_id":PACKAGE_ID});
    }
    if let Some(t) = flow["units"]["u-feed"]["parameters"].get("outlet_temperature_k") {
        if !t.as_f64().is_some_and(|k| k > 0.0) {
            return Err(unsupported());
        }
        template["units"]["u-feed"]["parameters"]["outlet_temperature_k"] = t.clone();
        template["streams"]["s-feed"]["temperature_k"] = t.clone();
    }
    Ok(expected)
}

pub(super) fn read(path: &Path) -> Result<Vec<u8>, Diagnostic> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| denied())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(unsupported());
    }
    Ok(bytes)
}

#[derive(Clone)]
pub(in crate::pr76_workbench) struct SavedCopies {
    base: PathBuf,
    directory: FileId,
}

impl SavedCopies {
    pub(in crate::pr76_workbench) fn grant(startup: &Path) -> Option<Self> {
        copy_name(startup)?;
        if !startup.is_absolute() || startup.canonicalize().ok()? != startup {
            return None;
        }
        identity(startup, true)?;
        Self::from_base(startup.parent()?.to_owned())
    }

    pub(in crate::pr76_workbench) fn from_base(base: PathBuf) -> Option<Self> {
        if !base.is_absolute() || base.canonicalize().ok()? != base {
            return None;
        }
        Some(Self {
            directory: identity(&base, true)?,
            base,
        })
    }

    pub(in crate::pr76_workbench) fn import(
        &self,
        selected: &Path,
    ) -> Result<(SampleCopy, AppState, StagedCopy), Diagnostic> {
        let source = selected.parent().ok_or_else(denied)?;
        if source.parent() != Some(&self.base)
            || copy_name(source).is_none()
            || selected != source.join(PROJECT)
            || identity(&self.base, true) != Some(self.directory)
        {
            return Err(denied());
        }
        let original = DirectoryFiles::inspect(source)?;
        let bytes = [
            read(selected)?,
            read(&source.join(MANIFEST))?,
            read(&source.join(PAYLOAD))?,
        ];
        check_project(&bytes[0])?;
        let digest = rf_store::sha256_hex(&bytes[0]);
        let mut staged = StagedCopy::create(self)?;
        for (name, data) in NAMES.into_iter().zip(&bytes) {
            let path = staged.path.join(name);
            let mut file = fs::File::create_new(&path).map_err(|_| staging_error())?;
            staged
                .created
                .push((name, identity(&path, false).ok_or_else(staging_error)?));
            file.write_all(data).map_err(|_| staging_error())?;
        }
        let (copy, app) = SampleCopy::open_exact(&staged.path, &digest)?;
        // Check the same pair the user will have to select and confirm later.
        copy.package(Files {
            manifest: staged.path.join(MANIFEST),
            payload: staged.path.join(PAYLOAD),
        })?;
        if identity(&self.base, true) != Some(self.directory)
            || DirectoryFiles::inspect(source)? != original
        {
            return Err(changed());
        }
        for (name, data) in NAMES.into_iter().zip(bytes) {
            if read(&source.join(name))? != data {
                return Err(changed());
            }
        }
        Ok((copy, app, staged))
    }
}

/// A failed validation, a closed page or an uncollected result must not
/// publish an incomplete copy as another saved project.
pub(in crate::pr76_workbench) struct StagedCopy {
    path: PathBuf,
    directory: FileId,
    created: Vec<(&'static str, FileId)>,
    keep: bool,
}

impl StagedCopy {
    fn create(grant: &SavedCopies) -> Result<Self, Diagnostic> {
        if identity(&grant.base, true) != Some(grant.directory) {
            return Err(denied());
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| staging_error())?
            .as_nanos();
        let path = grant.base.join(format!("sample-{stamp}"));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path).map_err(|_| staging_error())?;
        let directory = identity(&path, true).ok_or_else(staging_error)?;
        Ok(Self {
            path,
            directory,
            created: Vec::new(),
            keep: false,
        })
    }

    pub(in crate::pr76_workbench) fn keep(mut self) {
        self.keep = true;
    }
}

impl Drop for StagedCopy {
    fn drop(&mut self) {
        if !self.keep && identity(&self.path, true) == Some(self.directory) {
            for &(name, id) in &self.created {
                let path = self.path.join(name);
                if identity(&path, false) == Some(id)
                    && let Err(e) = fs::remove_file(path)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    eprintln!("workbench staging cleanup failed: {}", e.kind());
                }
            }
            if let Err(e) = fs::remove_dir(&self.path) {
                eprintln!("workbench staging directory cleanup failed: {}", e.kind());
            }
        }
    }
}
