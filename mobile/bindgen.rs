//! Génère les interfaces Swift et Kotlin d'une bibliothèque compilée, avec la version
//! du contrat à présenter à l'ouverture.
//!
//! `memora-bindgen <bibliothèque> <dossier>` écrit dans `<dossier>/swift` et
//! `<dossier>/kotlin`.
use anyhow::{Context, Result, ensure};
use std::{env, fs, path::Path};
use uniffi::{GenerateOptions, TargetLanguage, generate};

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let usage = "usage : memora-bindgen <bibliothèque> <dossier>";
    let library = args.next().context(usage)?;
    let out = args.next().context(usage)?;

    // Une bibliothèque d'une autre compilation donnerait des interfaces périmées.
    let contract = memora_mobile::contract_version();
    let bytes = fs::read(&library).context("bibliothèque illisible")?;
    ensure!(
        bytes
            .windows(contract.len())
            .any(|part| part == contract.as_bytes()),
        "la bibliothèque n'est pas celle du contrat {contract} : la recompiler"
    );

    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("bindings.toml");
    for (language, folder) in [
        (TargetLanguage::Swift, "swift"),
        (TargetLanguage::Kotlin, "kotlin"),
    ] {
        generate(GenerateOptions {
            languages: vec![language],
            source: library.clone().into(),
            out_dir: format!("{out}/{folder}").into(),
            config_override: Some(config.clone().try_into()?),
            ..GenerateOptions::default()
        })?;
    }
    let note = "/// Contrat de ces interfaces, à donner à `Memora.open`. Fichier généré.";
    fs::write(
        format!("{out}/swift/MemoraContract.swift"),
        format!("{note}\npublic let memoraContract = \"{contract}\"\n"),
    )?;
    fs::write(
        format!("{out}/kotlin/memora/core/MemoraContract.kt"),
        format!("package memora.core\n\n{note}\nconst val MEMORA_CONTRACT = \"{contract}\"\n"),
    )?;
    Ok(())
}
