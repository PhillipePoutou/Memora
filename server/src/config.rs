//! Réglages lus dans l'environnement. Une erreur nomme la variable, jamais sa valeur.
use crate::crypto::Key;
use sqlx::postgres::{PgConnectOptions, PgSslMode};
use std::{fmt, net::SocketAddr, path::PathBuf, str::FromStr};

const MINUTE: i64 = 60;
const DAY: i64 = 24 * 60 * MINUTE;

/// Durées en secondes. Valeurs provisoires de `docs/confidentialite.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// Jeton d'accès : 15 minutes au plus.
    pub access: i64,
    /// Session sans renouvellement.
    pub idle_session: i64,
    /// Compte sans connexion, avant l'avertissement.
    pub idle_account: i64,
    /// Entre l'avertissement et l'effacement.
    pub notice: i64,
    pub journal: i64,
    /// Durée des sauvegardes tenues par l'exploitant. Le service n'en fait aucune, mais
    /// les marques de suppression doivent leur survivre.
    pub backups: i64,
    pub deletion_marks: i64,
    /// Preuve des accords après la suppression du compte.
    pub consent_proof: i64,
    /// Inscription non confirmée.
    pub signup: i64,
    /// Version du texte d'accord que l'inscription doit citer.
    pub consent_version: String,
    /// Le service est derrière un relais qui ajoute `X-Forwarded-For`.
    pub trusted_proxy: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            access: 15 * MINUTE,
            idle_session: 90 * DAY,
            idle_account: 365 * DAY,
            notice: 30 * DAY,
            journal: 180 * DAY,
            backups: 30 * DAY,
            deletion_marks: 365 * DAY,
            consent_proof: 365 * DAY,
            signup: DAY,
            consent_version: "2026-12".into(),
            trusted_proxy: false,
        }
    }
}

pub struct Config {
    pub database: PgConnectOptions,
    pub key: Key,
    pub listen: SocketAddr,
    /// Dossier où la messagerie factice dépose ses messages. Sans lui, aucune
    /// inscription n'aboutit.
    pub mail_dir: Option<PathBuf>,
    pub rules: Rules,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Unusable(&'static str);

impl fmt::Display for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "réglage absent ou refusé : {}", self.0)
    }
}

impl std::error::Error for Unusable {}

impl Config {
    pub fn from_env() -> Result<Self, Unusable> {
        Self::read(|name| std::env::var(name).ok())
    }

    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Self, Unusable> {
        let days = |name: &'static str, default: i64| match var(name) {
            None => Ok(default),
            Some(text) => match text.parse::<i64>() {
                Ok(days @ 1..=3650) => Ok(days * DAY),
                _ => Err(Unusable(name)),
            },
        };
        // L'accord parental n'existe pas encore : ouvrir avant 15 ans n'est pas un
        // réglage disponible, et le demander empêche le démarrage.
        if var("MEMORA_UNDER_15").is_some_and(|choice| choice != "closed") {
            return Err(Unusable("MEMORA_UNDER_15"));
        }
        let base = Rules::default();
        let rules = Rules {
            access: match var("MEMORA_ACCESS_MINUTES") {
                None => base.access,
                Some(text) => match text.parse::<i64>() {
                    Ok(minutes @ 1..=15) => minutes * MINUTE,
                    _ => return Err(Unusable("MEMORA_ACCESS_MINUTES")),
                },
            },
            idle_session: days("MEMORA_SESSION_DAYS", base.idle_session)?,
            idle_account: days("MEMORA_INACTIVE_ACCOUNT_DAYS", base.idle_account)?,
            notice: days("MEMORA_INACTIVE_NOTICE_DAYS", base.notice)?,
            journal: days("MEMORA_LOG_DAYS", base.journal)?,
            backups: days("MEMORA_BACKUP_DAYS", base.backups)?,
            deletion_marks: days("MEMORA_DELETION_MARK_DAYS", base.deletion_marks)?,
            consent_proof: days("MEMORA_CONSENT_PROOF_DAYS", base.consent_proof)?,
            signup: base.signup,
            consent_version: match var("MEMORA_CONSENT_VERSION") {
                None => base.consent_version,
                Some(text) if (1..=40).contains(&text.len()) => text,
                Some(_) => return Err(Unusable("MEMORA_CONSENT_VERSION")),
            },
            trusted_proxy: match var("MEMORA_TRUSTED_PROXY").as_deref() {
                None | Some("no") => false,
                Some("yes") => true,
                Some(_) => return Err(Unusable("MEMORA_TRUSTED_PROXY")),
            },
        };
        // Six mois au plus, comme annoncé aux élèves.
        if rules.journal > base.journal {
            return Err(Unusable("MEMORA_LOG_DAYS"));
        }
        if rules.deletion_marks <= rules.backups {
            return Err(Unusable("MEMORA_DELETION_MARK_DAYS"));
        }
        // Un compte ne doit pas être jugé inactif pendant que sa session vaut encore.
        if rules.idle_account <= rules.idle_session {
            return Err(Unusable("MEMORA_INACTIVE_ACCOUNT_DAYS"));
        }
        let listen = var("MEMORA_LISTEN").unwrap_or_else(|| "127.0.0.1:8080".into());
        Ok(Self {
            database: database(var("DATABASE_URL"))?,
            key: var("MEMORA_SECRET_KEY")
                .and_then(|hex| Key::from_hex(&hex))
                .ok_or(Unusable("MEMORA_SECRET_KEY"))?,
            listen: listen.parse().map_err(|_| Unusable("MEMORA_LISTEN"))?,
            // Vide, il désignerait le dossier courant.
            mail_dir: match var("MEMORA_MAIL_DIR") {
                Some(folder) if folder.is_empty() => return Err(Unusable("MEMORA_MAIL_DIR")),
                folder => folder.map(PathBuf::from),
            },
            rules,
        })
    }
}

