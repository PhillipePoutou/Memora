//! Client réseau contre des réponses écrites d'avance. Données fictives seulement.
use memora::{
    domain::{
        account::RemoteProfileId,
        sync::{Kind, Notice, Operation, Position, Usage},
    },
    usecases::sync::{Remote, RemoteError},
};
use memora_sync::{
    Address, Client, Error, Https, Request, Response, Tokens, Transport, Unreachable, Vault,
};
use std::{cell::RefCell, collections::VecDeque, net::TcpListener};

const ACCOUNT: &str = "0f0f0f0f-0000-4000-8000-00000000000a";

/// Réponses dans l'ordre, et demandes reçues.
#[derive(Default)]
struct Script {
    answers: RefCell<VecDeque<Option<(u16, String)>>>,
    /// Attente jointe aux réponses 429 et 503.
    wait: Option<u32>,
    seen: RefCell<Vec<String>>,
}

impl Script {
    fn new(answers: &[Option<(u16, &str)>]) -> Self {
        let answers = answers
            .iter()
            .map(|a| a.map(|(code, body)| (code, body.to_owned())));
        Self {
            answers: RefCell::new(answers.collect()),
            seen: RefCell::default(),
            wait: None,
        }
    }
    fn seen(&self) -> Vec<String> {
        self.seen.borrow().clone()
    }
}

impl Transport for &Script {
    fn send(&self, request: &Request) -> Result<Response, Unreachable> {
        let path = request.url().rsplit_once("/v1/").unwrap().1.to_owned();
        let line = format!("{} {path}", request.method());
        self.seen.borrow_mut().push(line);
        let answer = self
            .answers
            .borrow_mut()
            .pop_front()
            .expect("demande de trop");
        let (status, body) = answer.ok_or(Unreachable)?;
        Ok(Response {
            status,
            retry_after: self.wait.filter(|_| matches!(status, 429 | 503)),
            body: body.into(),
        })
    }
}

#[derive(Default)]
struct Memory(RefCell<Option<Tokens>>);

impl Vault for Memory {
    fn load(&self) -> Option<Tokens> {
        self.0.borrow().clone()
    }
    fn save(&self, tokens: &Tokens) -> bool {
        *self.0.borrow_mut() = Some(tokens.clone());
        true
    }
    fn forget(&self) {
        *self.0.borrow_mut() = None;
    }
}

