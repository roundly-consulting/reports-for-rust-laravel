//! One row per report: who filed it (or a guest identifier), what it is about, who settled it,
//! its status and reason. Soft-deleted through `deleted_at` when pruned.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("reports", |table| {
            // `REPORTS_PRIMARY_KEY_TYPE`: the report is approvals' subject, keyed like its moderators.
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            table.id();
            #[cfg(feature = "uuid-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-keys")]
            table.ulid("id").primary();
            // Nullable: a guest or anonymous report has no reporter, a system action no resolver.
            // `REPORTS_KEY_TYPE`: the crate's `uuid-keys` / `ulid-keys` feature picks the columns.
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            {
                table.nullable_morphs("reporter");
                table.nullable_morphs("reported");
                table.nullable_morphs("resolved_by");
            }
            #[cfg(feature = "uuid-keys")]
            {
                table.nullable_uuid_morphs("reporter");
                table.nullable_uuid_morphs("reported");
                table.nullable_uuid_morphs("resolved_by");
            }
            #[cfg(feature = "ulid-keys")]
            {
                table.nullable_ulid_morphs("reporter");
                table.nullable_ulid_morphs("reported");
                table.nullable_ulid_morphs("resolved_by");
            }
            table.string("status").default("pending").index();
            table.string("reason").index();
            table.text("description").nullable();
            table.text("resolution_note").nullable();
            // A hashed IP or email that dedupes guest reports.
            table.string("guest_identifier").nullable().index();
            table.timestamp("resolved_at").nullable();
            table.timestamps();
            table.soft_deletes();
            // Aggregation and threshold queries filter by subject + status.
            table.index(["reported_type", "reported_id", "status"]);
            // Duplicate detection looks up subject + reporter.
            table
                .index(["reported_type", "reported_id", "reporter_type", "reporter_id"])
                .name("reports_dedupe_index");
        })
        .await
}
