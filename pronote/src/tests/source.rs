use super::server::{Failure, HOST, MARK, PIN, Server, grade, lesson, username};
use crate::{
    Error, Keep, Login, MemoryVault, ParentalConsent, PronoteSource, Request, Response, Secret,
    Throttle, Transport, Vault, VaultUnavailable,
};
use memora::{
    domain::profile::ProfileId,
    school::{ReadError, SchoolSource},
};
use serde_json::json;
use std::{
    fmt::Debug,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const FROM: &str = "2030-09-02";
const TO: &str = "2030-09-08";
const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

/// Horloge avancée à la main.
#[derive(Clone)]
pub struct Time(Arc<Mutex<Instant>>);

impl Time {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }
    pub fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
    pub fn clock(&self) -> Box<dyn Fn() -> Instant + Send + Sync> {
        let time = self.clone();
        Box::new(move || *time.0.lock().unwrap())
    }
}

fn keep(vault: &Arc<MemoryVault>, profile: &str) -> Option<Keep> {
    Some(Keep {
        vault: vault.clone(),
        profile: ProfileId::new(profile),
        stay_connected: true,
    })
}

fn stored(vault: &MemoryVault, profile: &str) -> Option<String> {
    let secret = vault.load(&ProfileId::new(profile)).unwrap();
    secret.map(|s| s.expose().to_owned())
}

/// Résultat d'une lecture sans son contenu.
fn outcome(source: &PronoteSource) -> Result<(), ReadError> {
    source.lessons(FROM, TO).map(drop)
}

fn wait(by: Duration) -> Result<(), ReadError> {
    Err(ReadError::Transient {
        retry_after: Some(by),
    })
}

#[test]
fn a_qr_code_opens_a_session_and_keeps_only_the_renewed_token() {
    let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
    let first = server.inner().password.clone();
    let source = server.connect(&Time::new(), keep(&vault, "a")).unwrap();
    assert!(source.stays_connected());
    let kept = stored(&vault, "a").unwrap();
    assert!(kept.contains(&server.inner().password) && !kept.contains(&first));
    assert_eq!(outcome(&source), Ok(()));
    let calls = [
        "GET",
        "FonctionParametres",
        "Identification",
        "Authentification",
        "ParametresUtilisateur",
        "PageInfosPerso",
        "PageEmploiDuTemps",
    ];
    assert_eq!(server.inner().calls, calls);
}

#[test]
fn a_secured_account_logs_in_again_with_the_token() {
    let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
    server.inner().secured = true;
    let source = server.connect(&Time::new(), keep(&vault, "a")).unwrap();
    assert_eq!(server.inner().logins, 2);
    let token = server.inner().password.clone();
    assert!(stored(&vault, "a").unwrap().contains(&token));
    assert_eq!(outcome(&source), Ok(()));
}

#[test]
fn a_password_is_never_kept() {
    let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
    server.inner().password = format!("{MARK}-mot-de-passe");
    let time = Time::new();
    let login = server.password();
    let source = PronoteSource::connect_at(
        server.transport(),
        Arc::default(),
        login,
        keep(&vault, "a").unwrap(),
        time.clock(),
    );
    let source = source.unwrap();
    assert!(!source.stays_connected());
    assert_eq!(stored(&vault, "a"), None);
    assert!(server.inner().urls[0].ends_with("/pronote/eleve.html?login=true"));
    time.advance(HOUR);
    assert_eq!(outcome(&source), Ok(()), "session encore bonne");
    // Session perdue : sans mot de passe, seule une nouvelle saisie peut la rouvrir.
    for _ in 0..2 {
        server.fail("PageEmploiDuTemps", Failure::Code(8));
        assert_eq!(outcome(&source), Err(ReadError::Unauthorized));
    }
    assert_eq!(server.inner().logins, 1);
}

#[test]
fn a_kept_token_reopens_without_asking() {
    let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
    drop(server.connect(&Time::new(), keep(&vault, "a")).unwrap());
    let calls = server.inner().calls.len();
    let resume = |profile| {
        let time = Time::new();
        PronoteSource::resume_at(
            server.transport(),
            Arc::default(),
            // Sans effet ici : le jeton renouvelé doit rester gardé.
            Keep {
                stay_connected: false,
                ..keep(&vault, profile).unwrap()
            },
            time.clock(),
        )
        .unwrap()
    };
    let source = resume("a").unwrap();
    assert_eq!(server.inner().calls.len(), calls, "rien avant une lecture");
    assert_eq!(outcome(&source), Ok(()));
    assert!(source.stays_connected());
    let token = server.inner().password.clone();
    assert!(stored(&vault, "a").unwrap().contains(&token));
    // Un autre profil ne voit rien.
    assert!(resume("b").is_none());
}

