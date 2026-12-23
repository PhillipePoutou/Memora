//! Compte facultatif : inscription confirmée par message, lecture, export, suppression.
use crate::{
    App,
    crypto::{Token, token_hash},
    error::Failure,
    http::{Body, Client},
    limits,
    mail::Message,
    profiles,
    sessions::{self, Session},
    sync,
    turns::Work,
};
use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// Usage couvert par l'accord donné à l'inscription. La synchronisation et l'IA auront
/// chacune le leur.
const ACCOUNT_PURPOSE: &str = "account";
const FULL_AGE: &str = "15_or_over";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signup {
    email: String,
    password: String,
    /// Absente, la règle des moins de 15 ans s'applique.
    age_band: Option<String>,
    consent_version: String,
}

/// Même réponse que l'adresse ait déjà un compte ou non : seul le message diffère.
pub async fn sign_up(
    State(app): State<App>,
    client: Client,
    Body(body): Body<Signup>,
) -> Result<(StatusCode, Json<Value>), Failure> {
    limits::count(&app, limits::SIGNUP_NETWORK, &[&client.network]).await?;
    match body.age_band.as_deref() {
        Some(FULL_AGE) => {}
        None | Some("under_15") => return Err(Failure::Closed("parental_consent_unavailable")),
        Some(_) => return Err(Failure::Invalid("age_band")),
    }
    if body.consent_version != app.rules.consent_version {
        return Err(Failure::Invalid("consent_version"));
    }
    let email = email(&body.email).ok_or(Failure::Invalid("email"))?;
    // Une longueur minimale plutôt que des signes imposés, avec des essais limités.
    if !(12..=128).contains(&body.password.chars().count()) {
        return Err(Failure::Invalid("password"));
    }
    limits::count(&app, limits::SIGNUP_EMAIL, &[&email]).await?;
    let password_hash = app.passwords.hash(body.password).await?;
    let token = Token::random()?;
    let token_hash = token.hash();
    let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT FROM accounts WHERE email = $1)")
        .bind(&email)
        .fetch_one(&app.db)
        .await?;
    // Écrite dans les deux cas, pour le même travail. Avec un compte existant, son jeton
    // n'est donné à personne et la confirmation la refuserait.
    sqlx::query(
        "INSERT INTO signups
             (token_hash, email, password_hash, age_band, consent_version, created_utc)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(&token_hash)
    .bind(&email)
    .bind(password_hash)
    .bind(FULL_AGE)
    .bind(body.consent_version)
    .bind(app.now())
    .execute(&app.db)
    .await?;
    let message = if taken {
        Message::AlreadyRegistered
    } else {
        Message::ConfirmSignup {
            token: token.reveal(),
        }
    };
    let sent = app.send(&email, message).await;
    if sent.is_err() {
        // Sans jeton reçu, cette demande ne servira jamais.
        sqlx::query("DELETE FROM signups WHERE token_hash = $1")
            .bind(token_hash)
            .execute(&app.db)
            .await?;
        return Err(Failure::Unavailable);
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "status": "check_email" })),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirmation {
    token: String,
    password: String,
}

