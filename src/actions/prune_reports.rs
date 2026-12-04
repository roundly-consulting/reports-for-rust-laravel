use laravel::model::update;
use laravel::time::SignedDuration;

use crate::config::ReportsConfig;
use crate::data::Prune;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::models::Report;

use super::now;

/// Deletes terminal (resolved, rejected or closed) reports created before the cutoff (the PHP
/// `PruneReportsAction`). Soft-deletes by default; `force` deletes permanently, rows an earlier
/// soft prune trashed included.
#[derive(Debug, Clone, Copy, Default)]
pub struct PruneReports;

impl PruneReports {
    /// The action.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Prunes; how many reports it pruned.
    ///
    /// # Errors
    ///
    /// [`ReportsError::MissingPruneWindow`] when neither the input nor `REPORTS_PRUNE_AFTER_DAYS`
    /// gives a window.
    pub async fn execute(&self, input: Prune) -> Result<u64, ReportsError> {
        let days = input
            .days
            .or(ReportsConfig::current().prune_after_days.0)
            .ok_or(ReportsError::MissingPruneWindow)?;
        let now = now();
        let seconds = i64::try_from(days.saturating_mul(86_400)).unwrap_or(i64::MAX);
        let cutoff = now
            .checked_sub(SignedDuration::from_secs(seconds))
            .unwrap_or(laravel::time::Timestamp::MIN);
        let query = Report::query()
            .filter(Report::status.is_in(Status::TERMINAL))
            .filter(Report::created_at.lt(Some(cutoff)));
        if input.force {
            return Ok(query.delete().await?);
        }
        Ok(update!(query.filter(Report::kept()) { deleted_at: Some(now) }).await?)
    }
}
