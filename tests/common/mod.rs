//! Host fixtures: a `User` that files reports and moderates them, and a reportable `Post`, with
//! the morph names the PHP contract scenario maps (`UserTestModel`, `PostTestModel`), and the test
//! application (approvals' provider and the reports provider).

#![allow(dead_code)]

use approvals_for_rust_laravel::{ApprovalsServiceProvider, GivesApprovals, SoftDeletable};
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::{GivesReports, HasReports, ReportsServiceProvider};

laravel::db::migrations!(fn fixture_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

#[model(table = "users", morph = "UserTestModel")]
pub struct User {
    pub id: i64,
    #[default]
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
}

impl GivesReports for User {}

impl GivesApprovals for User {}

impl SoftDeletable for User {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

#[model(table = "posts", morph = "PostTestModel")]
pub struct Post {
    pub id: i64,
    #[default]
    pub title: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl HasReports for Post {}

pub fn on_sqlite() -> bool {
    std::env::var("DB_CONNECTION").map_or(true, |connection| connection == "sqlite")
}

/// The reports provider with the fixtures registered.
pub fn provider() -> ReportsServiceProvider {
    ReportsServiceProvider::new().reportable::<Post>().reporter::<User>()
}

/// The test application with `provider` and extra environment.
pub fn configure_with(provider: ReportsServiceProvider, envs: &[(&str, &str)]) -> ApplicationBuilder {
    let mut all = vec![
        (
            "DB_CONNECTION".to_owned(),
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL".to_owned(),
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    testing_for_rust_laravel::app::configure(DIR, ApprovalsServiceProvider::new().approver::<User>())
        .with_providers(|providers| {
            providers.add(provider);
        })
        .with_envs(all)
        .with_migrations(fixture_migrations())
        .refresh_database()
}

pub fn configure() -> ApplicationBuilder {
    configure_with(provider(), &[])
}

pub fn create() -> Application {
    configure().create()
}

/// Settings for one test, as `REPORTS_*` env pairs.
pub fn create_with(envs: &[(&str, &str)]) -> Application {
    configure_with(provider(), envs).create()
}

pub fn r<M: laravel::model::Model<Key = i64>>(model: &M) -> ModelRef {
    ModelRef::new(M::META.morph, *M::META.key.get(model))
}

pub async fn user(name: &str) -> laravel::Result<User> {
    create!(User { name: name }).await
}

pub async fn post(title: &str) -> laravel::Result<Post> {
    create!(Post { title: title }).await
}
