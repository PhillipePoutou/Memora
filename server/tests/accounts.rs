//! Inscription, lecture, export et suppression d'un compte.
mod common;

use common::{DAY, PASSWORD, Service, Tokens};
use memora_server::mail::{Delivery, Mailer, Message, NoMailer};
use serde_json::{Value, json};
use std::sync::Arc;

const A: &str = "eleve-a@exemple.test";
const B: &str = "eleve-b@exemple.test";

#[tokio::test]
async fn signing_up_never_tells_whether_the_account_exists() {
    let s = Service::new().await;
    s.member(A).await;
    let known = s.sign_up(A, "autre-phrase-factice").await;
    let unknown = s.sign_up(B, "autre-phrase-factice").await;
    assert_eq!(known.status, unknown.status);
    assert_eq!(known.body, unknown.body);
    known.expect(202);
    // Seul le titulaire de l'adresse voit la différence.
    assert_eq!(s.last_mail(A), Some(Message::AlreadyRegistered));
    assert!(matches!(
        s.last_mail(B),
        Some(Message::ConfirmSignup { .. })
    ));

    // Même chose à la connexion : compte absent, non confirmé ou mauvais mot de passe.
    for email in [A, B, "personne@exemple.test"] {
        let refused = s.log_in(email, "phrase-factice-fausse").await;
        refused.fails(401, "invalid_credentials");
    }
    // Le mot de passe du compte n'a pas changé.
    s.log_in(A, PASSWORD).await.expect(201);
    s.end().await;
}

#[tokio::test]
async fn accounts_stay_closed_before_fifteen() {
    let s = Service::new().await;
    let version = s.app.rules.consent_version.clone();
    for age in [json!("under_15"), Value::Null] {
        let body = json!({
            "email": A, "password": PASSWORD, "age_band": age, "consent_version": version,
        });
        let refused = s.call("POST", "/v1/accounts", "", body).await;
        refused.fails(403, "parental_consent_unavailable");
    }
    let absent = json!({ "email": A, "password": PASSWORD, "consent_version": version });
    let refused = s.call("POST", "/v1/accounts", "", absent).await;
    refused.fails(403, "parental_consent_unavailable");
    assert_eq!(s.count("signups").await, 0);
    assert_eq!(s.last_mail(A), None);
    assert!(!s.dump().await.contains(A));
    s.end().await;
}

#[tokio::test]
async fn invalid_values_are_refused_without_being_repeated() {
    let s = Service::new().await;
    let good = json!({
        "email": A, "password": PASSWORD, "age_band": "15_or_over",
        "consent_version": s.app.rules.consent_version,
    });
    for (field, value, code) in [
        ("email", json!("ZZMARQUE"), "email"),
        ("password", json!("ZZMARQUE"), "password"),
        ("password", json!("x".repeat(129)), "password"),
        ("age_band", json!("ZZMARQUE"), "age_band"),
        ("consent_version", json!("ZZMARQUE"), "consent_version"),
        ("email", json!(["ZZMARQUE"]), "body"),
        // L'inscription ne propose aucun choix d'univers.
        ("universe", json!("ZZMARQUE"), "body"),
    ] {
        let mut body = good.clone();
        body[field] = value;
        s.call("POST", "/v1/accounts", "", body)
            .await
            .fails(422, code);
    }
    assert_eq!(s.count("signups").await, 0);
    s.end().await;
}

#[tokio::test]
async fn confirmation_needs_the_password_and_expires() {
    let s = Service::new().await;
    // Un tiers inscrit l'adresse de A. A ouvre le message sans connaître ce mot de passe.
    s.sign_up(A, "phrase-du-tiers-factice").await.expect(202);
    let foreign = s.signup_token(A);
    s.confirm(&foreign, PASSWORD)
        .await
        .fails(422, "confirmation");
    // A s'inscrit à son tour, sans être gêné par la première demande.
    s.sign_up(A, PASSWORD).await.expect(202);
    let own = s.signup_token(A);
    s.confirm(&own, PASSWORD).await.expect(204);
    s.log_in(A, PASSWORD).await.expect(201);
    // La demande du tiers ne vaut plus rien, une confirmation ne sert qu'une fois.
    s.confirm(&foreign, "phrase-du-tiers-factice")
        .await
        .fails(422, "confirmation");
    s.confirm(&own, PASSWORD).await.fails(422, "confirmation");
    s.confirm("inconnu", PASSWORD)
        .await
        .fails(422, "confirmation");
    assert_eq!(s.count("signups").await, 0);

    s.sign_up(B, PASSWORD).await.expect(202);
    let late = s.signup_token(B);
    s.advance(DAY);
    s.confirm(&late, PASSWORD).await.fails(422, "confirmation");
    assert_eq!(s.count("accounts").await, 1);
    s.end().await;
}