fn tokens(name: &str) -> String {
    format!(r#"{{"account_id":"{ACCOUNT}","access_token":"a-{name}","refresh_token":"r-{name}"}}"#)
}

fn profile() -> RemoteProfileId {
    RemoteProfileId::new("0e0e0e0e-0000-4000-8000-000000000001").unwrap()
}

fn position() -> Position {
    Position {
        epoch: "0a".into(),
        cursor: 3,
        whole: true,
    }
}

const EXPIRED: Option<(u16, &str)> = Some((401, r#"{"error":"session_required"}"#));
const PAGE: Option<(u16, &str)> = Some((200, r#"{"objects":[],"next":3,"more":false}"#));

fn open<'a>(script: &'a Script, vault: &'a Memory) -> Client<&'a Memory, &'a Script> {
    let mut client = Client::with(Address::loopback(1), vault, script);
    client
        .log_in("eleve@exemple.test", "ZZSECRET", "Appareil")
        .unwrap();
    client
}

#[test]
fn an_expired_access_is_renewed_once_and_the_request_repeated() {
    let (first, second) = (tokens("1"), tokens("2"));
    let script = Script::new(&[Some((201, &first)), EXPIRED, Some((200, &second)), PAGE]);
    let vault = Memory::default();
    let mut client = open(&script, &vault);
    let page = client
        .remote()
        .unwrap()
        .pull(&profile(), &position())
        .unwrap();
    assert_eq!((page.next, page.more), (3, false));
    let path = format!(
        "profiles/{}/objects?epoch=0a&after=3&whole=true",
        profile().as_str()
    );
    let seen = script.seen();
    assert_eq!(
        seen[1..],
        [
            format!("GET {path}"),
            "POST sessions/refresh".into(),
            format!("GET {path}")
        ]
    );
    assert_eq!(vault.load().unwrap().refresh.as_str(), "r-2");
    assert!(!format!("{:?} {client:?}", vault.load()).contains("r-2"));
}

#[test]
fn a_revoked_session_is_forgotten_and_an_unreachable_service_is_not() {
    let first = tokens("1");
    // Renouvellement sans réponse : les jetons restent, le prochain essai reprend.
    let script = Script::new(&[Some((201, &first)), EXPIRED, None, EXPIRED, EXPIRED]);
    let vault = Memory::default();
    let mut client = open(&script, &vault);
    let mut pull = || {
        let mut remote = client.remote().unwrap();
        remote.pull(&profile(), &position()).unwrap_err()
    };
    assert_eq!(pull(), RemoteError::Offline);
    assert!(vault.load().is_some());
    assert_eq!(pull(), RemoteError::SessionExpired);
    assert!(vault.load().is_none() && client.remote().is_none());
    // Sans session, plus aucune demande.
    let before = script.seen().len();
    assert_eq!(
        client.profiles(),
        Err(Error::Remote(RemoteError::SessionExpired))
    );
    assert_eq!(script.seen().len(), before);
}

#[test]
fn every_failure_has_its_meaning() {
    let cases = [
        (403, "sync_inactive", RemoteError::Inactive),
        (404, "not_found", RemoteError::NotFound),
        (404, "", RemoteError::Refused),
        (409, "epoch_changed", RemoteError::EpochChanged),
        (409, "cursor_expired", RemoteError::CursorExpired),
        (422, "cursor", RemoteError::CursorExpired),
        (422, "consent_version", RemoteError::ConsentOutdated),
        (422, "too_much_data", RemoteError::Full),
        (429, "too_many_attempts", RemoteError::Busy),
        (503, "", RemoteError::Busy),
        // Une redirection n'est pas suivie.
        (302, "", RemoteError::Refused),
    ];
    for (status, code, expected) in cases {
        let (first, body) = (tokens("1"), format!(r#"{{"error":"{code}"}}"#));
        let script = Script::new(&[Some((201, &first)), Some((status, &body))]);
        let vault = Memory::default();
        let mut client = open(&script, &vault);
        let failed = client.remote().unwrap().pull(&profile(), &position());
        assert_eq!(failed, Err(expected), "{status} {code}");
    }
}

/// Limite atteinte : plus aucune demande de synchronisation avant le délai, puis tout
/// reprend. Un retrait d'accord et une déconnexion n'attendent pas.
#[test]
fn a_requested_wait_is_respected() {
    let first = tokens("1");
    let limited = Some((429, r#"{"error":"too_many_attempts"}"#));
    let done = Some((200, "{}"));
    let mut script = Script::new(&[Some((201, &first)), limited, done, PAGE, limited, done]);
    script.wait = Some(1);
    let vault = Memory::default();
    let mut client = open(&script, &vault);
    let mut remote = client.remote().unwrap();
    let pull = Err(RemoteError::Later(1));
    assert_eq!(remote.pull(&profile(), &position()), pull);
    let before = script.seen().len();
    let agree = Notice::Agree {
        usage: Usage::Reviews,
        text: "2026-12".into(),
    };
    assert_eq!(remote.pull(&profile(), &position()), pull);
    assert_eq!(remote.push(&profile(), "0a", &[]).err(), pull.clone().err());
    assert_eq!(remote.state(&profile()).err(), pull.clone().err());
    assert_eq!(remote.rename(&profile(), "Nom").err(), pull.clone().err());
    assert_eq!(remote.notify(&profile(), &agree).err(), pull.clone().err());
    assert_eq!(script.seen().len(), before);
    let withdraw = Notice::Withdraw {
        usage: Usage::Reviews,
        erase: true,
    };
    assert_eq!(remote.notify(&profile(), &withdraw), Ok(()));
    assert_eq!(script.seen().len(), before + 1);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert!(remote.pull(&profile(), &position()).is_ok());
    assert_eq!(remote.pull(&profile(), &position()), pull);
    assert_eq!(client.log_out(), Ok(()));

    // Une autre connexion, peut-être d'un autre compte, n'hérite pas de l'attente.
    let script_b = Script::new(&[Some((201, &first)), PAGE]);
    let mut client = open(&script_b, &vault);
    assert!(
        client
            .remote()
            .unwrap()
            .pull(&profile(), &position())
            .is_ok()
    );

    // Une attente absurde est ramenée à une heure.
    let mut script = Script::new(&[Some((201, &first)), Some((503, ""))]);
    script.wait = Some(u32::MAX);
    let mut client = open(&script, &vault);
    let failed = client.remote().unwrap().pull(&profile(), &position());
    assert_eq!(failed, Err(RemoteError::Later(3600)));
}

#[test]
fn an_unreadable_answer_is_refused() {
    for body in [
        "",
        "[]",
        r#"{"objects":[],"next":2,"more":false}"#,
        r#"{"objects":[],"next":3,"more":true}"#,
        r#"{"objects":[{"kind":"subject"}],"next":4,"more":false}"#,
    ] {
        let first = tokens("1");
        let script = Script::new(&[Some((201, &first)), Some((200, body))]);
        let vault = Memory::default();
        let mut client = open(&script, &vault);
        let read = client.remote().unwrap().pull(&profile(), &position());
        assert_eq!(read, Err(RemoteError::Refused), "{body}");
    }
    let first = tokens("1");
    let unknown = r#"{"results":[{"key":"k","status":"zz","revision":1}]}"#;
    let script = Script::new(&[Some((201, &first)), Some((200, unknown))]);
    let vault = Memory::default();
    let mut client = open(&script, &vault);
    let operation = Operation {
        key: "k".into(),
        kind: Kind::Subject,
        id: "a".into(),
        base: 0,
        content: None,
    };
    let sent = client
        .remote()
        .unwrap()
        .push(&profile(), "0a", &[operation]);
    assert_eq!(sent, Err(RemoteError::Refused));
}

#[test]
fn a_refused_login_opens_nothing_and_logging_out_works_offline() {
    let vault = Memory::default();
    let refused = [
        Some((401, r#"{"error":"invalid_credentials"}"#)),
        Some((429, "{}")),
    ];
    let script = Script::new(&refused);
    let mut client = Client::with(Address::loopback(1), &vault, &script);
    let mut log_in = || client.log_in("eleve@exemple.test", "ZZSECRET", "Appareil");
    assert_eq!(log_in(), Err(Error::Credentials));
    assert_eq!(log_in(), Err(Error::TooManyAttempts));
    assert!(!client.is_open());

    let first = tokens("1");
    let script = Script::new(&[Some((201, &first)), None]);
    let mut client = open(&script, &vault);
    assert_eq!(client.log_out(), Err(Error::Remote(RemoteError::Offline)));
    assert!(!client.is_open() && vault.load().is_none());
}

#[test]
fn plain_http_leaves_only_for_this_machine() {
    // Rien n'écoute : l'échec est une absence de réponse, sans détail.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let vault = Memory::default();
    for address in [
        Address::loopback(port),
        Address::new(&format!("https://127.0.0.1:{port}")).unwrap(),
    ] {
        let mut client = Client::with(address, &vault, Https::new());
        let failed = client.log_in("eleve@exemple.test", "ZZSECRET", "Appareil");
        assert_eq!(failed, Err(Error::Remote(RemoteError::Offline)));
    }
}
