//! The read side: a subject's reports, a reporter's, counts, and the per-subject open counts.

use laravel::db::{self, Builder, col};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::SubjectCount;
use crate::enums::Status;
use crate::error::ReportsError;
use crate::keys::{self, HostKey};
use crate::models::Report;
use crate::support::hosts::key;

fn about_query(subject: &ModelRef, status: Option<Status>) -> Result<Builder<Report>, ReportsError> {
    key(subject)?;
    let query = Report::query().filter(Report::kept()).filter(Report::about(subject));
    Ok(match status {
        Some(status) => query.filter(Report::with_status(status)),
        None => query,
    })
}

pub(crate) async fn about(subject: &ModelRef, status: Option<Status>) -> Result<Vec<Report>, ReportsError> {
    Ok(about_query(subject, status)?.order_by(Report::id.asc()).get().await?)
}

pub(crate) async fn open_about(subject: &ModelRef) -> Result<Vec<Report>, ReportsError> {
    Ok(about_query(subject, None)?
        .filter(Report::open())
        .order_by(Report::id.asc())
        .get()
        .await?)
}

pub(crate) async fn by(reporter: &ModelRef) -> Result<Vec<Report>, ReportsError> {
    key(reporter)?;
    Ok(Report::query()
        .filter(Report::kept())
        .filter(Report::by(reporter))
        .order_by(Report::id.asc())
        .get()
        .await?)
}

pub(crate) async fn count(subject: &ModelRef, status: Option<Status>) -> Result<u64, ReportsError> {
    Ok(about_query(subject, status)?.count().await?)
}

pub(crate) async fn is_reported_by(subject: &ModelRef, reporter: &ModelRef) -> Result<bool, ReportsError> {
    key(reporter)?;
    Ok(about_query(subject, None)?
        .filter(Report::by(reporter))
        .exists()
        .await?)
}

/// One `reports:recount` row as read.
#[derive(Debug, db::FromRow)]
struct Row {
    reported_type: Option<String>,
    reported_id: Option<HostKey>,
    open_count: i64,
}

pub(crate) async fn open_counts(minimum: u64) -> Result<Vec<SubjectCount>, ReportsError> {
    let minimum = i64::try_from(minimum).unwrap_or(i64::MAX);
    let rows: Vec<Row> = db::table("reports")
        .select(("reported_type", "reported_id", col("*").count().alias("open_count")))
        .filter(col("deleted_at").is_null())
        .filter(col("status").is_in(Status::OPEN.map(Status::as_str)))
        .group_by(["reported_type", "reported_id"])
        .having(col("*").count().ge(minimum))
        .order_by(col("*").count().desc())
        .order_by("reported_type")
        .order_by("reported_id")
        .get()
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| match (row.reported_type, row.reported_id) {
            (Some(kind), Some(id)) => Some(SubjectCount {
                subject: ModelRef::new(kind, keys::to_ref(&id)),
                open_reports: u64::try_from(row.open_count).unwrap_or(0),
            }),
            _ => None,
        })
        .collect())
}
