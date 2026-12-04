# Changelog

All notable changes to `reports-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- Reports about any host model, by a reporter, a guest identifier or nobody, on the `reports` table
  of `reports-for-laravel`.
- Guarded status lifecycle (pending, in review, resolved, rejected, closed) with strict transitions,
  locked decisions and `ReportStatusChanged`, `ReportResolved` and `ReportRejected` events.
- Configurable reasons, duplicate prevention (`open` or `any` scope) and `ReportThresholdReached`.
- Multi-moderator sign-off on `approvals-for-rust-laravel`, settled by its outcome.
- `reports:prune` and `reports:recount` commands, host-model traits, query scopes and `ReportsFake`.
