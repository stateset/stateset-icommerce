//! Delegate kernel month-end close to the single unified transactional close engine.
use super::*;
use crate::sqlite as db;
use stateset_core::{CloseAccountingMonth, CloseMonthReport};

impl SqliteKernelExecutor {
    pub(super) fn close_month(
        &self,
        tx: &rusqlite::Transaction<'_>,
        p: &CloseAccountingMonth,
        actor: &str,
    ) -> Result<CloseMonthReport> {
        db::month_close::run_tx(tx, p, actor)
    }
}
