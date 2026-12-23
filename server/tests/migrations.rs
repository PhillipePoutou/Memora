//! Migrations sur un vrai PostgreSQL.
mod common;

use common::TestDb;
use memora_server::db::{migrate, migrate_first};
use sqlx::PgPool;

async fn exists(db: &PgPool, table: &str) -> bool {
    let found = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL");
    found.bind(table).fetch_one(db).await.unwrap()
}

async fn applied(db: &PgPool) -> Vec<i64> {
    let versions = sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version");
    versions.fetch_all(db).await.unwrap()
}

#[tokio::test]
async fn an_empty_database_reaches_the_current_schema_once() {
    let db = TestDb::new().await;
    // Deux services démarrent ensemble : le second attend le premier.
    let (first, second) = tokio::join!(migrate(&db.pool), migrate(&db.pool));
    first.unwrap();
    second.unwrap();
    migrate(&db.pool).await.unwrap();
    assert_eq!(applied(&db.pool).await, [1, 2, 3]);
    assert!(exists(&db.pool, "profiles").await);
    db.drop().await;
}

#[tokio::test]
async fn the_previous_version_keeps_its_accounts() {
    let db = TestDb::new().await;
    migrate_first(&db.pool, 1).await.unwrap();
    assert!(!exists(&db.pool, "profiles").await);
    sqlx::raw_sql(
        "INSERT INTO accounts (id, email, password_hash, age_band, created_utc, last_seen_utc)
         VALUES (gen_random_uuid(), 'eleve-a@exemple.test', 'factice', '15_or_over', 1, 1);
         INSERT INTO sessions
             (id, account_id, access_hash, access_expires_utc, created_utc, last_used_utc)
         SELECT gen_random_uuid(), id, '\\x01', 1, 1, 1 FROM accounts;",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    migrate(&db.pool).await.unwrap();
    let kept: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM accounts), (SELECT count(*) FROM sessions),
                (SELECT count(*) FROM profiles)",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(kept, (1, 1, 0));
    db.drop().await;
}

#[tokio::test]
async fn a_failed_migration_leaves_the_previous_schema_and_can_be_run_again() {
    let db = TestDb::new().await;
    migrate_first(&db.pool, 1).await.unwrap();
    let run = async |sql: &'static str| {
        sqlx::raw_sql(sql).execute(&db.pool).await.unwrap();
    };
    // Un objet de ce nom fait échouer la suite.
    run("CREATE TABLE profiles (x INT)").await;
    assert!(migrate(&db.pool).await.is_err());
    assert_eq!(applied(&db.pool).await, [1]);
    run("DROP TABLE profiles").await;
    migrate(&db.pool).await.unwrap();
    assert_eq!(applied(&db.pool).await, [1, 2, 3]);
    db.drop().await;
}

#[tokio::test]
async fn a_newer_or_altered_database_is_refused() {
    let db = TestDb::new().await;
    migrate(&db.pool).await.unwrap();
    // L'ancien service devant une base plus récente.
    assert!(migrate_first(&db.pool, 1).await.is_err());
    assert_eq!(applied(&db.pool).await, [1, 2, 3]);
    sqlx::query("UPDATE _sqlx_migrations SET checksum = '\\x00' WHERE version = 1")
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(migrate(&db.pool).await.is_err());
    db.drop().await;
}
