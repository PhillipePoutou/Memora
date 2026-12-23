//! Expiration, renouvellement, révocation et limitation des essais.
mod common;

use common::{DAY, PASSWORD, Service, Tokens, request};
use memora_server::config::Rules;
use serde_json::{Value, json};

const A: &str = "eleve-a@exemple.test";
const B: &str = "eleve-b@exemple.test";

async fn reads(s: &Service, access: &str) -> u16 {
    let reply = s.call("GET", "/v1/account", access, Value::Null).await;
    reply.status.as_u16()
}

#[tokio::test]
async fn an_expired_session_is_renewed_without_a_password() {
    let s = Service::new().await;
    let first = s.member(A).await;
    s.advance(899);
    assert_eq!(reads(&s, &first.access).await, 200);
    s.advance(1);
    assert_eq!(reads(&s, &first.access).await, 401);
    let next = Tokens::read(&s.refresh(&first.refresh).await.expect(200));
    assert_eq!(next.session, first.session);
    assert_eq!(next.account, first.account);
    assert_eq!(reads(&s, &next.access).await, 200);
    assert_eq!(reads(&s, &first.access).await, 401);

    // 90 jours sans renouvellement ferment la session. Chaque renouvellement repousse.
    s.advance(89 * DAY);
    let next = Tokens::read(&s.refresh(&next.refresh).await.expect(200));
    s.advance(90 * DAY);
    s.refresh(&next.refresh).await.fails(401, "session_expired");
    assert_eq!(s.count("sessions").await, 0);
    // Le compte, lui, reste.
    s.log_in(A, PASSWORD).await.expect(201);
    s.end().await;
}

#[tokio::test]
async fn a_lost_answer_can_be_asked_again_but_a_copied_token_closes_the_session() {
    let s = Service::new().await;
    let first = s.member(A).await;
    let lost = Tokens::read(&s.refresh(&first.refresh).await.expect(200));
    s.advance(60);
    let retried = Tokens::read(&s.refresh(&first.refresh).await.expect(200));
    assert_eq!(reads(&s, &retried.access).await, 200);
    assert_eq!(reads(&s, &lost.access).await, 401);

    // Un très ancien jeton est reconnu aussi, pas seulement le précédent.
    let next = Tokens::read(&s.refresh(&retried.refresh).await.expect(200));
    let last = Tokens::read(&s.refresh(&next.refresh).await.expect(200));
    s.advance(61);
    s.refresh(&first.refresh)
        .await
        .fails(401, "session_expired");
    assert_eq!(reads(&s, &last.access).await, 401);
    s.refresh(&last.refresh).await.fails(401, "session_expired");
    assert_eq!(s.count("refresh_tokens").await, 0);
    s.end().await;
}

#[tokio::test]
async fn renewals_at_once_leave_one_usable_token() {
    let s = Service::new().await;
    let first = s.member(A).await;
    let (x, y, z) = tokio::join!(
        s.refresh(&first.refresh),
        s.refresh(&first.refresh),
        s.refresh(&first.refresh)
    );
    for reply in [x, y, z] {
        reply.expect(200);
    }
    let usable: i64 =
        sqlx::query_scalar("SELECT count(*) FROM refresh_tokens WHERE spent_utc IS NULL")
            .fetch_one(&s.db.pool)
            .await
            .unwrap();
    assert_eq!(usable, 1);
    s.end().await;
}

#[tokio::test]
async fn revoking_another_device_is_immediate() {
    let s = Service::new().await;
    let kept = s.member(A).await;
    let lost = Tokens::read(&s.log_in(A, PASSWORD).await.expect(201));
    let listed = s
        .call("GET", "/v1/sessions", &kept.access, Value::Null)
        .await
        .expect(200);
    let listed = listed["sessions"].as_array().unwrap();
    assert_eq!(listed.len(), 2);
    let current: Vec<_> = listed.iter().filter(|x| x["current"] == true).collect();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0]["id"], kept.session);

    let path = format!("/v1/sessions/{}", lost.session);
    s.call("DELETE", &path, &kept.access, Value::Null)
        .await
        .expect(204);
    assert_eq!(reads(&s, &lost.access).await, 401);
    s.refresh(&lost.refresh).await.fails(401, "session_expired");
    assert_eq!(reads(&s, &kept.access).await, 200);
    s.call("DELETE", &path, &kept.access, Value::Null)
        .await
        .fails(404, "not_found");
    s.end().await;
}

#[tokio::test]
async fn attempts_are_limited_alike_for_known_and_unknown_addresses() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let body = |email: &str, password: &str| json!({ "email": email, "password": password });
    let from = async |email: &str, password: &str, network: &str| {
        let body = body(email, password);
        s.send(request("POST", "/v1/sessions", "", &body, network))
            .await
    };
    for email in [A, B] {
        for _ in 0..10 {
            let refused = from(email, "phrase-factice-fausse", "198.51.100.7").await;
            refused.fails(401, "invalid_credentials");
        }
        // Même le bon mot de passe attend.
        let blocked = from(email, PASSWORD, "198.51.100.7").await;
        assert_eq!(blocked.headers["retry-after"], "900");
        blocked.fails(429, "too_many_attempts");
    }
    // Le titulaire n'est bloqué ni sur sa session, ni depuis un autre réseau.
    assert_eq!(reads(&s, &a.access).await, 200);
    from(A, PASSWORD, "203.0.113.9").await.expect(201);
    s.advance(15 * 60);
    from(A, PASSWORD, "198.51.100.7").await.expect(201);

    // Une adresse ne reçoit pas plus de cinq messages par heure.
    let before = s.mails.0.lock().unwrap().len();
    for _ in 0..5 {
        s.sign_up(B, PASSWORD).await.expect(202);
    }
    s.sign_up(B, PASSWORD).await.fails(429, "too_many_attempts");
    assert_eq!(s.mails.0.lock().unwrap().len(), before + 5);
    s.end().await;
}

#[tokio::test]
async fn the_network_comes_from_the_proxy_only_when_it_is_trusted() {
    for trusted in [false, true] {
        let rules = Rules {
            trusted_proxy: trusted,
            ..Rules::default()
        };
        let s = Service::with(rules).await;
        let body = json!({ "email": A, "password": "phrase-factice-fausse" });
        let mut last = 0;
        for client in 0..11 {
            // La première valeur est écrite par le client, la dernière par le relais.
            let mut request = request("POST", "/v1/sessions", "", &body, "127.0.0.1");
            let forwarded = format!("203.0.113.{client}, 198.51.100.{client}");
            request
                .headers_mut()
                .insert("x-forwarded-for", forwarded.parse().unwrap());
            last = s.send(request).await.status.as_u16();
        }
        assert_eq!(last, if trusted { 401 } else { 429 });
        s.end().await;
    }
}
