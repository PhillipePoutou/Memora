//! Serveur Pronote fictif, chiffré et compressé comme la page mobile.
use crate::{
    Address, Error, MemoryVault, Request, Response, Secret, Transport, crypto,
    source::{Keep, Login, PronoteSource, Throttle},
    tests::source::Time,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use memora::domain::profile::ProfileId;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
};

/// Marque présente dans tout ce qui est secret ou personnel.
pub const MARK: &str = "ZZFICTIF";
pub const PIN: &str = "1234";
pub const HOST: &str = "zzfictif.index-education.net";

pub fn username() -> String {
    format!("{MARK}.eleve")
}

pub struct Inner {
    /// Jeton ou mot de passe attendu. Le jeton change à chaque connexion.
    pub password: String,
    pub logins: u32,
    /// Fonctions appelées, `GET` pour la page.
    pub calls: Vec<String>,
    pub urls: Vec<String>,
    pub payloads: Vec<(String, Value)>,
    /// Pannes à venir, par fonction.
    pub failures: BTreeMap<String, VecDeque<Failure>>,
    pub lessons: Value,
    pub grades: Value,
    pub general: Value,
    pub user: Value,
    pub double_auth: Value,
    pub secured: bool,
    pub page: Option<String>,
    web: bool,
    key: crypto::Block,
    iv: crypto::Block,
    order: u32,
    next_key: Option<crypto::Block>,
    challenge: String,
}

#[derive(Clone, Copy)]
pub enum Failure {
    Offline,
    Status(u16),
    /// `Erreur.G`.
    Code(i64),
    Html,
}

#[derive(Clone)]
pub struct Server(Arc<Mutex<Inner>>);

impl Server {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Inner {
            password: format!("{MARK}-jeton-0"),
            logins: 0,
            calls: Vec::new(),
            urls: Vec::new(),
            payloads: Vec::new(),
            failures: BTreeMap::new(),
            lessons: json!([]),
            grades: json!({"listeDevoirs": {"V": []}}),
            general: json!({
                "PremierLundi": {"_T": 7, "V": "02/09/2030"},
                "ListeHeuresFin": {"V": [
                    {"G": 0, "L": "8h25"}, {"G": 1, "L": "9h20"},
                    {"G": 2, "L": "10h15"}, {"G": 3, "L": "11h25"},
                ]},
                "ListePeriodes": [{
                    "N": "periode", "L": "Trimestre 1",
                    "dateDebut": {"V": "02/09/2030"}, "dateFin": {"V": "29/11/2030"},
                }],
            }),
            user: json!({
                "ressource": {"N": "eleve", "G": 4, "L": format!("{MARK} Nom")},
                "listeOnglets": [{"G": 16}, {"G": 1, "Onglet": [{"G": 198}, {"G": 49}]}],
            }),
            double_auth: Value::Null,
            secured: false,
            page: None,
            web: false,
            key: crypto::md5(b""),
            iv: [0; 16],
            order: 1,
            next_key: None,
            challenge: String::new(),
        })))
    }

    pub fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap()
    }

    pub fn fail(&self, function: &str, failure: Failure) {
        let mut inner = self.inner();
        let queue = inner.failures.entry(function.into()).or_default();
        queue.push_back(failure);
    }

    /// Nombre d'appels d'une fonction.
    pub fn count(&self, function: &str) -> usize {
        self.inner().calls.iter().filter(|c| *c == function).count()
    }

    pub fn transport(&self) -> Box<dyn Transport> {
        Box::new(self.clone())
    }

    pub fn qr(&self) -> Login {
        let key = crypto::md5(PIN.as_bytes());
        let seal = |text: &str| crypto::hex(&crypto::encrypt(text.as_bytes(), &key, &[0; 16]));
        let content = json!({
            "url": format!("https://{HOST}/pronote/eleve.html"),
            "login": seal(&username()),
            "jeton": seal(&self.inner().password),
        });
        Login::Qr {
            content: Secret::new(content.to_string()),
            pin: Secret::new(PIN),
        }
    }

    pub fn password(&self) -> Login {
        Login::Password {
            address: Address::parse(HOST).unwrap(),
            username: Secret::new(username()),
            password: Secret::new(self.inner().password.clone()),
        }
    }

    pub fn connect(&self, time: &Time, keep: Option<Keep>) -> Result<PronoteSource, Error> {
        self.connect_with(Arc::default(), time, keep)
    }

    pub fn connect_with(
        &self,
        throttle: Arc<Throttle>,
        time: &Time,
        keep: Option<Keep>,
    ) -> Result<PronoteSource, Error> {
        let keep = keep.unwrap_or_else(|| Keep {
            vault: Arc::new(MemoryVault::default()),
            profile: ProfileId::new("a"),
            stay_connected: false,
        });
        PronoteSource::connect_at(self.transport(), throttle, self.qr(), keep, time.clock())
    }
}

