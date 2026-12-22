/// État de la session du compte distant facultatif.
///
/// Il ne conditionne que les services distants. Aucun cas d'usage local ne le
/// demande : une session expirée laisse l'élève réviser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    /// Aucun compte rattaché.
    LocalOnly,
    Connected,
    /// Proposer de se reconnecter, sans fermer le profil.
    Expired,
}

impl SessionStatus {
    /// `expires_utc` est absent sans compte. La session est expirée dès cet instant.
    pub fn at(expires_utc: Option<i64>, now_utc: i64) -> Self {
        match expires_utc {
            None => Self::LocalOnly,
            Some(end) if now_utc < end => Self::Connected,
            Some(_) => Self::Expired,
        }
    }

    pub fn allows_remote(self) -> bool {
        self == Self::Connected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_current_session_reaches_remote_services() {
        for (expires, status) in [
            (None, SessionStatus::LocalOnly),
            (Some(101), SessionStatus::Connected),
            (Some(100), SessionStatus::Expired),
        ] {
            assert_eq!(SessionStatus::at(expires, 100), status);
            assert_eq!(status.allows_remote(), status == SessionStatus::Connected);
        }
    }
}
