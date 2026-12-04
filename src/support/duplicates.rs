//! The duplicate rule of a new filing (`REPORTS_PREVENT_DUPLICATES` / `REPORTS_DUPLICATE_SCOPE`,
//! the PHP `DuplicateReports`). A filing duplicates an earlier report about the same subject by
//! the same reporter (or, for a guest, with the same guest identifier) that is still open (the
//! `open` scope) or ever filed (`any`). An anonymous filing without a guest identifier has nothing
//! to compare against and never duplicates.

use crate::config::{DuplicateScope, ReportsConfig};
use crate::data::NewReport;
use crate::error::ReportsError;
use crate::models::Report;

/// The stored report the filing duplicates, if any.
pub(crate) async fn stored(config: &ReportsConfig, filing: &NewReport) -> Result<Option<Report>, ReportsError> {
    if !config.prevent_duplicates || (filing.reporter.is_none() && filing.guest_identifier.is_none()) {
        return Ok(None);
    }
    let mut query = Report::query()
        .filter(Report::kept())
        .filter(Report::about(&filing.subject));
    query = match &filing.reporter {
        Some(reporter) => query.filter(Report::by(reporter)),
        None => query
            .filter(Report::reporter_id.is_null())
            .filter(Report::guest_identifier.eq(filing.guest_identifier.clone())),
    };
    if config.duplicate_scope == DuplicateScope::Open {
        query = query.filter(Report::open());
    }
    Ok(query.order_by(Report::id.asc()).first().await?)
}
