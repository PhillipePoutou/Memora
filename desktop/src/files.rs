//! Fichiers choisis par l'élève et fichiers temporaires d'impression. Appelé hors du fil
//! d'affichage.
use std::{
    fs,
    future::{Future, poll_fn},
    io,
    io::{Read, Write},
    path::{Path, PathBuf},
    pin::pin,
    task::Poll,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Au-delà, une lecture ou un traitement est abandonné : un disque réseau muet ne garde
/// pas l'écran en attente.
pub const PATIENCE: Duration = Duration::from_secs(90);
pub const TOO_LONG: &str = "ce fichier met trop de temps à être traité";

/// Le résultat de `work`, ou rien si `limit` se termine avant.
pub async fn within<T>(
    limit: impl Future<Output = ()>,
    work: impl Future<Output = T>,
) -> Option<T> {
    let (mut limit, mut work) = (pin!(limit), pin!(work));
    poll_fn(|cx| match work.as_mut().poll(cx) {
        Poll::Ready(done) => Poll::Ready(Some(done)),
        Poll::Pending => limit.as_mut().poll(cx).map(|()| None),
    })
    .await
}

/// Sous-dossier des données où se préparent les impressions.
pub const PRINTS: &str = "impression";

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    TooLarge,
    Unreadable(String),
}

impl Refused {
    pub fn reason(&self) -> String {
        match self {
            Self::TooLarge => "ce fichier est trop gros".into(),
            Self::Unreadable(cause) => format!("ce fichier est illisible : {cause}"),
        }
    }
}

/// Lit au plus `max` octets d'un fichier ordinaire : ni dossier, ni tube ou périphérique,
/// dont la lecture pourrait ne jamais finir.
pub fn read(path: &Path, max: usize) -> Result<Vec<u8>, Refused> {
    let failed = |e: io::Error| Refused::Unreadable(e.to_string());
    let found = fs::metadata(path).map_err(failed)?;
    if !found.is_file() {
        return Err(Refused::Unreadable("ce n’est pas un fichier".into()));
    }
    if found.len() > max as u64 {
        return Err(Refused::TooLarge);
    }
    let mut bytes = Vec::new();
    let file = fs::File::open(path).map_err(failed)?;
    // Le fichier a pu grandir depuis.
    file.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() > max {
        return Err(Refused::TooLarge);
    }
    Ok(bytes)
}

fn stamp() -> u128 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.map_or(0, |t| t.as_nanos())
}

fn create_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}

/// Écrit le fichier en entier ou pas du tout : un échec laisse celui qu'il remplaçait.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = format!(".memora-{}.tmp", stamp());
    let draft = path.with_file_name(name);
    let written = create_new(&draft, bytes).and_then(|()| fs::rename(&draft, path));
    if written.is_err() {
        let _ = fs::remove_file(&draft);
    }
    written
}

/// Supprime les impressions précédentes, et rien d'autre.
pub fn clear_prints(data: &Path) {
    let Ok(entries) = fs::read_dir(data.join(PRINTS)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("fiche-") && name.ends_with(".html") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Dépose la page à imprimer, lisible du seul compte de l'élève, à la place de la
/// précédente.
pub fn print_file(data: &Path, html: &str) -> io::Result<PathBuf> {
    let folder = data.join(PRINTS);
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&folder)?;
    clear_prints(data);
    let file = folder.join(format!("fiche-{}.html", stamp()));
    create_new(&file, html.as_bytes())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("memora-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn only_a_small_enough_ordinary_file_is_read() {
        let folder = folder("lecture");
        let file = folder.join("a");
        fs::write(&file, b"abcd").unwrap();
        assert_eq!(read(&file, 4).unwrap(), b"abcd");
        assert_eq!(read(&file, 3), Err(Refused::TooLarge));
        assert!(matches!(read(&folder, 10), Err(Refused::Unreadable(_))));
        assert!(matches!(
            read(&folder.join("x"), 10),
            Err(Refused::Unreadable(_))
        ));
        #[cfg(unix)]
        assert!(matches!(
            read(Path::new("/dev/zero"), 10),
            Err(Refused::Unreadable(_))
        ));
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn work_that_never_ends_is_given_up() {
        use std::{future, task::Context, task::Waker};
        let mut context = Context::from_waker(Waker::noop());
        let done = pin!(within(future::pending(), future::ready(1))).poll(&mut context);
        assert_eq!(done, Poll::Ready(Some(1)));
        let given_up = pin!(within(future::ready(()), future::pending::<u8>()));
        assert_eq!(given_up.poll(&mut context), Poll::Ready(None));
    }

    #[test]
    fn a_print_replaces_the_previous_one() {
        let data = folder("impression");
        let first = print_file(&data, "un").unwrap();
        fs::write(data.join(PRINTS).join("autre.txt"), "gardé").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = print_file(&data, "deux").unwrap();
        assert!(!first.exists());
        assert_eq!(fs::read_to_string(&second).unwrap(), "deux");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!((mode(&second), mode(&data.join(PRINTS))), (0o600, 0o700));
        }
        clear_prints(&data);
        assert!(!second.exists());
        assert!(data.join(PRINTS).join("autre.txt").exists());
        let _ = fs::remove_dir_all(data);
    }

    #[test]
    fn a_failed_write_leaves_the_previous_file() {
        let folder = folder("ecriture");
        let file = folder.join("fiche");
        write(&file, b"avant").unwrap();
        write(&file, b"apres").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"apres");
        assert!(write(&folder.join("absent/fiche"), b"x").is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        let _ = fs::remove_dir_all(folder);
    }
}
