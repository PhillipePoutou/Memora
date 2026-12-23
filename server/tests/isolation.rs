//! T16 : deux comptes, chaque route. Conflits de version et valeurs invalides.
mod common;

use common::{Service, request};
use serde_json::{Value, json};
use uuid::Uuid;

const A: &str = "eleve-a@exemple.test";
const B: &str = "eleve-b@exemple.test";

#[tokio::test]
async fn another_account_sees_exactly_what_it_would_see_of_nothing() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let b = s.member(B).await;
    let mine = s.attach(&a.access, "ZZPROFIL").await;
    let profile = format!("/v1/profiles/{}", mine["id"].as_str().unwrap());
    let session = format!("/v1/sessions/{}", a.session);
    let nothing = [
        format!("/v1/profiles/{}", Uuid::new_v4()),
        format!("/v1/sessions/{}", Uuid::new_v4()),
    ];
    let change = json!({ "version": 1, "name": "Pris" });
    let stale = json!({ "version": 9, "name": "Pris" });
    for (method, path, absent, body) in [
        ("GET", &profile, &nothing[0], Value::Null),
        ("PUT", &profile, &nothing[0], change),
        // Ni 409 : la version d'un objet étranger ne se devine pas.
        ("PUT", &profile, &nothing[0], stale),
        ("DELETE", &profile, &nothing[0], Value::Null),
        ("DELETE", &session, &nothing[1], Value::Null),
    ] {
        let theirs = s.call(method, path, &b.access, body.clone()).await;
        let none = s.call(method, absent, &b.access, body).await;
        assert_eq!(theirs.headers, none.headers);
        assert_eq!(theirs.body, none.body);
        theirs.fails(404, "not_found");
    }
    // Les listes et l'export ne montrent que le compte de la session.
    for path in [
        "/v1/account",
        "/v1/account/export",
        "/v1/profiles",
        "/v1/sessions",
    ] {
        let seen = s
            .call("GET", path, &b.access, Value::Null)
            .await
            .expect(200)
            .to_string();
        for private in [A, "ZZPROFIL", &a.account, &a.session] {
            assert!(!seen.contains(private), "{path}");
        }
    }
    // Un propriétaire glissé dans la requête est refusé.
    let forged = json!({
        "request_key": Uuid::new_v4(), "name": "Pris", "account_id": a.account,
    });
    s.call("POST", "/v1/profiles", &b.access, forged)
        .await
        .fails(422, "body");

    let kept = s
        .call("GET", &profile, &a.access, Value::Null)
        .await
        .expect(200);
    assert_eq!(kept, mine);
    s.end().await;
}

#[tokio::test]
async fn the_same_request_key_belongs_to_each_account() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let b = s.member(B).await;
    // Le cœur compare la clé en texte : elle revient telle qu'envoyée.
    let key = Uuid::new_v4().to_string();
    let body = json!({ "request_key": key, "name": "Profil factice" });
    let send = async |token: &str| s.call("POST", "/v1/profiles", token, body.clone()).await;
    let (x, y) = tokio::join!(send(&a.access), send(&a.access));
    let mut codes = [x.status.as_u16(), y.status.as_u16()];
    codes.sort_unstable();
    assert_eq!(codes, [200, 201]);
    assert_eq!(x.body, y.body);
    assert_eq!(x.body["request_key"], body["request_key"]);
    let other = send(&b.access).await.expect(201);
    assert_ne!(other["id"], x.body["id"]);
    assert_eq!(s.count("profiles").await, 2);
    s.end().await;
}

