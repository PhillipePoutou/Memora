//! Sessions : un jeton d'accès court, et un jeton de renouvellement à usage unique.
use crate::{
    App, accounts,
    crypto::{Token, token_hash},
    error::Failure,
    http::{Body, Client, Id},
    journal::Seen,
    limits,
    turns::{Work, bound},
};
use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{StatusCode, header, request::Parts},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

/// Une réponse perdue en route peut être redemandée pendant ce délai, en secondes.
const RETRY: i64 = 60;

/// Session reconnue par son jeton d'accès. Le compte vient d'ici, jamais de la requête.
pub struct Session {
    pub id: Uuid,
    pub account: Uuid,
}

impl FromRequestParts<App> for Session {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Failure> {
        let refused = || Failure::Refused("session_required");
        let header = parts.headers.get(header::AUTHORIZATION);
        let token = header
            .and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "))
            .ok_or_else(refused)?;
        let found: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, account_id FROM sessions WHERE access_hash = $1 AND access_expires_utc > $2",
        )
        .bind(token_hash(token))
        .bind(app.now())
        .fetch_optional(&app.db)
        .await?;
        let (id, account) = found.ok_or_else(refused)?;
        if let Some(seen) = parts.extensions.get::<Seen>() {
            let _ = seen.0.set(account);
        }
        Ok(Self { id, account })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    email: String,
    password: String,
    /// Nom de l'appareil, facultatif.
    label: Option<String>,
}

pub async fn open(
    State(app): State<App>,
    client: Client,
    Body(body): Body<Login>,
) -> Result<(StatusCode, Json<Value>), Failure> {
    let label = match body.label.as_deref() {
        None => None,
        Some(typed) => Some(accounts::label(typed).ok_or(Failure::Invalid("label"))?),
    };
    let email = accounts::email(&body.email).ok_or(Failure::Invalid("email"))?;
    limits::count(&app, limits::LOGIN_NETWORK, &[&client.network]).await?;
    limits::count(&app, limits::LOGIN_PAIR, &[&email, &client.network]).await?;
    limits::count(&app, limits::LOGIN_EMAIL, &[&email]).await?;
    let known: Option<(Uuid, String)> =
        sqlx::query_as("SELECT id, password_hash FROM accounts WHERE email = $1")
            .bind(email)
            .fetch_optional(&app.db)
            .await?;
    let (account, stored) = known.unzip();
    let same = app.passwords.verify(body.password, stored).await?;
    let refused = || Failure::Refused("invalid_credentials");
    let account = account.filter(|_| same).ok_or_else(refused)?;

    let turn = app.turns.owner.enter(Some(account)).await?;
    let mut tx = Work::begin(&app, turn).await?;
    // Le compte a pu être supprimé pendant la vérification.
    if !seen(&mut tx, account, app.now()).await? {
        return Err(refused());
    }
    let id = Uuid::new_v4();
    let access = Token::random()?;
    let expires = app.now() + app.rules.access;
    sqlx::query(
        "INSERT INTO sessions
             (id, account_id, label, access_hash, access_expires_utc, created_utc, last_used_utc)
         VALUES ($1, $2, $3, $4, $5, $6, $6)",
    )
    .bind(id)
    .bind(account)
    .bind(label)
    .bind(access.hash())
    .bind(expires)
    .bind(app.now())
    .execute(&mut *tx)
    .await?;
    let refresh = add_refresh(&mut tx, id).await?;
    tx.commit().await?;
    let tokens = tokens(&app, id, account, access, expires, refresh);
    Ok((StatusCode::CREATED, Json(tokens)))
}

/// Note l'activité du compte et lève un avertissement d'inactivité.
async fn seen(tx: &mut PgConnection, account: Uuid, now: i64) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE accounts SET last_seen_utc = greatest(last_seen_utc, $2), warned_utc = NULL
         WHERE id = $1",
    )
    .bind(account)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(done.rows_affected() == 1)
}

async fn add_refresh(tx: &mut PgConnection, session: Uuid) -> Result<Token, Failure> {
    let token = Token::random()?;
    sqlx::query("INSERT INTO refresh_tokens (token_hash, session_id) VALUES ($1, $2)")
        .bind(token.hash())
        .bind(session)
        .execute(tx)
        .await?;
    Ok(token)
}

