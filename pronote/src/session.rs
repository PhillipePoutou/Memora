//! Session Pronote : connexion, enveloppes chiffrées et numéros d'ordre.
//! Protocole décrit par le POC jmethod, d'après pronotepy (MIT, `licenses/`).
use crate::{
    Address, Error, Secret, crypto,
    page::{self, Start},
    transport::{Request, Response, Transport},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use zeroize::Zeroizing;

/// Navigateurs annoncés, ceux avec lesquels le POC a été validé.
const MOBILE_AGENT: &str = "iPhone";
const WEB_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:135.0) Gecko/20100101 Firefox/135.0";
/// Pronote bloque les connexions après trop d'essais, au moins ce temps-là.
pub(crate) const BLOCK: Duration = Duration::from_secs(3600);
const TOO_MANY_ATTEMPTS: i64 = 25;
const MAX_COOKIES: usize = 32;
const MAX_COOKIE: usize = 4096;
const MAX_TOKEN: usize = 1024;

/// Seules fonctions appelables. Aucune n'écrit dans Pronote : en ajouter une
/// demande une relecture, et une fonction `Saisie…` n'a pas sa place ici.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Function {
    Parameters,
    Identification,
    Authentication,
    UserParameters,
    PersonalInfo,
    Timetable,
    LatestGrades,
}

impl Function {
    #[cfg(test)]
    pub const ALL: [Self; 7] = [
        Self::Parameters,
        Self::Identification,
        Self::Authentication,
        Self::UserParameters,
        Self::PersonalInfo,
        Self::Timetable,
        Self::LatestGrades,
    ];

    pub fn wire_name(self) -> &'static str {
        match self {
            Self::Parameters => "FonctionParametres",
            Self::Identification => "Identification",
            Self::Authentication => "Authentification",
            Self::UserParameters => "ParametresUtilisateur",
            Self::PersonalInfo => "PageInfosPerso",
            Self::Timetable => "PageEmploiDuTemps",
            Self::LatestGrades => "DernieresNotes",
        }
    }

    /// Onglet auquel la lecture est liée.
    pub fn tab(self) -> Option<i64> {
        match self {
            Self::PersonalInfo => Some(49),
            Self::Timetable => Some(16),
            Self::LatestGrades => Some(198),
            _ => None,
        }
    }
}

/// Seul passage vers le réseau. Une fois fermé, plus rien ne part.
pub(crate) struct Link {
    pub transport: Box<dyn Transport>,
    pub closed: AtomicBool,
    /// Une réponse au défi est partie depuis le début de cette connexion.
    pub authenticated: AtomicBool,
}

impl Link {
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn send(&self, request: &Request) -> Result<Response, Error> {
        if self.is_closed() {
            return Err(Error::Disconnected);
        }
        let response = self.transport.send(request)?;
        match response.status {
            200..300 => Ok(response),
            300..400 => Err(Error::Redirected),
            status => Err(Error::Http(status)),
        }
    }
}

/// Ce qu'il faut pour ouvrir une session.
#[derive(Clone)]
pub(crate) struct Credentials {
    pub address: Address,
    pub username: Secret,
    /// Jeton mobile, renouvelé à chaque connexion, ou mot de passe.
    pub password: Secret,
    /// Identifiant de cette installation, stable d'une connexion à l'autre.
    pub device: String,
    /// `identifiantNav`, rendu par le serveur et à lui renvoyer.
    pub browser: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Premier jeton, lu dans un code QR.
    Qr,
    /// Jeton gardé.
    Token,
    /// Mot de passe sur la page web. Pronote ne rend alors aucun jeton.
    Password,
}

pub(crate) struct Session {
    address: Address,
    agent: &'static str,
    start: Start,
    key: Zeroizing<crypto::Block>,
    iv: crypto::Block,
    order: u32,
    cookies: BTreeMap<String, String>,
    /// `General` : calendrier, grille horaire, périodes.
    pub general: Value,
    /// Ressource de l'élève, à renvoyer telle quelle. Elle contient son nom.
    pub student: Value,
    /// Onglets ouverts à l'élève, si Pronote les donne.
    pub tabs: Option<BTreeSet<i64>>,
}

