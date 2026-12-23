//! Échange HTTPS derrière un trait : les tests coupent la connexion où ils veulent.
use crate::Address;
use std::{fmt, time::Duration};
use ureq::{
    Agent,
    http::{self, header},
    tls::{RootCerts, TlsConfig, TlsProvider},
};

/// Une page tient en 4 Mio de contenu, et son dernier objet peut la dépasser.
const MAX_BODY: u64 = 16 * 1024 * 1024;

/// Ne se construit que dans cette crate, vers une [`Address`] vérifiée.
pub struct Request {
    pub(crate) method: &'static str,
    pub(crate) url: String,
    /// Jeton d'accès, vide hors session.
    pub(crate) token: zeroize::Zeroizing<String>,
    pub(crate) body: Option<String>,
}

impl Request {
    pub(crate) fn new(
        address: &Address,
        method: &'static str,
        path: &str,
        body: Option<String>,
    ) -> Self {
        Self {
            method,
            url: address.at(path),
            token: String::new().into(),
            body,
        }
    }
    pub fn method(&self) -> &str {
        self.method
    }
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn body(&self) -> Option<&str> {
        self.body.as_deref()
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Request(…)")
    }
}

pub struct Response {
    pub status: u16,
    /// Attente demandée par le service, en secondes.
    pub retry_after: Option<u32>,
    pub body: Vec<u8>,
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Response({}, …)", self.status)
    }
}

/// Aucune réponse entière. La demande a pu être reçue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreachable;

pub trait Transport {
    /// Ne suit aucune redirection : le jeton ne part que vers l'adresse choisie.
    fn send(&self, request: &Request) -> Result<Response, Unreachable>;
}

/// Certificat vérifié, aucune redirection, durée et taille bornées.
pub struct Https(Agent);

impl Https {
    pub fn new() -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::WebPki)
            .build();
        Self(
            Agent::config_builder()
                .tls_config(tls)
                // Pas de relais lu dans l'environnement : l'échange est direct.
                .proxy(None)
                .user_agent("Memora")
                .max_redirects(0)
                .max_redirects_will_error(false)
                .http_status_as_error(false)
                .timeout_connect(Some(Duration::from_secs(15)))
                .timeout_global(Some(Duration::from_secs(60)))
                .build()
                .into(),
        )
    }
}

impl Default for Https {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for Https {
    fn send(&self, request: &Request) -> Result<Response, Unreachable> {
        let mut builder = http::Request::builder()
            .method(request.method)
            .uri(&request.url)
            .header(header::ACCEPT, "application/json");
        if !request.token.is_empty() {
            let mut bearer = http::HeaderValue::from_str(&format!("Bearer {}", *request.token))
                .map_err(|_| Unreachable)?;
            bearer.set_sensitive(true);
            builder = builder.header(header::AUTHORIZATION, bearer);
        }
        // Le détail de l'erreur contient l'adresse : il s'arrête ici.
        let answer = match &request.body {
            None => self.0.run(builder.body(()).map_err(|_| Unreachable)?),
            Some(json) => {
                let sent = builder
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(json.as_str());
                self.0.run(sent.map_err(|_| Unreachable)?)
            }
        };
        let mut answer = answer.map_err(|_| Unreachable)?;
        let wait = answer.headers().get(header::RETRY_AFTER);
        let wait = wait.and_then(|wait| wait.to_str().ok()?.parse().ok());
        let body = answer
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_vec();
        Ok(Response {
            status: answer.status().as_u16(),
            retry_after: wait,
            body: body.map_err(|_| Unreachable)?,
        })
    }
}
