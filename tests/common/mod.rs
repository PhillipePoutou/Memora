use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

/// Deux essais du même nom peuvent partir au même instant.
static NEXT: AtomicU32 = AtomicU32::new(0);

/// Base temporaire propre à un test, effacée à la fin même en cas d'échec.
/// La déclarer avant les `Store` : Windows refuse d'effacer un fichier ouvert.
pub struct TempDb(PathBuf);

impl TempDb {
    pub fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "memora-{test}-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> PathBuf {
        self.0.join("test.sqlite")
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
