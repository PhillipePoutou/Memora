//! Lecture de `Start({...})` dans la page de connexion, sans exécuter de script.
use crate::Error;

/// Bornes de la recherche : la page peut être hostile, et longue.
const MAX_ATTRIBUTES: usize = 4096;
const MAX_TRIES: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Start {
    /// Genre d'espace.
    pub space: i64,
    pub session: i64,
    pub encrypted: bool,
    pub compressed: bool,
    /// La page demande RSA pour le premier vecteur.
    pub rsa: bool,
}

pub(crate) fn start(html: &str) -> Result<Start, Error> {
    html.match_indices("Start")
        .filter(|(at, _)| {
            // `Restart(` n'est pas `Start(`.
            !html[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '_')
        })
        .take(MAX_TRIES)
        .find_map(|(at, word)| {
            let after = &html[at + word.len()..];
            attributes(&after[..after.floor_char_boundary(MAX_ATTRIBUTES)])
        })
        .ok_or(Error::Format)
}

fn attributes(after: &str) -> Option<Start> {
    let body = after.trim_start().strip_prefix('(')?;
    let body = body.trim_start().strip_prefix('{')?;
    let mut start = Start {
        space: -1,
        session: -1,
        encrypted: false,
        compressed: false,
        rsa: false,
    };
    let mut rest = body;
    loop {
        let (name, tail) = token(rest)?;
        let (value, tail) = token(tail.trim_start().strip_prefix(':')?)?;
        // Un vrai booléen : la chaîne "false" ne doit pas valoir vrai.
        let flag = value.eq_ignore_ascii_case("true");
        match name {
            "a" => start.space = value.parse().ok()?,
            "h" => start.session = value.parse().ok()?,
            "CrA" => start.encrypted = flag,
            "CoA" => start.compressed = flag,
            "http" => start.rsa = flag,
            _ => {}
        }
        let tail = tail.trim_start();
        match tail.strip_prefix(',') {
            Some(next) => rest = next,
            None => {
                tail.strip_prefix('}')?;
                break;
            }
        }
    }
    ((0..=1000).contains(&start.space) && start.session >= 0).then_some(start)
}

/// Un nom ou une valeur, entre guillemets ou non, et ce qui suit.
fn token(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    if let Some(quote @ ('"' | '\'')) = text.chars().next() {
        let inner = &text[1..];
        let mut escaped = false;
        let end = inner.find(|c| {
            let closes = c == quote && !escaped;
            escaped = c == '\\' && !escaped;
            closes
        })?;
        return Some((&inner[..end], &inner[end + 1..]));
    }
    let end = text.find([',', ':', '}'])?;
    Some((text[..end].trim_end(), &text[end..]))
}
