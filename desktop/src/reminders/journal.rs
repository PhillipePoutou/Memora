//! Identifiants des rappels partis : leur type et leur instant, rien d'un élève. Un
//! fichier à part de la base, propre à cet appareil et absent des sauvegardes.
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const FILE: &str = "rappels-envoyes.txt";

pub struct Journal(PathBuf);

impl Journal {
    pub fn new(folder: &Path) -> Self {
        Self(folder.join(FILE))
    }

    pub fn sent(&self) -> io::Result<Vec<String>> {
        let text = match File::open(&self.0) {
            Ok(mut file) => {
                file.lock_shared()?;
                read(&mut file)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        Ok(text.lines().map(str::to_owned).collect())
    }

    /// Note `id`, et dit s'il ne l'était pas encore. Sous verrou : deux Memora ouverts
    /// sur les mêmes données n'envoient pas le même rappel.
    pub fn claim(&self, id: &str) -> io::Result<bool> {
        let mut options = OpenOptions::new();
        options.read(true).append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&self.0)?;
        // Relâché à la fermeture du fichier.
        file.lock()?;
        let text = read(&mut file)?;
        if text.lines().any(|line| line == id) {
            return Ok(false);
        }
        // Une écriture interrompue a pu laisser une ligne sans sa fin.
        let start = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        file.write_all(format!("{start}{id}\n").as_bytes())?;
        file.sync_data()?;
        Ok(true)
    }
}

/// Un fichier abîmé ne doit pas arrêter les rappels : ses autres lignes restent lues.
fn read(file: &mut File) -> io::Result<String> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
