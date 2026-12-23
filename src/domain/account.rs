//! Rattachement facultatif d'un profil local à un compte distant.

/// Identifiant rendu par le service, sous sa forme usuelle (UUID en minuscules).
fn canonical(text: &str) -> Option<String> {
    let valid = text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        });
    valid.then(|| text.to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccountId(String);

impl AccountId {
    pub fn new(text: &str) -> Option<Self> {
        canonical(text).map(Self)
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Profil tel que le service le désigne, distinct de l'identifiant local.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RemoteProfileId(String);

impl RemoteProfileId {
    pub fn new(text: &str) -> Option<Self> {
        canonical(text).map(Self)
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    LocalOnly,
    /// Accord donné, réponse du service pas encore reçue. Il a pu créer le profil : la
    /// clé permet de l'y retrouver pour l'effacer avant d'abandonner.
    Pending {
        account: AccountId,
        request_key: String,
    },
    Attached {
        account: AccountId,
        remote: RemoteProfileId,
    },
}

/// Ce que le rattachement laisse sur l'appareil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Establishment,
    Teachers,
    Timetable,
    Level,
    Preferences,
    /// Matières, cours, J, notes et supports. Leur envoi relève de la synchronisation
    /// (#44) et de son propre accord.
    Learning,
}

impl Kept {
    pub const ALL: [Self; 6] = [
        Self::Establishment,
        Self::Teachers,
        Self::Timetable,
        Self::Level,
        Self::Preferences,
        Self::Learning,
    ];
}

/// À montrer avant tout envoi. L'obtenir n'écrit rien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachPreview {
    /// Version montrée, à redonner avec l'accord.
    pub version: i64,
    /// Seule donnée qui partira.
    pub name: String,
    pub kept: [Kept; 6],
}

/// Tout ce que le client envoie au service, et rien d'autre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachRequest {
    pub request_key: String,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_service_identifier_is_accepted() {
        let id = "0f0f0f0f-0000-4000-8000-00000000000a";
        assert_eq!(AccountId::new(id).unwrap().as_str(), id);
        for refused in [
            "",
            "a",
            &id.to_uppercase(),
            &id.replace('-', "0"),
            &format!("{id} "),
        ] {
            assert_eq!(RemoteProfileId::new(refused), None);
        }
    }
}