/// Répété : un interblocage n'apparaît qu'une fois sur quelques-unes.
#[tokio::test]
async fn confirmations_at_once_create_one_account() {
    let s = Service::new().await;
    for round in 0..12 {
        let email = format!("eleve-{round}@exemple.test");
        s.sign_up(&email, PASSWORD).await.expect(202);
        let first = s.signup_token(&email);
        s.sign_up(&email, PASSWORD).await.expect(202);
        let second = s.signup_token(&email);
        let (x, y, z) = tokio::join!(
            s.confirm(&first, PASSWORD),
            s.confirm(&second, PASSWORD),
            s.confirm(&first, PASSWORD)
        );
        let mut codes = [x, y, z].map(|r| r.status.as_u16());
        codes.sort_unstable();
        assert_eq!(codes, [204, 422, 422]);
        s.advance(15 * 60);
    }
    assert_eq!(s.count("accounts").await, 12);
    assert_eq!(s.count("consents").await, 12);
    s.end().await;
}

/// Détachements, inscription et confirmation pendant la suppression du compte.
#[tokio::test]
async fn deleting_an_account_never_waits_in_a_circle() {
    let s = Service::new().await;
    for round in 0..8 {
        let email = format!("eleve-{round}@exemple.test");
        s.sign_up(&email, PASSWORD).await.expect(202);
        let spare = s.signup_token(&email);
        s.sign_up(&email, PASSWORD).await.expect(202);
        let used = s.signup_token(&email);
        s.confirm(&used, PASSWORD).await.expect(204);
        let a = Tokens::read(&s.log_in(&email, PASSWORD).await.expect(201));
        let mut paths = Vec::new();
        for _ in 0..4 {
            let profile = s.attach(&a.access, "Profil factice").await;
            paths.push(format!("/v1/profiles/{}", profile["id"].as_str().unwrap()));
        }
        let detach = |at: usize| s.call("DELETE", &paths[at], &a.access, Value::Null);
        let body = json!({ "password": PASSWORD });
        // Le calcul du mot de passe prend du temps : les autres partent un peu après.
        let later = async |at: usize| {
            tokio::time::sleep(std::time::Duration::from_millis(20 + 5 * at as u64)).await;
            detach(at).await
        };
        let (gone, w, x, y, z, late) = tokio::join!(
            s.call("POST", "/v1/account/deletion", &a.access, body),
            later(0),
            later(1),
            later(2),
            later(3),
            s.confirm(&spare, PASSWORD)
        );
        gone.expect(204);
        late.fails(422, "confirmation");
        for reply in [w, x, y, z] {
            assert!(
                [204, 401, 404].contains(&reply.status.as_u16()),
                "{}",
                reply.body
            );
        }
        s.advance(15 * 60);
    }
    assert_eq!(s.count("accounts").await, 0);
    s.end().await;
}

#[tokio::test]
async fn logging_out_keeps_the_account_and_deleting_it_leaves_nothing() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let b = s.member(B).await;
    s.attach(&a.access, "ZZPROFIL A").await;
    s.attach(&b.access, "ZZPROFIL B").await;

    // Déconnexion : tout est retrouvé ensuite.
    s.call("DELETE", "/v1/sessions/current", &a.access, Value::Null)
        .await
        .expect(204);
    let gone = s.call("GET", "/v1/account", &a.access, Value::Null).await;
    gone.fails(401, "session_required");
    s.refresh(&a.refresh).await.fails(401, "session_expired");
    let a = Tokens::read(&s.log_in(A, PASSWORD).await.expect(201));
    let kept = s
        .call("GET", "/v1/profiles", &a.access, Value::Null)
        .await
        .expect(200);
    assert_eq!(kept["profiles"][0]["name"], "ZZPROFIL A");

    // Suppression : le mot de passe est redemandé.
    let delete = |password: &str| json!({ "password": password });
    let path = "/v1/account/deletion";
    let refused = s
        .call("POST", path, &a.access, delete("phrase-factice-fausse"))
        .await;
    refused.fails(403, "wrong_password");
    s.sign_up(A, PASSWORD).await.expect(202);
    s.call("POST", path, &a.access, delete(PASSWORD))
        .await
        .expect(204);

    s.call("GET", "/v1/account", &a.access, Value::Null)
        .await
        .fails(401, "session_required");
    s.refresh(&a.refresh).await.fails(401, "session_expired");
    s.log_in(A, PASSWORD)
        .await
        .fails(401, "invalid_credentials");
    let left = s.dump().await;
    assert!(!left.contains(A) && !left.contains("ZZPROFIL A"));
    // Il ne reste de A que la marque de suppression et la preuve de l'accord.
    assert_eq!(left.matches(&a.account).count(), 2);
    let proof: i64 =
        sqlx::query_scalar("SELECT withdrawn_utc FROM consents WHERE withdrawn_utc IS NOT NULL")
            .fetch_one(&s.db.pool)
            .await
            .unwrap();
    assert_eq!(proof, s.app.now());

    // B n'a rien perdu, et l'adresse de A peut resservir.
    let kept = s
        .call("GET", "/v1/profiles", &b.access, Value::Null)
        .await
        .expect(200);
    assert_eq!(kept["profiles"].as_array().unwrap().len(), 1);
    let again = s.member(A).await;
    assert_ne!(again.account, a.account);
    let empty = s
        .call("GET", "/v1/profiles", &again.access, Value::Null)
        .await
        .expect(200);
    assert_eq!(empty, json!({ "profiles": [] }));
    s.end().await;
}

