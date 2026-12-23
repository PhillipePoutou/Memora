//! Limitation des essais, comptés avant toute vérification.
use crate::{App, error::Failure};
use uuid::Uuid;

const QUARTER: i64 = 15 * 60;
const HOUR: i64 = 60 * 60;
const FIVE_MINUTES: i64 = 5 * 60;
/// Fenêtre la plus longue : au-delà, un compteur ne sert plus.
pub const LONGEST: i64 = HOUR;

#[derive(Clone, Copy)]
pub struct Limit {
    name: &'static str,
    count: i32,
    window: i64,
}

const fn limit(name: &'static str, count: i32, window: i64) -> Limit {
    Limit {
        name,
        count,
        window,
    }
}

/// Une adresse visée depuis un même réseau.
pub const LOGIN_PAIR: Limit = limit("login-pair", 10, QUARTER);
pub const LOGIN_NETWORK: Limit = limit("login-network", 50, QUARTER);
/// Plus haute : un tiers ne doit pas bloquer facilement le titulaire.
pub const LOGIN_EMAIL: Limit = limit("login-email", 100, QUARTER);
pub const SIGNUP_NETWORK: Limit = limit("signup-network", 20, HOUR);
/// Borne aussi les messages reçus par une adresse.
pub const SIGNUP_EMAIL: Limit = limit("signup-email", 5, HOUR);
pub const CONFIRM_NETWORK: Limit = limit("confirm-network", 50, QUARTER);
pub const CONFIRM_TOKEN: Limit = limit("confirm-token", 10, QUARTER);
pub const DELETE_ACCOUNT: Limit = limit("delete-account", 10, QUARTER);

/// Demande de synchronisation d'un compte, tous appareils confondus, et contenu envoyé,
/// compté par Kio entamé.
pub async fn sync(app: &App, account: Uuid, bytes: usize) -> Result<(), Failure> {
    let subject = &[&*account.to_string()];
    let requests = limit("sync-requests", app.rules.sync_requests, FIVE_MINUTES);
    count(app, requests, subject).await?;
    if bytes > 0 {
        let volume = limit("sync-volume", app.rules.sync_volume, HOUR);
        let kibibytes = i32::try_from(bytes.div_ceil(1024)).unwrap_or(i32::MAX);
        add(app, volume, subject, kibibytes).await?;
    }
    Ok(())
}

pub async fn count(app: &App, limit: Limit, subject: &[&str]) -> Result<(), Failure> {
    add(app, limit, subject, 1).await
}

async fn add(app: &App, limit: Limit, subject: &[&str], amount: i32) -> Result<(), Failure> {
    let parts: Vec<&str> = [limit.name].iter().chain(subject).copied().collect();
    let now = app.now();
    let (count, started): (i32, i64) = sqlx::query_as(
        "INSERT INTO attempts AS a (key, started_utc, count) VALUES ($1, $2, $4)
         ON CONFLICT (key) DO UPDATE SET
             started_utc = CASE WHEN a.started_utc <= $2 - $3 THEN $2 ELSE a.started_utc END,
             count = CASE WHEN a.started_utc <= $2 - $3 THEN $4
                          ELSE least(a.count, 1000000000) + least($4, 1000000000) END
         RETURNING count, started_utc",
    )
    .bind(app.key.fingerprint(&parts))
    .bind(now)
    .bind(limit.window)
    .bind(amount)
    .fetch_one(&app.db)
    .await?;
    if count > limit.count {
        return Err(Failure::TooMany(started + limit.window - now));
    }
    Ok(())
}
