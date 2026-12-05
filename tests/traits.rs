//! The host-model traits, the read side and the query scopes.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use laravel::db::{self, col};
use laravel::testing::prelude::*;
use reports_for_rust_laravel::{Decision, GivesReports, HasReports, Reason, ReportsError, Status, reports, scopes};

use common::Post;

#[derive(Debug, db::FromRow)]
struct Row {
    id: i64,
    reports_count: i64,
}

#[laravel::test(app = common::create)]
async fn reporters_file_and_read_their_reports(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let first = common::post("first").await?;
    let second = common::post("second").await?;

    let one = ada.give_report_to(&common::r(&first), None, None).await?;
    assert_eq!(one.reason, "other");
    assert_eq!(one.description, None);
    let two = ada
        .give_report_to(
            &common::r(&second),
            Some("Lies.".to_owned()),
            Some(Reason::Misinformation.into()),
        )
        .await?;
    assert_eq!(two.reason, "misinformation");
    let error = ada.give_report_to(&common::r(&first), None, None).await.unwrap_err();
    assert!(matches!(error, ReportsError::Duplicate { .. }));

    let given: Vec<i64> = ada.given_reports().await?.iter().map(|report| report.id).collect();
    assert_eq!(given, vec![one.id, two.id]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn subjects_read_their_reports(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let bob = common::user("bob").await?;
    let cyd = common::user("cyd").await?;
    let post = common::post("p").await?;
    assert!(!post.has_been_reported().await?);

    let one = ada.report(&common::r(&post)).create().await?;
    bob.report(&common::r(&post)).create().await?;
    reports().await?.resolve(&one, Decision::new()).await?;

    assert!(post.has_been_reported().await?);
    assert_eq!(post.reports().await?.len(), 2);
    assert_eq!(post.pending_reports().await?.len(), 1);
    assert_eq!(post.reports_count(None).await?, 2);
    assert_eq!(post.reports_count(Some(Status::Resolved)).await?, 1);
    assert!(post.is_reported_by(&common::r(&ada)).await?);
    assert!(!post.is_reported_by(&common::r(&cyd)).await?);
    let resolved = reports()
        .await?
        .reports_about(&common::r(&post), Some(Status::Resolved))
        .await?;
    assert_eq!(resolved.len(), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_scopes_count_rank_and_filter_subjects(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let quiet = common::post("quiet").await?;
    let busy = common::post("busy").await?;
    let mid = common::post("mid").await?;
    let users = [
        common::user("a").await?,
        common::user("b").await?,
        common::user("c").await?,
    ];
    for user in &users {
        user.report(&common::r(&busy)).create().await?;
    }
    let settled = users[0].report(&common::r(&mid)).create().await?;
    reports().await?.resolve(&settled, Decision::new()).await?;
    users[1].report(&common::r(&mid)).create().await?;

    let ranked: Vec<i64> = Post::query()
        .order_by(scopes::report_count::<Post>(None).desc())
        .order_by(Post::id.asc())
        .get()
        .await?
        .iter()
        .map(|post| post.id)
        .collect();
    assert_eq!(ranked, vec![busy.id, mid.id, quiet.id]);

    let over_one: Vec<i64> = Post::query()
        .filter(scopes::reported_more_than::<Post>(1, None))
        .order_by(Post::id.asc())
        .get()
        .await?
        .iter()
        .map(|post| post.id)
        .collect();
    assert_eq!(over_one, vec![busy.id, mid.id]);

    let pending_over_one = Post::query()
        .filter(scopes::reported_more_than::<Post>(1, Some(Status::Pending)))
        .get()
        .await?;
    assert_eq!(pending_over_one.len(), 1);
    assert_eq!(pending_over_one[0].id, busy.id);

    let rows: Vec<Row> = db::table("posts")
        .select(("id", scopes::report_count::<Post>(None).alias("reports_count")))
        .order_by(col("id"))
        .get()
        .await?;
    let counts: Vec<(i64, i64)> = rows.iter().map(|row| (row.id, row.reports_count)).collect();
    assert_eq!(counts, vec![(quiet.id, 0), (busy.id, 3), (mid.id, 2)]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn pending_reports_filter_in_the_query(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let post = common::post("p").await?;
    let open = ada.report(&common::r(&post)).create().await?;
    let settled = common::user("bob").await?.report(&common::r(&post)).create().await?;
    reports().await?.resolve(&settled, Decision::new()).await?;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let recorder = seen.clone();
    db::listen(move |query| {
        if query.read && query.sql.contains("reports") {
            recorder.lock().unwrap().push(query.sql.clone());
        }
    });

    let pending = post.pending_reports().await?;

    assert_eq!(
        pending.iter().map(|report| report.id).collect::<Vec<_>>(),
        vec![open.id]
    );
    let sql = seen.lock().unwrap().clone();
    assert!(sql.iter().any(|sql| sql.contains("status")), "{sql:?}");
    Ok(())
}
