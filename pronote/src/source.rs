use crate::{
    Address, Error, Secret, Transport, Vault, VaultUnavailable,
    address::read_qr,
    crypto,
    read::{self, Subjects},
    session::{Credentials, Link, Mode, Session},
    vault,
};
use chrono::NaiveDate;
use memora::{
    domain::profile::ProfileId,
    school::{
        Average, Grade, Homework, Lesson, Read, ReadError, Reading, SchoolSource, Subject,
        TeacherAbsence, Test, Unavailable,
    },
};
use std::{
    fmt,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Au-delà, la session est rouverte avant de lire, comme le fait pronotepy.
const IDLE: Duration = Duration::from_secs(600);
/// Écart minimal entre deux connexions, pour ne jamais insister.
const LOGIN_GAP: Duration = Duration::from_secs(60);

/// L'élève déclare avoir l'accord d'un parent. Demandé avant toute première
/// connexion ; à construire seulement après son geste.
#[derive(Clone, Copy, Debug)]
pub struct ParentalConsent(());

impl ParentalConsent {
    pub fn declared_by_student() -> Self {
        Self(())
    }
}

/// Première connexion.
#[derive(Debug)]
pub enum Login {
    /// Contenu du code QR officiel et son code à quatre chiffres. Donne un jeton.
    Qr { content: Secret, pin: Secret },
    /// Compte Pronote, pas ÉduConnect. Le mot de passe sert une fois puis est
    /// oublié. Pronote ne rend pas de jeton : il faudra le saisir de nouveau.
    Password {
        address: Address,
        username: Secret,
        password: Secret,
    },
}

/// Où garder le jeton : « Rester connecté ».
#[derive(Clone)]
pub struct Keep {
    pub vault: Arc<dyn Vault>,
    pub profile: ProfileId,
}

type Clock = Box<dyn Fn() -> Instant + Send + Sync>;

/// Lecture seule de l'espace élève d'un profil.
///
/// Chaque appel est bloquant et les lectures se suivent : les faire hors du fil de
/// l'interface. [`disconnect`](Self::disconnect) n'attend pas la lecture en cours.
pub struct PronoteSource {
    link: Link,
    keep: Option<Keep>,
    /// Tenu pendant chaque écriture du jeton, pour qu'une déconnexion ait le
    /// dernier mot. Vrai tant que le jeton gardé est bon.
    kept: Mutex<bool>,
    state: Mutex<State>,
    clock: Clock,
}

#[derive(Default)]
struct State {
    /// Absents après une connexion par mot de passe.
    credentials: Option<Credentials>,
    session: Option<Session>,
    last_call: Option<Instant>,
    last_login: Option<Instant>,
    blocked_until: Option<Instant>,
    /// Échec qu'un nouvel essai ne résoudra pas.
    failure: Option<Error>,
    subjects: Subjects,
}

/// Ni adresse, ni identifiant, ni matière.
impl fmt::Debug for PronoteSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PronoteSource(…)")
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PronoteSource {
    /// Se connecte tout de suite. Avec `keep`, garde le jeton s'il y en a un ; vérifier
    /// ensuite [`stays_connected`](Self::stays_connected).
    pub fn connect(
        transport: Box<dyn Transport>,
        login: Login,
        _: ParentalConsent,
        keep: Option<Keep>,
    ) -> Result<Self, Error> {
        Self::connect_at(transport, login, keep, Box::new(Instant::now))
    }

    pub(crate) fn connect_at(
        transport: Box<dyn Transport>,
        login: Login,
        keep: Option<Keep>,
        clock: Clock,
    ) -> Result<Self, Error> {
        let (address, username, password, mode) = match login {
            Login::Qr { content, pin } => {
                let (address, username, token) = read_qr(content.expose(), pin.expose())?;
                (address, username, token, Mode::Qr)
            }
            Login::Password {
                address,
                username,
                password,
            } => (address, username, password, Mode::Password),
        };
        let credentials = Credentials {
            address,
            username,
            password,
            device: new_device()?,
            browser: None,
        };
        let source = Self::new(transport, keep, clock);
        source.log_in(&mut lock(&source.state), credentials, mode)?;
        Ok(source)
    }

    /// Reprend le jeton gardé, sans rien envoyer : la connexion attend la première
    /// lecture. `None` s'il n'y en a pas, la connexion est alors à refaire.
    pub fn resume(
        transport: Box<dyn Transport>,
        keep: Keep,
    ) -> Result<Option<Self>, VaultUnavailable> {
        Self::resume_at(transport, keep, Box::new(Instant::now))
    }

    pub(crate) fn resume_at(
        transport: Box<dyn Transport>,
        keep: Keep,
        clock: Clock,
    ) -> Result<Option<Self>, VaultUnavailable> {
        let Some(secret) = keep.vault.load(&keep.profile)? else {
            return Ok(None);
        };
        let Some(credentials) = vault::decode(&secret) else {
            keep.vault.delete(&keep.profile)?;
            return Ok(None);
        };
        let source = Self::new(transport, Some(keep), clock);
        *lock(&source.kept) = true;
        lock(&source.state).credentials = Some(credentials);
        Ok(Some(source))
    }

    fn new(transport: Box<dyn Transport>, keep: Option<Keep>, clock: Clock) -> Self {
        Self {
            link: Link {
                transport,
                closed: AtomicBool::new(false),
            },
            keep,
            kept: Mutex::new(false),
            state: Mutex::default(),
            clock,
        }
    }

    /// Le jeton est-il gardé pour le prochain lancement ? Faux après une connexion par
    /// mot de passe, ou si le stockage sécurisé a refusé.
    pub fn stays_connected(&self) -> bool {
        *lock(&self.kept)
    }

    /// Plus aucune requête ne part, même hors ligne, et le jeton gardé est effacé.
    /// Une requête déjà partie peut se terminer : sa réponse est jetée.
    ///
    /// En cas d'erreur, la source est bien coupée mais le jeton est peut-être encore
    /// dans le stockage : le dire à l'élève et proposer de recommencer.
    pub fn disconnect(&self) -> Result<(), VaultUnavailable> {
        self.link.closed.store(true, Ordering::SeqCst);
        // Une lecture en cours tient l'état : elle l'effacera en finissant.
        if let Ok(mut state) = self.state.try_lock() {
            *state = State::default();
        }
        self.forget_token()
    }

    fn forget_token(&self) -> Result<(), VaultUnavailable> {
        let mut kept = lock(&self.kept);
        *kept = false;
        match &self.keep {
            Some(keep) => keep.vault.delete(&keep.profile),
            None => Ok(()),
        }
    }

    fn keep_token(&self, credentials: &Credentials) {
        let mut kept = lock(&self.kept);
        let Some(keep) = &self.keep else { return };
        if self.link.is_closed() {
            return;
        }
        *kept = keep
            .vault
            .save(&keep.profile, &vault::encode(credentials))
            .is_ok();
        if !*kept {
            // L'ancien jeton ne vaut plus rien. S'il reste, il sera refusé.
            let _ = keep.vault.delete(&keep.profile);
        }
    }

    fn log_in(
        &self,
        state: &mut State,
        mut credentials: Credentials,
        mode: Mode,
    ) -> Result<(), Error> {
        let now = (self.clock)();
        state.session = None;
        state.last_login = Some(now);
        let opened = Session::open(&self.link, &mut credentials, mode, &mut |renewed| {
            self.keep_token(renewed);
        });
        // Même en échec, le jeton a pu être renouvelé.
        if mode != Mode::Password {
            state.credentials = Some(credentials);
        }
        match opened {
            Ok(session) => {
                state.session = Some(session);
                state.last_call = Some(now);
                Ok(())
            }
            Err(error) => {
                match error {
                    // Rien n'est arrivé jusqu'à Pronote : l'élève peut réessayer.
                    Error::Offline => state.last_login = None,
                    Error::Blocked(wait) => state.blocked_until = Some(now + wait),
                    Error::Refused | Error::DoubleAuth | Error::NotStudent => {
                        state.credentials = None;
                        state.failure = Some(error);
                        let _ = self.forget_token();
                    }
                    Error::Format | Error::Redirected => state.failure = Some(error),
                    _ => {}
                }
                Err(error)
            }
        }
    }

    fn log_in_again(&self, state: &mut State) -> Result<(), Error> {
        let credentials = state.credentials.clone().ok_or(Error::SessionLost)?;
        let since = state.last_login.map(|last| (self.clock)() - last);
        if let Some(since) = since.filter(|since| *since < LOGIN_GAP) {
            return Err(Error::TooSoon(LOGIN_GAP - since));
        }
        self.log_in(state, credentials, Mode::Token)
    }

    /// Une session perdue est rouverte une fois, et la lecture rejouée une fois.
    fn attempt<T>(
        &self,
        state: &mut State,
        read: &impl Fn(&Link, &mut Session, &mut Subjects) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if let Some(error) = state.failure {
            return Err(error);
        }
        let now = (self.clock)();
        if let Some(until) = state.blocked_until.filter(|until| *until > now) {
            return Err(Error::Blocked(until - now));
        }
        let idle = state.last_call.is_none_or(|last| now - last > IDLE);
        // Sans jeton, mieux vaut tenter la session inactive que la perdre.
        if state.session.is_none() || (idle && state.credentials.is_some()) {
            self.log_in_again(state)?;
        }
        let mut result = self.once(state, read);
        if result.as_ref().is_err_and(|error| error.is_session_lost()) {
            state.session = None;
            self.log_in_again(state)?;
            result = self.once(state, read);
        }
        if let Err(Error::Blocked(wait)) = result {
            state.blocked_until = Some((self.clock)() + wait);
        }
        result
    }

    fn once<T>(
        &self,
        state: &mut State,
        read: &impl Fn(&Link, &mut Session, &mut Subjects) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let session = state.session.as_mut().ok_or(Error::SessionLost)?;
        let value = read(&self.link, session, &mut state.subjects)?;
        state.last_call = Some((self.clock)());
        Ok(value)
    }

    fn read<T>(
        &self,
        read: impl Fn(&Link, &mut Session, &mut Subjects) -> Result<Option<Vec<T>>, Error>,
    ) -> Read<T> {
        let mut state = lock(&self.state);
        let result = if self.link.is_closed() {
            Err(Error::Disconnected)
        } else {
            self.attempt(&mut state, &read)
        };
        if self.link.is_closed() {
            *state = State::default();
            return Err(ReadError::Unauthorized);
        }
        Ok(match result? {
            Some(items) => Reading::Available(items),
            None => Reading::Unavailable(Unavailable::NotShared),
        })
    }
}

/// UUID version 4.
fn new_device() -> Result<String, Error> {
    let mut bytes = crypto::random::<16>()?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex = crypto::hex(&bytes);
    let parts = [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ];
    Ok(parts.join("-"))
}

fn range(from: &str, to: &str) -> Result<(NaiveDate, NaiveDate), ReadError> {
    let day = |text: &str| text.parse().map_err(|_| ReadError::Incompatible);
    Ok((day(from)?, day(to)?))
}

fn not_supported<T>() -> Read<T> {
    Ok(Reading::Unavailable(Unavailable::NotSupported))
}

impl SchoolSource for PronoteSource {
    /// Celles rencontrées dans les cours et les notes déjà lus, sans requête.
    fn subjects(&self) -> Read<Subject> {
        if self.link.is_closed() {
            return Err(ReadError::Unauthorized);
        }
        let known = &lock(&self.state).subjects;
        let subjects = known.iter().map(|(id, label)| Subject {
            external_id: id.clone(),
            label: label.clone(),
        });
        Ok(Reading::Available(subjects.collect()))
    }

    /// Huit semaines au plus, à partir de la première.
    fn lessons(&self, from: &str, to: &str) -> Read<Lesson> {
        let (from, to) = range(from, to)?;
        self.read(|link, session, subjects| read::lessons(link, session, subjects, from, to))
    }

    /// Celles de la période scolaire courante, dans l'intervalle.
    fn grades(&self, from: &str, to: &str) -> Read<Grade> {
        let (from, to) = range(from, to)?;
        self.read(|link, session, subjects| read::grades(link, session, subjects, from, to))
    }

    fn homework(&self, _: &str, _: &str) -> Read<Homework> {
        not_supported()
    }
    fn tests(&self, _: &str, _: &str) -> Read<Test> {
        not_supported()
    }
    fn averages(&self) -> Read<Average> {
        not_supported()
    }
    fn teacher_absences(&self, _: &str, _: &str) -> Read<TeacherAbsence> {
        not_supported()
    }
}