#[test]
fn an_unreadable_secret_is_dropped() {
    let vault = Arc::new(MemoryVault::default());
    let profile = ProfileId::new("a");
    for content in [
        "",
        "{}",
        r#"{"version":2}"#,
        r#"{"version":1,"adresse":"https://exemple.org"}"#,
    ] {
        vault.save(&profile, &Secret::new(content)).unwrap();
        let resumed = PronoteSource::resume(
            Server::new().transport(),
            Arc::default(),
            keep(&vault, "a").unwrap(),
        );
        assert!(resumed.unwrap().is_none());
        assert_eq!(stored(&vault, "a"), None);
    }
}

#[test]
fn an_idle_session_is_reopened_before_reading() {
    let (server, time) = (Server::new(), Time::new());
    let source = server.connect(&time, None).unwrap();
    time.advance(9 * MINUTE);
    assert_eq!(outcome(&source), Ok(()));
    assert_eq!(server.inner().logins, 1);
    time.advance(11 * MINUTE);
    assert_eq!(outcome(&source), Ok(()));
    assert_eq!(server.inner().logins, 2);
}

#[test]
fn a_lost_session_is_reopened_once_and_the_read_replayed_once() {
    for failure in [
        Failure::Code(8),
        Failure::Code(10),
        Failure::Html,
        Failure::Status(403),
    ] {
        let (server, time) = (Server::new(), Time::new());
        let source = server.connect(&time, None).unwrap();
        time.advance(5 * MINUTE);
        server.fail("PageEmploiDuTemps", failure);
        assert_eq!(outcome(&source), Ok(()));
        assert_eq!(server.inner().logins, 2);

        time.advance(5 * MINUTE);
        server.fail("PageEmploiDuTemps", failure);
        server.fail("PageEmploiDuTemps", failure);
        assert_eq!(outcome(&source), Err(ReadError::Incompatible));
        assert_eq!(server.inner().logins, 3);
        assert_eq!(server.count("PageEmploiDuTemps"), 4);
    }
}

#[test]
fn logins_are_never_close_together() {
    let (server, time) = (Server::new(), Time::new());
    let source = server.connect(&time, None).unwrap();
    server.fail("PageEmploiDuTemps", Failure::Code(8));
    // Session neuve : l'erreur ne vient pas d'une expiration.
    time.advance(Duration::from_secs(20));
    assert_eq!(outcome(&source), Err(ReadError::Incompatible));
    assert_eq!(server.inner().logins, 1);
    // Sauf si une requête s'est perdue entre-temps.
    server.fail("PageEmploiDuTemps", Failure::Offline);
    server.fail("PageEmploiDuTemps", Failure::Code(8));
    assert!(outcome(&source).is_err());
    assert_eq!(outcome(&source), wait(Duration::from_secs(40)));
    time.advance(Duration::from_secs(40));
    assert_eq!(outcome(&source), Ok(()));
}

#[test]
fn a_read_that_always_fails_does_not_log_in_again_and_again() {
    let (server, time) = (Server::new(), Time::new());
    let source = server.connect(&time, None).unwrap();
    time.advance(5 * MINUTE);
    for _ in 0..8 {
        server.fail("PageEmploiDuTemps", Failure::Code(7));
        server.fail("PageEmploiDuTemps", Failure::Code(7));
        assert_eq!(outcome(&source), Err(ReadError::Incompatible));
        server.inner().failures.clear();
        // Les autres lectures restent possibles.
        assert!(source.grades(FROM, TO).is_ok());
        time.advance(MINUTE);
    }
    assert_eq!(server.inner().logins, 2);
}

#[test]
fn a_maintenance_page_pauses_logins_for_an_hour_only() {
    let (server, time) = (Server::new(), Time::new());
    let source = server.connect(&time, None).unwrap();
    time.advance(HOUR);
    server.fail("GET", Failure::Html);
    assert_eq!(outcome(&source), Err(ReadError::Incompatible));
    let calls = server.inner().calls.len();
    time.advance(59 * MINUTE);
    assert_eq!(outcome(&source), Err(ReadError::Incompatible));
    assert_eq!(server.inner().calls.len(), calls);
    time.advance(MINUTE);
    assert_eq!(outcome(&source), Ok(()));
}