fn tokens(
    app: &App,
    session: Uuid,
    account: Uuid,
    access: Token,
    expires: i64,
    refresh: Token,
) -> Value {
    json!({
        "session_id": session, "account_id": account,
        "access_token": access.reveal(), "access_expires_utc": expires,
        "refresh_token": refresh.reveal(),
        "refresh_expires_utc": app.now() + app.rules.idle_session,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refresh {
    refresh_token: String,
}

/// Remplace les deux jetons. Réutiliser un jeton déjà remplacé ferme la session : il en
/// existe une copie.
pub async fn refresh(
    State(app): State<App>,
    Body(body): Body<Refresh>,
) -> Result<Json<Value>, Failure> {
    let refused = || Failure::Refused("session_expired");
    let presented = token_hash(&body.refresh_token);
    let now = app.now();
    // Même ordre de verrous que la suppression du compte : compte, puis session.
    let owner: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT s.id, s.account_id FROM refresh_tokens r JOIN sessions s ON s.id = r.session_id
         WHERE r.token_hash = $1",
    )
    .bind(&presented)
    .fetch_optional(&app.db)
    .await?;
    let (id, account) = owner.ok_or_else(refused)?;
    let turn = app.turns.renewal.enter(Some(account)).await?;
    let mut tx = Work::begin(&app, turn).await?;
    sqlx::query("SELECT FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(&mut *tx)
        .await?;
    let state: Option<(i64, Option<i64>)> = sqlx::query_as(
        "SELECT s.last_used_utc, r.spent_utc
         FROM sessions s JOIN refresh_tokens r ON r.session_id = s.id
         WHERE s.id = $1 AND r.token_hash = $2 FOR UPDATE OF s",
    )
    .bind(id)
    .bind(&presented)
    .fetch_optional(&mut *tx)
    .await?;
    let (last_used, spent) = state.ok_or_else(refused)?;
    let reused = spent.is_some_and(|at| now - at > RETRY);
    if reused || now - last_used >= app.rules.idle_session {
        close(&mut tx, account, id).await?;
        tx.commit().await?;
        return Err(refused());
    }
    // Un seul jeton reste utilisable, y compris après une reprise.
    sqlx::query(
        "UPDATE refresh_tokens SET spent_utc = $2 WHERE session_id = $1 AND spent_utc IS NULL",
    )
    .bind(id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let access = Token::random()?;
    let expires = now + app.rules.access;
    sqlx::query(
        "UPDATE sessions SET access_hash = $2, access_expires_utc = $3, last_used_utc = $4
         WHERE id = $1",
    )
    .bind(id)
    .bind(access.hash())
    .bind(expires)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    seen(&mut tx, account, now).await?;
    let refresh = add_refresh(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(tokens(&app, id, account, access, expires, refresh)))
}

/// Fermer une session l'efface, avec tous ses jetons.
async fn close(tx: &mut PgConnection, account: Uuid, id: Uuid) -> Result<bool, sqlx::Error> {
    let done = sqlx::query("DELETE FROM sessions WHERE id = $1 AND account_id = $2")
        .bind(id)
        .bind(account)
        .execute(tx)
        .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn list(State(app): State<App>, session: Session) -> Result<Json<Value>, Failure> {
    let _turn = app.turns.usual.enter(Some(session.account)).await?;
    Ok(Json(json!({ "sessions": of(&app, &session).await? })))
}

/// Sessions encore renouvelables du compte.
pub async fn of(app: &App, current: &Session) -> Result<Vec<Value>, Failure> {
    let rows: Vec<(Uuid, Option<String>, i64, i64)> = sqlx::query_as(
        "SELECT id, label, created_utc, last_used_utc FROM sessions
         WHERE account_id = $1 AND last_used_utc > $2 ORDER BY created_utc, id",
    )
    .bind(current.account)
    .bind(app.now() - app.rules.idle_session)
    .fetch_all(&app.db)
    .await?;
    let shown = rows.into_iter().map(|(id, label, created, used)| {
        json!({
            "id": id, "label": label, "current": id == current.id,
            "created_utc": created, "last_used_utc": used,
        })
    });
    Ok(shown.collect())
}

/// Déconnexion : le compte et ses données restent.
pub async fn close_current(
    State(app): State<App>,
    session: Session,
) -> Result<StatusCode, Failure> {
    close_one(&app, session.account, session.id).await
}

/// Révocation d'un autre appareil, effective dès la réponse.
pub async fn revoke(
    State(app): State<App>,
    session: Session,
    Id(id): Id,
) -> Result<StatusCode, Failure> {
    close_one(&app, session.account, id).await
}

async fn close_one(app: &App, account: Uuid, id: Uuid) -> Result<StatusCode, Failure> {
    // Sans file : fermer une session trop active doit toujours être possible.
    let mut tx = app.db.begin().await?;
    bound(&mut tx).await?;
    if close(&mut tx, account, id).await? {
        tx.commit().await?;
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Failure::NotFound)
    }
}
