//! Limites d'usage de la synchronisation (#44) : un compte ne gêne pas les autres.
mod common;

use axum::http::StatusCode;
use common::{Service, TestDb, Tokens, request};
use memora_server::{config::Rules, http};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use std::time::{Duration, Instant};
use tokio::task::JoinSet;
use tower::ServiceExt;
use uuid::Uuid;

const A: &str = "eleve-a@exemple.test";
const B: &str = "eleve-b@exemple.test";

/// Profil rattaché, avec l'accord sur les J.
async fn synced(s: &Service, tokens: &Tokens) -> String {
    let profile = s.attach(&tokens.access, "Profil factice").await;
    let path = format!("/v1/profiles/{}/sync", profile["id"].as_str().unwrap());
    let body = json!({ "usage": "reviews", "consent_version": "2026-12" });
    s.call("POST", &path, &tokens.access, body)
        .await
        .expect(200);
    path
}

/// Demandes lancées ensemble, comme par un client qui n'attend pas ses réponses.
fn together(s: &Service, times: usize, path: &str, token: &str, body: &Value) -> JoinSet<Answer> {
    let method = if body.is_null() { "GET" } else { "POST" };
    let mut running = JoinSet::new();
    for _ in 0..times {
        let sent = request(method, path, token, body, "192.0.2.1");
        let router = http::router(s.app.clone());
        running.spawn(async move {
            let answer = router.oneshot(sent).await.unwrap();
            let wait = answer.headers().get("retry-after");
            let wait = wait.map(|wait| wait.to_str().unwrap().parse().unwrap());
            (answer.status(), wait)
        });
    }
    running
}

type Answer = (StatusCode, Option<u32>);

/// Une autre connexion tient une ligne, comme une écriture longue.
async fn hold(s: &Service, sql: &'static str) -> PgConnection {
    let options = TestDb::options(&s.db.name);
    let mut held = PgConnection::connect_with(&options).await.unwrap();
    sqlx::query("BEGIN").execute(&mut held).await.unwrap();
    sqlx::query(sql).execute(&mut held).await.unwrap();
    held
}

/// Un autre élève obtient sa réponse sans attendre.
async fn others_are_served(s: &Service, path: &str, token: &str) {
    tokio::time::sleep(Duration::from_millis(500)).await;
    let answer = s.call("GET", path, token, Value::Null);
    let answer = tokio::time::timeout(Duration::from_secs(2), answer).await;
    answer.expect("aucune connexion libre").expect(200);
}

#[tokio::test]
async fn one_profile_never_takes_every_connection() {
    let s = Service::new().await;
    let (a, b) = (s.member(A).await, s.member(B).await);
    let mine = synced(&s, &a).await;
    let theirs = synced(&s, &b).await;
    let held = hold(
        &s,
        "SELECT FROM sync_profiles s JOIN profiles p ON p.id = s.profile_id
         JOIN accounts a ON a.id = p.account_id
         WHERE a.email = 'eleve-a@exemple.test' FOR UPDATE OF s",
    )
    .await;
    let running = together(&s, 30, &mine, &a.access, &Value::Null);
    others_are_served(&s, &theirs, &b.access).await;
    assert!(waiting(&s).await <= 2);
    // Le titulaire garde la main : il se reconnecte et ferme la session trop active.
    let tokens = Tokens::read(&s.log_in(A, common::PASSWORD).await.expect(201));
    let path = format!("/v1/sessions/{}", a.session);
    let revoked = s.call("DELETE", &path, &tokens.access, Value::Null).await;
    revoked.expect(204);
    held.close().await.unwrap();
    // Deux étaient en cours. Les huit en attente s'arrêtent avec leur session, et les autres
    // savent quand revenir.
    let answers = running.join_all().await;
    let count = |answer| answers.iter().filter(|a| **a == answer).count();
    assert_eq!(count((StatusCode::OK, None)), 2, "{answers:?}");
    assert_eq!(count((StatusCode::UNAUTHORIZED, None)), 8);
    assert_eq!(count((StatusCode::TOO_MANY_REQUESTS, Some(5))), 20);
    s.end().await;
}