/// Hors de la machine, la connexion à la base doit être chiffrée et vérifiée.
fn database(url: Option<String>) -> Result<PgConnectOptions, Unusable> {
    let refused = Unusable("DATABASE_URL");
    let Some(url) = url.filter(|url| url.starts_with("postgres")) else {
        return Err(refused);
    };
    let Ok(options) = PgConnectOptions::from_str(&url) else {
        return Err(refused);
    };
    let local = options.get_socket().is_some()
        || options.get_host().starts_with('/')
        || matches!(
            options.get_host(),
            "localhost" | "127.0.0.1" | "::1" | "[::1]"
        );
    // `verify-ca` accepterait le certificat d'un autre domaine.
    let verified = matches!(options.get_ssl_mode(), PgSslMode::VerifyFull);
    if local || verified {
        Ok(options)
    } else {
        Err(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "00000000000000000000000000000000000000000000000000000000000000ff";

    fn read(changes: &[(&str, &str)]) -> Result<Rules, Unusable> {
        let mut vars = vec![
            (
                "DATABASE_URL",
                "postgres://factice:factice@localhost/factice",
            ),
            ("MEMORA_SECRET_KEY", KEY),
        ];
        vars.extend(changes);
        let find = |name: &str| vars.iter().rev().find(|(n, _)| *n == name);
        Config::read(|name| find(name).map(|(_, value)| (*value).to_string())).map(|c| c.rules)
    }

    #[test]
    fn provisional_rules_apply_by_default() {
        let rules = read(&[]).unwrap();
        assert_eq!(rules, Rules::default());
        assert_eq!(rules.access, 900);
        assert_eq!(rules.journal, 180 * DAY);
        assert_eq!(rules.backups, 30 * DAY);
        assert_eq!(rules.idle_account, 365 * DAY);
        let shorter = read(&[("MEMORA_LOG_DAYS", "10"), ("MEMORA_UNDER_15", "closed")]).unwrap();
        assert_eq!(shorter.journal, 10 * DAY);
    }

    #[test]
    fn unsafe_settings_stop_the_service_without_showing_their_value() {
        for (name, value) in [
            ("MEMORA_UNDER_15", "open"),
            ("MEMORA_ACCESS_MINUTES", "16"),
            ("MEMORA_LOG_DAYS", "0"),
            ("MEMORA_LOG_DAYS", "181"),
            ("MEMORA_MAIL_DIR", ""),
            ("MEMORA_LOG_DAYS", "secret-factice"),
            ("MEMORA_DELETION_MARK_DAYS", "30"),
            ("MEMORA_INACTIVE_ACCOUNT_DAYS", "90"),
            ("MEMORA_TRUSTED_PROXY", "peut-être"),
            ("MEMORA_SECRET_KEY", "secret-factice"),
            ("MEMORA_LISTEN", "secret-factice"),
            ("DATABASE_URL", "secret-factice"),
            // Base distante sans chiffrement vérifié.
            ("DATABASE_URL", "postgres://factice@base.example/factice"),
            (
                "DATABASE_URL",
                "postgres://factice@base.example/factice?sslmode=verify-ca",
            ),
            (
                "DATABASE_URL",
                "postgres://factice@base.example/factice?sslmode=require",
            ),
        ] {
            let refused = read(&[(name, value)]).unwrap_err();
            assert_eq!(refused, Unusable(name), "{name}={value}");
            assert!(value.is_empty() || !refused.to_string().contains(value));
        }
        let remote = "postgres://factice@base.example/factice?sslmode=verify-full";
        assert!(read(&[("DATABASE_URL", remote)]).is_ok());
    }
}