#[tokio::test]
async fn the_export_holds_everything_but_secrets() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let a = Tokens::read(&s.refresh(&a.refresh).await.expect(200));
    s.member(B).await;
    let profile = s.attach(&a.access, "Profil factice").await;
    let export = s
        .call("GET", "/v1/account/export", &a.access, Value::Null)
        .await;
    assert_eq!(export.headers["cache-control"], "no-store");
    let export = export.expect(200);
    assert_eq!(export["account"]["email"], A);
    assert_eq!(export["account"]["age_band"], "15_or_over");
    assert_eq!(export["consents"][0]["purpose"], "account");
    assert_eq!(export["sessions"][0]["label"], "Appareil factice");
    assert_eq!(export["profiles"], json!([profile]));
    assert_eq!(export["journal"][0]["route"], "/v1/profiles");
    // Toute table tenue par compte ou par session est connue de ce test.
    let owned: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT table_name::text FROM information_schema.columns
         WHERE table_schema = 'public' AND column_name IN ('account_id', 'session_id') ORDER BY 1",
    )
    .fetch_all(&s.db.pool)
    .await
    .unwrap();
    assert_eq!(
        owned,
        [
            "consents",
            "journal",
            "profiles",
            "refresh_tokens",
            "sessions"
        ]
    );
    // Chaque colonne tenue sur ce compte y figure, sauf les secrets.
    for (table, held) in [
        ("accounts", &export["account"]),
        ("consents", &export["consents"][0]),
        ("sessions", &export["sessions"][0]),
        ("refresh_tokens", &export["renewals"][0]),
        ("profiles", &export["profiles"][0]),
        ("journal", &export["journal"][0]),
    ] {
        let columns: Vec<String> = sqlx::query_scalar(
            "SELECT column_name::text FROM information_schema.columns
             WHERE table_schema = 'public' AND table_name = $1",
        )
        .bind(table)
        .fetch_all(&s.db.pool)
        .await
        .unwrap();
        for column in columns {
            let left_out = [
                "account_id",
                "password_hash",
                "token_hash",
                "access_hash",
                "access_expires_utc",
            ];
            let shown = held.get(&column).is_some();
            assert_ne!(
                shown,
                left_out.contains(&column.as_str()),
                "{table}.{column}"
            );
        }
    }
    let text = export.to_string();
    for absent in [B, PASSWORD, "argon2", "hash", &a.access, &a.refresh] {
        assert!(!text.contains(absent), "{absent}");
    }
    s.end().await;
}

/// Messagerie qui ne répond jamais.
struct Stuck;

impl Mailer for Stuck {
    fn send<'a>(&'a self, _: &'a str, _: Message) -> Delivery<'a> {
        Box::pin(std::future::pending())
    }
}

#[tokio::test]
async fn a_message_that_cannot_leave_keeps_nothing() {
    let mut s = Service::new().await;
    let mailers: [Arc<dyn Mailer>; 2] = [Arc::new(NoMailer), Arc::new(Stuck)];
    for mailer in mailers {
        s.app.mailer = mailer;
        s.rebuild();
        s.sign_up(A, PASSWORD).await.fails(503, "unavailable");
        assert!(!s.dump().await.contains(A));
    }
    s.end().await;
}
