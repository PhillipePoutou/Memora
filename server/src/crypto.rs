//! Mots de passe, jetons et empreintes.
use crate::error::Failure;
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tokio::sync::Semaphore;
use unicode_normalization::UnicodeNormalization;

/// Clé des empreintes d'adresses, pour qu'une fuite de la base ne permette pas de les
/// deviner.
pub struct Key([u8; 32]);

impl Key {
    pub fn from_hex(text: &str) -> Option<Self> {
        if text.len() != 64 || !text.is_ascii() {
            return None;
        }
        let mut key = [0; 32];
        for (byte, pair) in key.iter_mut().zip(text.as_bytes().chunks(2)) {
            *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        }
        // La valeur de l'exemple ne protège rien.
        (key != [0; 32]).then_some(Self(key))
    }

    /// `parts` est séparé par un octet absent des textes acceptés.
    pub fn fingerprint(&self, parts: &[&str]) -> Vec<u8> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0).expect("clé de toute taille");
        for part in parts {
            mac.update(part.as_bytes());
            mac.update(&[0]);
        }
        mac.finalize().into_bytes().to_vec()
    }
}

/// Jeton de 256 bits, rendu une seule fois à son titulaire.
pub struct Token(String);

impl Token {
    pub fn random() -> Result<Self, Failure> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| Failure::internal("hasard"))?;
        Ok(Self(bytes.iter().map(|b| format!("{b:02x}")).collect()))
    }
    pub fn hash(&self) -> Vec<u8> {
        token_hash(&self.0)
    }
    pub fn reveal(self) -> String {
        self.0
    }
}

/// Un jeton est tiré au hasard sur 256 bits : une empreinte simple suffit.
pub fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// Argon2id aux réglages par défaut de la bibliothèque (19 Mio, 2 passes), dans un
/// nombre limité de fils pour borner la mémoire.
#[derive(Clone)]
pub struct Passwords {
    slots: Arc<Semaphore>,
    /// Vérifiée quand le compte n'existe pas, pour répondre aussi lentement.
    decoy: Arc<str>,
}

impl Passwords {
    pub fn new(parallel: usize) -> Result<Self, Failure> {
        Ok(Self {
            slots: Arc::new(Semaphore::new(parallel)),
            decoy: hash(&Token::random()?.reveal())?.into(),
        })
    }

    pub async fn hash(&self, password: String) -> Result<String, Failure> {
        self.run(move || hash(&password)).await?
    }

    pub async fn verify(&self, password: String, stored: Option<String>) -> Result<bool, Failure> {
        let decoy = self.decoy.clone();
        self.run(move || {
            let known = stored.is_some();
            let expected = stored.as_deref().unwrap_or(&decoy);
            let expected =
                PasswordHash::new(expected).map_err(|_| Failure::internal("empreinte"))?;
            let same = Argon2::default()
                .verify_password(normalized(&password).as_bytes(), &expected)
                .is_ok();
            Ok(known && same)
        })
        .await?
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        let stopped = |_| Failure::internal("calcul interrompu");
        let permit = self.slots.clone().acquire_owned().await;
        let permit = permit.map_err(|_| Failure::internal("arrêt"))?;
        // La place reste prise jusqu'au bout, même si le client est parti.
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(stopped)
    }
}

fn hash(password: &str) -> Result<String, Failure> {
    let hash = Argon2::default().hash_password(normalized(password).as_bytes());
    Ok(hash
        .map_err(|_| Failure::internal("empreinte"))?
        .to_string())
}

/// Un même accent s'écrit de deux façons selon le système.
fn normalized(password: &str) -> String {
    password.nfc().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn passwords_are_salted_and_checked() {
        let passwords = Passwords::new(1).unwrap();
        let first = passwords.hash("é-phrase-factice".into()).await.unwrap();
        let second = passwords.hash("é-phrase-factice".into()).await.unwrap();
        assert!(first.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert_ne!(first, second);
        for (typed, stored, expected) in [
            ("é-phrase-factice", Some(first.clone()), true),
            ("e\u{301}-phrase-factice", Some(first.clone()), true),
            ("autre-phrase-factice", Some(first), false),
            ("é-phrase-factice", None, false),
        ] {
            assert_eq!(passwords.verify(typed.into(), stored).await, Ok(expected));
        }
    }

    #[test]
    fn the_example_key_is_refused() {
        assert!(Key::from_hex(&"0".repeat(64)).is_none());
        assert!(Key::from_hex("é".repeat(32).as_str()).is_none());
        let key = Key::from_hex(&"0f".repeat(32)).unwrap();
        assert_ne!(key.fingerprint(&["ab", "c"]), key.fingerprint(&["a", "bc"]));
    }
}
