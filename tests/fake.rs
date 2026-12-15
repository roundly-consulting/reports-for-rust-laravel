//! The recording fake.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use laravel::testing::prelude::*;
use reports_for_rust_laravel::{
    Decision, GivesReports, Prune, Reason, Report, ReportsApi, ReportsFake, Status, moderate, report, reports,
};

fn fake(app: &Application) -> Arc<ReportsFake> {
    let fake = Arc::new(ReportsFake::new());
    app.swap_as(fake.clone() as Arc<dyn ReportsApi>);
    fake
}

#[laravel::test(app = common::create)]
async fn the_fake_records_every_call_and_still_runs_it(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    fake.assert_nothing_reported();
    fake.assert_nothing_moderated();
    fake.assert_nothing_resolved();
    fake.assert_nothing_rejected();
    fake.assert_nothing_status_changed();
    fake.assert_nothing_pruned();

    let ada = common::user("ada").await?;
    let mia = common::user("mia").await?;
    let post = common::post("p").await?;
    let subject = common::r(&post);

    let one = ada.report(&subject).reason(Reason::Spam).create().await?;
    let guest = report(subject.clone()).as_guest("g").create().await?;
    fake.assert_reported(&subject, Some(&common::r(&ada)), Some("spam"));
    fake.assert_reported(&subject, None, None);
    assert_eq!(fake.reported().len(), 2);
    assert_eq!(fake.reported()[1].guest_identifier.as_deref(), Some("g"));
    assert_eq!(Report::query().count().await?, 2);

    let mut moved = one.clone();
    moved.change_status_to(Status::InReview).await?;
    fake.assert_status_changed(&one, Some(Status::InReview));
    fake.assert_status_changed(&one, None);
    assert_eq!(fake.status_changes().len(), 1);

    let api = reports().await?;
    api.resolve(&moved, Decision::new().by(common::r(&mia)).note("done"))
        .await?;
    fake.assert_resolved(&one, Some(&common::r(&mia)), Some("done"));
    fake.assert_resolved(&one, None, None);
    assert_eq!(fake.resolved().len(), 1);
    api.reject(&guest, Decision::new().note("fine")).await?;
    fake.assert_rejected(&guest, None, Some("fine"));
    assert_eq!(fake.rejected().len(), 1);

    let open = ada.report(&common::r(&common::post("q").await?)).create().await?;
    moderate(&open).requiring([common::r(&mia)]).open().await?;
    fake.assert_moderated(&open);

    api.prune(Prune::older_than(5).force()).await?;
    fake.assert_pruned(Some(5), Some(true));
    fake.assert_pruned(None, None);
    assert_eq!(fake.pruned(), vec![Prune::older_than(5).force()]);

    // The reads answer for real.
    assert_eq!(api.reasons()?.len(), 6);
    assert_eq!(api.reason_label("in-house"), "in-house");
    assert_eq!(api.default_reason()?, "other");
    assert!(api.allows_reason("spam")?);
    assert_eq!(api.reports_about(&subject, None).await?.len(), 2);
    assert_eq!(api.reports_by(&common::r(&ada)).await?.len(), 2);
    assert_eq!(api.report_count(&subject, None).await?, 2);
    assert!(api.is_reported_by(&subject, &common::r(&ada)).await?);
    assert_eq!(api.open_counts(1).await?.len(), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_refused_call_is_not_recorded(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    let post = common::post("p").await?;
    assert!(report(common::r(&post)).reason("angry").create().await.is_err());
    fake.assert_nothing_reported();
    assert!(reports().await?.prune(Prune::configured()).await.is_err());
    fake.assert_nothing_pruned();
    let filed = report(common::r(&post)).create().await?;
    assert!(reports().await?.close(&filed).await.is_err());
    fake.assert_nothing_status_changed();
    assert!(moderate(&filed).open().await.is_err());
    fake.assert_nothing_moderated();
    Ok(())
}

#[test]
#[should_panic(expected = "Expected the subject to be reported by the given reporter for [spam].")]
fn assert_reported_fails_when_nothing_matches() {
    let subject = package_toolkit_for_rust_laravel::reference::ModelRef::new("post", 1_i64);
    ReportsFake::new().assert_reported(&subject, Some(&subject), Some("spam"));
}

/// The panic message of a failing assertion.
fn failure(assertion: impl FnOnce()) -> String {
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(assertion)).unwrap_err();
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|message| (*message).to_owned()))
        .unwrap_or_default()
}

