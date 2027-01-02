//! Local presentation belongs to one published working generation. The project
//! and the case manifest remain independently readable without the layout.
use super::*;
use crate::pr76_workbench::{CanvasPoint, CanvasViewport, canvas::align_layout};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod frozen;
pub(super) use frozen::{frozen_name, frozen_path, frozen_status, orphan_frozen};
mod publish;
#[cfg(all(test, unix))]
mod tests;

type Positions = BTreeMap<String, CanvasPoint>;

const KIND: &str = "radishflow.local-case-layout";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Stored {
    kind: String,
    schema_version: u32,
    case_id: String,
    document_id: String,
    generation: u64,
    project_sha256: String,
    positions: Positions,
    viewport: Option<CanvasViewport>,
}

impl Stored {
    fn decode(bytes: &[u8], record: &Record) -> Result<Self, Diagnostic> {
        rf_store::strict_json::validate(bytes).map_err(|_| invalid())?;
        // Reject positional arrays and absent optional fields. A null viewport
        // means automatic fit and differs from a manual view at the origin.
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| invalid())?;
        if !value
            .get("viewport")
            .is_some_and(|v| v.is_null() || v.is_object())
            || !value["positions"].as_object().is_some_and(|map| {
                map.iter()
                    .all(|(key, point)| !key.trim().is_empty() && point.is_object())
            })
        {
            return Err(invalid());
        }
        let stored: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        if stored.kind != KIND
            || stored.schema_version != 1
            || stored.case_id != record.case_id
            || Some(&stored.document_id) != record.document_id.as_ref()
            || stored.generation > 9_007_199_254_740_991
            || stored.project_sha256.len() != 64
            || !record::hex(&stored.project_sha256)
            || !stored.positions.values().all(|p| p.valid())
            || stored.viewport.is_some_and(|v| !v.valid())
        {
            return Err(invalid());
        }
        Ok(stored)
    }

    fn matches(&self, record: &Record) -> bool {
        self.generation == record.working.generation && self.project_sha256 == record.working.sha256
    }
}

pub(super) fn path(dir: &Path, record: &Record) -> PathBuf {
    dir.join(format!(
        "layout-{}-{}.json",
        record.working.generation, record.working.sha256
    ))
}

pub(super) fn candidate(name: &str) -> bool {
    name.strip_prefix("layout-")
        .and_then(|s| s.strip_suffix(".json"))
        .and_then(|s| s.split_once('-'))
        .is_some_and(|(generation, digest)| {
            generation.parse::<u64>().is_ok() && digest.len() == 64 && record::hex(digest)
        })
}

pub(super) fn orphan(dir: &Path, file: &Path, record: &Record) -> Result<(), Diagnostic> {
    let stored = Stored::decode(&checked_read(file)?, record)?;
    if stored.matches(record)
        || stored.generation > record.working.generation + 1
        || file
            != dir.join(format!(
                "layout-{}-{}.json",
                stored.generation, stored.project_sha256
            ))
    {
        return Err(invalid());
    }
    let bytes = checked_read(&record.body_path(dir, &stored.project_sha256))?;
    if sha256_hex(&bytes) != stored.project_sha256 {
        return Err(invalid());
    }
    let flow = authoring::checked_flow(&bytes, &stored.document_id, false)?;
    if !matches_units(&stored.positions, &flow) {
        return Err(invalid());
    }
    Ok(())
}

fn matches_units(positions: &Positions, flow: &rf_model::Flowsheet) -> bool {
    positions.len() == flow.units.len()
        && flow
            .units
            .keys()
            .all(|id| positions.contains_key(id.as_str()))
}

#[derive(Clone, PartialEq, Eq)]
enum Stamp {
    Missing,
    File(FileId, String),
    Unavailable,
}

impl Stamp {
    fn inspect(path: &Path) -> (Self, Option<Vec<u8>>) {
        let meta = match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Self::Missing, None),
            value => value,
        };
        if let Some(id) = meta.ok().and_then(|m| metadata_id(&m, false))
            && let Ok(bytes) = checked_read(path)
            && identity(path, false) == Some(id)
        {
            (Self::File(id, sha256_hex(&bytes)), Some(bytes))
        } else {
            (Self::Unavailable, None)
        }
    }
}

fn changed_layout() -> Diagnostic {
    Diagnostic::new(
        "studio.case.layout_changed",
        "布局文件已被替换或修改。为避免覆盖，请重新打开案例核对。",
    )
}

#[derive(Clone)]
pub(in crate::pr76_workbench) struct Layout {
    pub(in crate::pr76_workbench) positions: Positions,
    pub(in crate::pr76_workbench) viewport: Option<CanvasViewport>,
    pub(in crate::pr76_workbench) dirty: bool,
    pub(in crate::pr76_workbench) warning: Option<String>,
    baseline: Arc<(Positions, Option<CanvasViewport>)>,
    stamp: Stamp,
}

impl Layout {
    pub(super) fn load(dir: &Path, record: &Record, app: &AppState) -> Self {
        let (stamp, bytes) = Stamp::inspect(&path(dir, record));
        let stored = bytes
            .and_then(|bytes| Stored::decode(&bytes, record).ok())
            .filter(|stored| stored.matches(record));
        let (mut positions, viewport, mut warning) = if let Some(stored) = stored {
            (stored.positions, stored.viewport, None)
        } else {
            let warning = match stamp {
                Stamp::Missing if app.workspace.document.flowsheet.units.is_empty() => None,
                Stamp::Missing => Some("缺少布局，已临时排列。调整后保存即可记录位置。"),
                Stamp::File(..) => {
                    Some("布局损坏或不匹配，已临时排列。调整并保存时将保留原布局备份。")
                }
                Stamp::Unavailable => {
                    Some("无法安全读取布局，已临时排列。请核对文件和权限后重新打开。")
                }
            };
            (Positions::new(), None, warning)
        };
        let consistent = matches_units(&positions, &app.workspace.document.flowsheet);
        align_layout(&mut positions, app);
        if warning.is_none() && !consistent {
            warning = Some("布局与设备不完全匹配，已补齐缺失位置。调整并保存时将保留原布局备份。");
        }
        Self {
            baseline: Arc::new((positions.clone(), viewport)),
            positions,
            viewport,
            dirty: false,
            warning: warning.map(String::from),
            stamp,
        }
    }

    pub(in crate::pr76_workbench) fn refresh_dirty(&mut self) {
        self.dirty = self.positions != self.baseline.0 || self.viewport != self.baseline.1;
    }

    pub(super) fn verify(&self, dir: &Path, record: &Record) -> Result<(), Diagnostic> {
        if Stamp::inspect(&path(dir, record)).0 != self.stamp {
            return Err(changed_layout());
        }
        Ok(())
    }
}
