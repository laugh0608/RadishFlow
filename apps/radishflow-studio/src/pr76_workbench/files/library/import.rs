//! Local names and whole-file matches are advisory until the publisher owns
//! the library lock. Neither sender IDs nor equal project bytes confer access.
use super::*;
use crate::pr76_workbench::{DeliveryView, ImportMatch, ImportProposal, stale};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Catalog {
    names: BTreeSet<String>,
    existing: Vec<ImportMatch>,
}

impl Library {
    // Read only local manifests. In particular, inspecting a delivery must
    // not run the recovery scan or grant permission to open another case.
    pub(super) fn catalog(&self, digest: Option<&str>) -> Result<Catalog, Diagnostic> {
        let mut catalog = Catalog::default();
        for id in self.root.ids()? {
            let path = self.root.case(&id);
            if identity(&path, true).is_some()
                && let Ok(raw) = checked_read(&path.join(INDEX))
                && let Ok(record) = Record::decode(&raw, &id)
            {
                catalog.names.insert(record.name.to_lowercase());
                if let Some(digest) = digest
                    && record
                        .external_origin()
                        .is_some_and(|o| o.file_sha256 == digest)
                {
                    catalog.existing.push(ImportMatch {
                        case_id: id,
                        name: record.name,
                    });
                }
            }
        }
        catalog.existing.sort_by(|a, b| a.case_id.cmp(&b.case_id));
        self.root.check()?;
        Ok(catalog)
    }
}

impl Catalog {
    pub(super) fn check_name(&self, name: &str) -> Result<(), Diagnostic> {
        if !valid_name(name) {
            return Err(Diagnostic::new(
                "studio.case.name",
                "请输入 1 至 60 个字符的名称，不能包含斜线或控制字符。",
            ));
        }
        if self.names.contains(&name.to_lowercase()) {
            return Err(Diagnostic::new(
                "studio.case.duplicate",
                "案例名称已存在，请换一个名称。",
            ));
        }
        Ok(())
    }

    fn suggest(&self, source: &DeliverySource) -> String {
        let (stem, suffix) = match source {
            DeliverySource::Hidden {} => ("外部副本", ""),
            DeliverySource::Direct { case_name, .. } => (case_name.as_str(), "_Copy"),
        };
        let mut n = 1;
        loop {
            let tail = if n == 1 {
                suffix.into()
            } else {
                format!("{suffix}_{n}")
            };
            let prefix: String = stem.chars().take(60 - tail.len()).collect();
            let name = format!("{prefix}{tail}");
            if !self.names.contains(&name.to_lowercase()) {
                return name;
            }
            n += 1;
        }
    }
}

pub(super) struct Source {
    original: export::Original,
    digest: String,
    existing: Vec<ImportMatch>,
}

impl Source {
    // Called both after locking and immediately before publication. An
    // intervening import must never turn consent for a first copy into a retry.
    pub(super) fn verify(&self, library: &Library, name: &str) -> Result<Vec<u8>, Diagnostic> {
        let catalog = library.catalog(Some(&self.digest))?;
        if catalog.existing != self.existing {
            return Err(Diagnostic::new(
                "studio.delivery.copies_changed",
                "已有副本列表已变化。请重新选择交付件并核对。",
            ));
        }
        catalog.check_name(name)?;
        self.original.read()
    }
}

pub(in crate::pr76_workbench) struct Review {
    pub(in crate::pr76_workbench) view: Box<DeliveryView>,
    source: Box<Source>,
    names: Catalog,
}

impl Review {
    pub(in crate::pr76_workbench) fn new(
        library: &Library,
        original: export::Original,
        report: DeliveryReport,
    ) -> Result<Box<Self>, Diagnostic> {
        let mut names = library.catalog(Some(&report.file_sha256))?;
        let proposal = ImportProposal {
            inspection_id: token(),
            suggested_name: names.suggest(&report.source),
            existing: names.existing.clone(),
        };
        let source = Box::new(Source {
            original,
            digest: report.file_sha256.clone(),
            existing: std::mem::take(&mut names.existing),
        });
        Ok(Box::new(Self {
            view: Box::new(DeliveryView::Inspection {
                report: Box::new(report),
                import: Some(Box::new(proposal)),
            }),
            source,
            names,
        }))
    }

    pub(in crate::pr76_workbench) fn prepare(
        &mut self,
        id: &str,
        name: &str,
        another: bool,
    ) -> Result<(), Diagnostic> {
        let DeliveryView::Inspection {
            report,
            import: Some(proposal),
        } = &*self.view
        else {
            return Err(stale());
        };
        if proposal.inspection_id != id || another == proposal.existing.is_empty() {
            return Err(stale());
        }
        let name = name.trim();
        self.names.check_name(name)?;
        *self.view = DeliveryView::ImportConfirmation {
            report: report.clone(),
            confirmation_id: token(),
            name: name.into(),
            another,
        };
        Ok(())
    }

    pub(in crate::pr76_workbench) fn matches(&self, id: &str) -> bool {
        matches!(&*self.view, DeliveryView::ImportConfirmation { confirmation_id, .. } if confirmation_id == id)
    }

    pub(in crate::pr76_workbench) fn stage(
        self,
        library: Library,
    ) -> Result<Box<Prepared>, Diagnostic> {
        let DeliveryView::ImportConfirmation { name, .. } = *self.view else {
            return Err(stale());
        };
        let source = self.source;
        let lock = library.root.lock()?;
        let raw = source.verify(&library, &name)?;
        let (record, body) = format::import_record(&raw, &library.software, &name)?;
        library
            .stage_creation(record, lock, &body, CreationSource::Import(source))
            .map(Box::new)
    }
}
