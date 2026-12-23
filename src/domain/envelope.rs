//! Enveloppe chiffrée d'une archive (#42) : le format `age`, par phrase secrète.
//!
//! Toute la cryptographie est celle de la bibliothèque `age`. Le fichier s'ouvre
//! aussi avec l'outil `age` (<https://age-encryption.org>), sans Memora, et rend
//! alors l'archive en clair, octet pour octet.
//!
//! Il s'écrit et se lit par morceaux de 64 Kio, chacun authentifié : un fichier
//! modifié est refusé, et rien n'est gardé entier en mémoire.
use super::backup::{self, Broken, Refusal};
use age::{
    DecryptError, Decryptor, Encryptor, scrypt,
    secrecy::{ExposeSecret, SecretString},
    stream::{StreamReader, StreamWriter},
};
use std::{
    fmt,
    io::{self, Read, Seek, Write},
};
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, Zeroizing};

pub(crate) const MAGIC: &str = "age-encryption.org/";

/// Coût de la dérivation à l'écriture, 2^18 : celui de l'outil `age`. Environ une
/// seconde et 256 Mio. Fixe, et non mesuré sur l'appareil : un ordinateur rapide
/// écrirait sinon un fichier qu'un téléphone n'ouvre pas.
const WORK: u8 = 18;
/// Coût le plus élevé accepté à la lecture : 512 Mio, et deux fois plus de temps. La
/// bibliothèque réserve cette mémoire d'un bloc : en manquer arrêterait le programme.
const MAX_WORK: u8 = 19;
/// Début de fichier lu pour le reconnaître. Un en-tête à phrase secrète tient en
/// moins de 200 octets ; `age` lirait sans borne celui d'un fichier piégé.
pub(crate) const HEAD: u64 = 1024;

/// Caractères demandés à une nouvelle phrase, espaces non compris.
pub const MIN_LENGTH: usize = 12;
/// À montrer avant d'écrire une sauvegarde chiffrée.
pub const WARNING: &str = "Memora n'enregistre pas cette phrase secrète et ne peut pas la \
    retrouver. Si vous l'oubliez, cette sauvegarde devient illisible, définitivement.";

/// Phrase secrète saisie pour ouvrir une sauvegarde. Effacée de la mémoire quand
/// elle n'est plus utile, jamais affichée ni enregistrée.
pub struct Passphrase(SecretString);

impl Passphrase {
    /// Prend la saisie et l'efface. Les accents sont ramenés à leur forme composée :
    /// un même texte ne s'écrit pas pareil selon le système ou le clavier.
    pub fn new(mut text: String) -> Self {
        // Assez grand d'emblée : une chaîne qui grandit laisse sa copie derrière elle.
        let mut composed = Zeroizing::new(String::with_capacity(3 * text.len()));
        composed.extend(text.nfc());
        text.zeroize();
        Self(SecretString::from(composed.as_str()))
    }
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Passphrase(..)")
    }
}

/// Pourquoi une phrase ne protège pas une nouvelle sauvegarde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weakness {
    TooShort,
    /// Retour à la ligne ou tabulation, impossible à saisir dans l'outil `age`.
    ControlCharacter,
}

impl fmt::Display for Weakness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => write!(
                f,
                "la phrase secrète doit compter au moins {MIN_LENGTH} caractères, sans les espaces"
            ),
            Self::ControlCharacter => {
                f.write_str("la phrase secrète doit tenir sur une ligne, sans tabulation")
            }
        }
    }
}

/// Phrase admise pour chiffrer. Seule l'écriture l'exige : un fichier préparé avec
/// l'outil `age` et une phrase plus courte s'ouvre quand même.
#[derive(Debug)]
pub struct NewPassphrase(Passphrase);

impl NewPassphrase {
    pub fn new(text: String) -> Result<Self, Weakness> {
        let phrase = Passphrase::new(text);
        let text = phrase.0.expose_secret();
        if text.chars().any(char::is_control) {
            return Err(Weakness::ControlCharacter);
        }
        if text.chars().filter(|c| !c.is_whitespace()).count() < MIN_LENGTH {
            return Err(Weakness::TooShort);
        }
        Ok(Self(phrase))
    }

    pub(crate) fn as_passphrase(&self) -> &Passphrase {
        &self.0
    }
}

/// Ce qu'annonce le début d'un fichier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Envelope {
    Plain,
    Encrypted,
}

