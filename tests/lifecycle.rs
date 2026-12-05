//! The status lifecycle: the strict graph, decisions, reopening and the stored-status checks.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use reports_for_rust_laravel::events::{ReportRejected, ReportResolved, ReportStatusChanged};
use reports_for_rust_laravel::{Decision, GivesReports, Report, ReportsError, Status, reports};

fn lenient() -> Application {
    common::create_with(&[("REPORTS_STRICT_TRANSITIONS", "false")])
}

async fn filed() -> laravel::Result<Report> {
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;
    Ok(ada.report(&common::r(&post)).create().await?)
}

#[laravel::test(app = common::create)]
async fn a_report_walks_the_legal_lifecycle(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = reports().await?;
    let events = event::fake().only::<ReportStatusChanged>().only::<ReportResolved>();
    let moderator = common::user("mia").await?;
    let report = filed().await?;

    let report = api.review(&report).await?;
    assert_eq!(report.status, Status::InReview);
    let report = api
        .resolve(&report, Decision::new().by(common::r(&moderator)).note("Gone."))
        .await?;
    assert_eq!(report.status, Status::Resolved);
    assert_eq!(report.resolved_by(), Some(common::r(&moderator)));
    assert_eq!(report.resolution_note.as_deref(), Some("Gone."));
    assert!(report.resolved_at.is_some());
    let report = api.close(&report).await?;
    assert_eq!(report.status, Status::Closed);
    // Closing keeps the resolution it closes out.
    assert_eq!(report.resolution_note.as_deref(), Some("Gone."));

    events.assert_dispatched_times::<ReportStatusChanged>(3);
    events.assert_dispatched_times::<ReportResolved>(1);
    events.assert_dispatched_where::<ReportStatusChanged>(|changed| {
        changed.status_before == Status::InReview && changed.status_now == Status::Resolved
    });
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_move_the_strict_graph_forbids_writes_nothing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = reports().await?;
    let events = event::fake().only::<ReportStatusChanged>();
    let report = filed().await?;
    let error = api.close(&report).await.unwrap_err();
    assert!(matches!(
        error,
        ReportsError::InvalidStatusTransition {
            from: Status::Pending,
            to: Status::Closed,
            ..
        }
    ));
    let rejected = api.reject(&report, Decision::new()).await?;
    let error = api.resolve(&rejected, Decision::new().note("late")).await.unwrap_err();
    assert!(matches!(error, ReportsError::InvalidStatusTransition { .. }));
    let stored = Report::query().find(report.id).await?.unwrap();
    assert_eq!(stored.status, Status::Rejected);
    assert_eq!(stored.resolution_note, None);
    events.assert_dispatched_times::<ReportStatusChanged>(1);
    Ok(())
}

