//! Échange HTTPS derrière un trait : les tests rejouent des réponses fictives.
use crate::Error;
use std::{fmt, time::Duration};
use ureq::{
    Agent,
    http::{self, header::SET_COOKIE},
    tls::{RootCerts, TlsConfig, TlsProvider},
};

/// Taille maximale d'une réponse lue en mémoire.
const MAX_BODY: u64 = 8 * 1024 * 1024;

/// Une requête ne se construit que dans cette crate, à partir d'une
/// [`Address`](crate::Address) vérifiée.
pub struct Request {
    pub(crate) url: String,
    pub(crate) agent: &'static str,
    pub(crate) cookies: String,
    /// JSON à envoyer en POST. Absent : GET.
    pub(crate) body: Option<String>,
}

impl Request {
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn user_agent(&self) -> &str {
        self.agent
    }
    /// Valeur de l'en-tête `Cookie`, vide s'il n'y en a pas.
    pub fn cookies(&self) -> &str {
        &self.cookies
    }
    pub fn body(&self) -> Option<&str> {
        self.body.as_deref()
    }
}

/// L'adresse, les cookies et le corps sont sensibles.
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Request(…)")
    }
}

pub struct Response {
    pub status: u16,
    /// Valeurs brutes des en-têtes `Set-Cookie`.
    pub cookies: Vec<String>,
    pub body: Vec<u8>,
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Response({}, …)", self.status)
    }
}

/// Échoue par `Offline` si rien n'est arrivé, par `Format` si la réponse est démesurée.
pub trait Transport: Send + Sync {
    /// Ne suit aucune redirection : la réponse 3xx est rendue telle quelle.
    fn send(&self, request: &Request) -> Result<Response, Error>;
}

/// HTTPS réel : certificat vérifié, aucune redirection, durée et taille bornées.
pub struct Https(Agent);

impl Https {
    pub fn new() -> Self {
        Self::with(true)
    }

    /// `false` : pour les tests, contre un serveur local sans certificat.
    fn with(https_only: bool) -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::WebPki)
            .build();
        Self(
            Agent::config_builder()
                .tls_config(tls)
                .https_only(https_only)
                .max_redirects(0)
                .max_redirects_will_error(false)
                .http_status_as_error(false)
                .timeout_connect(Some(Duration::from_secs(15)))
                .timeout_global(Some(Duration::from_secs(45)))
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
    fn send(&self, request: &Request) -> Result<Response, Error> {
        let mut builder = http::Request::builder()
            .uri(&request.url)
            .header("User-Agent", request.agent);
        if !request.cookies.is_empty() {
            builder = builder.header("Cookie", &request.cookies);
        }
        // Le détail de l'erreur contient l'adresse : il s'arrête ici.
        let answer = match &request.body {
            None => {
                let get = builder.header("Accept", "text/html").body(());
                self.0.run(get.map_err(|_| Error::Format)?)
            }
            Some(json) => {
                let post = builder
                    .method("POST")
                    .header("Accept", "application/json")
                    .header("Content-Type", "application/json")
                    .body(json.as_str());
                self.0.run(post.map_err(|_| Error::Format)?)
            }
        };
        let mut answer = answer.map_err(|_| Error::Offline)?;
        let cookies = answer
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok().map(str::to_owned))
            .collect();
        let body = answer
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_vec()
            .map_err(|error| match error {
                ureq::Error::BodyExceedsLimit(_) => Error::Format,
                _ => Error::Offline,
            })?;
        Ok(Response {
            status: answer.status().as_u16(),
            cookies,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread::{self, JoinHandle},
    };

    /// Répond une fois sur cette machine, puis rend la requête reçue.
    fn serve(answer: Vec<u8>) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/zzfictif", listener.local_addr().unwrap());
        let served = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut received = Vec::new();
            let mut chunk = [0; 1024];
            // Lire tout le corps : fermer avant couperait la connexion sous Windows.
            let end = |r: &[u8]| match r.starts_with(b"POST") {
                true => r.ends_with(b"{}"),
                false => r.ends_with(b"\r\n\r\n"),
            };
            while !end(&received) {
                let read = stream.read(&mut chunk).unwrap();
                received.extend(&chunk[..read]);
            }
            // Le client peut couper une réponse trop longue.
            let _ = stream.write_all(&answer);
            String::from_utf8(received).unwrap()
        });
        (url, served)
    }

    fn request(url: String, body: Option<&str>) -> Request {
        Request {
            url,
            agent: "fictif",
            cookies: "a=1; b=2".into(),
            body: body.map(str::to_owned),
        }
    }

    fn answer(head: &str, body: &[u8]) -> Vec<u8> {
        let length = body.len();
        let head =
            format!("HTTP/1.1 {head}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
        [head.as_bytes(), body].concat()
    }

    #[test]
    fn a_redirection_is_returned_and_not_followed() {
        let head = "302 Found\r\nLocation: http://127.0.0.1:1/ailleurs\r\nSet-Cookie: c=3; Path=/";
        let (url, served) = serve(answer(head, b""));
        let response = Https::with(false).send(&request(url, None)).unwrap();
        assert_eq!(
            (response.status, response.cookies),
            (302, vec!["c=3; Path=/".into()])
        );
        let received = served.join().unwrap().to_lowercase();
        assert!(received.starts_with("get /zzfictif "));
        assert!(received.contains("cookie: a=1; b=2") && received.contains("user-agent: fictif"));
    }

    #[test]
    fn an_error_status_keeps_its_code_and_a_body_is_posted() {
        let (url, served) = serve(answer("503 Service Unavailable", b"x"));
        let response = Https::with(false).send(&request(url, Some("{}"))).unwrap();
        assert_eq!((response.status, &response.body[..]), (503, &b"x"[..]));
        assert!(served.join().unwrap().starts_with("POST /zzfictif "));
    }

    #[test]
    fn an_oversized_response_is_refused() {
        let (url, served) = serve(answer("200 OK", &vec![b'x'; MAX_BODY as usize + 1]));
        let refused = Https::with(false).send(&request(url, None));
        assert_eq!(refused.err(), Some(Error::Format));
        served.join().unwrap();
    }

    #[test]
    fn plain_http_never_leaves() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let refused = Https::new().send(&request(format!("http://127.0.0.1:{port}/"), None));
        assert_eq!(refused.err(), Some(Error::Offline));
        assert!(listener.accept().is_err(), "aucune connexion");
        drop(listener);
        let absent = Https::new().send(&request(format!("https://127.0.0.1:{port}/"), None));
        assert_eq!(absent.err(), Some(Error::Offline));
    }
}