/// Reconnaît un fichier à ses [`HEAD`] premiers octets, ou à tous s'il est plus
/// court. L'en-tête chiffré est entièrement jugé ici, sauf sa clé.
pub(crate) fn recognize(head: &[u8]) -> Result<Envelope, Refusal> {
    if head.starts_with(backup::MAGIC.as_bytes()) {
        return Ok(Envelope::Plain);
    }
    if !head.starts_with(MAGIC.as_bytes()) {
        return Err(Refusal::NotAnArchive);
    }
    match Decryptor::new(head) {
        Ok(found) if found.is_scrypt() => Ok(Envelope::Encrypted),
        // `age` dit aussi « version inconnue » d'un en-tête v1 qu'il n'arrive pas à lire.
        Err(DecryptError::UnknownFormat) if head[MAGIC.len()..].starts_with(b"v1\n") => {
            Err(Refusal::Corrupted)
        }
        Ok(_) | Err(DecryptError::UnknownFormat) => Err(Refusal::UnsupportedEncryption),
        // Trop long pour une phrase secrète : des clés, que Memora n'emploie pas.
        Err(DecryptError::Io(_)) if head.len() as u64 == HEAD => {
            Err(Refusal::UnsupportedEncryption)
        }
        Err(_) => Err(Refusal::Corrupted),
    }
}

/// Lit le début de `input` et le reconnaît.
pub(crate) fn recognize_input(input: &mut (impl Read + Seek)) -> Result<Envelope, Broken> {
    input.rewind()?;
    let mut head = Vec::new();
    input.by_ref().take(HEAD).read_to_end(&mut head)?;
    input.rewind()?;
    Ok(recognize(&head)?)
}

/// Chiffre ce qui s'écrira dans `out`. `finish` est obligatoire : sans lui, le
/// fichier est tronqué et ne s'ouvre pas.
pub(crate) fn seal<W: Write>(out: W, phrase: &NewPassphrase) -> io::Result<StreamWriter<W>> {
    let mut recipient = scrypt::Recipient::new(phrase.0.0.clone());
    recipient.set_work_factor(WORK);
    Encryptor::with_recipients(std::iter::once(&recipient as _))
        .map_err(io::Error::other)?
        .wrap_output(out)
}

