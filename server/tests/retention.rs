//! Durées de conservation, journal sans donnée, suppressions rejouées.
mod common;

use common::{DAY, PASSWORD, Service, Tokens};
use memora_server::{mail::Message, purge};
use serde_json::{Value, json};

const A: &str = "eleve-a@exemple.test";
const B: &str = "eleve-b@exemple.test";

#[tokio::test]
async fn the_journal_holds_no_data_and_is_purged() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let profile = s.attach(&a.access, "ZZPROFIL").await;
    let path = format!(
        "/v1/profiles/{}?nom=ZZREQUETE",
        profile["id"].as_str().unwrap()
    );
    s.call("GET", &path, &a.access, Value::Null)
        .await
        .expect(200);
    s.call("GET", "/v1/ZZCHEMIN", &a.access, Value::Null)
        .await
        .expect(404);
    s.call("ZZMETHODE", "/v1/account", &a.access, Value::Null)
        .await
        .expect(405);
    s.log_in(A, "phrase-ZZFAUSSE").await.expect(401);

    let rows: Vec<String> = sqlx::query_scalar("SELECT j::text FROM journal j ORDER BY j::text")
        .fetch_all(&s.db.pool)
        .await
        .unwrap();
    let text = rows.join("\n");
    for absent in [
        "ZZ",
        "exemple.test",
        "192.0.2",
        &a.access,
        &a.refresh,
        &a.session,
    ] {
        assert!(!text.contains(absent), "{absent} dans {text}");
    }
    assert!(text.contains(&format!("GET,/v1/profiles/{{id}},200,{},1", a.account)));
    // Une rafale ne fait pas grandir le journal.
    for _ in 0..50 {
        s.call("GET", "/v1/ZZCHEMIN", "", Value::Null)
            .await
            .expect(404);
    }
    assert_eq!(s.count("journal").await, rows.len() as i64);
    let counted: i64 = sqlx::query_scalar("SELECT count FROM journal WHERE route = '?'")
        .fetch_one(&s.db.pool)
        .await
        .unwrap();
    assert_eq!(counted, 51);
    // Mots de passe, jetons et adresse réseau ne sont en clair nulle part dans la base.
    let all = s.dump().await;
    for absent in ["ZZSECRET", "ZZFAUSSE", "192.0.2", &a.access, &a.refresh] {
        assert!(!all.contains(absent), "{absent}");
    }

    s.advance(180 * DAY - 1);
    purge::run(&s.app).await.unwrap();
    assert_eq!(s.count("journal").await, rows.len() as i64);
    s.advance(1);
    purge::run(&s.app).await.unwrap();
    assert_eq!(s.count("journal").await, 0);
    s.end().await;
}

#[tokio::test]
async fn an_inactive_account_is_warned_then_erased() {
    let s = Service::new().await;
    s.member(A).await;
    let b = s.member(B).await;
    s.attach(&b.access, "ZZPROFIL").await;
    s.advance(365 * DAY - 1);
    purge::run(&s.app).await.unwrap();
    assert!(matches!(
        s.last_mail(A),
        Some(Message::ConfirmSignup { .. })
    ));
    s.advance(1);
    purge::run(&s.app).await.unwrap();
    let warning = Some(Message::InactiveAccount { days: 30 });
    assert_eq!(s.last_mail(A), warning);
    assert_eq!(s.last_mail(B), warning);
    let sent = s.mails.0.lock().unwrap().len();

    // A revient pendant le préavis, B non.
    s.advance(29 * DAY);
    s.log_in(A, PASSWORD).await.expect(201);
    purge::run(&s.app).await.unwrap();
    assert_eq!(s.count("accounts").await, 2);
    s.advance(DAY);
    purge::run(&s.app).await.unwrap();
    assert_eq!(s.mails.0.lock().unwrap().len(), sent);
    let left = s.dump().await;
    assert!(left.contains(A) && !left.contains(B) && !left.contains("ZZPROFIL"));
    s.log_in(A, PASSWORD).await.expect(201);

    // Marques et preuves partent à leur tour, celle du compte vivant reste.
    s.advance(365 * DAY - 1);
    purge::run(&s.app).await.unwrap();
    assert_eq!(
        (s.count("deletions").await, s.count("consents").await),
        (2, 2)
    );
    s.advance(1);
    purge::run(&s.app).await.unwrap();
    assert_eq!(
        (s.count("deletions").await, s.count("consents").await),
        (0, 1)
    );
    s.end().await;
}