impl Session {
    /// `renewed` reçoit les identifiants dès qu'un jeton est renouvelé, avant toute
    /// autre lecture : l'ancien ne vaut déjà plus rien.
    pub fn open(
        link: &Link,
        credentials: &mut Credentials,
        mode: Mode,
        renewed: &mut dyn FnMut(&Credentials),
    ) -> Result<Self, Error> {
        let session = Self::open_once(link, credentials, mode, renewed)?;
        if mode == Mode::Qr {
            let mut session = session;
            // Compte sécurisé : Pronote attend une seconde connexion, par le jeton.
            let info = session.call(link, Function::PersonalInfo, None)?;
            if info["securisation"]["mode"].as_i64().unwrap_or(0) != 0 {
                return Self::open_once(link, credentials, Mode::Token, renewed);
            }
            return Ok(session);
        }
        Ok(session)
    }

    fn open_once(
        link: &Link,
        credentials: &mut Credentials,
        mode: Mode,
        renewed: &mut dyn FnMut(&Credentials),
    ) -> Result<Self, Error> {
        let web = mode == Mode::Password;
        let address = credentials.address.clone();
        let (url, agent) = if web {
            (address.web_page(), WEB_AGENT)
        } else {
            (address.mobile_page(), MOBILE_AGENT)
        };
        let page = link.send(&Request {
            url,
            agent,
            cookies: String::new(),
            body: None,
        })?;
        let html = String::from_utf8_lossy(&page.body);
        let start = page::start(&html).map_err(|error| {
            // Page d'attente servie à une adresse IP suspendue.
            if html.contains("suspendue") {
                Error::Blocked(BLOCK)
            } else {
                error
            }
        })?;
        let mut session = Self {
            address,
            agent,
            start,
            key: Zeroizing::new(crypto::md5(b"")),
            iv: [0; 16],
            order: 1,
            cookies: BTreeMap::new(),
            general: Value::Null,
            student: Value::Null,
            tabs: None,
        };
        session.keep_cookies(&page.cookies);

        let seed = crypto::random::<16>()?;
        let uuid = if session.start.rsa {
            crypto::rsa(&seed)?
        } else {
            seed.to_vec()
        };
        let data = json!({
            "Uuid": BASE64_STANDARD.encode(uuid),
            "identifiantNav": credentials.browser,
        });
        // La réponse est déjà chiffrée avec le nouveau vecteur.
        let next = Some(crypto::md5(&seed));
        let mut parameters = session.exchange(link, Function::Parameters, Some(data), next)?;
        if let Some(browser) = short_text(&parameters["identifiantNav"]) {
            credentials.browser = Some(browser.to_owned());
        }
        session.general = parameters["General"].take();

        let space = session.start.space;
        let identity = session.call(
            link,
            Function::Identification,
            Some(json!({
                "genreConnexion": 0,
                "genreEspace": space,
                "identifiant": credentials.username.expose(),
                "pourENT": false,
                "enConnexionAuto": false,
                "demandeConnexionAuto": false,
                "demandeConnexionAppliMobile": mode == Mode::Qr,
                "demandeConnexionAppliMobileJeton": mode == Mode::Qr,
                "enConnexionAppliMobile": mode == Mode::Token,
                "uuidAppliMobile": if web { "" } else { &credentials.device },
                "loginTokenSAV": "",
            })),
        )?;
        // Booléens sur la page mobile, 0 ou 1 sur la page web.
        let folded = |name: &str, text: &Secret| {
            let flag = &identity[name];
            if flag.as_bool().unwrap_or(false) || flag.as_i64().is_some_and(|n| n != 0) {
                Secret::new(text.expose().to_lowercase())
            } else {
                text.clone()
            }
        };
        let key = crypto::login_key(
            folded("modeCompLog", &credentials.username).expose(),
            identity["alea"].as_str().unwrap_or_default(),
            folded("modeCompMdp", &credentials.password).expose(),
        );
        let challenge = identity["challenge"].as_str().ok_or(Error::Format)?;
        let answer = crypto::hex(&crypto::encrypt(challenge.as_bytes(), &key, &session.iv));
        link.authenticated.store(true, Ordering::SeqCst);
        let data = json!({"connexion": 0, "challenge": answer, "espace": space});
        // Un refus arrive sans clé, ou par une erreur (23 pour un jeton). Insister
        // verrouille le compte : toute erreur vaut refus, sauf « trop d'essais ».
        let welcome = session
            .call(link, Function::Authentication, Some(data))
            .map_err(|error| match error {
                Error::Server(_) => Error::Refused,
                error => error,
            })?;
        let sealed = welcome["cle"].as_str().ok_or(Error::Refused)?;
        let clear = crypto::decrypt(&crypto::unhex(sealed)?, &key, &session.iv)?;
        session.key = crypto::session_key(&clear)?;
        if needs_double_auth(&welcome["actionsDoubleAuth"]) {
            return Err(Error::DoubleAuth);
        }
        if !web {
            let token = &welcome["jetonConnexionAppliMobile"];
            if let Some(token) = token.as_str().filter(|t| !t.is_empty()) {
                if token.len() > MAX_TOKEN {
                    return Err(Error::Format);
                }
                credentials.password = Secret::new(token);
                renewed(credentials);
            }
        }

        let mut user = session.call(link, Function::UserParameters, None)?;
        session.student = user["ressource"].take();
        if !session.student.is_object() {
            return Err(Error::Format);
        }
        // Un parent voit les données de ses enfants : hors du périmètre.
        if !session.student["listeRessources"].is_null() {
            return Err(Error::NotStudent);
        }
        session.tabs = user.get("listeOnglets").map(|tabs| {
            let mut found = BTreeSet::new();
            flatten(tabs, &mut found);
            found
        });
        Ok(session)
    }

