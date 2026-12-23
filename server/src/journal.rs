//! Journal technique, compté par heure : méthode, modèle de route, code et identifiant de compte.
//! Ni corps, ni adresse demandée, ni jeton, ni adresse réseau.
use crate::{App, error::Failure};
use axum::{
    extract::{MatchedPath, Request, State},
    middleware::Next,
    response::Response,
};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};
use uuid::Uuid;

const HOUR: i64 = 60 * 60;
const LONGEST_WRITE: Duration = Duration::from_secs(2);

/// Compte reconnu pendant la requête, déposé par la lecture de la session.
#[derive(Clone, Default)]
pub struct Seen(pub Arc<OnceLock<Uuid>>);

pub async fn record(State(app): State<App>, mut request: Request, next: Next) -> Response {
    // Une méthode ou une adresse inconnue est un texte libre du client.
    let method = match request.method().as_str() {
        known @ ("GET" | "HEAD" | "POST" | "PUT" | "DELETE" | "OPTIONS" | "PATCH") => {
            known.to_string()
        }
        _ => "?".into(),
    };
    let route = request.extensions().get::<MatchedPath>();
    let route = route.map_or("?".into(), |path| path.as_str().to_string());
    let seen = Seen::default();
    request.extensions_mut().insert(seen.clone());
    let response = next.run(request).await;
    let account = seen.0.get().copied();
    let status = response.status().as_u16() as i16;
    // Un journal en panne ou lent ne change pas la réponse déjà décidée. Le compte peut avoir
    // disparu pendant la requête.
    let written = write(&app, method, route, status, account);
    match tokio::time::timeout(LONGEST_WRITE, written).await {
        Ok(Ok(())) => {}
        Ok(Err(cause)) => {
            let _ = Failure::from(cause);
        }
        Err(_) => crate::report("journal", "trop lent"),
    }
    response
}

/// PostgreSQL abandonne de lui-même une écriture qui attend : sinon elle garderait sa
/// connexion, et le service n'en aurait bientôt plus.
async fn write(
    app: &App,
    method: String,
    route: String,
    status: i16,
    account: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    let Ok(_turn) = app.turns.journal.enter(account).await else {
        crate::report("journal", "file pleine");
        return Ok(());
    };
    let mut tx = app.db.begin().await?;
    sqlx::query(
        "SELECT set_config('lock_timeout', '500ms', true),
                set_config('statement_timeout', '1s', true)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO journal AS j (hour_utc, method, route, status, account_id, count)
         VALUES ($1, $2, $3, $4, (SELECT id FROM accounts WHERE id = $5 FOR KEY SHARE), 1)
         ON CONFLICT (hour_utc, method, route, status, account_id)
         DO UPDATE SET count = j.count + 1",
    )
    .bind(app.now() / HOUR * HOUR)
    .bind(method)
    .bind(route)
    .bind(status)
    .bind(account)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}