/// Beaucoup de comptes bloqués à la fois : la moitié des connexions reste au reste du
/// service, et aucune attente ne dure.
#[tokio::test]
async fn synchronisation_leaves_connections_to_the_rest() {
    let s = Service::new().await;
    let mut accounts = Vec::new();
    for n in 0..6 {
        let tokens = s.member(&format!("eleve-{n}@exemple.test")).await;
        accounts.push((synced(&s, &tokens).await, tokens));
    }
    let held = hold(&s, "SELECT FROM sync_profiles FOR UPDATE").await;
    let begun = Instant::now();
    let mut all = Vec::new();
    for (path, tokens) in &accounts {
        all.push(together(&s, 5, path, &tokens.access, &Value::Null));
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let health = s.call("GET", "/v1/health", "", Value::Null);
    let health = tokio::time::timeout(Duration::from_secs(2), health).await;
    health.expect("aucune connexion libre").expect(204);
    s.log_in("eleve-0@exemple.test", common::PASSWORD)
        .await
        .expect(201);
    assert!(waiting(&s).await <= 5);
    for running in all {
        for (status, wait) in running.join_all().await {
            assert!([503, 429].contains(&status.as_u16()), "{status}");
            assert_eq!(wait, Some(5));
        }
    }
    assert!(begun.elapsed() < Duration::from_secs(25));
    held.close().await.unwrap();
    s.end().await;
}

/// Connexions du service arrêtées sur un verrou.
async fn waiting(s: &Service) -> i64 {
    let mut db = PgConnection::connect_with(&TestDb::options(&s.db.name))
        .await
        .unwrap();
    sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock'",
    )
    .fetch_one(&mut db)
    .await
    .unwrap()
}

#[tokio::test]
async fn renewing_a_session_never_takes_every_connection() {
    let s = Service::new().await;
    let (a, b) = (s.member(A).await, s.member(B).await);
    let theirs = synced(&s, &b).await;
    let held = hold(
        &s,
        "SELECT FROM accounts WHERE email = 'eleve-a@exemple.test' FOR UPDATE",
    )
    .await;
    let body = json!({ "refresh_token": a.refresh });
    let running = together(&s, 30, "/v1/sessions/refresh", "", &body);
    others_are_served(&s, &theirs, &b.access).await;
    // Une demande, et le journal des refus.
    assert!(waiting(&s).await <= 2);
    held.close().await.unwrap();
    for (status, _) in running.join_all().await {
        assert!([200, 429].contains(&status.as_u16()), "{status}");
    }
    s.end().await;
}

/// Un client qui coupe ses demandes et recommence : la place reste prise tant que la base
/// n'a pas fini.
#[tokio::test]
async fn abandoned_requests_keep_their_place_until_the_database_is_done() {
    let s = Service::new().await;
    let (a, b) = (s.member(A).await, s.member(B).await);
    let (mine, theirs) = (synced(&s, &a).await, synced(&s, &b).await);
    let held = hold(
        &s,
        "SELECT FROM sync_profiles s JOIN profiles p ON p.id = s.profile_id
         JOIN accounts a ON a.id = p.account_id
         WHERE a.email = 'eleve-a@exemple.test' FOR UPDATE",
    )
    .await;
    let body = json!({ "refresh_token": a.refresh });
    for _ in 0..8 {
        let mut reads = together(&s, 3, &mine, &a.access, &Value::Null);
        let mut renewals = together(&s, 3, "/v1/sessions/refresh", "", &body);
        tokio::time::sleep(Duration::from_millis(100)).await;
        reads.abort_all();
        renewals.abort_all();
        while reads.join_next().await.is_some() || renewals.join_next().await.is_some() {}
    }
    assert!(waiting(&s).await <= 3);
    others_are_served(&s, &theirs, &b.access).await;
    held.close().await.unwrap();
    // Les places reviennent avec les connexions.
    others_are_served(&s, &mine, &a.access).await;
    s.end().await;
}

fn write(epoch: &Value, id: &str, content: Value) -> Value {
    json!({ "epoch": epoch, "operations": [
        { "key": Uuid::new_v4(), "kind": "subject", "id": id, "base": 0, "content": content },
    ] })
}

#[tokio::test]
async fn requests_are_counted_by_account_and_a_withdrawal_always_passes() {
    let s = Service::with(Rules {
        sync_requests: 3,
        ..Rules::default()
    })
    .await;
    let (a, b) = (s.member(A).await, s.member(B).await);
    let (mine, theirs) = (synced(&s, &a).await, synced(&s, &b).await);
    s.advance(100);
    // L'accord comptait déjà pour une demande.
    for _ in 0..2 {
        s.call("GET", &mine, &a.access, Value::Null)
            .await
            .expect(200);
    }
    // Un autre appareil du compte partage la limite.
    let other = Tokens::read(&s.log_in(A, common::PASSWORD).await.expect(201));
    let refused = s.call("GET", &mine, &other.access, Value::Null).await;
    assert_eq!(refused.headers["retry-after"], "200");
    refused.fails(429, "too_many_attempts");
    s.call("GET", &theirs, &b.access, Value::Null)
        .await
        .expect(200);
    let withdrawal = json!({ "usage": "reviews", "erase": true });
    let path = format!("{mine}/withdrawal");
    let state = s.call("POST", &path, &a.access, withdrawal).await;
    assert_eq!(state.expect(200)["reviews"], false);
    s.advance(200);
    s.call("GET", &mine, &a.access, Value::Null)
        .await
        .expect(200);
    s.end().await;
}

