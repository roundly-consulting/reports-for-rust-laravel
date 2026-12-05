//! A listener that fails after a write committed (approvals' `ApprovalRoundOpened`, a host
//! listener on the report model) is reported, never returned: the write is stored, so a caller
//! must not retry it, and the package's own after-write events still fire.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use approvals_for_rust_laravel::events::ApprovalRoundOpened;
use laravel::event::{self, Event};
use laravel::model::{Created, Updated};
use laravel::testing::prelude::*;
use reports_for_rust_laravel::events::{ReportStatusChanged, ReportThresholdReached};
use reports_for_rust_laravel::{GivesReports, Report, ReportsError, Status, moderate, reports};

use common::{post, r, user};

async fn round_listener_fails(_event: Event<ApprovalRoundOpened>) -> laravel::Result<()> {
    Err(laravel::Error::msg("notifying the moderators failed"))
}

fn failing_round_listener() -> Application {
    common::configure()
        .with_events(|events, _| {
            events.listen(round_listener_fails);
        })
        .create()
}

#[laravel::test(app = failing_round_listener)]
async fn a_failing_round_listener_never_fails_an_opened_moderation(_app: Application) -> laravel::Result<()> {
    let (reporter, alice) = (user("reporter").await?, user("alice").await?);
    let report = reporter.report(&r(&post("p").await?)).create().await?;

    let request = moderate(&report).requiring([r(&alice)]).open().await?;

    assert_eq!(request.subject_type.as_deref(), Some("report"));
    assert!(report.is_under_moderation().await?);
    let again = moderate(&report).requiring([r(&alice)]).open().await;
    assert!(
        matches!(again, Err(ReportsError::ModerationAlreadyOpen { .. })),
        "{again:?}"
    );
    Ok(())
}

async fn created_listener_fails(_event: Event<Created<Report>>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}

async fn updated_listener_fails(_event: Event<Updated<Report>>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}

fn failing_host_listeners() -> Application {
    common::configure_with(common::provider(), &[("REPORTS_THRESHOLD", "1")])
        .with_events(|events, _| {
            events.listen(created_listener_fails);
            events.listen(updated_listener_fails);
        })
        .create()
}

#[laravel::test(app = failing_host_listeners)]
async fn a_failing_host_listener_never_fails_a_stored_filing(_app: Application) -> laravel::Result<()> {
    let reporter = user("reporter").await?;
    let subject = r(&post("p").await?);
    let events = event::fake().only::<ReportThresholdReached>();

    let report = reporter.report(&subject).create().await?;

    assert_eq!(Report::query().count().await?, 1);
    assert_eq!(report.status, Status::Pending);
    events.assert_dispatched_times::<ReportThresholdReached>(1);
    Ok(())
}

#[laravel::test(app = failing_host_listeners)]
async fn a_failing_host_listener_never_fails_a_stored_move(_app: Application) -> laravel::Result<()> {
    let reporter = user("reporter").await?;
    let report = reporter.report(&r(&post("p").await?)).create().await?;
    let events = event::fake().only::<ReportStatusChanged>();

    let moved = reports().await?.review(&report).await?;

    assert_eq!(moved.status, Status::InReview);
    assert_eq!(
        Report::query().find(report.id).await?.map(|stored| stored.status),
        Some(Status::InReview)
    );
    events.assert_dispatched_times::<ReportStatusChanged>(1);
    Ok(())
}
