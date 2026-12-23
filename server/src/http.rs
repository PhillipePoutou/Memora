//! Routes `/v1`, lecture des requêtes et protections communes.
use crate::{App, accounts, error::Failure, journal, profiles, sessions, sync};
use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, FromRequest, FromRequestParts, Path, Request, State},
    http::{HeaderValue, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use serde::de::DeserializeOwned;
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tower_http::{limit::RequestBodyLimitLayer, timeout::TimeoutLayer};
use uuid::Uuid;

/// Seul l'envoi d'objets synchronisés, sous session, en accepte davantage.
const LARGEST_BODY: usize = 16 * 1024;
const LONGEST_REQUEST: Duration = Duration::from_secs(30);

pub fn router(app: App) -> Router {
    let large = Router::new()
        .route("/v1/profiles/{id}/operations", post(sync::push))
        .layer(DefaultBodyLimit::max(sync::LARGEST_REQUEST))
        .layer(RequestBodyLimitLayer::new(sync::LARGEST_REQUEST));
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/accounts", post(accounts::sign_up))
        .route("/v1/accounts/confirm", post(accounts::confirm))
        .route("/v1/account", get(accounts::show))
        .route("/v1/account/export", get(accounts::export))
        .route("/v1/account/deletion", post(accounts::delete))
        .route("/v1/sessions", post(sessions::open).get(sessions::list))
        .route("/v1/sessions/refresh", post(sessions::refresh))
        .route(
            "/v1/sessions/current",
            axum::routing::delete(sessions::close_current),
        )
        .route("/v1/sessions/{id}", axum::routing::delete(sessions::revoke))
        .route("/v1/profiles", post(profiles::attach).get(profiles::list))
        .route(
            "/v1/profiles/{id}",
            get(profiles::show)
                .put(profiles::change)
                .delete(profiles::detach),
        )
        .route("/v1/profiles/{id}/sync", get(sync::show).post(sync::agree))
        .route("/v1/profiles/{id}/sync/withdrawal", post(sync::withdraw))
        .route("/v1/profiles/{id}/objects", get(sync::pull))
        .layer(RequestBodyLimitLayer::new(LARGEST_BODY))
        .merge(large)
        .fallback(async || Failure::NotFound)
        .method_not_allowed_fallback(async || Failure::Unreadable(StatusCode::METHOD_NOT_ALLOWED))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::SERVICE_UNAVAILABLE,
            LONGEST_REQUEST,
        ))
        .layer(middleware::from_fn(private))
        .layer(middleware::from_fn_with_state(app.clone(), journal::record))
        .with_state(app)
}

async fn health(State(app): State<App>) -> Result<StatusCode, Failure> {
    sqlx::query("SELECT 1").execute(&app.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Aucune réponse ne se garde dans un cache.
async fn private(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

/// Corps JSON. Un champ inconnu ou mal typé vaut 422. Le message de la bibliothèque
/// peut citer la saisie : il n'est pas rendu.
pub struct Body<T>(pub T);

impl<T: DeserializeOwned> FromRequest<App> for Body<T> {
    type Rejection = Failure;

    async fn from_request(request: Request, app: &App) -> Result<Self, Failure> {
        match Json::from_request(request, app).await {
            Ok(Json(body)) => Ok(Self(body)),
            Err(cause) if cause.status() == StatusCode::UNPROCESSABLE_ENTITY => {
                Err(Failure::Invalid("body"))
            }
            Err(cause) => Err(Failure::Unreadable(cause.status())),
        }
    }
}

/// Identifiant de l'adresse. Illisible, il ne désigne rien.
pub struct Id(pub Uuid);

impl FromRequestParts<App> for Id {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Failure> {
        let path = Path::<Uuid>::from_request_parts(parts, app).await;
        path.map(|Path(id)| Self(id)).map_err(|_| Failure::NotFound)
    }
}

/// Réseau d'origine, pour la seule limitation des essais. Jamais enregistré en clair.
pub struct Client {
    pub network: String,
}

impl FromRequestParts<App> for Client {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Failure> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        let peer = peer.map(|ConnectInfo(address)| address.ip());
        // Seule la dernière valeur vient du relais, les autres viennent du client.
        let forwarded = || {
            let mut values = parts.headers.get_all("x-forwarded-for").iter();
            let last = values.next_back()?.to_str().ok()?.rsplit(',').next()?;
            last.trim().parse::<IpAddr>().ok()
        };
        let address = if app.rules.trusted_proxy {
            forwarded().or(peer)
        } else {
            peer
        };
        let address = address.ok_or_else(|| Failure::internal("adresse réseau absente"))?;
        Ok(Self {
            network: network(address),
        })
    }
}

/// Un abonné IPv6 dispose d'un bloc /64 entier.
fn network(address: IpAddr) -> String {
    match address.to_canonical() {
        IpAddr::V4(address) => address.to_string(),
        IpAddr::V6(address) => {
            let [a, b, c, d, ..] = address.segments();
            format!("{a:x}:{b:x}:{c:x}:{d:x}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_ipv6_block_counts_as_one_network() {
        let network = |text: &str| network(text.parse().unwrap());
        assert_eq!(network("2001:db8::1"), network("2001:db8::ffff:2"));
        assert_ne!(network("2001:db8::1"), network("2001:db8:0:1::1"));
        assert_eq!(network("::ffff:192.0.2.1"), network("192.0.2.1"));
    }
}
