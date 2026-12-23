//! Durées de conservation, et suppressions rejouées après une restauration.
use crate::{App, accounts, error::Failure, limits, mail::Message, sync};
use uuid::Uuid;

const DAY: i64 = 24 * 60 * 60;

/// Efface ce qui a dépassé sa durée. Peut être interrompue et relancée sans risque.
pub async fn run(app: &App) -> Result<(), Failure> {
    let now = app.now();
    let rules = &app.rules;
    // Une ligne prise par une requête en cours attendra la purge suivante : la purge ne
    // bloque jamais une suppression de compte.
    for (sql, oldest) in [
        (
            "DELETE FROM journal WHERE ctid = ANY (ARRAY(
                 SELECT ctid FROM journal WHERE hour_utc <= $1 FOR UPDATE SKIP LOCKED))",
            now - rules.journal,
        ),
        (
            "DELETE FROM signups WHERE token_hash IN (
                 SELECT token_hash FROM signups WHERE created_utc <= $1 FOR UPDATE SKIP LOCKED)",
            now - rules.signup,
        ),
        (
            "DELETE FROM sessions WHERE id IN (
                 SELECT id FROM sessions WHERE last_used_utc <= $1 FOR UPDATE SKIP LOCKED)",
            now - rules.idle_session,
        ),
        (
            "DELETE FROM refresh_tokens WHERE token_hash IN (
                 SELECT token_hash FROM refresh_tokens WHERE spent_utc <= $1
                 FOR UPDATE SKIP LOCKED)",
            now - rules.idle_session,
        ),
        (
            "DELETE FROM attempts WHERE started_utc <= $1",
            now - limits::LONGEST,
        ),
        (
            "DELETE FROM deletions WHERE ctid = ANY (ARRAY(
                 SELECT ctid FROM deletions WHERE deleted_utc <= $1 FOR UPDATE SKIP LOCKED))",
            now - rules.deletion_marks,
        ),
        // Un accord retiré pendant la vie du compte reste prouvable jusqu'à sa fin.
        (
            "DELETE FROM consents c WHERE withdrawn_utc <= $1
             AND NOT EXISTS (SELECT FROM accounts a WHERE a.id = c.account_id)",
            now - rules.consent_proof,
        ),
    ] {
        sqlx::query(sql).bind(oldest).execute(&app.db).await?;
    }
    sync::purge(app).await?;
    erase_inactive(app, now).await?;
    warn_inactive(app, now).await
}

/// Efface seulement après un avertissement parti et resté sans connexion.
async fn erase_inactive(app: &App, now: i64) -> Result<(), Failure> {
    let warned_before = now - app.rules.notice;
    let due: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM accounts WHERE warned_utc <= $1")
        .bind(warned_before)
        .fetch_all(&app.db)
        .await?;
    for id in due {
        let mut tx = app.db.begin().await?;
        accounts::lock(&mut tx, id).await?;
        // Une connexion a pu lever l'avertissement depuis la lecture.
        let still: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM accounts WHERE id = $1 AND warned_utc <= $2")
                .bind(id)
                .bind(warned_before)
                .fetch_optional(&mut *tx)
                .await?;
        if still.is_some() {
            accounts::erase(&mut tx, id, now).await?;
            tx.commit().await?;
        }
    }
    Ok(())
}

async fn warn_inactive(app: &App, now: i64) -> Result<(), Failure> {
    let idle_since = now - app.rules.idle_account;
    let due: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, email FROM accounts WHERE warned_utc IS NULL AND last_seen_utc <= $1",
    )
    .bind(idle_since)
    .fetch_all(&app.db)
    .await?;
    for (id, email) in due {
        let days = app.rules.notice / DAY;
        // Sans message parti, le délai ne commence pas.
        let message = Message::InactiveAccount { days };
        if app.send(&email, message).await.is_err() {
            crate::report("avertissement d'inactivité", "message non parti");
            continue;
        }
        sqlx::query("UPDATE accounts SET warned_utc = $2 WHERE id = $1 AND last_seen_utc <= $3")
            .bind(id)
            .bind(now)
            .bind(idle_since)
            .execute(&app.db)
            .await?;
    }
    Ok(())
}

/// Marques à garder hors des sauvegardes, une par ligne : nature, identifiant, instant.
pub async fn deletions(app: &App) -> Result<String, Failure> {
    let marks: Vec<(String, Uuid, i64)> = sqlx::query_as(
        "SELECT kind, object_id, deleted_utc FROM deletions ORDER BY deleted_utc, object_id",
    )
    .fetch_all(&app.db)
    .await?;
    Ok(marks
        .iter()
        .map(|(kind, id, at)| format!("{kind} {id} {at}\n"))
        .collect())
}

/// Rejoue ces marques sur une base restaurée, en entier ou pas du tout. À faire avant
/// de rouvrir le service. Une session révoquée depuis la sauvegarde y serait de nouveau
/// valable, et un avertissement levé y courrait encore : toutes les sessions sont fermées
/// et les avertissements recommencent. Une inscription en attente a pu devenir un compte
/// supprimé depuis, inconnu de la sauvegarde : elles sont toutes à refaire.
pub async fn replay(app: &App, marks: &str) -> Result<(), Failure> {
    let mut tx = app.db.begin().await?;
    sqlx::query("DELETE FROM sessions")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM signups").execute(&mut *tx).await?;
    sqlx::query("UPDATE accounts SET warned_utc = NULL")
        .execute(&mut *tx)
        .await?;
    for line in marks.lines() {
        let mut parts = line.split(' ');
        let (Some(kind), Some(Ok(id)), Some(Ok(at)), None) = (
            parts.next(),
            parts.next().map(str::parse::<Uuid>),
            parts.next().map(str::parse::<i64>),
            parts.next(),
        ) else {
            return Err(Failure::Invalid("marks"));
        };
        match kind {
            "account" => accounts::erase(&mut tx, id, at).await?,
            "object" => sync::erase_again(&mut tx, id, at).await?,
            "request" => {
                sqlx::query(
                    "INSERT INTO deletions (kind, object_id, deleted_utc)
                     VALUES ('request', $1, $2) ON CONFLICT DO NOTHING",
                )
                .bind(id)
                .bind(at)
                .execute(&mut *tx)
                .await?;
            }
            "profile" => {
                sqlx::query(
                    "UPDATE consents SET withdrawn_utc = $2
                     WHERE profile_id = $1 AND withdrawn_utc IS NULL",
                )
                .bind(id)
                .bind(at)
                .execute(&mut *tx)
                .await?;
                sqlx::query(
                    "WITH gone AS (DELETE FROM profiles WHERE id = $1)
                     INSERT INTO deletions (kind, object_id, deleted_utc)
                     VALUES ('profile', $1, $2) ON CONFLICT DO NOTHING",
                )
                .bind(id)
                .bind(at)
                .execute(&mut *tx)
                .await?;
            }
            _ if sync::withdraw_again(&mut tx, kind, id, at).await? => {}
            _ => return Err(Failure::Invalid("marks")),
        }
    }
    sync::restarted(&mut tx, app.now()).await?;
    tx.commit().await?;
    Ok(())
}
