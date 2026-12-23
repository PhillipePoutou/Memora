//! Adresse du service, vérifiée avant la première requête.
use std::fmt;
use ureq::http::Uri;

/// Service joint en HTTPS, ou sur cet appareil même pour les essais.
#[derive(Clone, PartialEq, Eq)]
pub struct Address(String);

impl Address {
    /// `None` si l'adresse n'est pas exactement `https://hôte[:port]`.
    pub fn new(text: &str) -> Option<Self> {
        let host = text.strip_prefix("https://")?;
        let host = host.strip_suffix('/').unwrap_or(host);
        Self::plain(host).then(|| Self(format!("https://{host}")))
    }

    /// Service lancé sur cet appareil : rien ne quitte la machine.
    pub fn loopback(port: u16) -> Self {
        Self(format!("http://127.0.0.1:{port}"))
    }

    /// Ni chemin, ni identifiants, ni caractère inattendu.
    fn plain(host: &str) -> bool {
        let known = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':');
        let parsed = format!("https://{host}/").parse::<Uri>();
        !host.is_empty()
            && host.bytes().all(known)
            && parsed.is_ok_and(|uri| {
                uri.host().is_some_and(|name| !name.is_empty())
                    && uri.port().is_some() == host.contains(':')
            })
    }

    pub(crate) fn at(&self, path: &str) -> String {
        format!("{}/v1/{path}", self.0)
    }
}

/// Une adresse d'essai privée ne doit pas partir dans un journal.
impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Address(…)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bare_https_host_is_accepted() {
        for good in ["https://service.test", "https://service.test:8443/"] {
            let address = Address::new(good).unwrap();
            assert!(address.at("x").starts_with("https://service.test"));
            assert!(address.at("x").ends_with("/v1/x"));
        }
        for bad in [
            "",
            "service.test",
            "http://service.test",
            "HTTPS://service.test",
            "https://",
            "https://a@service.test",
            "https://service.test/chemin",
            "https://service.test?x=1",
            "https://service.test#x",
            "https://service.test\r\nx: y",
            "https://service.test:port",
        ] {
            assert_eq!(Address::new(bad), None, "{bad}");
        }
        assert_eq!(Address::loopback(80).at("x"), "http://127.0.0.1:80/v1/x");
        assert!(!format!("{:?}", Address::loopback(80)).contains("127"));
    }
}
