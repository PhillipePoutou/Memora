//! Connexion et migrations.
use sqlx::{
    ConnectOptions, Connection, PgPool,
    migrate::{MigrateError, Migration, MigrationType, Migrator},
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::time::Duration;

/// Dans l'ordre. Une migration livrée n'est jamais modifiée, on en ajoute une à la
/// suite : la base refuse un texte différent de celui qu'elle a reçu.
const MIGRATIONS: &[(&str, &str)] = &[
    ("accounts", include_str!("../migrations/0001_accounts.sql")),
    ("profiles", include_str!("../migrations/0002_profiles.sql")),
    ("sync", include_str!("../migrations/0003_sync.sql")),
];

pub async fn connect(options: PgConnectOptions, most: u32) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(most)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(options.disable_statement_logging())
        .await
}

/// Amène la base au schéma courant. Une base plus récente que le service est refusée,
/// sans rien y changer. Chaque migration est validée en entier ou pas du tout.
pub async fn migrate(db: &PgPool) -> Result<(), MigrateError> {
    migrate_first(db, MIGRATIONS.len()).await
}

/// Base telle que la laissait la version qui s'arrêtait à ce schéma.
pub async fn migrate_first(db: &PgPool, count: usize) -> Result<(), MigrateError> {
    let steps = MIGRATIONS.iter().zip(1..).take(count);
    let steps = steps.map(|((name, sql), version)| {
        let sql = sqlx::SqlStr::from_static(sql);
        Migration::new(version, (*name).into(), MigrationType::Simple, sql, false)
    });
    let steps = Migrator::with_migrations(steps.collect());
    // Après un échec, sqlx garde son verrou sur la connexion. Elle est donc à part, et
    // fermée ensuite : le verrou part avec elle.
    let mut alone = db.acquire().await?.detach();
    let done = steps.run(&mut alone).await;
    let _ = alone.close().await;
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::token_hash;

    /// Débuts d'empreinte SHA-256. Ajouter une ligne par migration, ne jamais en
    /// changer une.
    const DELIVERED: &[&str] = &["6e8320cfe0cf0d22", "8e37522ea88ef49a", "f8364e7ba5cb95b4"];

    #[test]
    fn delivered_migrations_are_frozen() {
        let short = |sql: &str| -> String {
            let hash = token_hash(sql);
            hash[..8].iter().map(|b| format!("{b:02x}")).collect()
        };
        let current: Vec<String> = MIGRATIONS.iter().map(|(_, sql)| short(sql)).collect();
        assert_eq!(current, DELIVERED);
    }
}