#[tokio::test]
async fn sent_content_is_counted_by_the_hour() {
    let s = Service::with(Rules {
        sync_volume: 3,
        ..Rules::default()
    })
    .await;
    let a = s.member(A).await;
    let sync = synced(&s, &a).await;
    let state = s.call("GET", &sync, &a.access, Value::Null).await;
    let epoch = state.expect(200)["epoch"].clone();
    let path = sync.replace("/sync", "/operations");
    let send = |id| {
        let body = write(&epoch, id, json!("a".repeat(1500)));
        s.call("POST", &path, &a.access, body)
    };
    send("a").await.expect(200);
    let refused = send("b").await;
    assert_eq!(refused.headers["retry-after"], "3600");
    refused.fails(429, "too_many_attempts");
    // Rien d'écrit, et la lecture continue.
    assert_eq!(s.count("sync_objects").await, 1);
    s.call("GET", &sync, &a.access, Value::Null)
        .await
        .expect(200);
    // Le jeton d'accès a expiré entre-temps.
    s.advance(60 * 60);
    let a = Tokens::read(&s.log_in(A, common::PASSWORD).await.expect(201));
    let body = write(&epoch, "b", json!("a".repeat(1500)));
    s.call("POST", &path, &a.access, body).await.expect(200);
    s.end().await;
}

/// Deux profils envoient ensemble : le total du compte n'est jamais dépassé.
#[tokio::test]
async fn an_account_has_one_total_for_all_its_profiles() {
    let s = Service::with(Rules {
        account_bytes: 14_000,
        ..Rules::default()
    })
    .await;
    let (a, b) = (s.member(A).await, s.member(B).await);
    let mut profiles = Vec::new();
    for tokens in [&a, &a, &b] {
        let sync = synced(&s, tokens).await;
        let state = s.call("GET", &sync, &tokens.access, Value::Null).await;
        let epoch = state.expect(200)["epoch"].clone();
        profiles.push((sync.replace("/sync", "/operations"), epoch));
    }
    let send = |n: usize, id: &str, tokens: &Tokens| {
        let (path, epoch) = profiles[n].clone();
        let (body, token) = (
            write(&epoch, id, json!("a".repeat(3000))),
            tokens.access.clone(),
        );
        let s = &s;
        async move { s.call("POST", &path, &token, body).await }
    };
    // 4 002 octets par objet, forfait compris : trois tiennent. Une seule place reste au
    // second tour, et les deux envois partent d'un même verrou relâché.
    send(0, "o0", &a).await.expect(200);
    send(1, "o0", &a).await.expect(200);
    let held = hold(&s, "SELECT FROM sync_profiles FOR UPDATE").await;
    let release = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        held.close().await.unwrap();
    };
    let (x, y, ()) = tokio::join!(send(0, "o1", &a), send(1, "o1", &a), release);
    let mut statuses = [x.status.as_u16(), y.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 422]);
    let total: i64 = sqlx::query_scalar(
        "SELECT sum(s.bytes)::bigint FROM sync_profiles s JOIN profiles p ON p.id = s.profile_id
         JOIN accounts a ON a.id = p.account_id WHERE a.email = 'eleve-a@exemple.test'",
    )
    .fetch_one(&s.db.pool)
    .await
    .unwrap();
    assert_eq!(total, 3 * 4002);
    send(0, "neuf", &a).await.fails(422, "too_much_data");
    send(2, "neuf", &b).await.expect(200);
    // Supprimer reste possible, et rend la place à l'autre profil.
    let (path, epoch) = &profiles[0];
    let gone = json!({ "epoch": epoch, "operations": [
        { "key": Uuid::new_v4(), "kind": "subject", "id": "o0", "base": 1, "content": null },
    ] });
    let reply = s.call("POST", path, &a.access, gone).await.expect(200);
    assert_eq!(reply["results"][0]["status"], "accepted");
    send(1, "neuf", &a).await.expect(200);
    s.end().await;
}