/// Déchiffre `input` au fil de la lecture. Les données ne sont jugées qu'ensuite,
/// morceau par morceau.
pub(crate) fn unlock<R: Read + Seek>(
    mut input: R,
    phrase: &Passphrase,
) -> Result<StreamReader<R>, Broken> {
    if recognize_input(&mut input)? == Envelope::Plain {
        return Err(Refusal::UnsupportedEncryption.into());
    }
    let mut identity = scrypt::Identity::new(phrase.0.clone());
    identity.set_max_work_factor(MAX_WORK);
    Decryptor::new(input)
        .and_then(|found| found.decrypt(std::iter::once(&identity as _)))
        .map_err(|error| match error {
            DecryptError::DecryptionFailed => Refusal::WrongPassphrase.into(),
            DecryptError::ExcessiveWork { .. } => Refusal::TooCostly.into(),
            DecryptError::Io(error) => error.into(),
            DecryptError::InvalidHeader | DecryptError::InvalidMac => Refusal::Corrupted.into(),
            _ => Refusal::UnsupportedEncryption.into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const PHRASE: &str = "douze cerises bleues";

    fn sealed(content: &[u8], work: u8) -> Vec<u8> {
        let mut recipient = scrypt::Recipient::new(SecretString::from(PHRASE));
        recipient.set_work_factor(work);
        age::encrypt(&recipient, content).unwrap()
    }

    fn opened(bytes: &[u8]) -> Result<Vec<u8>, Broken> {
        let mut content = Vec::new();
        unlock(Cursor::new(bytes), &Passphrase::new(PHRASE.into()))?.read_to_end(&mut content)?;
        Ok(content)
    }

    fn refused(bytes: &[u8]) -> Refusal {
        match opened(bytes) {
            Err(Broken::Refused(refusal)) => refusal,
            other => panic!("{other:?}"),
        }
    }

    /// Chaque octet compte, en-tête compris. Coût de dérivation réduit.
    #[test]
    fn any_truncation_or_changed_byte_is_refused() {
        let bytes = sealed(b"MEMORA-ARCHIVE 1\n", 2);
        assert_eq!(opened(&bytes).unwrap(), b"MEMORA-ARCHIVE 1\n");
        for length in 0..bytes.len() {
            let expected = if length < MAGIC.len() {
                Refusal::NotAnArchive
            } else {
                Refusal::Corrupted
            };
            assert_eq!(refused(&bytes[..length]), expected, "{length}");
        }
        // Signature, version, genre de clé, clé et son coût, puis tout le reste.
        let find = |text: &[u8]| bytes.windows(text.len()).position(|w| w == text).unwrap();
        let (version, kind, mac) = (MAGIC.len(), find(b"scrypt"), find(b"\n---"));
        for position in 0..bytes.len() {
            for bit in 0..8 {
                let mut damaged = bytes.clone();
                damaged[position] ^= 1 << bit;
                let refusal = refused(&damaged);
                let expected: &[Refusal] = if position < version {
                    &[Refusal::NotAnArchive]
                } else if position < version + 3 {
                    &[Refusal::UnsupportedEncryption, Refusal::Corrupted]
                } else if (kind..kind + 6).contains(&position) {
                    &[Refusal::UnsupportedEncryption, Refusal::Corrupted]
                } else if (kind + 6..mac).contains(&position) {
                    &[Refusal::WrongPassphrase, Refusal::Corrupted]
                } else {
                    &[Refusal::Corrupted]
                };
                assert!(expected.contains(&refusal), "{position} {bit} {refusal:?}");
            }
        }
        assert_eq!(refused(&[&bytes[..], b"\n"].concat()), Refusal::Corrupted);
    }

    #[test]
    fn a_file_too_costly_to_open_is_refused_at_once() {
        let bytes = sealed(b"", 2);
        let header = String::from_utf8_lossy(&bytes[..60]).into_owned();
        let at = header.find(" 2\n").unwrap();
        for work in ["20", "21", "40", "63", "64", "255", "999"] {
            let costly = [&bytes[..at + 1], work.as_bytes(), &bytes[at + 2..]].concat();
            let start = std::time::Instant::now();
            let refusal = refused(&costly);
            let expected = if work == "999" {
                Refusal::Corrupted
            } else {
                Refusal::TooCostly
            };
            assert_eq!(refusal, expected, "{work}");
            assert!(start.elapsed().as_secs() < 2, "{work}");
        }
    }

    #[test]
    fn other_encrypted_files_are_told_apart() {
        let stanza = "-> X25519 AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n\
                      AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n";
        let mac = "--- AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n";
        let file =
            |keys: usize| format!("{MAGIC}v1\n{}{mac}{}", stanza.repeat(keys), "x".repeat(16));
        for keys in [1, 200] {
            assert_eq!(
                refused(file(keys).as_bytes()),
                Refusal::UnsupportedEncryption
            );
        }
        assert_eq!(
            refused(b"age-encryption.org/v2\nabc"),
            Refusal::UnsupportedEncryption
        );
        assert_eq!(refused(b"age-encryption.org/v1\n"), Refusal::Corrupted);
        assert_eq!(refused(b"age-encry"), Refusal::NotAnArchive);
    }

    #[test]
    fn a_new_passphrase_is_long_enough_and_fits_on_a_line() {
        let judged = |text: &str| NewPassphrase::new(text.into()).err();
        assert_eq!(judged(PHRASE), None);
        assert_eq!(judged("abcdefghijkl"), None);
        assert_eq!(judged("abcdefghijk"), Some(Weakness::TooShort));
        assert_eq!(judged("a b c d e f g h"), Some(Weakness::TooShort));
        assert_eq!(judged(&" ".repeat(20)), Some(Weakness::TooShort));
        // Composés, ces accents ne comptent qu'une fois.
        assert_eq!(judged(&"e\u{301}".repeat(6)), Some(Weakness::TooShort));
        assert_eq!(
            judged("douze cerises bleues\n"),
            Some(Weakness::ControlCharacter)
        );
    }

    #[test]
    fn the_same_accents_make_the_same_passphrase() {
        let composed = Passphrase::new("\u{e9}t\u{e9}".into());
        let split = Passphrase::new("e\u{301}te\u{301}".into());
        assert_eq!(composed.0.expose_secret(), split.0.expose_secret());
    }

    #[test]
    fn a_passphrase_is_never_shown() {
        assert_eq!(
            format!("{:?}", NewPassphrase::new(PHRASE.into()).unwrap()),
            "NewPassphrase(Passphrase(..))"
        );
    }
}