#[tokio::test]
async fn every_private_route_needs_a_session() {
    let s = Service::new().await;
    let id = Uuid::new_v4();
    for (method, path) in [
        ("GET", "/v1/account".to_string()),
        ("GET", "/v1/account/export".into()),
        ("POST", "/v1/account/deletion".into()),
        ("GET", "/v1/sessions".into()),
        ("DELETE", "/v1/sessions/current".into()),
        ("DELETE", format!("/v1/sessions/{id}")),
        ("GET", "/v1/profiles".into()),
        ("POST", "/v1/profiles".into()),
        ("GET", format!("/v1/profiles/{id}")),
        ("PUT", format!("/v1/profiles/{id}")),
        ("DELETE", format!("/v1/profiles/{id}")),
        ("GET", format!("/v1/profiles/{id}/sync")),
        ("POST", format!("/v1/profiles/{id}/sync")),
        ("POST", format!("/v1/profiles/{id}/sync/withdrawal")),
        ("GET", format!("/v1/profiles/{id}/objects")),
        ("POST", format!("/v1/profiles/{id}/operations")),
    ] {
        for token in ["", "faux"] {
            let refused = s.call(method, &path, token, Value::Null).await;
            refused.fails(401, "session_required");
        }
    }
    s.call("GET", "/v1/health", "", Value::Null)
        .await
        .expect(204);
    s.call("GET", "/v1/inconnu", "", Value::Null)
        .await
        .fails(404, "not_found");
    let wrong = s.call("PATCH", "/v1/profiles", "", Value::Null).await;
    wrong.fails(405, "unreadable_request");
    s.end().await;
}

#[tokio::test]
async fn a_stale_version_conflicts_and_an_invalid_value_changes_nothing() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let profile = s.attach(&a.access, "Un").await;
    let path = format!("/v1/profiles/{}", profile["id"].as_str().unwrap());
    let put = async |version: Value, name: &str| {
        let body = json!({ "version": version, "name": name });
        s.call("PUT", &path, &a.access, body).await
    };
    let changed = put(json!(1), " Deux ").await.expect(200);
    assert_eq!(
        (&changed["version"], &changed["name"]),
        (&json!(2), &json!("Deux"))
    );
    put(json!(1), "Trois").await.fails(409, "version_conflict");
    put(json!(3), "Trois").await.fails(409, "version_conflict");
    for name in ["", "  ", "a\u{0}b", &"x".repeat(101)] {
        put(json!(2), name).await.fails(422, "name");
    }
    put(json!("deux"), "Trois").await.fails(422, "body");
    put(Value::Null, "Trois").await.fails(422, "body");

    // Deux écritures de la même version : une seule passe.
    let (x, y) = tokio::join!(put(json!(2), "Ici"), put(json!(2), "Là"));
    let mut codes = [x.status.as_u16(), y.status.as_u16()];
    codes.sort_unstable();
    assert_eq!(codes, [200, 409]);

    let mut broken = request("PUT", &path, &a.access, &json!({}), "192.0.2.1");
    *broken.body_mut() = "{".into();
    s.send(broken).await.fails(400, "unreadable_request");
    let huge = json!({ "version": 3, "name": "x".repeat(20_000) });
    let huge = s.call("PUT", &path, &a.access, huge).await;
    assert_eq!(huge.status.as_u16(), 413);
    s.call("DELETE", &path, &a.access, Value::Null)
        .await
        .expect(204);
    s.call("DELETE", &path, &a.access, Value::Null)
        .await
        .fails(404, "not_found");
    put(json!(3), "Trois").await.fails(404, "not_found");
    // Un envoi resté en attente ne fait pas revenir un profil effacé.
    let late = json!({ "request_key": profile["request_key"], "name": "Un" });
    s.call("POST", "/v1/profiles", &a.access, late.clone())
        .await
        .fails(404, "not_found");
    // La marque ne vaut que pour ce compte.
    let b = s.member(B).await;
    s.call("POST", "/v1/profiles", &b.access, late)
        .await
        .expect(201);
    s.end().await;
}

#[tokio::test]
async fn an_account_cannot_attach_profiles_without_end() {
    let s = Service::new().await;
    let a = s.member(A).await;
    for _ in 0..20 {
        s.attach(&a.access, "Profil factice").await;
    }
    let body = json!({ "request_key": Uuid::new_v4(), "name": "De trop" });
    let refused = s.call("POST", "/v1/profiles", &a.access, body).await;
    refused.fails(422, "too_many_profiles");
    s.end().await;
}
