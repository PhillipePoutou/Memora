//! Version du contrat : celle de la crate, suivie de l'empreinte de `src`.
//!
//! UniFFI vérifie la signature des fonctions, pas les champs des objets échangés.
//! Cette empreinte change avec le moindre d'entre eux.
use sha2::{Digest, Sha256};
use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=src");
    let mut files: Vec<PathBuf> = fs::read_dir("src")?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    // Sans les fichiers du système ou de l'éditeur, comme `.DS_Store`.
    files.retain(|file| file.extension().is_some_and(|kind| kind == "rs"));
    files.sort();
    let mut hash = Sha256::new();
    for file in files {
        // Même empreinte quelles que soient les fins de ligne de la copie de travail.
        let text = fs::read_to_string(&file)?.replace("\r\n", "\n");
        hash.update(file.file_name().unwrap_or_default().as_encoded_bytes());
        hash.update([0]);
        hash.update(text);
        hash.update([0]);
    }
    let digest: String = hash.finalize()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let version = env::var("CARGO_PKG_VERSION")?;
    println!("cargo::rustc-env=MEMORA_CONTRACT={version}+{digest}");
    Ok(())
}
