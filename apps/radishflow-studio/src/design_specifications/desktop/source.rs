//! A lease on the selected Studio cache. Capture only in-memory facts on the
//! UI thread. Binding and every later load read the actual package on a worker.
use crate::{
    PropertyPackageCacheRoot, WorkspaceRunPackageSelection, design_specifications::DesignBasis,
    resolve_workspace_run_package_id,
    workspace_run_command::WORKSPACE_RUN_DIAGNOSTIC_EXPLICIT_PACKAGE_SELECTION_REQUIRED,
};
use rf_property_package::{
    CachedPropertyPackageProvider, LoadedPropertyPackage, PackageFailureKind, PackageListing,
    PackageLoadError, PackageResult, PropertyPackageProvider, prepare_local_context,
};
use rf_store::{
    StoredAuthCacheIndex, StoredAuthCacheLayout, StoredPropertyPackageRecord, read_auth_cache_index,
};
use rf_types::{RfError, RfResult};
use rf_ui::AppState;
use std::{thread, time::SystemTime};

/// Keep the root alive across a document switch. No token, credential handle
/// or complete authentication cache is retained by the desktop task.
#[derive(Debug, Clone)]
pub(super) struct Source {
    root: PropertyPackageCacheRoot,
    authority: String,
    subject: String,
    tenant: Option<String>,
    record: StoredPropertyPackageRecord,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.root.path() == other.root.path()
            && self.authority == other.authority
            && self.subject == other.subject
            && self.tenant == other.tenant
            && self.record == other.record
    }
}

impl Eq for Source {}

impl Source {
    pub(super) fn capture(
        app: &AppState,
        root: &PropertyPackageCacheRoot,
        index: &StoredAuthCacheIndex,
    ) -> RfResult<Self> {
        let id = app
            .workspace
            .document
            .flowsheet
            .property_package_id()
            .ok_or_else(|| {
                RfError::invalid_input("select a property package for the design task")
                    .with_diagnostic_code(
                        WORKSPACE_RUN_DIAGNOSTIC_EXPLICIT_PACKAGE_SELECTION_REQUIRED,
                    )
            })?;
        resolve_workspace_run_package_id(
            app,
            index,
            &WorkspaceRunPackageSelection::Explicit(id.to_owned()),
        )?;
        let record = selected_record(index, id).map_err(PackageLoadError::into_rf_error)?;
        Ok(Self {
            root: root.clone(),
            authority: index.authority_url.clone(),
            subject: index.subject_id.clone(),
            tenant: index.entitlement.as_ref().and_then(|e| e.tenant_id.clone()),
            record: record.clone(),
        })
    }

    /// Source equality never reuses a binding. An explicit rebind of identical
    /// bytes must give the host a fresh DesignBasis generation.
    pub(super) fn bind(&self) -> RfResult<BindingWorker> {
        let source = self.clone();
        thread::Builder::new()
            .name("studio-design-basis".into())
            .spawn(move || {
                source
                    .load_package(&source.record.package_id, SystemTime::now())
                    .and_then(prepare_local_context)
                    .map(|context| DesignBasis::from_context(&context))
                    .map_err(PackageLoadError::into_rf_error)
            })
            .map(BindingWorker)
            .map_err(|error| {
                RfError::invalid_input(format!("failed to start design package load: {error}"))
                    .with_diagnostic_code("studio.design_specifications.spawn_failed")
            })
    }

    fn current(&self) -> PackageResult<CachedPropertyPackageProvider> {
        let id = &self.record.package_id;
        let path = StoredAuthCacheLayout::index_relative_path(&self.authority, &self.subject);
        let mut index = read_auth_cache_index(self.root.path().join(path)).map_err(|source| {
            PackageLoadError {
                kind: PackageFailureKind::ResourceUnavailable,
                package_id: Some(id.clone()),
                source,
            }
        })?;
        if index.authority_url != self.authority
            || index.subject_id != self.subject
            || index
                .entitlement
                .as_ref()
                .and_then(|e| e.tenant_id.as_ref())
                != self.tenant.as_ref()
            || selected_record(&index, id)? != &self.record
        {
            return Err(mismatch(id));
        }
        // Restrict the provider to the selected record after checking that its
        // identity is unambiguous in the live index.
        index
            .property_packages
            .retain(|entry| entry.package_id == *id);
        CachedPropertyPackageProvider::new(self.root.path(), &index)
    }
}

fn mismatch(id: &str) -> PackageLoadError {
    PackageLoadError {
        kind: PackageFailureKind::MetadataMismatch,
        package_id: Some(id.into()),
        source: RfError::invalid_input(
            "the selected property package no longer matches the local index",
        ),
    }
}

fn selected_record<'a>(
    index: &'a StoredAuthCacheIndex,
    id: &str,
) -> PackageResult<&'a StoredPropertyPackageRecord> {
    let mut matches = index
        .property_packages
        .iter()
        .filter(|r| r.package_id == id);
    let record = matches.next().ok_or_else(|| PackageLoadError {
        kind: PackageFailureKind::Missing,
        package_id: Some(id.into()),
        source: RfError::missing_entity("cached property package", id),
    })?;
    if matches.next().is_some()
        || index.entitlement.as_ref().is_some_and(|grant| {
            grant.subject_id != index.subject_id || !grant.allowed_package_ids.contains(id)
        })
    {
        return Err(mismatch(id));
    }
    Ok(record)
}

impl PropertyPackageProvider for Source {
    fn list_packages(&self, at: SystemTime) -> PackageResult<Vec<PackageListing>> {
        self.current()?.list_packages(at)
    }

    fn load_package(&self, id: &str, at: SystemTime) -> PackageResult<LoadedPropertyPackage> {
        if id != self.record.package_id {
            return Err(mismatch(id));
        }
        self.current()?.load_package(id, at)
    }
}

#[derive(Debug)]
#[must_use = "keep the binding slot until the loading worker has been joined"]
pub(super) struct BindingWorker(thread::JoinHandle<RfResult<DesignBasis>>);

impl BindingWorker {
    pub(super) fn is_finished(&self) -> bool {
        self.0.is_finished()
    }

    pub(super) fn join(self) -> RfResult<DesignBasis> {
        self.0.join().map_err(|_| {
            RfError::invalid_input("design property package worker panicked")
                .with_diagnostic_code("studio.design_specifications.worker_panicked")
        })?
    }
}

#[cfg(test)]
mod tests;
