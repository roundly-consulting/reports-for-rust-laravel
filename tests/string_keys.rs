//! Reporters, subjects and resolvers keyed by UUID or ULID (`REPORTS_KEY_TYPE=uuid|ulid`), built
//! with the `uuid-keys` / `ulid-keys` feature:
//! `cargo test --features sqlite,uuid-keys --test string_keys`. The PHP twin's string-keyed
//! `reports.key_type`.

#![cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]

use approvals_for_rust_laravel::ApprovalsServiceProvider;
use laravel::db;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use reports_for_rust_laravel::{
    Decision, GivesReports, HasReports, HostKey, ModelRef, Reason, RefKey, Report, ReportsError,
    ReportsServiceProvider, Status, host_key_type, report, reports, scopes,
};

laravel::db::migrations!(fn string_migrations = "tests/string_migrations");

/// A reporter (and resolver) keyed by UUID or ULID.
#[model(table = "members", morph = "member")]
pub struct Member {
    /// The key.
    pub id: HostKey,
    /// The name.
    #[default]
    pub name: String,
    /// When it was created.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
}

impl GivesReports for Member {}

/// A reportable subject keyed by UUID or ULID.
#[model(table = "articles", morph = "article")]
pub struct Article {
    /// The key.
    pub id: HostKey,
    /// The title.
    #[default]
    pub title: String,
    /// When it was created.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
}

impl HasReports for Article {}

#[derive(Debug, db::FromRow)]
struct CountedArticle {
    id: HostKey,
    reports_count: i64,
}

fn new_key() -> HostKey {
    #[cfg(feature = "uuid-keys")]
    {
        laravel::str::uuid7()
    }
    #[cfg(feature = "ulid-keys")]
    {
        laravel::str::ulid()
    }
}

fn configure(key_type: &str) -> laravel::foundation::ApplicationBuilder {
    let connection = std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned());
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned());
    testing_for_rust_laravel::app::configure(env!("CARGO_MANIFEST_DIR"), ApprovalsServiceProvider::new())
        .with_providers(|providers| {
            providers.add(
                ReportsServiceProvider::new()
                    .reportable::<Article>()
                    .reporter::<Member>(),
            );
        })
        .with_envs([
            ("DB_CONNECTION".to_owned(), connection),
            ("DATABASE_URL".to_owned(), url),
            ("REPORTS_KEY_TYPE".to_owned(), key_type.to_owned()),
        ])
        .with_migrations(string_migrations())
        .refresh_database()
}

fn keyed() -> Application {
    configure(host_key_type()).create()
}

async fn member(name: &str) -> laravel::Result<Member> {
    create!(Member {
        id: new_key(),
        name: name
    })
    .await
}

async fn article(title: &str) -> laravel::Result<Article> {
    create!(Article {
        id: new_key(),
        title: title
    })
    .await
}

#[laravel::test(app = keyed)]
async fn string_keyed_models_file_read_and_settle_reports(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = member("ada").await?;
    let mia = member("mia").await?;
    let post = article("hello").await?;
    let subject = ModelRef::of(&post);
    assert!(matches!(subject.id, RefKey::String(_)));

    let filed = ada.report(&subject).reason(Reason::Spam).create().await?;
    assert_eq!(filed.reported(), Some(subject.clone()));
    assert_eq!(filed.reporter(), Some(ModelRef::of(&ada)));
    assert_eq!(post.reports_count(None).await?, 1);
    assert!(post.is_reported_by(&ModelRef::of(&ada)).await?);
    assert_eq!(ada.given_reports().await?.len(), 1);

    // The same reporter again is a duplicate; another one is not.
    let again = ada.report(&subject).create().await;
    assert!(matches!(again, Err(ReportsError::Duplicate { .. })), "{again:?}");
    mia.report(&subject).create().await?;

    let api = reports().await?;
    let counts = api.open_counts(2).await?;
    assert_eq!(counts.len(), 1);
    assert_eq!(counts[0].subject, subject);
    assert_eq!(counts[0].open_reports, 2);

    let settled = api
        .resolve(&filed, Decision::new().by(ModelRef::of(&mia)).note("Removed."))
        .await?;
    assert_eq!(settled.status, Status::Resolved);
    assert_eq!(settled.resolved_by(), Some(ModelRef::of(&mia)));
    let stored = Report::find(filed.id).await?.unwrap_or_else(|| panic!("stored"));
    assert_eq!(stored.resolved_by(), Some(ModelRef::of(&mia)));

    // The scopes correlate on the host's string key.
    let reported: Vec<Article> = Article::query()
        .filter(scopes::reported_more_than::<Article>(1, None))
        .get()
        .await?;
    assert_eq!(reported.len(), 1);
    let unreported = article("quiet").await?;
    let rows: Vec<CountedArticle> = db::table("articles")
        .select(["id"])
        .add_select([scopes::report_count::<Article>(None).alias("reports_count")])
        .order_by(scopes::report_count::<Article>(None).desc())
        .get()
        .await?;
    let rows: Vec<(HostKey, i64)> = rows.into_iter().map(|row| (row.id, row.reports_count)).collect();
    assert_eq!(rows, vec![(post.id, 2), (unreported.id, 0)]);
    Ok(())
}

#[laravel::test(app = keyed)]
async fn keys_this_build_does_not_store_are_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = article("hello").await?;

    // An integer key, or a non-canonical spelling of a string key, never names a row.
    let id = post.id.to_string();
    let other_case = if host_key_type() == "uuid" {
        id.to_uppercase()
    } else {
        id.to_lowercase()
    };
    for subject in [ModelRef::new("article", 5_i64), ModelRef::new("article", other_case)] {
        let error = report(subject.clone()).create().await.unwrap_err();
        assert!(matches!(error, ReportsError::UnsupportedKey(_)), "{error:?}");
        let expected = if host_key_type() == "uuid" { "UUID" } else { "ULID" };
        assert!(
            error.to_string().starts_with(&format!("Only {expected} model keys")),
            "{error}"
        );
        assert!(Report::query().filter(Report::about(&subject)).get().await?.is_empty());
    }

    // A registered model that doesn't exist is refused.
    let missing = report(ModelRef::new("article", new_key().to_string())).create().await;
    assert!(matches!(missing, Err(ReportsError::UnsavedSubject)), "{missing:?}");

    // The factory takes the same keys.
    let made = Report::factory().against(&ModelRef::of(&post)).create().await?;
    assert_eq!(made.reported(), Some(ModelRef::of(&post)));
    Ok(())
}

#[laravel::test]
async fn a_key_type_other_than_the_build_stores_stops_the_boot() {
    let error = configure("bigint")
        .create()
        .boot()
        .await
        .err()
        .map_or_default(|error| error.to_string());
    assert!(error.contains("reports.key_type"), "{error}");
    assert!(error.contains(host_key_type()), "{error}");
}
