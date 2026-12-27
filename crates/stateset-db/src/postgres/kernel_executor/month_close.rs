//! Delegate kernel month-end close to the single unified transactional close engine.
use super::*;
use crate::postgres as db;
use stateset_core::{CloseAccountingMonth, CloseMonthReport};

impl PgKernelExecutor {
    pub(super) async fn close_month(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        p: &CloseAccountingMonth,
        actor: &str,
    ) -> Result<CloseMonthReport> {
        db::month_close::run_tx(tx, &self.pool, p, actor).await
    }
}