#[laravel::test(app = common::create)]
async fn the_assertions_fail_when_nothing_matches(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = common::post("p").await?;
    let filed = report(common::r(&post)).create().await?;
    let actor = common::r(&common::user("a").await?);
    let fake = ReportsFake::new();
    let cases: Vec<(String, &str)> = vec![
        (
            failure(|| fake.assert_resolved(&filed, None, Some("x"))),
            "Expected the report to be resolved with note [x].",
        ),
        (
            failure(|| fake.assert_rejected(&filed, Some(&actor), None)),
            "Expected the report to be rejected by the given actor.",
        ),
        (
            failure(|| fake.assert_status_changed(&filed, Some(Status::Closed))),
            "Expected the report status to change to [closed].",
        ),
        (
            failure(|| fake.assert_status_changed(&filed, None)),
            "Expected the report status to change.",
        ),
        (
            failure(|| fake.assert_moderated(&filed)),
            "Expected moderation to be opened for the report.",
        ),
        (
            failure(|| fake.assert_pruned(Some(3), Some(true))),
            "Expected reports to be pruned with a 3-day window permanently.",
        ),
        (
            failure(|| fake.assert_pruned(None, Some(false))),
            "Expected reports to be pruned softly.",
        ),
    ];
    for (message, expected) in cases {
        assert_eq!(message, expected);
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_nothing_assertions_fail_once_something_happened(app: Application) -> laravel::Result<()> {
    let fake = fake(&app);
    let post = common::post("p").await?;
    let mia = common::user("mia").await?;
    let filed = report(common::r(&post)).create().await?;
    let reviewed = reports().await?.review(&filed).await?;
    moderate(&reviewed).requiring([common::r(&mia)]).open().await?;
    reports()
        .await?
        .resolve(&reviewed, Decision::new().by(common::r(&mia)))
        .await?;
    let other = report(common::r(&common::post("q").await?)).create().await?;
    reports().await?.reject(&other, Decision::new()).await?;
    reports().await?.prune(Prune::older_than(1)).await?;
    for (message, expected) in [
        (
            failure(|| fake.assert_nothing_reported()),
            "Expected no report to be filed, but 2 were.",
        ),
        (
            failure(|| fake.assert_nothing_moderated()),
            "Expected no moderation to be opened.",
        ),
        (
            failure(|| fake.assert_nothing_resolved()),
            "Expected no report to be resolved.",
        ),
        (
            failure(|| fake.assert_nothing_rejected()),
            "Expected no report to be rejected.",
        ),
        (
            failure(|| fake.assert_nothing_status_changed()),
            "Expected no report status to change.",
        ),
        (
            failure(|| fake.assert_nothing_pruned()),
            "Expected no reports to be pruned.",
        ),
    ] {
        assert_eq!(message, expected);
    }
    Ok(())
}

/// References spelled with text keys match the fake's records however they were spelled: the
/// real API accepts `"1"` for row 1, so the fake's assertions do too (chat review 2026-12-15).
#[laravel::test(app = common::create)]
async fn the_fake_matches_text_spelled_integer_keys(app: Application) -> laravel::Result<()> {
    use reports_for_rust_laravel::{ModelRef, NewReport};

    let fake = fake(&app);
    let ada = common::user("ada").await?;
    let mia = common::user("mia").await?;
    let post = common::post("p").await?;
    let subject = ModelRef::new("PostTestModel", post.id.to_string());
    let reporter = ModelRef::new("UserTestModel", ada.id.to_string());
    let moderator = ModelRef::new("UserTestModel", mia.id.to_string());

    let mut filing = NewReport::about(subject.clone());
    filing.reporter = Some(reporter.clone());
    let filed = reports().await?.create(filing).await?;
    fake.assert_reported(&subject, Some(&reporter), None);
    fake.assert_reported(&common::r(&post), Some(&common::r(&ada)), None);

    reports()
        .await?
        .resolve(&filed, Decision::new().by(moderator.clone()))
        .await?;
    fake.assert_resolved(&filed, Some(&moderator), None);
    fake.assert_resolved(&filed, Some(&common::r(&mia)), None);
    Ok(())
}
