//! Le vrai exécutable, tué sans préavis pendant des écritures, puis relancé.
#![cfg(unix)]
mod common;

use common::{KEY, PASSWORD, TestDb, Tokens};
use serde_json::{Value, json};
use std::{
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    process::{Child, Command},
};
use uuid::Uuid;

const A: &str = "eleve-a@exemple.test";
/// Nom des connexions du service à la base, pour les distinguer de celles de l'essai.
const SERVICE: &str = "memora-essai-relance";

struct Running {
    process: Child,
    address: String,
}

fn command(db: &TestDb, mails: &Path, action: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_memora-server"));
    command
        .arg(action)
        .env(
            "DATABASE_URL",
            format!("{}?application_name={SERVICE}", db.url()),
        )
        .env("MEMORA_SECRET_KEY", KEY)
        .env("MEMORA_LISTEN", "127.0.0.1:0")
        .env("MEMORA_MAIL_DIR", mails)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

async fn start(db: &TestDb, mails: &Path) -> Running {
    let mut process = command(db, mails, "serve").spawn().unwrap();
    let mut lines = BufReader::new(process.stderr.take().unwrap()).lines();
    let line = lines.next_line().await.unwrap().unwrap();
    let address = line.split(['(', ')']).nth(1).unwrap().to_string();
    // Garder la sortie ouverte, sans quoi le service échouerait à y écrire.
    tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
    Running { process, address }
}

/// Client HTTP minimal. `None` si la connexion est coupée avant la réponse entière.
async fn call(
    address: &str,
    method: &str,
    path: &str,
    token: &str,
    body: &Value,
) -> Option<(u16, Value)> {
    let body = body.to_string();
    let mut stream = TcpStream::connect(address).await.ok()?;
    let request = format!(
        "{method} {path} HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\
         authorization: Bearer {token}\r\ncontent-type: application/json\r\n\
         content-length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.ok()?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.ok()?;
    let (head, body) = reply.split_once("\r\n\r\n")?;
    let status = head.split(' ').nth(1)?.parse().ok()?;
    if status == 204 {
        return Some((status, Value::Null));
    }
    Some((status, serde_json::from_str(body).ok()?))
}

/// Attend que la base compte `count` connexions du service qui remplissent `filter`.
async fn until(db: &TestDb, filter: &'static str, count: i64) {
    let sql = format!(
        "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND application_name = $1 AND {filter}"
    );
    let start = Instant::now();
    loop {
        let found: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.clone()))
            .bind(SERVICE)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        if found == count {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{filter} : {found}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Étape d'une écriture où le service meurt, retenue par un verrou de l'essai.
struct Cut {
    lock: &'static str,
    /// Requête du service qui attend ce verrou.
    waiting: &'static str,
    /// Versions gardées au-delà de la dernière annoncée.
    kept: i64,
}

/// PostgreSQL attend encore la validation : il annule l'écriture, que personne n'a annoncée.
const BEFORE_COMMIT: Cut = Cut {
    lock: "SELECT id FROM profiles FOR UPDATE",
    waiting: "wait_event_type = 'Lock' AND query LIKE 'UPDATE profiles%'",
    kept: 0,
};
/// PostgreSQL a reçu la validation : il la finit sans le service. Seule la réponse se perd.
const DURING_COMMIT: Cut = Cut {
    lock: "SELECT pg_advisory_xact_lock(43)",
    waiting: "wait_event_type = 'Lock' AND query = 'COMMIT'",
    kept: 1,
};
/// Fait passer chaque validation d'un profil par le verrou de `DURING_COMMIT`.
const HOLD_COMMITS: &str = "
    CREATE FUNCTION hold_commit() RETURNS trigger LANGUAGE plpgsql AS $$
    BEGIN PERFORM pg_advisory_xact_lock(43); RETURN NULL; END $$;
    CREATE CONSTRAINT TRIGGER hold_commit AFTER UPDATE ON profiles
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION hold_commit();";

/// Écrit à la suite depuis `version`, tue le service à l'étape voulue et rend la dernière
/// version annoncée au client.
async fn kill_while_writing(
    db: &TestDb,
    mut running: Running,
    path: &str,
    access: &str,
    version: i64,
    cut: &Cut,
) -> i64 {
    let writing = tokio::spawn({
        let (at, path, access) = (
            running.address.clone(),
            path.to_string(),
            access.to_string(),
        );
        async move {
            let mut version = version;
            loop {
                let change = json!({ "version": version, "name": version.to_string() });
                match call(&at, "PUT", &path, &access, &change).await {
                    Some((200, body)) => version = body["version"].as_i64().unwrap(),
                    Some(other) => panic!("{other:?}"),
                    None => return version,
                }
            }
        }
    });
    tokio::time::sleep(Duration::from_millis(700)).await;
    let mut lock = db.pool.begin().await.unwrap();
    sqlx::query(cut.lock).execute(&mut *lock).await.unwrap();
    until(db, cut.waiting, 1).await;
    // Un service qui répondrait sans attendre la base aurait ici le temps de le faire.
    tokio::time::sleep(Duration::from_millis(200)).await;
    running.process.start_kill().unwrap();
    running.process.wait().await.unwrap();
    let acknowledged = writing.await.unwrap();
    assert!(acknowledged > version, "aucune écriture avant la coupure");
    // Rien n'a été annoncé sans être déjà validé.
    let stored: i64 = sqlx::query_scalar("SELECT version FROM profiles")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(stored, acknowledged);
    lock.commit().await.unwrap();
    // PostgreSQL en a fini avec la dernière écriture quand ses connexions sont fermées.
    until(db, "true", 0).await;
    acknowledged
}

#[tokio::test]
async fn acknowledged_writes_survive_a_brutal_stop() {
    let db = TestDb::new().await;
    let mails = std::env::temp_dir().join(format!("memora-{}", Uuid::new_v4()));
    std::fs::create_dir(&mails).unwrap();
    let mut running = start(&db, &mails).await;

    let signup = json!({
        "email": A, "password": PASSWORD, "age_band": "15_or_over", "consent_version": "2026-12",
    });
    let at = running.address.clone();
    let reply = call(&at, "POST", "/v1/accounts", "", &signup)
        .await
        .unwrap();
    assert_eq!(reply.0, 202);
    let mail = std::fs::read_dir(&mails).unwrap().next().unwrap().unwrap();
    let mail = std::fs::read_to_string(mail.path()).unwrap();
    let token = mail.trim_end().rsplit(' ').next().unwrap();
    let confirm = json!({ "token": token, "password": PASSWORD });
    let reply = call(&at, "POST", "/v1/accounts/confirm", "", &confirm).await;
    assert_eq!(reply.unwrap().0, 204);
    let login = json!({ "email": A, "password": PASSWORD });
    let (status, body) = call(&at, "POST", "/v1/sessions", "", &login).await.unwrap();
    assert_eq!(status, 201);
    let session = Tokens::read(&body);
    let attach = json!({ "request_key": Uuid::new_v4(), "name": "0" });
    let (_, profile) = call(&at, "POST", "/v1/profiles", &session.access, &attach)
        .await
        .unwrap();
    let path = format!("/v1/profiles/{}", profile["id"].as_str().unwrap());

    sqlx::raw_sql(HOLD_COMMITS).execute(&db.pool).await.unwrap();
    let mut kept = profile;
    for cut in [BEFORE_COMMIT, DURING_COMMIT] {
        let version = kept["version"].as_i64().unwrap();
        let acknowledged =
            kill_while_writing(&db, running, &path, &session.access, version, &cut).await;
        // Relance : la même session lit toutes les écritures annoncées. Celle que la coupure
        // a interrompue est entière ou absente, selon l'étape.
        running = start(&db, &mails).await;
        let (status, read) = call(
            &running.address,
            "GET",
            &path,
            &session.access,
            &Value::Null,
        )
        .await
        .unwrap();
        assert_eq!(status, 200);
        let version = read["version"].as_i64().unwrap();
        assert_eq!(version, acknowledged + cut.kept, "{}", cut.waiting);
        assert_eq!(read["name"], (version - 1).to_string());
        kept = read;
    }
    let at = running.address.clone();
    // Le rattachement répété ne crée pas de second profil.
    let (status, again) = call(&at, "POST", "/v1/profiles", &session.access, &attach)
        .await
        .unwrap();
    assert_eq!((status, &again), (200, &kept));

    // Arrêt demandé : le service rend la main de lui-même.
    // Une requête inachevée ne le retient pas.
    let mut unfinished = TcpStream::connect(&at).await.unwrap();
    unfinished
        .write_all(b"GET /v1/health HTTP/1.1\r\nhost:")
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut process = running.process;
    let pid = process.id().unwrap().to_string();
    assert!(
        Command::new("kill")
            .arg(&pid)
            .status()
            .await
            .unwrap()
            .success()
    );
    let waited = Instant::now();
    assert!(process.wait().await.unwrap().success());
    assert!(waited.elapsed() < Duration::from_secs(10));

    // Tâches de l'exploitant, sur la même base.
    let purged = command(&db, &mails, "purge").output().await.unwrap();
    assert!(purged.status.success());
    let marks = format!("account {} 1800000000\n", session.account);
    let mut replay = command(&db, &mails, "replay-deletions")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    replay
        .stdin
        .take()
        .unwrap()
        .write_all(marks.as_bytes())
        .await
        .unwrap();
    assert!(replay.wait().await.unwrap().success());
    let listed = command(&db, &mails, "deletions").output().await.unwrap();
    assert!(
        String::from_utf8(listed.stdout)
            .unwrap()
            .contains(marks.trim_end())
    );
    std::fs::remove_dir_all(&mails).unwrap();
    db.drop().await;
}

/// La base coupe toutes les connexions : le service répond de nouveau sans relance.
#[tokio::test]
async fn the_service_recovers_when_the_database_drops_its_connections() {
    let s = common::Service::new().await;
    let a = s.member(A).await;
    common::admin(format!(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{}'",
        s.db.name
    ))
    .await;
    let mut replies = Vec::new();
    for _ in 0..20 {
        let reply = s.call("GET", "/v1/account", &a.access, Value::Null).await;
        replies.push(reply.status.as_u16());
    }
    assert!(
        replies.iter().all(|code| [200, 503].contains(code)),
        "{replies:?}"
    );
    assert_eq!(replies.last(), Some(&200));
    s.end().await;
}