    /// L'onglet de cette lecture est-il ouvert à l'élève ?
    pub fn allows(&self, function: Function) -> bool {
        match (&self.tabs, function.tab()) {
            (Some(tabs), Some(tab)) => tabs.contains(&tab),
            _ => true,
        }
    }

    pub fn call(
        &mut self,
        link: &Link,
        function: Function,
        data: Option<Value>,
    ) -> Result<Value, Error> {
        self.exchange(link, function, data, None)
    }

    fn exchange(
        &mut self,
        link: &Link,
        function: Function,
        data: Option<Value>,
        next_iv: Option<crypto::Block>,
    ) -> Result<Value, Error> {
        let mut payload = Map::new();
        if let Some(tab) = function.tab() {
            payload.insert("Signature".into(), json!({"onglet": tab}));
        }
        if let Some(data) = data {
            payload.insert("data".into(), data);
        }
        let envelope = self.envelope(function.wire_name(), &Value::Object(payload))?;
        let order = envelope["no"].as_str().unwrap_or_default();
        let request = Request {
            url: self
                .address
                .call(self.start.space, self.start.session, order),
            agent: self.agent,
            cookies: self.cookie_header(),
            body: Some(envelope.to_string()),
        };
        let response = link.send(&request)?;
        self.keep_cookies(&response.cookies);
        let answer: Value = serde_json::from_slice(&response.body).map_err(|_| Error::Format)?;
        self.order += 2;
        if let Some(error) = answer.get("Erreur") {
            return Err(match error["G"].as_i64().unwrap_or(0) {
                TOO_MANY_ATTEMPTS => Error::Blocked(BLOCK),
                code => Error::Server(code),
            });
        }
        if let Some(iv) = next_iv {
            self.iv = iv;
        }
        let mut section = self.unseal(&answer["dataSec"])?;
        if section["data"].is_object() {
            Ok(section["data"].take())
        } else if section.is_object() {
            Ok(section)
        } else {
            Err(Error::Format)
        }
    }

    /// JSON, puis texte hexadécimal compressé, puis chiffré, selon la page.
    fn envelope(&self, name: &str, payload: &Value) -> Result<Value, Error> {
        let order = crypto::encrypt(self.order.to_string().as_bytes(), &self.key, &self.iv);
        let sealed = if self.start.compressed || self.start.encrypted {
            Value::String(self.seal(payload.to_string().as_bytes())?)
        } else {
            payload.clone()
        };
        Ok(json!({
            "session": self.start.session,
            "no": crypto::hex(&order),
            "id": name,
            "dataSec": sealed,
        }))
    }

