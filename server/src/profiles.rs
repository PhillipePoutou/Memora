//! Profils rattachés. Chaque requête SQL porte le compte de la session.
use crate::{
    App, accounts,
    crypto::token_hash,
    error::Failure,
    http::{Body, Id},
    sessions::Session,
    sync,
    turns::Work,
};
use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// Au-delà, ce n'est plus l'usage d'une personne.
const MOST: i64 = 20;

type Row = (Uuid, Uuid, String, i64, i64, i64);

fn shown((id, key, name, version, created, updated): Row) -> Value {
    json!({
        "id": id, "request_key": key, "name": name, "version": version,
        "created_utc": created, "updated_utc": updated,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    request_key: Uuid,
    name: String,
}

/// Rattache un profil local. Le même envoi répété rend le profil déjà créé, tel qu'il
/// est aujourd'hui.
pub async fn attach(
    State(app): State<App>,
    session: Session,
    Body(body): Body<Attachment>,
) -> Result<(StatusCode, Json<Value>), Failure> {
    let name = accounts::label(&body.name).ok_or(Failure::Invalid("name"))?;
    let mut tx = Work::under(&app, &session, &app.turns.usual).await?;
    // Deux envois du même compte passent l'un après l'autre.
    let account: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(session.account)
            .fetch_optional(&mut *tx)
            .await?;
    let account = account.ok_or(Failure::Refused("session_required"))?;
    let known: Option<Row> = sqlx::query_as(
        "SELECT id, request_key, name, version, created_utc, updated_utc FROM profiles
         WHERE account_id = $1 AND request_key = $2",
    )
    .bind(account)
    .bind(body.request_key)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(known) = known {
        return Ok((StatusCode::OK, Json(shown(known))));
    }
    // Profil effacé depuis : un envoi resté en attente ne le fait pas revenir.
    let erased: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM deletions WHERE kind = 'request' AND object_id = $1)",
    )
    .bind(request_mark(account, body.request_key))
    .fetch_one(&mut *tx)
    .await?;
    if erased {
        return Err(Failure::NotFound);
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM profiles WHERE account_id = $1")
        .bind(account)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MOST {
        return Err(Failure::Invalid("too_many_profiles"));
    }
    let created: Row = sqlx::query_as(
        "INSERT INTO profiles (id, account_id, request_key, name, created_utc, updated_utc)
         VALUES ($1, $2, $3, $4, $5, $5)
         RETURNING id, request_key, name, version, created_utc, updated_utc",
    )
    .bind(Uuid::new_v4())
    .bind(account)
    .bind(body.request_key)
    .bind(name)
    .bind(app.now())
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(shown(created))))
}

pub async fn list(State(app): State<App>, session: Session) -> Result<Json<Value>, Failure> {
    let _turn = app.turns.usual.enter(Some(session.account)).await?;
    let profiles = of(&app.db, session.account).await?;
    Ok(Json(json!({ "profiles": profiles })))
}

pub async fn of(db: &PgPool, account: Uuid) -> Result<Vec<Value>, Failure> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, request_key, name, version, created_utc, updated_utc FROM profiles
         WHERE account_id = $1 ORDER BY created_utc, id",
    )
    .bind(account)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(shown).collect())
}

async fn find(db: &mut PgConnection, account: Uuid, id: Uuid) -> Result<Row, Failure> {
    let found = sqlx::query_as(
        "SELECT id, request_key, name, version, created_utc, updated_utc FROM profiles
         WHERE account_id = $1 AND id = $2",
    )
    .bind(account)
    .bind(id)
    .fetch_optional(db)
    .await?;
    found.ok_or(Failure::NotFound)
}

pub async fn show(
    State(app): State<App>,
    session: Session,
    Id(id): Id,
) -> Result<Json<Value>, Failure> {
    let _turn = app.turns.usual.enter(Some(session.account)).await?;
    let mut db = app.db.acquire().await?;
    Ok(Json(shown(find(&mut db, session.account, id).await?)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    /// Version lue par le client.
    version: i64,
    name: String,
}

pub async fn change(
    State(app): State<App>,
    session: Session,
    Id(id): Id,
    Body(body): Body<Change>,
) -> Result<Json<Value>, Failure> {
    let name = accounts::label(&body.name).ok_or(Failure::Invalid("name"))?;
    let mut tx = Work::under(&app, &session, &app.turns.usual).await?;
    let changed: Option<Row> = sqlx::query_as(
        "UPDATE profiles SET name = $4, version = version + 1, updated_utc = $5
         WHERE account_id = $1 AND id = $2 AND version = $3
         RETURNING id, request_key, name, version, created_utc, updated_utc",
    )
    .bind(session.account)
    .bind(id)
    .bind(body.version)
    .bind(name)
    .bind(app.now())
    .fetch_optional(&mut *tx)
    .await?;
    match changed {
        Some(changed) => {
            tx.commit().await?;
            Ok(Json(shown(changed)))
        }
        // Absent ou à un autre : 404. À ce compte, mais modifié depuis : 409.
        None => {
            find(&mut tx, session.account, id).await?;
            Err(Failure::Conflict)
        }
    }
}

/// Détache le profil : sa copie est effacée du service, l'appareil garde la sienne.
pub async fn detach(
    State(app): State<App>,
    session: Session,
    Id(id): Id,
) -> Result<StatusCode, Failure> {
    let mut tx = Work::under(&app, &session, &app.turns.withdrawal).await?;
    // Même ordre de verrous que la suppression du compte.
    sqlx::query("SELECT FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(session.account)
        .execute(&mut *tx)
        .await?;
    sync::forget_marks(&mut tx, session.account, Some(id)).await?;
    let key: Option<Uuid> = sqlx::query_scalar(
        "DELETE FROM profiles WHERE account_id = $1 AND id = $2 RETURNING request_key",
    )
    .bind(session.account)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let key = key.ok_or(Failure::NotFound)?;
    sync::end_consent(&mut tx, session.account, id, None, app.now()).await?;
    sqlx::query(
        "INSERT INTO deletions (kind, object_id, deleted_utc)
         VALUES ('profile', $1, $3), ('request', $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(request_mark(session.account, key))
    .bind(app.now())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Marque d'un envoi effacé, propre au compte : la même clé reste libre pour un autre.
fn request_mark(account: Uuid, key: Uuid) -> Uuid {
    let hash = token_hash(&format!("{account} {key}"));
    let mut mark = [0; 16];
    mark.copy_from_slice(&hash[..16]);
    Uuid::from_bytes(mark)
}
