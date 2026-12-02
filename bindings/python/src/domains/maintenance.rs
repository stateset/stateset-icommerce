#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Maintenance (Backup, Restore, Export, Import) Types & API
// ============================================================================

/// Sidecar manifest describing a SQLite database backup.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BackupManifest {
    #[pyo3(get)]
    pub(crate) manifest_version: u32,
    #[pyo3(get)]
    pub(crate) schema_version: String,
    #[pyo3(get)]
    pub(crate) migration_count: u32,
    #[pyo3(get)]
    pub(crate) engine_version: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) source_path: String,
    #[pyo3(get)]
    pub(crate) size_bytes: u64,
    #[pyo3(get)]
    pub(crate) checksum: String,
}

/// Report returned by `maintenance.backup_to`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BackupReport {
    #[pyo3(get)]
    pub(crate) backup_path: String,
    #[pyo3(get)]
    pub(crate) manifest_path: String,
    #[pyo3(get)]
    pub(crate) manifest: BackupManifest,
}

/// Report returned by `maintenance.restore_from`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RestoreReport {
    #[pyo3(get)]
    pub(crate) target_path: String,
    #[pyo3(get)]
    pub(crate) schema_version: String,
    #[pyo3(get)]
    pub(crate) size_bytes: u64,
    #[pyo3(get)]
    pub(crate) checksum_verified: bool,
    #[pyo3(get)]
    pub(crate) replaced_existing: bool,
}

/// Report returned by `maintenance.export_to_file_with`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ExportReport {
    #[pyo3(get)]
    pub(crate) total: u64,
    #[pyo3(get)]
    pub(crate) counts: std::collections::HashMap<String, u64>,
}

/// Result of `maintenance.export_all` (JSON envelope string + counts).
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ExportAllResult {
    #[pyo3(get)]
    pub(crate) data: String,
    #[pyo3(get)]
    pub(crate) total: u64,
    #[pyo3(get)]
    pub(crate) counts: std::collections::HashMap<String, u64>,
}

/// Report returned by `maintenance.import_from_file`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ImportReport {
    #[pyo3(get)]
    pub(crate) created: std::collections::HashMap<String, u64>,
    #[pyo3(get)]
    pub(crate) skipped: std::collections::HashMap<String, u64>,
    #[pyo3(get)]
    pub(crate) unsupported_domains: Vec<String>,
    #[pyo3(get)]
    pub(crate) total_created: u64,
}

