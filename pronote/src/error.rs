use memora::school::ReadError;
use std::{fmt, time::Duration};

/// Aucune variante ne transporte de texte : ni saisie, ni adresse, ni réponse du
/// serveur ne peut finir dans un message ou un journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Adresse ou code d'établissement non pris en charge.
    Address,
    /// Espace parent, enseignant ou autre : seul l'espace élève est lu.
    NotStudent,
    /// Code QR illisible, expiré, ou code à quatre chiffres faux.
    Qr,
    /// Identifiant, mot de passe ou jeton refusé.
    Refused,
    /// Vérification supplémentaire demandée. Elle n'est jamais contournée.
    DoubleAuth,
    /// Trop d'essais : Pronote refuse les connexions pendant ce temps.
    Blocked(Duration),
    /// Connexion trop proche de la précédente.
    TooSoon(Duration),
    /// Réseau absent, délai dépassé ou certificat refusé.
    Offline,
    /// Statut HTTP inattendu.
    Http(u16),
    /// Pronote renvoie vers un autre site, sans doute un ENT. Jamais suivi.
    Redirected,
    /// Erreur numérotée de Pronote.
    Server(i64),
    /// Réponse illisible ou démesurée.
    Format,
    /// Réponse bien reçue, mais d'une forme inconnue : la session reste bonne.
    Content,
    /// Plus de session, et aucun jeton pour en rouvrir une.
    SessionLost,
    /// Source déconnectée par l'élève.
    Disconnected,
}

impl Error {
    /// La session est sans doute perdue. La liste des codes d'expiration n'est pas
    /// connue : toute réponse anormale en fait partie.
    pub(crate) fn is_session_lost(self) -> bool {
        match self {
            Self::Server(_) | Self::Format | Self::Redirected => true,
            Self::Http(status) => !is_outage(status),
            _ => false,
        }
    }
}

fn is_outage(status: u16) -> bool {
    status == 429 || status >= 500
}

impl From<Error> for ReadError {
    fn from(error: Error) -> Self {
        match error {
            Error::Blocked(wait) | Error::TooSoon(wait) => Self::Transient {
                retry_after: Some(wait),
            },
            Error::Offline => Self::Transient { retry_after: None },
            Error::Http(status) if is_outage(status) => Self::Transient { retry_after: None },
            Error::Http(_) | Error::Server(_) | Error::Format | Error::Content => {
                Self::Incompatible
            }
            Error::Address
            | Error::NotStudent
            | Error::Qr
            | Error::Refused
            | Error::DoubleAuth
            | Error::Redirected
            | Error::SessionLost
            | Error::Disconnected => Self::Unauthorized,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Address => "Adresse Pronote non prise en charge.",
            Self::NotStudent => "Seul l’espace élève peut être lu.",
            Self::Qr => "Code QR expiré ou code à quatre chiffres incorrect.",
            Self::Refused => "Pronote a refusé la connexion.",
            Self::DoubleAuth => "Pronote demande une vérification supplémentaire.",
            Self::Blocked(_) => "Pronote bloque les connexions après trop d’essais.",
            Self::TooSoon(_) => "Connexion trop proche de la précédente.",
            Self::Offline => "Pronote est injoignable.",
            Self::Http(_) => "Pronote a répondu par une erreur.",
            Self::Redirected => "Cet établissement passe par un autre site pour se connecter.",
            Self::Server(_) => "Pronote a refusé la demande.",
            Self::Format | Self::Content => "Réponse de Pronote non comprise.",
            Self::SessionLost => "Session terminée : reconnexion nécessaire.",
            Self::Disconnected => "Pronote est déconnecté.",
        })
    }
}

impl std::error::Error for Error {}