    pub(crate) fn seal(&self, json: &[u8]) -> Result<String, Error> {
        let mut bytes = json.to_vec();
        if self.start.compressed {
            bytes = crypto::deflate(crypto::hex(&bytes).as_bytes())?;
        }
        if self.start.encrypted {
            bytes = crypto::encrypt(&bytes, &self.key, &self.iv);
        }
        Ok(crypto::hex(&bytes).to_uppercase())
    }

    /// Sens inverse, sans la couche hexadécimale : Pronote n'est pas symétrique.
    pub(crate) fn unseal(&self, sealed: &Value) -> Result<Value, Error> {
        if !self.start.compressed && !self.start.encrypted {
            return Ok(sealed.clone());
        }
        let mut bytes = Zeroizing::new(crypto::unhex(sealed.as_str().ok_or(Error::Format)?)?);
        if self.start.encrypted {
            bytes = crypto::decrypt(&bytes, &self.key, &self.iv)?;
        }
        if self.start.compressed {
            bytes = Zeroizing::new(crypto::inflate(&bytes, crypto::MAX_INFLATED)?);
        }
        serde_json::from_slice(&bytes).map_err(|_| Error::Format)
    }

    fn cookie_header(&self) -> String {
        let pairs: Vec<String> = self
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        pairs.join("; ")
    }

    /// Tous vont au même hôte : domaine et chemin annoncés sont ignorés.
    fn keep_cookies(&mut self, received: &[String]) {
        for cookie in received {
            let pair = cookie.split(';').next().unwrap_or_default();
            let Some((name, value)) = pair.split_once('=') else {
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            let plain = pair.len() <= MAX_COOKIE && pair.bytes().all(|b| (0x20..0x7f).contains(&b));
            let known = self.cookies.contains_key(name);
            if plain && !name.is_empty() && (known || self.cookies.len() < MAX_COOKIES) {
                self.cookies.insert(name.to_owned(), value.to_owned());
            }
        }
    }

    #[cfg(test)]
    pub fn for_vectors(
        address: Address,
        start: Start,
        key: crypto::Block,
        iv: crypto::Block,
        order: u32,
    ) -> Self {
        Self {
            address,
            agent: MOBILE_AGENT,
            start,
            key: Zeroizing::new(key),
            iv,
            order,
            cookies: BTreeMap::new(),
            general: Value::Null,
            student: Value::Null,
            tabs: None,
        }
    }

    #[cfg(test)]
    pub fn envelope_for_vectors(&self, name: &str, payload: &Value) -> (String, Value) {
        let envelope = self.envelope(name, payload).unwrap();
        let order = envelope["no"].as_str().unwrap();
        let url = self
            .address
            .call(self.start.space, self.start.session, order);
        (url, envelope)
    }
}

fn short_text(value: &Value) -> Option<&str> {
    value.as_str().filter(|t| !t.is_empty() && t.len() <= 200)
}

/// Actions 3 (code personnel) et 5 (enregistrement de l'appareil). Une liste
/// illisible compte comme une demande : dans le doute, on s'arrête.
fn needs_double_auth(actions: &Value) -> bool {
    let actions = match actions.get("V") {
        Some(inner) => inner,
        None => actions,
    };
    match actions {
        Value::Null => false,
        Value::String(text) if text.trim().is_empty() => false,
        Value::String(text) => match serde_json::from_str::<Vec<i64>>(text) {
            Ok(list) => list.iter().any(|action| [3, 5].contains(action)),
            Err(_) => true,
        },
        _ => true,
    }
}

/// `listeOnglets` imbrique des onglets à plusieurs niveaux. La profondeur est
/// bornée par la lecture du JSON.
fn flatten(value: &Value, found: &mut BTreeSet<i64>) {
    match value {
        Value::Array(items) => items.iter().for_each(|v| flatten(v, found)),
        Value::Object(fields) => fields.values().for_each(|v| flatten(v, found)),
        Value::Number(n) => found.extend(n.as_i64()),
        Value::String(text) => found.extend(text.parse::<i64>().ok()),
        _ => {}
    }
}