#[laravel::test(app = lenient)]
async fn any_move_is_allowed_when_strict_transitions_are_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let report = filed().await?;
    let closed = reports().await?.close(&report).await?;
    assert_eq!(closed.status, Status::Closed);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn staying_on_the_current_status_is_a_no_op(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<ReportStatusChanged>();
    let report = filed().await?;
    let same = reports().await?.change_status(&report, Status::Pending).await?;
    assert_eq!(same.status, Status::Pending);
    events.assert_not_dispatched::<ReportStatusChanged>();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn deciding_twice_keeps_the_first_decision(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = reports().await?;
    let events = event::fake().only::<ReportResolved>().only::<ReportRejected>();
    let ada = common::user("a").await?;
    let bob = common::user("b").await?;
    let report = filed().await?;
    api.resolve(&report, Decision::new().by(common::r(&ada)).note("first"))
        .await?;
    // A stale copy (still pending) resolved again: the stored status decides, nothing changes.
    let again = api
        .resolve(&report, Decision::new().by(common::r(&bob)).note("second"))
        .await?;
    assert_eq!(again.resolution_note.as_deref(), Some("first"));
    assert_eq!(again.resolved_by(), Some(common::r(&ada)));
    events.assert_dispatched_times::<ReportResolved>(1);

    let other = filed_by("c").await?;
    api.reject(&other, Decision::new().note("no")).await?;
    let again = api.reject(&other, Decision::new().note("again")).await?;
    assert_eq!(again.resolution_note.as_deref(), Some("no"));
    events.assert_dispatched_times::<ReportRejected>(1);

    // A stale pending copy rejected after the resolve: refused against the stored status.
    let error = api.reject(&report, Decision::new()).await.unwrap_err();
    assert!(matches!(
        error,
        ReportsError::InvalidStatusTransition {
            from: Status::Resolved,
            ..
        }
    ));
    Ok(())
}

async fn filed_by(name: &str) -> laravel::Result<Report> {
    let user = common::user(name).await?;
    let post = common::post(name).await?;
    Ok(user.report(&common::r(&post)).create().await?)
}

#[laravel::test(app = common::create)]
async fn reopening_or_reviewing_again_clears_the_resolution(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = reports().await?;
    let moderator = common::user("mia").await?;
    let report = filed().await?;
    let resolved = api
        .resolve(&report, Decision::new().by(common::r(&moderator)).note("x"))
        .await?;
    let reopened = api.change_status(&resolved, Status::Pending).await?;
    assert_eq!(reopened.resolved_by(), None);
    assert_eq!(reopened.resolution_note, None);
    assert_eq!(reopened.resolved_at, None);

    // Resolved again after the reopen.
    let resolved = api.resolve(&reopened, Decision::new().note("y")).await?;
    assert_eq!(resolved.resolution_note.as_deref(), Some("y"));

    let other = filed_by("o").await?;
    let reviewing = api.review(&other).await?;
    let rejected = api.reject(&reviewing, Decision::new().note("z")).await?;
    assert_eq!(rejected.status, Status::Rejected);
    let lenient_back = api.change_status(&rejected, Status::Pending).await?;
    let in_review = api.review(&lenient_back).await?;
    assert_eq!(in_review.resolution_note, None);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_model_moves_through_the_api(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut report = filed().await?;
    report.change_status_to(Status::InReview).await?;
    assert_eq!(report.status, Status::InReview);
    let stored = Report::query().find(report.id).await?.unwrap();
    assert_eq!(stored.status, Status::InReview);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_deleted_report_cannot_move(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let report = filed().await?;
    report.clone().force_delete().await?;
    let error = reports().await?.review(&report).await.unwrap_err();
    assert!(matches!(error, ReportsError::MissingReport(id) if id == report.id));
    assert_eq!(error.to_string(), format!("Report [{}] does not exist.", report.id));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn reports_soft_delete_and_restore(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut report = filed().await?;
    report.trash().await?;
    assert!(report.trashed());
    assert_eq!(Report::query().filter(Report::kept()).count().await?, 0);
    assert_eq!(Report::query().filter(Report::only_trashed()).count().await?, 1);
    report.restore().await?;
    assert!(!report.trashed());
    assert_eq!(Report::query().filter(Report::kept()).count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_model_scopes_filter_by_status_and_reason(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    let user = common::user("u").await?;
    let subject = common::r(&post);
    Report::factory().against(&subject).pending().create().await?;
    Report::factory()
        .against(&subject)
        .in_review()
        .reason("abuse")
        .create()
        .await?;
    Report::factory()
        .against(&subject)
        .resolved(Some(&common::r(&user)))
        .create()
        .await?;
    Report::factory().against(&subject).rejected().create().await?;
    Report::factory().against(&subject).closed().create().await?;
    Report::factory()
        .against(&subject)
        .guest(None)
        .trashed()
        .create()
        .await?;
    Report::factory()
        .against(&subject)
        .for_reporter(&common::r(&user))
        .status(Status::Pending)
        .guest(Some("g"))
        .create()
        .await?;

    let count = |condition| async move { Report::query().filter(condition).count().await };
    assert_eq!(count(Report::pending()).await?, 3);
    assert_eq!(count(Report::resolved()).await?, 1);
    assert_eq!(count(Report::rejected()).await?, 1);
    assert_eq!(count(Report::open()).await?, 4);
    assert_eq!(count(Report::with_reason("abuse")).await?, 1);
    assert_eq!(count(Report::about(&subject)).await?, 7);
    assert_eq!(count(Report::by(&common::r(&user))).await?, 0);
    assert_eq!(count(Report::only_trashed()).await?, 1);
    let resolved = Report::query().filter(Report::resolved()).first().await?.unwrap();
    assert_eq!(resolved.resolved_by(), Some(common::r(&user)));
    assert!(resolved.resolved_at.is_some());
    let guest = Report::query().filter(Report::only_trashed()).first().await?.unwrap();
    assert_eq!(guest.guest_identifier.as_ref().map(String::len), Some(64));
    Ok(())
}