#[test]
fn too_many_attempts_stop_everything_for_an_hour() {
    let (server, time) = (Server::new(), Time::new());
    let source = server.connect(&time, None).unwrap();
    time.advance(5 * MINUTE);
    server.fail("PageEmploiDuTemps", Failure::Code(25));
    assert_eq!(outcome(&source), wait(HOUR));
    let calls = server.inner().calls.len();
    time.advance(59 * MINUTE);
    assert_eq!(outcome(&source), wait(MINUTE));
    assert_eq!(source.grades(FROM, TO).map(drop), wait(MINUTE));
    assert_eq!(server.inner().calls.len(), calls);
    time.advance(MINUTE);
    assert_eq!(outcome(&source), Ok(()));

    // À la connexion aussi, et une nouvelle connexion ne contourne pas l'attente.
    let shared = Arc::new(Throttle::default());
    let connect = |wait| {
        let blocked = server.connect_with(shared.clone(), &time, None);
        assert_eq!(blocked.err(), Some(Error::Blocked(wait)));
    };
    server.fail("Authentification", Failure::Code(25));
    connect(HOUR);
    let calls = server.inner().calls.len();
    time.advance(MINUTE);
    connect(59 * MINUTE);
    assert_eq!(server.inner().calls.len(), calls);
    // Page servie à une adresse IP suspendue.
    server.inner().page = Some("<p>Votre adresse IP est provisoirement suspendue</p>".into());
    assert_eq!(
        server.connect(&time, None).err(),
        Some(Error::Blocked(HOUR))
    );
}

#[test]
fn an_outage_changes_nothing_and_can_be_retried() {
    let (server, time, vault) = (Server::new(), Time::new(), Arc::new(MemoryVault::default()));
    let source = server.connect(&time, keep(&vault, "a")).unwrap();
    let kept = stored(&vault, "a");
    let again = Err(ReadError::Transient { retry_after: None });
    for failure in [Failure::Offline, Failure::Status(503), Failure::Status(429)] {
        server.fail("PageEmploiDuTemps", failure);
        assert_eq!(outcome(&source), again);
    }
    assert_eq!(stored(&vault, "a"), kept);
    // Coupure pendant une reconnexion : réessai immédiat permis.
    time.advance(HOUR);
    server.fail("GET", Failure::Offline);
    assert_eq!(outcome(&source), again);
}

#[test]
fn the_token_is_kept_even_if_the_login_breaks_right_after() {
    let (server, time, vault) = (Server::new(), Time::new(), Arc::new(MemoryVault::default()));
    let source = server.connect(&time, keep(&vault, "a")).unwrap();
    time.advance(HOUR);
    server.fail("ParametresUtilisateur", Failure::Offline);
    assert!(outcome(&source).is_err());
    let token = server.inner().password.clone();
    assert!(stored(&vault, "a").unwrap().contains(&token));
    // Un essai est bien parti : attendre avant le suivant.
    assert_eq!(outcome(&source), wait(MINUTE));
    time.advance(MINUTE);
    assert_eq!(outcome(&source), Ok(()));
}

#[test]
fn a_failed_first_connection_leaves_no_new_token() {
    for function in ["ParametresUtilisateur", "PageInfosPerso"] {
        let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
        server.fail(function, Failure::Status(503));
        let failed = server.connect(&Time::new(), keep(&vault, "a"));
        assert_eq!(failed.err(), Some(Error::Http(503)));
        assert_eq!(stored(&vault, "a"), None);
    }
    // Sans avoir atteint Pronote, un ancien jeton n'est pas perdu.
    let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
    drop(server.connect(&Time::new(), keep(&vault, "a")).unwrap());
    server.fail("GET", Failure::Offline);
    assert!(server.connect(&Time::new(), keep(&vault, "a")).is_err());
    assert!(stored(&vault, "a").is_some());
}

/// Pronote refuse sans clé, ou par l'erreur 23.
#[test]
fn a_refused_token_is_forgotten_and_not_tried_again() {
    refuse_token(|server| server.inner().password = "révoqué".into());
    refuse_token(|server| server.fail("Authentification", Failure::Code(23)));
}

