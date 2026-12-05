use laravel::model::update;
use laravel::time::{SignedDuration, Timestamp};

use crate::config::ReportsConfig;
use crate::data::Prune;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::models::Report;

use super::now;

/// The earliest instant MySQL stores in a date-time column, `1000-01-01T00:00:00Z`.
fn earliest() -> Timestamp {
    Timestamp::from_second(-30_610_224_000).unwrap_or(Timestamp::MIN)
}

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
            .or(ReportsConfig::current()?.prune_after_days.0)
            .ok_or(ReportsError::MissingPruneWindow)?;
        let now = now();
        let seconds = i64::try_from(days.saturating_mul(86_400)).unwrap_or(i64::MAX);
        // A window reaching before MySQL's earliest date: PostgreSQL and MySQL refuse to bind such
        // a cutoff. Nothing stored is older, so nothing is pruned.
        let Some(cutoff) = now
            .checked_sub(SignedDuration::from_secs(seconds))
            .ok()
            .filter(|cutoff| *cutoff >= earliest())
        else {
            return Ok(0);
        };
        let query = Report::query()
            .filter(Report::status.is_in(Status::TERMINAL))
            .filter(Report::created_at.lt(Some(cutoff)));
        if input.force {
            return Ok(query.delete().await?);
        }
        Ok(update!(query.filter(Report::kept()) { deleted_at: Some(now) }).await?)
    }
}
