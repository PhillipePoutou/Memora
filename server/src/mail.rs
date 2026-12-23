//! Messages du service. Aucun envoi réel : seules existent des versions factices.
use std::{future::Future, io::Write as _, path::PathBuf, pin::Pin, sync::Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Jeton à recopier pour confirmer l'inscription.
    ConfirmSignup { token: String },
    /// L'adresse a déjà un compte. Seul son titulaire l'apprend.
    AlreadyRegistered,
    /// Compte inactif, effacé après ce nombre de jours sans connexion.
    InactiveAccount { days: i64 },
}

/// L'envoi a échoué. La cause peut citer l'adresse : elle n'est pas transmise.
#[derive(Debug)]
pub struct Undelivered;

pub type Delivery<'a> = Pin<Box<dyn Future<Output = Result<(), Undelivered>> + Send + 'a>>;

pub trait Mailer: Send + Sync {
    fn send<'a>(&'a self, to: &'a str, message: Message) -> Delivery<'a>;
}

/// Aucun moyen d'envoi.
pub struct NoMailer;

impl Mailer for NoMailer {
    fn send<'a>(&'a self, _: &'a str, _: Message) -> Delivery<'a> {
        Box::pin(async { Err(Undelivered) })
    }
}

/// Garde les messages en mémoire, pour les tests.
#[derive(Default)]
pub struct MemoryMailer(pub Mutex<Vec<(String, Message)>>);

impl Mailer for MemoryMailer {
    fn send<'a>(&'a self, to: &'a str, message: Message) -> Delivery<'a> {
        Box::pin(async move {
            let mut sent = self.0.lock().map_err(|_| Undelivered)?;
            sent.push((to.into(), message));
            Ok(())
        })
    }
}

/// Dépose chaque message dans un fichier, pour essayer le service sur sa machine.
/// Ne pas utiliser avec de vraies adresses.
pub struct FolderMailer(pub PathBuf);

impl FolderMailer {
    fn write(&self, to: &str, message: &Message) -> std::io::Result<()> {
        let text = match message {
            Message::ConfirmSignup { token } => format!("confirm_signup {token}"),
            Message::AlreadyRegistered => "already_registered".into(),
            Message::InactiveAccount { days } => format!("inactive_account {days}"),
        };
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        // Nom définitif donné à la fin : un lecteur ne voit jamais un message coupé.
        let name = self.0.join(uuid::Uuid::new_v4().to_string());
        let mut file = options.open(name.with_extension("partiel"))?;
        write!(file, "{to}\n{text}\n")?;
        std::fs::rename(name.with_extension("partiel"), name.with_extension("txt"))
    }
}

impl Mailer for FolderMailer {
    fn send<'a>(&'a self, to: &'a str, message: Message) -> Delivery<'a> {
        Box::pin(async move { self.write(to, &message).map_err(|_| Undelivered) })
    }
}
