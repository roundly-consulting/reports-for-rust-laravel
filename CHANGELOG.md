# Changelog

All notable changes to `reports-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 roundly crates.
- **Breaking:** with `ulid-keys`, `HostKey` is the framework's `laravel::str::Ulid` (lower case, as PHP's
  `HasUlids` stores it) instead of the toolkit's removed `LowerUlid`. Keys still read all lower or all
  upper case; mixed case is still refused.

## 0.1.0 - 2026-12-16

### Added

- Reports about any host model, by a reporter, a guest identifier or nobody, on the `reports` table
  of `reports-for-laravel`.
- Guarded status lifecycle (pending, in review, resolved, rejected, closed) with strict transitions,
  locked decisions and `ReportStatusChanged`, `ReportResolved` and `ReportRejected` events.
- Configurable reasons, duplicate prevention (`open` or `any` scope) and `ReportThresholdReached`.
- Multi-moderator sign-off on `approvals-for-rust-laravel`, settled by its outcome.
- `reports:prune` and `reports:recount` commands, host-model traits, query scopes and `ReportsFake`.
- `report_from(reporter).about(subject)`, the reporter-first builder (PHP `Reports::from`).
- The boot refuses an application without `ApprovalsServiceProvider`.
- UUID and ULID host keys (`REPORTS_KEY_TYPE=uuid|ulid`, as in PHP) with the `uuid-keys` /
  `ulid-keys` feature; `HostKey` and `host_key_type()` name the build's type.
- `ModelRef`, `RefKey`, `async_trait` and the enums' `Helpers` are re-exported, so hosts don't add
  the toolkit or the enums crate for them.
- CI runs the doctests and the string-key builds.

### Changed

- `reports()`, `ReportsConfig::current()` and every manager call return an error outside a running
  application instead of panicking; `reasons()`, `default_reason()` and `allows_reason()` return
  `Result`.
- A host key given as text is read only in its canonical spelling: `"5"` names row 5, `"05"`, `"+5"`
  and `" 5"` are `UnsupportedKey`.
- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
- With `ulid-keys`, `HostKey` is the toolkit's `LowerUlid`: reporter, reported and resolver keys
  are bound and stored lower case, as PHP's `HasUlids` writes them, so rows the PHP twin wrote match
  on PostgreSQL and SQLite. A ULID now reads in lower or upper case (mixed case is still
  `UnsupportedKey`); both name the same row.
- Filing holds the toolkit's lock on the subject reference (`lock::transaction`): concurrent filings
  about a subject whose type isn't registered with the provider take turns too, so they can't both
  pass the duplicate check or the threshold count. A registered subject is still locked by row.

### Fixed

- A listener failing after the commit (a host `Report` listener, approvals' `ApprovalRoundOpened`)
  is reported instead of failing a stored filing, status move or opened moderation.
- A prune window reaching before 1000-01-01 prunes nothing instead of failing on PostgreSQL/MySQL.
- `ReportsError::Approvals` responds with approvals' own status (403, 409 or 422), not always 422.
- `pending_reports()` filters open reports in the query.
- Resolve, reject and status moves check for open moderation under the report's row lock, so a
  moderation request opened meanwhile still gets its moderators' sign-off.
- `ReportThresholdReached.subject` carries the subject's stored key (`1`, not the `"1"` a caller
  passed), as `report.reported()` does.
- The README's settle example imports `GivesReports`, which `ada.report(..)` needs.

### Removed

- `From<&str>` on `Reasons`, `DuplicateScope`, `Count` and `ModerationRule` (a panicking path for
  code defaults); `Reasons` implements `Default`.
