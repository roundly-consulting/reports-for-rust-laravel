//! Query pieces for host models (the PHP `HasReports` scopes).
//!
//! Each function is generic over the host model and correlates a reports subquery with its
//! table, so it drops into the host's own queries:
//!
//! ```ignore
//! use reports_for_rust_laravel::scopes;
//!
//! // Posts with more than three pending reports, most reported first (`reportedMoreThan` +
//! // `mostReported`).
//! let posts = Post::query()
//!     .filter(scopes::reported_more_than::<Post>(3, Some(Status::Pending)))
//!     .order_by(scopes::report_count::<Post>(None).desc())
//!     .get()
//!     .await?;
//!
//! // The count as a column on a table query (`withReportCounts`).
//! let rows = db::table("posts")
//!     .select(["id"])
//!     .add_select([scopes::report_count::<Post>(None).alias("reports_count")]);
//! ```

use laravel::db::{self, Builder, Condition, Expr, col};
use laravel::model::Model;

use crate::enums::Status;

fn owner<M: Model>() -> Expr {
    col(format!("{}.{}", M::META.table, M::META.key.name()))
}

/// The (kept) reports about the outer row of `M`, optionally on one status.
fn received<M: Model>(status: Option<Status>) -> Builder {
    let query = db::table("reports")
        .filter(col("reports.reported_type").eq(M::META.morph))
        .filter(col("reports.reported_id").eq(owner::<M>()))
        .filter(col("reports.deleted_at").is_null());
    match status {
        Some(status) => query.filter(col("reports.status").eq(status.as_str())),
        None => query,
    }
}

/// The row's report count (on `status` when given): `order_by(.. .desc())` is the PHP
/// `mostReported`, `.alias("reports_count")` its `withReportCounts`.
#[must_use]
pub fn report_count<M: Model>(status: Option<Status>) -> Expr {
    db::expr(received::<M>(status).select([col("*").count()]))
}

/// Rows with more than `threshold` reports (on `status` when given): the PHP `reportedMoreThan`.
#[must_use]
pub fn reported_more_than<M: Model>(threshold: u64, status: Option<Status>) -> Condition {
    report_count::<M>(status).gt(i64::try_from(threshold).unwrap_or(i64::MAX))
}
