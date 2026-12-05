//! The threshold event, pruning, recounting and the console commands.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use reports_for_rust_laravel::events::ReportThresholdReached;
use reports_for_rust_laravel::{Decision, GivesReports, Prune, Report, ReportsError, reports};

fn threshold_two() -> Application {
    common::create_with(&[("REPORTS_THRESHOLD", "2")])
}

fn threshold_zero() -> Application {
    common::create_with(&[("REPORTS_THRESHOLD", "0")])
}

fn prune_window() -> Application {
    common::create_with(&[("REPORTS_PRUNE_AFTER_DAYS", "10")])
}

#[laravel::test(app = threshold_two)]
async fn the_threshold_fires_once_per_crossing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<ReportThresholdReached>();
    let post = common::post("p").await?;
    let subject = common::r(&post);
    let a = common::user("a").await?;
    let b = common::user("b").await?;
    let c = common::user("c").await?;
    let d = common::user("d").await?;

    let first = a.report(&subject).create().await?;
    events.assert_not_dispatched::<ReportThresholdReached>();
    b.report(&subject).create().await?;
    events.assert_dispatched_where::<ReportThresholdReached>(|reached| {
        reached.subject == subject && reached.count == 2 && reached.threshold == 2
    });
    c.report(&subject).create().await?;
    events.assert_dispatched_times::<ReportThresholdReached>(1);

    // Below the threshold and back: fires again.
    let api = reports().await?;
    api.resolve(&first, Decision::new()).await?;
    let third = Report::query()
        .filter(Report::by(&common::r(&c)))
        .first()
        .await?
        .unwrap();
    api.reject(&third, Decision::new()).await?;
    d.report(&subject).create().await?;
    events.assert_dispatched_times::<ReportThresholdReached>(2);
    Ok(())
}

#[laravel::test(app = threshold_zero)]
async fn a_zero_threshold_is_disabled(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let events = event::fake().only::<ReportThresholdReached>();
    let post = common::post("p").await?;
    for name in ["a", "b"] {
        common::user(name).await?.report(&common::r(&post)).create().await?;
    }
    events.assert_not_dispatched::<ReportThresholdReached>();
    Ok(())
}

async fn age_reports() -> laravel::Result<(Report, Report, Report)> {
    let post = common::post("p").await?;
    let a = common::user("a").await?;
    let b = common::user("b").await?;
    let c = common::user("c").await?;
    let api = reports().await?;
    let resolved = api
        .resolve(&a.report(&common::r(&post)).create().await?, Decision::new())
        .await?;
    let rejected = api
        .reject(&b.report(&common::r(&post)).create().await?, Decision::new())
        .await?;
    let pending = c.report(&common::r(&post)).create().await?;
    Ok((resolved, rejected, pending))
}

#[laravel::test(app = common::create)]
async fn pruning_soft_deletes_only_old_terminal_reports(app: Application) -> laravel::Result<()> {
    let (resolved, rejected, pending) = age_reports().await?;
    let api = reports().await?;
    assert!(matches!(
        api.prune(Prune::configured()).await.unwrap_err(),
        ReportsError::MissingPruneWindow
    ));
    assert_eq!(api.prune(Prune::older_than(30)).await?, 0);

    app.travel(31.days());
    assert_eq!(api.prune(Prune::older_than(30)).await?, 2);
    assert_eq!(api.prune(Prune::older_than(30)).await?, 0);
    let trashed: Vec<i64> = Report::query()
        .filter(Report::only_trashed())
        .order_by(Report::id.asc())
        .get()
        .await?
        .iter()
        .map(|report| report.id)
        .collect();
    assert_eq!(trashed, vec![resolved.id, rejected.id]);

    // Force deletes the trashed rows too; the pending one stays.
    assert_eq!(api.prune(Prune::older_than(30).force()).await?, 2);
    let left: Vec<i64> = Report::query().get().await?.iter().map(|report| report.id).collect();
    assert_eq!(left, vec![pending.id]);
    app.travel_back();
    Ok(())
}

#[laravel::test(app = prune_window)]
async fn pruning_falls_back_to_the_configured_window(app: Application) -> laravel::Result<()> {
    age_reports().await?;
    app.travel(11.days());
    assert_eq!(reports().await?.prune(Prune::configured()).await?, 2);
    app.travel_back();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_prune_command_prunes_and_validates(app: Application) -> laravel::Result<()> {
    age_reports().await?;
    app.command("reports:prune")
        .await
        .assert_failed()
        .assert_error_output_contains("No --days given and reports.prune_after_days is not configured.");
    for bad in ["abc", "-5", "2.9"] {
        app.command(&format!("reports:prune --days={bad}"))
            .await
            .assert_failed()
            .assert_error_output_contains("--days must be a whole number of days (0 or more).");
    }
    app.travel(31.days());
    app.command("reports:prune --days=30")
        .await
        .assert_successful()
        .assert_output_contains("Pruned 2 report(s) (soft-deleted).");
    app.command("reports:prune --days=30 --force")
        .await
        .assert_successful()
        .assert_output_contains("Pruned 2 report(s) (permanently deleted).");
    app.travel_back();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_recount_command_lists_open_counts(app: Application) -> laravel::Result<()> {
    app.command("reports:recount")
        .await
        .assert_successful()
        .assert_output_contains("No subjects with open reports.");
    let first = common::post("first").await?;
    let second = common::post("second").await?;
    let a = common::user("a").await?;
    let b = common::user("b").await?;
    a.report(&common::r(&first)).create().await?;
    b.report(&common::r(&first)).create().await?;
    a.report(&common::r(&second)).create().await?;
    let closed = b.report(&common::r(&second)).create().await?;
    reports().await?.reject(&closed, Decision::new()).await?;

    let rows = reports().await?.open_counts(1).await?;
    assert_eq!(
        rows.iter()
            .map(|row| (row.subject.clone(), row.open_reports))
            .collect::<Vec<_>>(),
        vec![(common::r(&first), 2), (common::r(&second), 1)]
    );

    app.command("reports:recount")
        .await
        .assert_successful()
        .assert_output_contains("Subject type")
        .assert_output_contains("Open reports")
        .assert_output_contains("PostTestModel");
    app.command("reports:recount --threshold=2")
        .await
        .assert_successful()
        .assert_output_contains(&first.id.to_string());
    app.command("reports:recount --threshold=3")
        .await
        .assert_successful()
        .assert_output_contains("No subjects with open reports.");
    app.command("reports:recount --threshold=x")
        .await
        .assert_failed()
        .assert_error_output_contains("--threshold must be a whole number (0 or more).");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_window_past_the_databases_range_prunes_nothing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let reporter = common::user("r").await?;
    let report = reporter.report(&common::r(&common::post("p").await?)).create().await?;
    reports().await?.resolve(&report, Decision::new()).await?;
    let api = reports().await?;

    // Thousands of years back: a cutoff PostgreSQL and MySQL refuse to bind. Nothing is older.
    assert_eq!(api.prune(Prune::older_than(3_000_000)).await?, 0);
    assert_eq!(api.prune(Prune::older_than(3_000_000).force()).await?, 0);
    assert_eq!(api.prune(Prune::older_than(u64::MAX)).await?, 0);
    assert_eq!(Report::query().count().await?, 1);
    Ok(())
}
