#[test]
fn echec_provisoire() {
    panic!("echec voulu, dossier temporaire : {}", std::env::temp_dir().display());
}
