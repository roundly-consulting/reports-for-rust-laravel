//! The README's usage example, run as written.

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
