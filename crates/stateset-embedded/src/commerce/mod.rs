//! Main Commerce struct - the entry point to the library

mod accessors;
mod approvals;
mod builder;
mod constructors;
mod events;
mod host_effect;
mod introspection;
#[cfg(feature = "sqlite")]
pub(crate) mod kernel;
mod outbox;

#[cfg(all(test, feature = "sqlite"))]
mod tests;

use std::sync::Arc;

#[cfg(feature = "postgres")]
use stateset_core::CommerceError;
use stateset_db::Database;
#[cfg(feature = "postgres")]
use stateset_db::PostgresDatabase;
use stateset_observability::Metrics;

#[cfg(feature = "events")]
use crate::events::EventSystem;

#[cfg(feature = "sqlite")]
use stateset_db::SqliteDatabase;

pub use approvals::Approvals;
pub use builder::CommerceBuilder;
pub use introspection::CommerceHealth;
pub use outbox::Outbox;

#[cfg(feature = "postgres")]
fn new_postgres_runtime() -> Result<tokio::runtime::Runtime, CommerceError> {
    tokio::runtime::Runtime::new()
        .map_err(|e| CommerceError::Internal(format!("Failed to create runtime: {e}")))
}

/// Process-shared runtime that outlives every pool it creates.
///
/// A `sqlx` pool is bound to the runtime that was current when it was
/// created: once that runtime shuts down, every later acquire hangs until
/// the acquire timeout, even from other live runtimes. Connecting on a
/// throwaway runtime therefore bricks the pool on return (every sync
/// `Commerce::with_postgres` query would hang for 30s and fail). Creating
/// the pool here keeps it drivable for the life of the process; queries may
/// still run on any other live runtime.
#[cfg(feature = "postgres")]
static SHARED_PG_RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();

#[cfg(feature = "postgres")]
fn shared_pg_runtime() -> Result<&'static tokio::runtime::Runtime, CommerceError> {
    if let Some(rt) = SHARED_PG_RUNTIME.get() {
        return Ok(rt);
    }
    // A loser of the init race builds a spare runtime that is immediately
    // dropped without ever creating a pool — harmless.
    let rt = new_postgres_runtime()?;
    Ok(SHARED_PG_RUNTIME.get_or_init(|| rt))
}

#[cfg(feature = "postgres")]
fn block_on_postgres_connect(url: String) -> Result<PostgresDatabase, CommerceError> {
    match tokio::runtime::Handle::try_current() {
        Ok(handle)
            if matches!(handle.runtime_flavor(), tokio::runtime::RuntimeFlavor::MultiThread) =>
        {
            tokio::task::block_in_place(|| handle.block_on(PostgresDatabase::connect(url)))
        }
        Ok(_) => std::thread::spawn(move || {
            let rt = shared_pg_runtime()?;
            rt.block_on(PostgresDatabase::connect(url))
        })
        .join()
        .map_err(|_| {
            CommerceError::Internal("PostgreSQL initialization thread panicked".to_string())
        })?,
        Err(_) => {
            let rt = shared_pg_runtime()?;
            rt.block_on(PostgresDatabase::connect(url))
        }
    }
}

#[cfg(feature = "postgres")]
fn block_on_postgres_connect_with_options(
    url: String,
    max_connections: u32,
    acquire_timeout_secs: u64,
) -> Result<PostgresDatabase, CommerceError> {
    match tokio::runtime::Handle::try_current() {
        Ok(handle)
            if matches!(handle.runtime_flavor(), tokio::runtime::RuntimeFlavor::MultiThread) =>
        {
            tokio::task::block_in_place(|| {
                handle.block_on(PostgresDatabase::connect_with_options(
                    url,
                    max_connections,
                    acquire_timeout_secs,
                ))
            })
        }
        Ok(_) => std::thread::spawn(move || {
            let rt = shared_pg_runtime()?;
            rt.block_on(PostgresDatabase::connect_with_options(
                url,
                max_connections,
                acquire_timeout_secs,
            ))
        })
        .join()
        .map_err(|_| {
            CommerceError::Internal("PostgreSQL initialization thread panicked".to_string())
        })?,
        Err(_) => {
            let rt = shared_pg_runtime()?;
            rt.block_on(PostgresDatabase::connect_with_options(
                url,
                max_connections,
                acquire_timeout_secs,
            ))
        }
    }
}

/// Active database backend used by a [`Commerce`] instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CommerceBackend {
    /// Embedded SQLite backend.
    Sqlite,
    /// PostgreSQL backend.
    Postgres,
    /// Caller-provided database implementation.
    External,
}

/// The main commerce interface.
///
/// This is the entry point to all commerce operations. Initialize it once
/// and use the accessor methods to perform operations.
///
/// # Example
///
/// ```rust,no_run
/// use stateset_embedded::Commerce;
///
/// // SQLite (default)
/// let commerce = Commerce::new("./store.db")?;
///
/// // Access different domains
/// let orders = commerce.orders();
/// let inventory = commerce.inventory();
/// let customers = commerce.customers();
/// let products = commerce.products();
/// let returns = commerce.returns();
/// # Ok::<(), stateset_embedded::CommerceError>(())
/// ```
pub struct Commerce {
    db: Arc<dyn Database>,
    backend: CommerceBackend,
    metrics: Metrics,
    #[cfg(feature = "events")]
    event_system: Arc<EventSystem>,
    #[cfg(feature = "sqlite")]
    sqlite_db: Option<Arc<SqliteDatabase>>,
    /// Filesystem path of the SQLite database, when one is backing this
    /// instance. Needed by backup/restore, which operate on files rather than
    /// on the repository abstraction. `None` for `:memory:` and non-SQLite.
    #[cfg(feature = "sqlite")]
    sqlite_path: Option<String>,
}

impl std::fmt::Debug for Commerce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Commerce").field("backend", &self.backend).finish_non_exhaustive()
    }
}

impl Commerce {
    /// Execute a versioned commerce command under trusted host policy and return its receipt.
    pub fn execute_kernel_command(
        &self,
        command: serde_json::Value,
        policy: stateset_core::KernelPolicy,
    ) -> stateset_core::Result<serde_json::Value> {
        self.db.execute_kernel_command(command, policy)
    }
}