/// Database maintenance operations: backup, restore, portable JSON export and import.
#[pyclass]
pub struct MaintenanceApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl MaintenanceApi {
    /// Whether file-level SQLite backup and restore are supported on this handle.
    fn supports_backup(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.maintenance().supports_backup())
    }

    /// Take a consistent SQLite backup with a SHA-256 verified sidecar manifest.
    fn backup_to(&self, backup_path: String) -> PyResult<BackupReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let report = commerce
            .maintenance()
            .backup_to(&backup_path)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to back up database: {}", e)))?;
        let m = report.manifest;
        Ok(BackupReport {
            backup_path: report.backup_path.display().to_string(),
            manifest_path: report.manifest_path.display().to_string(),
            manifest: BackupManifest {
                manifest_version: m.manifest_version,
                schema_version: m.schema_version,
                migration_count: m.migration_count as u32,
                engine_version: m.engine_version,
                created_at: m.created_at.to_rfc3339(),
                source_path: m.source_path,
                size_bytes: m.size_bytes,
                checksum: m.checksum,
            },
        })
    }

    /// Restore a SQLite backup to `target_path`.
    #[pyo3(signature = (backup_path, target_path, overwrite=false, skip_checksum=false, allow_newer_schema=false))]
    fn restore_from(
        &self,
        backup_path: String,
        target_path: String,
        overwrite: bool,
        skip_checksum: bool,
        allow_newer_schema: bool,
    ) -> PyResult<RestoreReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let options = ::stateset_embedded::maintenance::RestoreOptions {
            overwrite,
            skip_checksum,
            allow_newer_schema,
        };
        let report = commerce
            .maintenance()
            .restore_from(&backup_path, &target_path, &options)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to restore database: {}", e)))?;
        Ok(RestoreReport {
            target_path: report.target_path.display().to_string(),
            schema_version: report.schema_version,
            size_bytes: report.size_bytes,
            checksum_verified: report.checksum_verified,
            replaced_existing: report.replaced_existing,
        })
    }

    /// Export store domains to a portable JSON file.
    #[pyo3(signature = (path, domains=None, page_size=None, pretty=None))]
    fn export_to_file_with(
        &self,
        path: String,
        domains: Option<Vec<String>>,
        page_size: Option<u32>,
        pretty: Option<bool>,
    ) -> PyResult<ExportReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mut options = ::stateset_embedded::maintenance::ExportOptions::default();
        if let Some(d) = domains {
            options.domains = d;
        }
        if let Some(ps) = page_size.filter(|p| *p > 0) {
            options.page_size = ps;
        }
        if let Some(p) = pretty {
            options.pretty = p;
        }
        let report = commerce
            .maintenance()
            .export_to_file_with(&path, &options)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to export data: {}", e)))?;
        Ok(ExportReport {
            total: report.total as u64,
            counts: report.counts.into_iter().map(|(k, v)| (k, v as u64)).collect(),
        })
    }

    /// Import store domains from a portable JSON export file.
    #[pyo3(signature = (path, domains=None, on_conflict=None, dry_run=None))]
    fn import_from_file(
        &self,
        path: String,
        domains: Option<Vec<String>>,
        on_conflict: Option<String>,
        dry_run: Option<bool>,
    ) -> PyResult<ImportReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mut options = ::stateset_embedded::maintenance::ImportOptions::default();
        if let Some(d) = domains {
            options.domains = d;
        }
        if let Some(policy) = on_conflict {
            options.on_conflict = match policy.to_lowercase().as_str() {
                "skip" => ::stateset_embedded::maintenance::ConflictPolicy::Skip,
                "fail" => ::stateset_embedded::maintenance::ConflictPolicy::Fail,
                other => return Err(unknown_variant("on_conflict", other, &["skip", "fail"])),
            };
        }
        if let Some(dr) = dry_run {
            options.dry_run = dr;
        }
        let report = commerce
            .maintenance()
            .import_from_file(&path, &options)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to import data: {}", e)))?;
        Ok(ImportReport {
            created: report.created.into_iter().map(|(k, v)| (k, v as u64)).collect(),
            skipped: report.skipped.into_iter().map(|(k, v)| (k, v as u64)).collect(),
            unsupported_domains: report.unsupported_domains,
            total_created: report.total_created as u64,
        })
    }

    /// List domains supported for structured JSON export.
    fn exportable_domains(&self) -> PyResult<Vec<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.maintenance().exportable_domains().into_iter().map(ToOwned::to_owned).collect())
    }

    /// List domains supported for structured JSON import.
    fn importable_domains(&self) -> PyResult<Vec<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.maintenance().importable_domains().into_iter().map(ToOwned::to_owned).collect())
    }

    /// Export all portable domains to a JSON file using engine defaults.
    fn export_to_file(&self, path: String) -> PyResult<ExportReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let report = commerce
            .maintenance()
            .export_to_file(&path)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to export data: {}", e)))?;
        Ok(ExportReport {
            total: report.total as u64,
            counts: report.counts.into_iter().map(|(k, v)| (k, v as u64)).collect(),
        })
    }

    /// Export store domains to an in-memory JSON envelope string.
    #[pyo3(signature = (domains=None, page_size=None, pretty=None))]
    fn export_all(
        &self,
        domains: Option<Vec<String>>,
        page_size: Option<u32>,
        pretty: Option<bool>,
    ) -> PyResult<ExportAllResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mut options = ::stateset_embedded::maintenance::ExportOptions::default();
        if let Some(d) = domains {
            options.domains = d;
        }
        if let Some(ps) = page_size.filter(|p| *p > 0) {
            options.page_size = ps;
        }
        if let Some(p) = pretty {
            options.pretty = p;
        }
        let mut buf = Vec::new();
        let report = commerce
            .maintenance()
            .export_all(&mut buf, &options)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to export data: {}", e)))?;
        let data = String::from_utf8(buf)
            .map_err(|e| PyRuntimeError::new_err(format!("Export output was not UTF-8: {}", e)))?;
        Ok(ExportAllResult {
            data,
            total: report.total as u64,
            counts: report.counts.into_iter().map(|(k, v)| (k, v as u64)).collect(),
        })
    }

    /// Import store domains from an in-memory JSON envelope string.
    #[pyo3(signature = (data, domains=None, on_conflict=None, dry_run=None))]
    fn import_all(
        &self,
        data: String,
        domains: Option<Vec<String>>,
        on_conflict: Option<String>,
        dry_run: Option<bool>,
    ) -> PyResult<ImportReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mut options = ::stateset_embedded::maintenance::ImportOptions::default();
        if let Some(d) = domains {
            options.domains = d;
        }
        if let Some(policy) = on_conflict {
            options.on_conflict = match policy.to_lowercase().as_str() {
                "skip" => ::stateset_embedded::maintenance::ConflictPolicy::Skip,
                "fail" => ::stateset_embedded::maintenance::ConflictPolicy::Fail,
                other => return Err(unknown_variant("on_conflict", other, &["skip", "fail"])),
            };
        }
        if let Some(dr) = dry_run {
            options.dry_run = dr;
        }
        let mut cursor = std::io::Cursor::new(data.as_bytes());
        let report = commerce
            .maintenance()
            .import_all(&mut cursor, &options)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to import data: {}", e)))?;
        Ok(ImportReport {
            created: report.created.into_iter().map(|(k, v)| (k, v as u64)).collect(),
            skipped: report.skipped.into_iter().map(|(k, v)| (k, v as u64)).collect(),
            unsupported_domains: report.unsupported_domains,
            total_created: report.total_created as u64,
        })
    }
}
