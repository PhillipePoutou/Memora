//! Réponses d'échec. Elles portent un code fixe, jamais une valeur reçue.
use crate::turns;
use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// Requête que le service n'a pas su lire.
    Unreadable(StatusCode),
    /// 422
    Invalid(&'static str),
    /// 401
    Refused(&'static str),
    /// 403
    Closed(&'static str),
    /// 404, y compris pour la ressource d'un autre compte.
    NotFound,
    /// 409
    Conflict,
    /// 409, quand l'appareil doit relire toute la synchronisation.
    Outdated(&'static str),
    /// 429, avec l'attente en secondes.
    TooMany(i64),
    /// 503, avec une courte attente.
    Unavailable,
    /// 500
    Internal,
}

impl Failure {
    pub fn internal(what: &'static str) -> Self {
        crate::report("erreur interne", what);
        Self::Internal
    }
}

/// Seul le code d'erreur est écrit : le message de PostgreSQL peut citer une adresse.
impl From<sqlx::Error> for Failure {
    fn from(error: sqlx::Error) -> Self {
        use sqlx::Error::{Database, Io, PoolClosed, PoolTimedOut, Protocol, Tls, WorkerCrashed};
        let (code, passing) = match &error {
            Database(cause) => {
                let code = cause.code().unwrap_or_default().into_owned();
                // Connexion perdue, interblocage, ressources, arrêt ou panne du système.
                let passing = ["08", "40", "53", "57", "58"]
                    .iter()
                    .any(|class| code.starts_with(class))
                    // Verrou attendu trop longtemps.
                    || code == "55P03";
                (code, passing)
            }
            Io(_) | Tls(_) | Protocol(_) | WorkerCrashed => ("connexion".into(), true),
            PoolTimedOut | PoolClosed => ("connexions épuisées".into(), true),
            _ => ("lecture".into(), false),
        };
        crate::report("échec de la base", &code);
        if passing {
            Self::Unavailable
        } else {
            Self::Internal
        }
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            Self::Unreadable(status) => (status, "unreadable_request"),
            Self::Invalid(code) => (StatusCode::UNPROCESSABLE_ENTITY, code),
            Self::Refused(code) => (StatusCode::UNAUTHORIZED, code),
            Self::Closed(code) => (StatusCode::FORBIDDEN, code),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Self::Conflict => (StatusCode::CONFLICT, "version_conflict"),
            Self::Outdated(code) => (StatusCode::CONFLICT, code),
            Self::TooMany(_) => (StatusCode::TOO_MANY_REQUESTS, "too_many_attempts"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
        let mut response = (status, Json(json!({ "error": code }))).into_response();
        let wait = match self {
            Self::TooMany(wait) => Some(wait),
            Self::Unavailable => Some(turns::RETRY),
            _ => None,
        };
        if let Some(wait) = wait {
            let wait = HeaderValue::from(wait.max(1));
            response.headers_mut().insert(header::RETRY_AFTER, wait);
        }
        response
    }
}
