//! The README's usage example, run as written.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::{Decision, GivesReports, Reason, Status, reports};

use common::{Post, User};

#[laravel::test(app = common::create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let moderator = common::user("mia").await?;
    let post = common::post("hello").await?;
    let _: (&User, &Post) = (&ada, &post);

    // README:start
    // A user reports a post.
    let report = ada
        .report(&ModelRef::of(&post))
        .reason(Reason::Spam)
        .because("Selling fake watches.")
        .create()
        .await?;

    // A moderator settles it.
    let report = reports()
        .await?
        .resolve(&report, Decision::new().by(ModelRef::of(&moderator)).note("Removed."))
        .await?;
    // README:end

    assert_eq!(report.status, Status::Resolved);
    assert_eq!(report.resolution_note.as_deref(), Some("Removed."));
    Ok(())
}

#[tokio::test]
async fn outside_an_application_the_api_is_an_error_not_a_panic() {
    use reports_for_rust_laravel::{NewReport, ReportsApi, ReportsConfig, ReportsManager, report};

    assert!(reports().await.is_err());
    let subject = ModelRef::new("post", 1_i64);
    let manager = ReportsManager;
    let errors = [
        manager
            .create(NewReport::about(subject.clone()))
            .await
            .err()
            .map(|e| e.to_string()),
        manager.reasons().err().map(|e| e.to_string()),
        manager.default_reason().err().map(|e| e.to_string()),
        manager.allows_reason("spam").err().map(|e| e.to_string()),
        report(subject.clone()).create().await.err().map(|e| e.to_string()),
        ReportsConfig::current().err().map(|e| e.to_string()),
        manager.report_count(&subject, None).await.err().map(|e| e.to_string()),
        manager.open_counts(1).await.err().map(|e| e.to_string()),
    ];
    for error in errors {
        let error = error.unwrap_or_else(|| panic!("ran outside an application"));
        assert!(error.contains("needs a running Laravel Rust application"), "{error}");
    }
}