fn refuse_token(refuse: impl Fn(&Server)) {
    let (server, time, vault) = (Server::new(), Time::new(), Arc::new(MemoryVault::default()));
    let source = server.connect(&time, keep(&vault, "a")).unwrap();
    refuse(&server);
    time.advance(HOUR);
    assert_eq!(outcome(&source), Err(ReadError::Unauthorized));
    assert_eq!(stored(&vault, "a"), None);
    assert!(!source.stays_connected());
    let calls = server.inner().calls.len();
    time.advance(HOUR);
    assert_eq!(outcome(&source), Err(ReadError::Unauthorized));
    assert_eq!(server.inner().calls.len(), calls);
}

#[test]
fn double_authentication_is_reported_and_never_bypassed() {
    for actions in [
        json!({"V": "[3]"}),
        json!({"V": "[1,5]"}),
        json!({"V": "x"}),
        json!([3]),
    ] {
        let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
        server.inner().double_auth = actions;
        let refused = server.connect(&Time::new(), keep(&vault, "a"));
        assert_eq!(refused.err(), Some(Error::DoubleAuth));
        assert_eq!(stored(&vault, "a"), None);
        assert_eq!(server.count("ParametresUtilisateur"), 0);
    }
    let server = Server::new();
    server.inner().double_auth = json!({"V": "[]"});
    assert!(server.connect(&Time::new(), None).is_ok());
}

#[test]
fn other_spaces_and_other_sites_are_refused() {
    let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
    server.inner().user["ressource"]["listeRessources"] = json!([{"N": "enfant"}]);
    let parent = server.connect(&Time::new(), keep(&vault, "a"));
    assert_eq!(parent.err(), Some(Error::NotStudent));
    assert_eq!(stored(&vault, "a"), None);

    let server = Server::new();
    server.fail("GET", Failure::Status(302));
    assert_eq!(
        server.connect(&Time::new(), None).err(),
        Some(Error::Redirected)
    );
    assert_eq!(server.inner().calls, ["GET"], "redirection non suivie");
}

#[test]
fn after_disconnecting_nothing_leaves() {
    let (server, time, vault) = (Server::new(), Time::new(), Arc::new(MemoryVault::default()));
    let source = server.connect(&time, keep(&vault, "a")).unwrap();
    let other = server.connect(&time, keep(&vault, "b")).unwrap();
    assert_eq!(source.disconnect(), Ok(()));
    let calls = server.inner().calls.len();
    for _ in 0..3 {
        time.advance(HOUR);
        assert_eq!(outcome(&source), Err(ReadError::Unauthorized));
        assert!(source.grades(FROM, TO).is_err() && source.subjects().is_err());
    }
    assert_eq!(server.inner().calls.len(), calls);
    assert_eq!(stored(&vault, "a"), None);
    let resumed = PronoteSource::resume(
        server.transport(),
        Arc::default(),
        keep(&vault, "a").unwrap(),
    );
    assert!(resumed.unwrap().is_none());
    assert!(stored(&vault, "b").is_some() && other.stays_connected());
}

