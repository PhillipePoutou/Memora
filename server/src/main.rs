//! Lancement du service et tâches de l'exploitant. Voir `docs/serveur.md`.
use memora_server::{
    App,
    config::Config,
    crypto::Passwords,
    db, http,
    mail::{FolderMailer, Mailer, NoMailer},
    purge, report, system_clock,
    turns::Turns,
};
use std::{io::Write as _, net::SocketAddr, process::ExitCode, sync::Arc, time::Duration};

/// Délai laissé aux requêtes en cours quand l'arrêt est demandé.
const LAST_REPLIES: Duration = Duration::from_secs(5);

#[tokio::main]
async fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next();
    let command = command.as_deref().filter(|_| args.next().is_none());
    match run(command).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            report("arrêt", &cause);
            ExitCode::FAILURE
        }
    }
}

async fn run(command: Option<&str>) -> Result<(), String> {
    let Some(command @ ("serve" | "purge" | "deletions" | "replay-deletions")) = command else {
        return Err("commandes : serve, purge, deletions, replay-deletions".into());
    };
    let config = Config::from_env().map_err(|cause| cause.to_string())?;
    // Les messages de la base peuvent citer une donnée : seule l'étape est nommée.
    let pool = db::connect(config.database, config.rules.connections)
        .await
        .map_err(|_| "base injoignable")?;
    db::migrate(&pool)
        .await
        .map_err(|_| "migration refusée, base inchangée depuis la dernière réussie")?;
    let mailer: Arc<dyn Mailer> = match config.mail_dir {
        Some(folder) => Arc::new(FolderMailer(folder)),
        None => Arc::new(NoMailer),
    };
    let app = App {
        db: pool,
        turns: Turns::new(&config.rules),
        rules: Arc::new(config.rules),
        key: Arc::new(config.key),
        passwords: Passwords::new(4).map_err(|_| "empreintes indisponibles")?,
        mailer,
        clock: system_clock(),
    };
    match command {
        "serve" => serve(app, config.listen).await,
        "purge" => purge::run(&app)
            .await
            .map_err(|_| "purge interrompue".into()),
        "deletions" => {
            let marks = purge::deletions(&app).await;
            let marks = marks.map_err(|_| "marques illisibles")?;
            let written = std::io::stdout().write_all(marks.as_bytes());
            written.map_err(|_| "sortie fermée".into())
        }
        _ => {
            let marks = std::io::read_to_string(std::io::stdin());
            let marks = marks.map_err(|_| "marques illisibles")?;
            let replayed = purge::replay(&app, &marks).await;
            replayed.map_err(|_| "marques refusées, base inchangée".into())
        }
    }
}

async fn serve(app: App, listen: SocketAddr) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .map_err(|_| "adresse d'écoute indisponible")?;
    let address = listener.local_addr().map_err(|_| "adresse d'écoute")?;
    report("écoute", &address.to_string());
    let purging = tokio::spawn({
        let app = app.clone();
        async move {
            let mut hourly = tokio::time::interval(Duration::from_secs(60 * 60));
            loop {
                hourly.tick().await;
                // L'échec est déjà signalé. La suivante reprendra.
                let _ = purge::run(&app).await;
            }
        }
    });
    let service = http::router(app).into_make_service_with_connect_info::<SocketAddr>();
    let (asked, asking) = tokio::sync::oneshot::channel();
    let server = axum::serve(listener, service).with_graceful_shutdown(async {
        stopped().await;
        let _ = asked.send(());
    });
    // Une requête jamais terminée ne retient pas l'arrêt.
    let overdue = async {
        let _ = asking.await;
        tokio::time::sleep(LAST_REPLIES).await;
    };
    let served = tokio::select! {
        served = async { server.await } => served,
        () = overdue => Ok(()),
    };
    purging.abort();
    served.map_err(|_| "service interrompu".into())
}

async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = term.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