impl Transport for Server {
    fn send(&self, request: &Request) -> Result<Response, Error> {
        let mut inner = self.inner();
        assert!(request.url().starts_with(&format!("https://{HOST}/")));
        inner.urls.push(request.url().to_owned());
        let envelope: Value = match request.body() {
            None => json!({"id": "GET"}),
            Some(body) => serde_json::from_str(body).unwrap(),
        };
        let function = envelope["id"].as_str().unwrap().to_owned();
        inner.calls.push(function.clone());
        let failure = inner
            .failures
            .get_mut(&function)
            .and_then(VecDeque::pop_front);
        let reply = |status, body: String| {
            Ok(Response {
                status,
                cookies: vec![format!("session={MARK}; Path=/; Secure")],
                body: body.into_bytes(),
            })
        };
        match failure {
            Some(Failure::Offline) => return Err(Error::Offline),
            Some(Failure::Status(status)) => return reply(status, MARK.into()),
            Some(Failure::Code(code)) => {
                // Une erreur est une réponse : elle compte dans l'ordre.
                inner.order += 2;
                return reply(
                    200,
                    json!({"Erreur": {"G": code, "Titre": MARK}}).to_string(),
                );
            }
            Some(Failure::Html) => return reply(200, format!("<html>{MARK}</html>")),
            None => {}
        }
        if function == "GET" {
            inner.web = !request.url().contains("/mobile.");
            inner.key = crypto::md5(b"");
            inner.iv = [0; 16];
            inner.order = 1;
            let start = if inner.web {
                r#"Start ({"h":424242,"d":true,"a":3})"#
            } else {
                "Start({h:424242,a:3,CrA:true,CoA:true,http:false})"
            };
            let page = inner.page.clone();
            return reply(200, page.unwrap_or(format!("<script>{start}</script>")));
        }
        assert!(request.cookies().contains("session="));
        let answer = inner.answer(&function, &envelope);
        reply(200, answer.to_string())
    }
}

impl Inner {
    fn answer(&mut self, function: &str, envelope: &Value) -> Value {
        let order = crypto::encrypt(self.order.to_string().as_bytes(), &self.key, &self.iv);
        assert_eq!(envelope["no"], crypto::hex(&order), "numéro d'ordre");
        self.order += 2;
        let payload: Value = if self.web {
            envelope["dataSec"].clone()
        } else {
            let sealed = crypto::unhex(envelope["dataSec"].as_str().unwrap()).unwrap();
            let clear = crypto::decrypt(&sealed, &self.key, &self.iv).unwrap();
            let text = crypto::inflate(&clear, crypto::MAX_INFLATED).unwrap();
            let json = crypto::unhex(std::str::from_utf8(&text).unwrap()).unwrap();
            serde_json::from_slice(&json).unwrap()
        };
        let data = payload["data"].clone();
        self.payloads.push((function.to_owned(), payload));
        let answer = match function {
            "FonctionParametres" => {
                let seed = BASE64_STANDARD.decode(data["Uuid"].as_str().unwrap());
                self.iv = crypto::md5(&seed.unwrap());
                json!({"identifiantNav": format!("{MARK}-nav"), "General": self.general})
            }
            "Identification" => {
                self.challenge = format!("défi {}", self.logins);
                let flag = if self.web { json!(0) } else { json!(false) };
                json!({"challenge": self.challenge, "alea": "sel", "modeCompLog": flag})
            }
            "Authentification" => self.authenticate(&data),
            "ParametresUtilisateur" => self.user.clone(),
            "PageInfosPerso" => json!({"securisation": {"mode": i32::from(self.secured)}}),
            "PageEmploiDuTemps" => json!({"ListeCours": self.lessons}),
            "DernieresNotes" => self.grades.clone(),
            other => panic!("fonction inattendue : {other}"),
        };
        let mut section = json!({"data": answer});
        if !self.web {
            let clear = crypto::deflate(section.to_string().as_bytes()).unwrap();
            let sealed = crypto::encrypt(&clear, &self.key, &self.iv);
            section = Value::String(crypto::hex(&sealed).to_uppercase());
        }
        if let Some(key) = self.next_key.take() {
            self.key = key;
        }
        json!({"dataSec": section})
    }

    fn authenticate(&mut self, data: &Value) -> Value {
        self.logins += 1;
        let key = crypto::login_key(&username(), "sel", &self.password);
        let expected = crypto::encrypt(self.challenge.as_bytes(), &key, &self.iv);
        if data["challenge"] != crypto::hex(&expected) {
            return json!({"Acces": 1});
        }
        self.next_key = Some(crypto::md5(&[1, 2, 3]));
        let mut answer = json!({
            "cle": crypto::hex(&crypto::encrypt(b"1,2,3", &key, &self.iv)),
            "actionsDoubleAuth": self.double_auth,
        });
        if !self.web {
            self.password = format!("{MARK}-jeton-{}", self.logins);
            answer["jetonConnexionAppliMobile"] = json!(self.password);
        }
        answer
    }
}

/// Un cours du 2 septembre 2030 ou après, au format de Pronote.
pub fn lesson(id: &str, start: &str, end: Option<&str>, subject: &str) -> Value {
    let mut lesson = json!({
        "N": id, "P": 1, "place": 0, "duree": 1,
        "DateDuCours": {"_T": 7, "V": start},
        "ListeContenus": {"_T": 24, "V": [
            {"G": 16, "L": subject, "N": id},
            {"G": 3, "L": format!("{MARK} Enseignant")},
            {"G": 17, "L": "Salle 1"},
        ]},
    });
    if let Some(end) = end {
        lesson["DateDuCoursFin"] = json!({"_T": 7, "V": end});
    }
    lesson
}

pub fn grade(id: &str, date: &str, subject: &str, note: &str) -> Value {
    json!({
        "N": id,
        "service": {"_T": 24, "V": {"L": subject, "N": id}},
        "date": {"_T": 7, "V": date},
        "note": {"_T": 10, "V": note},
        "bareme": {"_T": 10, "V": "20"},
        "coefficient": 1,
        "commentaire": format!("{MARK} commentaire"),
        "moyenne": {"V": "11,2"},
    })
}
