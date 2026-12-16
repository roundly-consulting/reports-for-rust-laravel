//! Q36: filings about one subject take turns on the toolkit's lock on the reference, whether or
//! not the subject's type is registered (a registered one is locked by row too). Without it, two
//! filings about an unregistered type both pass the duplicate lookup and both insert. PostgreSQL
//! and MySQL only: SQLite runs one writer at a time already.

// Integer host keys; the lock itself doesn't depend on the key type.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::time::Duration;

use approvals_for_rust_laravel::ApprovalsServiceProvider;
use laravel::db::{self, col};
use laravel::event::Event;
use laravel::testing::prelude::*;
use reports_for_rust_laravel::events::ReportCreated;
use reports_for_rust_laravel::{ModelRef, ReportsError, ReportsServiceProvider, report};

/// The application without the per-test transaction, so the filings run on connections of their
/// own and see each other's commits. No host type is registered: `comment` can't be locked by row.
/// An insert holds its transaction open a while, so an unserialised second filing would look for
/// duplicates before the first one commits.
fn committing() -> Application {
    testing_for_rust_laravel::app::configure(common::DIR, ApprovalsServiceProvider::new())
        .with_providers(|providers| {
            providers.add(ReportsServiceProvider::new());
        })
        .with_envs([
            (
                "DB_CONNECTION",
                std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
            ),
            (
                "DATABASE_URL",
                std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
            ),
        ])
        .with_events(|events, _| {
            events.listen_at_dispatch(async |_event: Event<ReportCreated>| -> laravel::Result<()> {
                tokio::time::sleep(Duration::from_millis(300)).await;
                Ok(())
            });
        })
        .create()
}

#[laravel::test(app = committing)]
async fn concurrent_filings_about_an_unregistered_subject_take_turns(app: Application) -> laravel::Result<()> {
    if common::on_sqlite() {
        return Ok(());
    }
    app.command("migrate --force").await.assert_successful();
    // A subject of its own per run: the committed rows outlive the test until it removes them.
    let id = laravel::now().timestamp().as_millisecond();
    let subject = ModelRef::new("comment", id);
    let guest = format!("guest-{id}");

    let filings: Vec<_> = (0..2)
        .map(|_| {
            let (subject, guest) = (subject.clone(), guest.clone());
            laravel::task::spawn(async move { report(subject).as_guest(guest).create().await })
        })
        .collect();
    let mut outcomes = Vec::new();
    for filing in filings {
        outcomes.push(filing.await.map_err(|error| laravel::Error::msg(error.to_string()))?);
    }

    let stored = db::table("reports")
        .filter(col("reported_type").eq("comment"))
        .filter(col("reported_id").eq(id))
        .count()
        .await?;
    db::table("reports")
        .filter(col("reported_type").eq("comment"))
        .filter(col("reported_id").eq(id))
        .delete()
        .await?;
    assert_eq!(stored, 1, "both filings were stored: they didn't take turns");
    assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
    assert!(
        outcomes
            .iter()
            .any(|outcome| matches!(outcome, Err(ReportsError::Duplicate { .. }))),
        "{outcomes:?}"
    );
    Ok(())
}
