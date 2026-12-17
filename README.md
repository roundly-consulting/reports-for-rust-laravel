<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/reports-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reports-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/reports-for-rust-laravel/main/art/hero.png" alt="Reports for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/reports-for-rust-laravel"><img src="https://img.shields.io/crates/v/reports-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/reports-for-rust-laravel"><img src="https://img.shields.io/docsrs/reports-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/reports-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/reports-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/reports-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/reports-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reports-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Reports for Rust Laravel

Content reports for Laravel Rust models: users or guests report posts, comments or any model;
moderators review, resolve, reject and close them through a guarded status lifecycle, alone or as
a multi-moderator sign-off. Duplicates are refused, a threshold event flags busy subjects, and old
settled reports are pruned. The twin of `reports-for-laravel`, sharing its table and messages.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4. Moderation runs on `approvals-for-rust-laravel`, whose
provider you register first. `ModelRef` comes re-exported from this crate:

```bash
cargo add reports-for-rust-laravel
cargo add approvals-for-rust-laravel
```

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql` or
`database-sqlite`) completes the build. Hosts keyed by UUID or ULID enable one feature in
`Cargo.toml`; reports and approvals are then keyed by it, so `REPORTS_KEY_TYPE`,
`REPORTS_PRIMARY_KEY_TYPE` and `APPROVALS_KEY_TYPE` all name it:

```toml
reports-for-rust-laravel = { version = "0.2", features = ["uuid-keys"] } # or "ulid-keys"
```

## Usage

Register both providers and let models file and receive reports:

```rust
use approvals_for_rust_laravel::ApprovalsServiceProvider;
use reports_for_rust_laravel::{GivesReports, HasReports, ReportsServiceProvider};

Application::configure().with_providers(|providers| {
    providers.add(ApprovalsServiceProvider::new());
    providers.add(ReportsServiceProvider::new().reportable::<Post>().reporter::<User>());
});

impl GivesReports for User {}
impl HasReports for Post {}
```

File a report and settle it:

```rust
use reports_for_rust_laravel::{Decision, GivesReports, ModelRef, Reason, reports};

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
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/reports-for-rust-laravel](https://roundly-consulting.com/open-source/docs/reports-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reports-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reports-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=reports-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