/// Le mot de passe est redemandé : ouvrir le message d'une inscription faite par un
/// tiers ne doit pas créer un compte dont ce tiers connaît le mot de passe.
pub async fn confirm(
    State(app): State<App>,
    client: Client,
    Body(body): Body<Confirmation>,
) -> Result<StatusCode, Failure> {
    let refused = Failure::Invalid("confirmation");
    limits::count(&app, limits::CONFIRM_NETWORK, &[&client.network]).await?;
    limits::count(&app, limits::CONFIRM_TOKEN, &[&body.token]).await?;
    let token = token_hash(&body.token);
    let oldest = app.now() - app.rules.signup;
    let pending: Option<(String, String)> = sqlx::query_as(
        "SELECT email, password_hash FROM signups WHERE token_hash = $1 AND created_utc > $2",
    )
    .bind(&token)
    .bind(oldest)
    .fetch_optional(&app.db)
    .await?;
    let (email, expected) = pending.unzip();
    let same = app.passwords.verify(body.password, expected).await?;
    let Some(email) = email.filter(|_| same) else {
        return Err(refused);
    };
    let mut tx = app.db.begin().await?;
    lock_email(&mut tx, &email).await?;
    let id = Uuid::new_v4();
    let created: Option<(i64, String)> = sqlx::query_as(
        "WITH pending AS (DELETE FROM signups WHERE token_hash = $1 RETURNING *),
              created AS (
                  INSERT INTO accounts
                      (id, email, password_hash, age_band, created_utc, last_seen_utc)
                  SELECT $2, email, password_hash, age_band, $3, $3 FROM pending
                  ON CONFLICT (email) DO NOTHING RETURNING email)
         SELECT pending.created_utc, pending.consent_version
         FROM pending JOIN created USING (email)",
    )
    .bind(&token)
    .bind(id)
    .bind(app.now())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((given, version)) = created else {
        return Err(refused);
    };
    sqlx::query(
        "INSERT INTO consents (account_id, purpose, version, given_utc) VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(ACCOUNT_PURPOSE)
    .bind(version)
    .bind(given)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM signups WHERE email = $1")
        .bind(email)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Une seule confirmation ou suppression à la fois pour une adresse. À prendre avant tout
/// autre verrou, sans quoi deux demandes s'attendraient l'une l'autre.
async fn lock_email(tx: &mut PgConnection, email: &str) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(email)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn show(State(app): State<App>, session: Session) -> Result<Json<Value>, Failure> {
    let _turn = app.turns.usual.enter(Some(session.account)).await?;
    Ok(Json(account(&app.db, session.account).await?))
}

async fn account(db: &PgPool, id: Uuid) -> Result<Value, Failure> {
    let found: Option<(String, String, i64, i64, Option<i64>)> = sqlx::query_as(
        "SELECT email, age_band, created_utc, last_seen_utc, warned_utc
         FROM accounts WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(db)
    .await?;
    let (email, age_band, created, seen, warned) = found.ok_or(Failure::NotFound)?;
    Ok(json!({
        "id": id, "email": email, "age_band": age_band,
        "created_utc": created, "last_seen_utc": seen, "warned_utc": warned,
    }))
}

/// Usage, version du texte, accord, retrait, et profil visé par une synchronisation.
type Consent = (String, String, i64, Option<i64>, Option<Uuid>);

/// Tout ce que le service garde pour ce compte, sans secret ni empreinte.
pub async fn export(State(app): State<App>, session: Session) -> Result<Json<Value>, Failure> {
    let _turn = app.turns.usual.enter(Some(session.account)).await?;
    let consents: Vec<Consent> = sqlx::query_as(
        "SELECT purpose, version, given_utc, withdrawn_utc, profile_id FROM consents
         WHERE account_id = $1 ORDER BY given_utc, purpose",
    )
    .bind(session.account)
    .fetch_all(&app.db)
    .await?;
    let consents: Vec<Value> = consents
        .into_iter()
        .map(|(purpose, version, given, withdrawn, profile)| {
            json!({
                "purpose": purpose, "version": version,
                "given_utc": given, "withdrawn_utc": withdrawn, "profile_id": profile,
            })
        })
        .collect();
    let renewals: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT r.session_id, r.spent_utc FROM refresh_tokens r
         JOIN sessions s ON s.id = r.session_id
         WHERE s.account_id = $1 AND r.spent_utc IS NOT NULL ORDER BY r.spent_utc",
    )
    .bind(session.account)
    .fetch_all(&app.db)
    .await?;
    let renewals: Vec<Value> = renewals
        .into_iter()
        .map(|(id, spent)| json!({ "session_id": id, "spent_utc": spent }))
        .collect();
    let journal: Vec<(i64, String, String, i16, i64)> = sqlx::query_as(
        "SELECT hour_utc, method, route, status, count FROM journal
         WHERE account_id = $1 ORDER BY hour_utc, route, method, status",
    )
    .bind(session.account)
    .fetch_all(&app.db)
    .await?;
    let journal: Vec<Value> = journal
        .into_iter()
        .map(|(hour, method, route, status, count)| {
            json!({
                "hour_utc": hour, "method": method, "route": route,
                "status": status, "count": count,
            })
        })
        .collect();
    Ok(Json(json!({
        "account": account(&app.db, session.account).await?,
        "consents": consents,
        "sessions": sessions::of(&app, &session).await?,
        "renewals": renewals,
        "profiles": profiles::of(&app.db, session.account).await?,
        "sync": sync::of(&app.db, session.account).await?,
        "journal": journal,
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deletion {
    password: String,
}

/// Distincte de la déconnexion : elle redemande le mot de passe et efface tout.
pub async fn delete(
    State(app): State<App>,
    session: Session,
    Body(body): Body<Deletion>,
) -> Result<StatusCode, Failure> {
    let id = session.account;
    limits::count(&app, limits::DELETE_ACCOUNT, &[&id.to_string()]).await?;
    let stored: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
            .bind(id)
            .fetch_optional(&app.db)
            .await?;
    if !app.passwords.verify(body.password, stored).await? {
        return Err(Failure::Closed("wrong_password"));
    }
    let mut tx = Work::under(&app, &session, &app.turns.owner).await?;
    erase(&mut tx, id, app.now()).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Verrouille l'adresse puis le compte, dans cet ordre. Rend l'adresse.
pub async fn lock(tx: &mut PgConnection, id: Uuid) -> Result<Option<String>, sqlx::Error> {
    let email: Option<String> = sqlx::query_scalar("SELECT email FROM accounts WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if let Some(email) = &email {
        lock_email(tx, email).await?;
    }
    sqlx::query("SELECT FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    Ok(email)
}

/// Efface le compte et tout ce qui en dépend. Restent la marque de suppression et la
/// preuve des accords, sans adresse. Sans effet sur un compte déjà effacé, hors marque.
pub async fn erase(tx: &mut PgConnection, id: Uuid, now: i64) -> Result<(), sqlx::Error> {
    let email = lock(tx, id).await?;
    sync::forget_marks(tx, id, None).await?;
    sqlx::query(
        "INSERT INTO deletions (kind, object_id, deleted_utc)
         SELECT 'profile', id, $2 FROM profiles WHERE account_id = $1
         UNION ALL SELECT 'account', $1, $2
         ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE consents SET withdrawn_utc = $2 WHERE account_id = $1 AND withdrawn_utc IS NULL",
    )
    .bind(id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM signups WHERE email = $1")
        .bind(email)
        .execute(&mut *tx)
        .await?;
    // Sessions, jetons, profils et journal suivent par les clés étrangères.
    sqlx::query("DELETE FROM accounts WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    Ok(())
}

/// Forme commune d'une adresse, ou `None` si elle n'est pas utilisable. Seuls les
/// caractères ASCII sont acceptés pour l'instant.
pub fn email(typed: &str) -> Option<String> {
    let email = typed.trim().to_ascii_lowercase();
    let (local, domain) = email.split_once('@')?;
    let plain = |text: &str| text.bytes().all(|b| b.is_ascii_graphic() && b != b'@');
    let valid = email.len() <= 254
        && (1..=64).contains(&local.len())
        && plain(local)
        && plain(domain)
        && domain.split('.').count() > 1
        && domain.split('.').all(|part| !part.is_empty());
    valid.then_some(email)
}

/// Nom choisi par l'élève : ni vide, ni trop long, ni caractère de commande.
pub fn label(typed: &str) -> Option<String> {
    let label = typed.trim();
    let valid = (1..=100).contains(&label.chars().count()) && !label.chars().any(char::is_control);
    valid.then(|| label.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_share_one_form() {
        let known = Some("eleve@exemple.test".to_string());
        assert_eq!(email(" Eleve@Exemple.TEST "), known);
        for refused in [
            "",
            "eleve",
            "@exemple.test",
            "eleve@",
            "eleve@test",
            "a@b@c.test",
            "a b@c.test",
            "a@c..test",
            "a@c.test\0",
            "élève@exemple.test",
        ] {
            assert_eq!(email(refused), None, "{refused:?}");
        }
        assert_eq!(label(" Révisions "), Some("Révisions".into()));
        for refused in ["  ".into(), "a\0b".into(), "a\nb".into(), "é".repeat(101)] {
            assert_eq!(label(&refused), None);
        }
    }
}