/// Retient une requête jusqu'au signal du test.
struct Slow {
    server: Server,
    function: &'static str,
    reached: mpsc::SyncSender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl Transport for Slow {
    fn send(&self, request: &Request) -> Result<Response, Error> {
        let answer = self.server.send(request);
        if self.server.inner().calls.last().unwrap() == self.function {
            self.reached.send(()).unwrap();
            self.release.lock().unwrap().recv().unwrap();
        }
        answer
    }
}

/// La réponse porte déjà un nouveau jeton quand l'élève se déconnecte.
#[test]
fn disconnecting_during_a_login_leaves_no_token() {
    let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
    drop(server.connect(&Time::new(), keep(&vault, "a")).unwrap());
    let (reached, arrived) = mpsc::sync_channel(0);
    let (free, release) = mpsc::sync_channel(1);
    let slow = Slow {
        server: server.clone(),
        function: "Authentification",
        reached,
        release: Mutex::new(release),
    };
    let source = PronoteSource::resume(Box::new(slow), Arc::default(), keep(&vault, "a").unwrap());
    let source = source.unwrap().unwrap();
    std::thread::scope(|threads| {
        let reading = threads.spawn(|| outcome(&source));
        arrived.recv().unwrap();
        assert_eq!(source.disconnect(), Ok(()), "sans attendre la lecture");
        free.send(()).unwrap();
        assert_eq!(reading.join().unwrap(), Err(ReadError::Unauthorized));
    });
    assert_eq!(stored(&vault, "a"), None);
    assert_eq!(server.inner().calls.last().unwrap(), "Authentification");
}

struct BrokenVault;

impl Vault for BrokenVault {
    fn load(&self, _: &ProfileId) -> Result<Option<Secret>, VaultUnavailable> {
        Err(VaultUnavailable)
    }
    fn save(&self, _: &ProfileId, _: &Secret) -> Result<(), VaultUnavailable> {
        Err(VaultUnavailable)
    }
    fn delete(&self, _: &ProfileId) -> Result<(), VaultUnavailable> {
        Err(VaultUnavailable)
    }
}

#[test]
fn without_secure_storage_the_session_works_but_is_not_kept() {
    let (server, time) = (Server::new(), Time::new());
    let keep = Keep {
        vault: Arc::new(BrokenVault),
        profile: ProfileId::new("a"),
        stay_connected: true,
    };
    let source = server.connect(&time, Some(keep.clone())).unwrap();
    assert!(!source.stays_connected());
    assert_eq!(outcome(&source), Ok(()));
    assert!(PronoteSource::resume(server.transport(), Arc::default(), keep).is_err());
    // La source est coupée même si l'effacement échoue, et l'échec se voit.
    assert_eq!(source.disconnect(), Err(VaultUnavailable));
    assert_eq!(outcome(&source), Err(ReadError::Unauthorized));
}

/// P2 : tout ce qui est secret ou personnel porte `MARK`.
#[test]
fn nothing_secret_is_printed() {
    fn silent(value: impl Debug) {
        let text = format!("{value:?}").to_uppercase();
        assert!(!text.contains(MARK) && !text.contains(PIN), "{text}");
    }
    assert!(HOST.to_uppercase().contains(MARK) && username().contains(MARK));
    let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
    silent(server.qr());
    silent(server.password());
    let end = Some("02/09/2030 09:00:00");
    server.inner().lessons = json!([lesson("1", "02/09/2030 08:00:00", end, "Maths")]);
    server.inner().grades = json!({"listeDevoirs": [grade("1", "03/09/2030", "Maths", "12")]});
    let source = server.connect(&Time::new(), keep(&vault, "a")).unwrap();
    silent(&source);
    silent(vault.load(&ProfileId::new("a")).unwrap().unwrap());
    // Ni nom d'élève, d'enseignant, ni commentaire dans ce qui est lu.
    silent(source.lessons(FROM, TO));
    silent(source.grades(FROM, TO));
    silent(source.subjects());
    for failure in [Failure::Html, Failure::Code(8), Failure::Status(500)] {
        server.fail("GET", failure);
        let error = server.connect(&Time::new(), None).unwrap_err();
        silent(error);
        assert!(!error.to_string().contains(MARK));
    }
    let consent = ParentalConsent::declared_by_student();
    let login = Login::Qr {
        content: Secret::new(MARK),
        pin: Secret::new(PIN),
    };
    silent(
        PronoteSource::connect(
            server.transport(),
            Arc::default(),
            login,
            consent,
            keep(&vault, "a").unwrap(),
        )
        .unwrap_err(),
    );
}

/// Sinon un élève déconnecté, ou un autre compte, serait reconnecté au lancement.
#[test]
fn a_new_connection_never_leaves_the_previous_token() {
    let choice = |vault: &Arc<MemoryVault>, stay_connected| Keep {
        stay_connected,
        ..keep(vault, "a").unwrap()
    };
    for by_password in [false, true] {
        let (server, vault) = (Server::new(), Arc::new(MemoryVault::default()));
        drop(server.connect(&Time::new(), keep(&vault, "a")).unwrap());
        assert!(stored(&vault, "a").is_some());
        let login = match by_password {
            true => server.password(),
            false => server.qr(),
        };
        let source = PronoteSource::connect_at(
            server.transport(),
            Arc::default(),
            login,
            choice(&vault, by_password),
            Time::new().clock(),
        );
        assert!(!source.unwrap().stays_connected());
        assert_eq!(stored(&vault, "a"), None);
    }
}

/// Une lecture qui échoue toujours n'empêche pas les autres après une pause.
#[test]
fn a_failing_read_does_not_block_the_others_when_idle() {
    let (server, time) = (Server::new(), Time::new());
    let source = server.connect(&time, None).unwrap();
    time.advance(5 * MINUTE);
    server.fail("PageEmploiDuTemps", Failure::Code(7));
    server.fail("PageEmploiDuTemps", Failure::Code(7));
    assert_eq!(outcome(&source), Err(ReadError::Incompatible));
    for _ in 0..3 {
        time.advance(11 * MINUTE);
        assert!(source.grades(FROM, TO).is_ok());
    }
}
