//! Jetons d'une session. Leur place est dans le stockage sécurisé du système, jamais dans
//! la base ni dans l'archive (docs/serveur.md).
use memora::domain::account::AccountId;
use serde::Deserialize;
use std::fmt;
use zeroize::Zeroizing;

#[derive(Clone, PartialEq, Eq)]
pub struct Tokens {
    pub account: AccountId,
    pub access: Zeroizing<String>,
    pub refresh: Zeroizing<String>,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Tokens(…)")
    }
}

#[derive(Deserialize)]
struct Received {
    account_id: String,
    access_token: String,
    refresh_token: String,
}

impl Tokens {
    pub(crate) fn read(body: &[u8]) -> Option<Self> {
        let received: Received = serde_json::from_slice(body).ok()?;
        // Le jeton entre dans un en-tête : rien d'autre qu'un mot simple.
        let word = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_graphic());
        let access = Zeroizing::new(received.access_token);
        let refresh = Zeroizing::new(received.refresh_token);
        (word(&access) && word(&refresh)).then_some(())?;
        Some(Self {
            account: AccountId::new(&received.account_id)?,
            access,
            refresh,
        })
    }
}

/// Garde les jetons d'un renouvellement à l'autre. Une seule session à la fois.
pub trait Vault {
    fn load(&self) -> Option<Tokens>;
    /// `false` si le système refuse de les garder : la session n'est pas ouverte.
    fn save(&self, tokens: &Tokens) -> bool;
    /// Session fermée ou révoquée.
    fn forget(&self);
}

impl<V: Vault + ?Sized> Vault for &V {
    fn load(&self) -> Option<Tokens> {
        (**self).load()
    }
    fn save(&self, tokens: &Tokens) -> bool {
        (**self).save(tokens)
    }
    fn forget(&self) {
        (**self).forget();
    }
}
