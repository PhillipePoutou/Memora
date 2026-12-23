//! Limites d'usage de la synchronisation (#44) : un compte ne gêne pas les autres.
mod common;

use axum::http::StatusCode;
use common::{Service, TestDb, Tokens, request};
use memora_server::http;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use std::time::Duration;
use tokio::task::JoinSet;
use tower::ServiceExt;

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
    held.close().await.unwrap();
    drop(running);
    s.end().await;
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
    held.close().await.unwrap();
    drop(running);
    s.end().await;
}
