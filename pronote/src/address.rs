//! Adresse de l'espace élève. Toutes les adresses jointes sont construites ici :
//! aucune ne vient d'une réponse du serveur.
use crate::{Error, Secret, crypto};
use serde_json::Value;
use std::fmt;

const DOMAIN: &str = ".index-education.net";
const PAGE: &str = "eleve.html";
/// Identifiant public de l'application mobile, attendu par la page mobile.
const MOBILE_QUERY: &str = "fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335&login=true";
const MAX_ADDRESS: usize = 300;
const MAX_QR: usize = 4096;

/// Espace élève d'une instance hébergée par Index Éducation, toujours en HTTPS.
#[derive(Clone, PartialEq, Eq)]
pub struct Address {
    host: String,
    /// `/pronote`, sans barre finale.
    folder: String,
}

/// L'adresse désigne l'établissement de l'élève : elle n'est jamais affichée.
impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Address(…)")
    }
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

impl Address {
    /// Code de l'établissement (`0750000a`), hôte, ou adresse complète.
    pub fn parse(input: &str) -> Result<Self, Error> {
        let text: String = input.chars().filter(|c| !c.is_whitespace()).collect();
        if text.len() > MAX_ADDRESS {
            return Err(Error::Address);
        }
        if is_name(&text) {
            return Self::new(&format!("{text}{DOMAIN}"), "/pronote");
        }
        let rest = match text.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => rest,
            Some(_) => return Err(Error::Address),
            None => &text,
        };
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (folder, page) = match path.rsplit_once('/') {
            Some((folder, page)) if page.contains('.') => (folder, page),
            None if path.contains('.') => ("", path),
            _ => (path.trim_end_matches('/'), PAGE),
        };
        let page = page.to_ascii_lowercase();
        let page = page.strip_prefix("mobile.").unwrap_or(&page);
        let folder = match folder {
            "" => "/pronote".to_owned(),
            folder => format!("/{folder}"),
        };
        let address = Self::new(host, &folder)?;
        if page != PAGE {
            return Err(Error::NotStudent);
        }
        Ok(address)
    }

    fn new(host: &str, folder: &str) -> Result<Self, Error> {
        let host = host.to_ascii_lowercase();
        // Ni port, ni compte, ni hôte voisin : `…index-education.net.exemple.org` échoue.
        let school = host.strip_suffix(DOMAIN).ok_or(Error::Address)?;
        if !school.split('.').all(is_name) || !folder[1..].split('/').all(is_name) {
            return Err(Error::Address);
        }
        Ok(Self {
            folder: folder.to_owned(),
            host,
        })
    }

    pub(crate) fn web_page(&self) -> String {
        format!("https://{}{}/{PAGE}?login=true", self.host, self.folder)
    }

    pub(crate) fn mobile_page(&self) -> String {
        format!(
            "https://{}{}/mobile.{PAGE}?{MOBILE_QUERY}",
            self.host, self.folder
        )
    }

    pub(crate) fn call(&self, space: i64, session: i64, order: &str) -> String {
        format!(
            "https://{}{}/appelfonction/{space}/{session}/{order}",
            self.host, self.folder
        )
    }
}

/// Lit le code QR officiel, chiffré par le code à quatre chiffres.
pub(crate) fn read_qr(content: &str, pin: &str) -> Result<(Address, Secret, Secret), Error> {
    if content.len() > MAX_QR || pin.len() != 4 || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Qr);
    }
    let qr: Value = serde_json::from_str(content).map_err(|_| Error::Qr)?;
    let field = |name: &str| qr[name].as_str().ok_or(Error::Qr);
    let key = crypto::md5(pin.as_bytes());
    let open = |name| -> Result<Secret, Error> {
        let clear = crypto::unhex(field(name)?)
            .and_then(|sealed| crypto::decrypt(&sealed, &key, &[0; 16]))
            .map_err(|_| Error::Qr)?;
        match std::str::from_utf8(&clear) {
            Ok(text) if !text.is_empty() => Ok(Secret::new(text)),
            _ => Err(Error::Qr),
        }
    };
    Ok((
        Address::parse(field("url")?)?,
        open("login")?,
        open("jeton")?,
    ))
}
