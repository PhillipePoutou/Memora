use memora::{Profiles, create_profile, storage::Store};

#[test]
fn offline_round_trip() -> rusqlite::Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "memora-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let store = Store::open(&path)?;
    assert!(create_profile(&store, "  ")?.is_none());
    let p = create_profile(&store, " Élève ")?.unwrap();
    assert_eq!(p.name, "Élève");
    assert_eq!(p.version, 1);
    assert_ne!(p.id, create_profile(&store, "Élève")?.unwrap().id);
    drop(store);
    let reopened = Store::open(path)?;
    assert_eq!(reopened.load(&p.id)?, Some(p));
    drop(reopened);
    std::fs::remove_dir_all(dir).unwrap();
    Ok(())
}