#[tokio::test]
async fn expired_rows_are_purged() {
    let s = Service::new().await;
    let a = s.member(A).await;
    s.refresh(&a.refresh).await.expect(200);
    s.sign_up(B, PASSWORD).await.expect(202);
    purge::run(&s.app).await.unwrap();
    assert_eq!(
        (s.count("signups").await, s.count("sessions").await),
        (1, 1)
    );
    assert!(s.count("attempts").await > 0);
    s.advance(DAY);
    purge::run(&s.app).await.unwrap();
    assert_eq!(
        (s.count("signups").await, s.count("attempts").await),
        (0, 0)
    );
    assert!(!s.dump().await.contains(B));
    s.advance(89 * DAY);
    purge::run(&s.app).await.unwrap();
    assert_eq!(
        (s.count("sessions").await, s.count("refresh_tokens").await),
        (0, 0)
    );
    assert_eq!(s.count("accounts").await, 1);
    s.end().await;
}

/// Une base restaurée contient encore ce qui a été effacé depuis la sauvegarde.
#[tokio::test]
async fn deletions_are_replayed_on_a_restored_backup() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let b = s.member(B).await;
    s.attach(&a.access, "ZZPROFIL A").await;
    let detached = s.attach(&b.access, "ZZPROFIL B").await;
    s.attach(&b.access, "Profil gardé").await;
    let detached = detached["id"].as_str().unwrap();
    // Marques prises ailleurs : ici, la base est restée à l'état de la sauvegarde.
    let marks = format!(
        "account {} 1800000100\nprofile {detached} 1800000200\n",
        a.account
    );

    // Avertissement levé depuis par une connexion que la sauvegarde ignore.
    sqlx::query("UPDATE accounts SET warned_utc = 1")
        .execute(&s.db.pool)
        .await
        .unwrap();

    // Inscription en attente dans la sauvegarde, dont le compte a été supprimé depuis.
    s.sign_up("eleve-c@exemple.test", PASSWORD)
        .await
        .expect(202);

    // Une ligne abîmée arrête tout, sans suppression partielle.
    for broken in ["profile x 1\n", "autre", "compte 1 2 3\n"] {
        let refused = purge::replay(&s.app, &format!("{marks}{broken}")).await;
        assert!(refused.is_err());
        assert_eq!(s.count("accounts").await, 2);
    }
    for _ in 0..2 {
        purge::replay(&s.app, &marks).await.unwrap();
    }
    let left = s.dump().await;
    assert!(!left.contains(A) && !left.contains("ZZPROFIL") && !left.contains("eleve-c@"));
    // Une session révoquée depuis la sauvegarde ne revient pas : chacun se reconnecte.
    s.refresh(&b.refresh).await.fails(401, "session_expired");
    let warned = s.count("accounts WHERE warned_utc IS NOT NULL").await;
    assert_eq!(warned, 0);
    let b = Tokens::read(&s.log_in(B, PASSWORD).await.expect(201));
    let kept = s
        .call("GET", "/v1/profiles", &b.access, Value::Null)
        .await
        .expect(200);
    assert_eq!(kept["profiles"].as_array().unwrap().len(), 1);
    // Les marques rejouées ressortent, avec leur date d'origine.
    let again = purge::deletions(&s.app).await.unwrap();
    assert!(marks.lines().all(|line| again.contains(line)));
    s.end().await;
}

#[tokio::test]
async fn real_deletions_leave_marks_for_later() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let detached = s.attach(&a.access, "Un").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let kept = s.attach(&a.access, "Deux").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let path = format!("/v1/profiles/{detached}");
    s.call("DELETE", &path, &a.access, Value::Null)
        .await
        .expect(204);
    let body = json!({ "password": PASSWORD });
    s.call("POST", "/v1/account/deletion", &a.access, body)
        .await
        .expect(204);
    let marks = purge::deletions(&s.app).await.unwrap();
    let now = s.app.now();
    for line in [
        format!("profile {detached} {now}"),
        format!("profile {kept} {now}"),
        format!("account {} {now}", a.account),
    ] {
        assert!(marks.lines().any(|mark| mark == line), "{line}");
    }
    // La quatrième garde la clé d'envoi du profil détaché.
    assert_eq!(marks.lines().count(), 4);
    assert!(marks.lines().any(|mark| mark.starts_with("request ")));
    // La sortie se relit telle quelle, sur une base qui ne connaît rien.
    let other = Service::new().await;
    purge::replay(&other.app, &marks).await.unwrap();
    assert_eq!(purge::deletions(&other.app).await.unwrap(), marks);
    other.end().await;
    s.end().await;
}

#[tokio::test]
async fn a_blocked_journal_does_not_hold_the_answer() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let mut blocking = s.db.pool.begin().await.unwrap();
    // Laisse lire, mais plus écrire.
    sqlx::query("LOCK TABLE journal IN SHARE MODE")
        .execute(&mut *blocking)
        .await
        .unwrap();
    // Plus de requêtes que de connexions : aucune ne reste prise.
    for _ in 0..12 {
        let reply = s.call("GET", "/v1/account", &a.access, Value::Null);
        let reply = tokio::time::timeout(std::time::Duration::from_secs(3), reply).await;
        reply.unwrap().expect(200);
    }
    blocking.rollback().await.unwrap();
    s.end().await;
}
