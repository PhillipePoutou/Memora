//! Synchronisation (#44) : accords, écritures concurrentes, cloisonnement, effacement.
mod common;

use common::{DAY, Reply, Service, Tokens};
use memora_server::purge;
use serde_json::{Value, json};
use uuid::Uuid;

const A: &str = "eleve-a@exemple.test";
const B: &str = "eleve-b@exemple.test";

/// Profil rattaché vu d'un appareil.
struct Device<'s> {
    service: &'s Service,
    token: String,
    profile: String,
}

impl<'s> Device<'s> {
    async fn new(service: &'s Service, tokens: &Tokens) -> Self {
        let profile = service.attach(&tokens.access, "Profil factice").await;
        Self {
            service,
            token: tokens.access.clone(),
            profile: profile["id"].as_str().unwrap().into(),
        }
    }
    async fn call(&self, method: &str, path: &str, body: Value) -> Reply {
        let path = format!("/v1/profiles/{}/{path}", self.profile);
        self.service.call(method, &path, &self.token, body).await
    }
    async fn agree(&self, usage: &str) -> Value {
        let body = json!({ "usage": usage, "consent_version": "2026-12" });
        self.call("POST", "sync", body).await.expect(200)
    }
    async fn withdraw(&self, usage: &str, erase: bool) -> Value {
        let body = json!({ "usage": usage, "erase": erase });
        self.call("POST", "sync/withdrawal", body).await.expect(200)
    }
    async fn epoch(&self) -> String {
        let state = self.call("GET", "sync", Value::Null).await.expect(200);
        state["epoch"].as_str().unwrap().into()
    }
    async fn send(&self, operations: Value) -> Reply {
        let body = json!({ "epoch": self.epoch().await, "operations": operations });
        self.call("POST", "operations", body).await
    }
    /// Issue et révision d'une seule opération.
    async fn write(&self, kind: &str, id: &str, base: i64, content: Value) -> (String, i64) {
        let sent = self.send(json!([operation(kind, id, base, content)])).await;
        let result = &sent.expect(200)["results"][0];
        let status = result["status"].as_str().unwrap().to_string();
        (status, result["revision"].as_i64().unwrap())
    }
    async fn read(&self, after: i64) -> Reply {
        let path = format!("objects?epoch={}&after={after}", self.epoch().await);
        self.call("GET", &path, Value::Null).await
    }
}

fn operation(kind: &str, id: &str, base: i64, content: Value) -> Value {
    json!({ "key": Uuid::new_v4(), "kind": kind, "id": id, "base": base, "content": content })
}

fn done(status: &str, revision: i64) -> (String, i64) {
    (status.into(), revision)
}

#[tokio::test]
async fn an_account_alone_synchronises_nothing() {
    let s = Service::new().await;
    let device = Device::new(&s, &s.member(A).await).await;
    let state = device.call("GET", "sync", Value::Null).await.expect(200);
    assert_eq!(
        state,
        json!({ "reviews": false, "documents": false, "epoch": null, "head": 0 })
    );
    let batch = json!({ "epoch": Uuid::new_v4(), "operations": [] });
    device
        .call("POST", "operations", batch)
        .await
        .fails(403, "sync_inactive");
    let read = format!("objects?epoch={}&after=0", Uuid::new_v4());
    device
        .call("GET", &read, Value::Null)
        .await
        .fails(403, "sync_inactive");
    let old = json!({ "usage": "reviews", "consent_version": "2020-01" });
    device
        .call("POST", "sync", old)
        .await
        .fails(422, "consent_version");
    assert_eq!(s.count("sync_profiles").await, 0);

    // L'accord est distinct de celui du compte, daté, et répétable sans effet.
    let agreed = device.agree("reviews").await;
    assert_eq!(device.agree("reviews").await, agreed);
    let consents = "SELECT purpose || ' ' || (withdrawn_utc IS NULL) FROM consents ORDER BY 1";
    let consents = async || -> Vec<String> {
        let found = sqlx::query_scalar(consents).fetch_all(&s.db.pool).await;
        found.unwrap()
    };
    assert_eq!(consents().await, ["account true", "sync_reviews true"]);
    device.withdraw("reviews", false).await;
    assert_eq!(consents().await, ["account true", "sync_reviews false"]);
    s.end().await;
}

/// N1 et N2 : une pièce ne part que si les deux accords sont actifs.
#[tokio::test]
async fn a_document_needs_both_agreements() {
    let s = Service::new().await;
    let tokens = s.member(A).await;
    for (reviews, documents) in [(false, false), (true, false), (false, true), (true, true)] {
        let device = Device::new(&s, &tokens).await;
        if documents {
            device.agree("documents").await;
        }
        if reviews {
            device.agree("reviews").await;
        }
        let state = device.call("GET", "sync", Value::Null).await.expect(200);
        assert_eq!(
            (&state["reviews"], &state["documents"]),
            (&json!(reviews), &json!(documents))
        );
        let epoch = state["epoch"]
            .as_str()
            .map_or(Uuid::new_v4(), |epoch| epoch.parse().expect("époque"));
        // Le J du même envoi n'est pas gardé non plus : tout ou rien.
        let batch = json!({ "epoch": epoch, "operations": [
            operation("subject", "a", 0, json!({ "v": 1 })),
            operation("document", "b", 0, json!({ "name": "ZZPIECE" })),
        ]});
        let sent = device.call("POST", "operations", batch).await;
        match (reviews, documents) {
            (true, true) => {
                sent.expect(200);
            }
            (true, false) => sent.fails(403, "documents_inactive"),
            _ => sent.fails(403, "sync_inactive"),
        }
        assert_eq!(s.dump().await.contains("ZZPIECE"), reviews && documents);
        if reviews && documents {
            // N3 : l'arrêt efface les pièces, garde les J et coupe les transferts.
            let before = device.epoch().await;
            device.withdraw("documents", false).await;
            assert!(!s.dump().await.contains("ZZPIECE"));
            assert_ne!(device.epoch().await, before);
            let late = json!([operation("document", "c", 0, json!({ "name": "ZZPIECE" }))]);
            device.send(late).await.fails(403, "documents_inactive");
            let page = device.read(0).await.expect(200);
            assert_eq!(page["objects"].as_array().unwrap().len(), 1);
            assert_eq!(page["objects"][0]["kind"], "subject");
        }
    }
    s.end().await;
}

#[tokio::test]
async fn stopping_reviews_suspends_documents_and_keeps_their_setting() {
    let s = Service::new().await;
    let device = Device::new(&s, &s.member(A).await).await;
    device.agree("reviews").await;
    device.agree("documents").await;
    device
        .write("document", "b", 0, json!({ "name": "ZZPIECE" }))
        .await;
    device.write("subject", "a", 0, json!({ "v": 1 })).await;
    let kept = device.withdraw("reviews", false).await;
    assert_eq!(
        (&kept["reviews"], &kept["documents"]),
        (&json!(false), &json!(true))
    );
    device.read(0).await.fails(403, "sync_inactive");
    assert_eq!(s.count("sync_objects").await, 2);
    let erased = device.withdraw("reviews", true).await;
    assert_eq!(erased["documents"], true);
    assert_ne!(erased["epoch"], kept["epoch"]);
    assert_eq!(s.count("sync_objects").await, 0);
    // Aucune marque : l'appareil garde les siens et peut les renvoyer.
    assert_eq!(s.count("deletions").await, 0);
    s.end().await;
}

#[tokio::test]
async fn a_repeated_operation_is_written_once() {
    let s = Service::new().await;
    let device = Device::new(&s, &s.member(A).await).await;
    device.agree("reviews").await;
    let first = operation("cycle", "a", 0, json!({ "score": 40 }));
    let sent = device.send(json!([first])).await.expect(200);
    assert_eq!(sent["results"][0]["status"], "accepted");
    // Réponse perdue, puis un autre appareil écrit par-dessus.
    assert_eq!(
        device.write("cycle", "a", 1, json!({ "score": 41 })).await,
        done("accepted", 2)
    );
    let again = device.send(json!([first])).await.expect(200);
    assert_eq!(again, sent);
    let page = device.read(0).await.expect(200);
    assert_eq!(
        page["objects"],
        json!([{ "kind": "cycle", "id": "a", "revision": 2, "content": { "score": 41 } }])
    );
    assert_eq!((&page["next"], &page["more"]), (&json!(2), &json!(false)));
    let twice = json!([first, first]);
    device.send(twice).await.fails(422, "operations");
    s.end().await;
}

/// 40 % et 90 % envoyés ensemble : le second n'écrase rien.
#[tokio::test]
async fn an_outdated_device_overwrites_nothing() {
    let s = Service::new().await;
    let device = Device::new(&s, &s.member(A).await).await;
    device.agree("reviews").await;
    let (x, y) = tokio::join!(
        device.write("cycle", "a", 0, json!({ "score": 40 })),
        device.write("cycle", "a", 0, json!({ "score": 90 })),
    );
    let mut statuses = [x.0, y.0];
    statuses.sort();
    assert_eq!(statuses, ["accepted", "conflict"]);
    assert_eq!(s.count("sync_objects").await, 1);
    // Un conflit n'empêche pas les autres opérations de l'envoi.
    let mixed = json!([
        operation("cycle", "a", 0, json!({})),
        operation("subject", "b", 0, json!({}))
    ]);
    let results = device.send(mixed).await.expect(200);
    assert_eq!(results["results"][0]["status"], "conflict");
    assert_eq!(results["results"][0]["revision"], 1);
    assert_eq!(results["results"][1]["status"], "accepted");
    s.end().await;
}

#[tokio::test]
async fn a_deletion_reaches_everyone_and_is_not_undone_by_a_late_device() {
    let s = Service::new().await;
    let device = Device::new(&s, &s.member(A).await).await;
    device.agree("reviews").await;
    device
        .write("support", "a", 0, json!({ "front": "ZZTEXTE" }))
        .await;
    assert_eq!(
        device.write("support", "a", 1, Value::Null).await,
        done("accepted", 2)
    );
    assert!(!s.dump().await.contains("ZZTEXTE"));
    let late = device
        .write("support", "a", 1, json!({ "front": "ZZTEXTE" }))
        .await;
    assert_eq!(late, done("conflict", 2));
    let page = device.read(1).await.expect(200);
    assert_eq!(page["objects"][0]["content"], Value::Null);

    // Un an après, la marque part, et un curseur antérieur doit tout relire.
    device.write("subject", "b", 0, json!({})).await;
    s.advance(366 * DAY);
    let tokens = Tokens::read(&s.log_in(A, common::PASSWORD).await.expect(201));
    purge::run(&s.app).await.unwrap();
    let device = Device {
        token: tokens.access,
        ..device
    };
    assert_eq!(s.count("sync_objects").await, 1);
    device.read(1).await.fails(409, "cursor_expired");
    device.read(2).await.expect(200);
    // La suite d'une lecture entière n'est pas une absence.
    device.read(0).await.expect(200);
    let path = format!("objects?epoch={}&after=1&whole=true", device.epoch().await);
    let page = device.call("GET", &path, Value::Null).await.expect(200);
    assert_eq!(page["objects"].as_array().unwrap().len(), 1);
    s.end().await;
}

#[tokio::test]
async fn pages_follow_one_another_without_gap() {
    let s = Service::new().await;
    let device = Device::new(&s, &s.member(A).await).await;
    device.agree("reviews").await;
    let mut sent = Vec::new();
    for number in 0..200 {
        sent.push(operation("notion", &format!("n{number}"), 0, json!({})));
    }
    device.send(json!(sent)).await.expect(200);
    sent.push(operation("notion", "trop", 0, json!({})));
    device.send(json!(sent)).await.fails(422, "operations");
    // Quatre objets qui ne tiennent pas dans une seule page.
    for name in ["x", "y", "z", "zz"] {
        let large = json!({ "data": "x".repeat(1_900_000) });
        assert_eq!(device.write("picture", name, 0, large).await.0, "accepted");
    }
    let (mut after, mut seen, mut pages) = (0, Vec::new(), 0);
    loop {
        let page = device.read(after).await.expect(200);
        for object in page["objects"].as_array().unwrap() {
            seen.push(object["revision"].as_i64().unwrap());
        }
        after = page["next"].as_i64().unwrap();
        pages += 1;
        if page["more"] == false {
            break;
        }
    }
    assert_eq!(seen, (1..=204).collect::<Vec<_>>());
    assert_eq!((after, pages), (204, 3));
    let huge = json!([operation(
        "picture",
        "w",
        0,
        json!({ "data": "x".repeat(2_100_000) })
    )]);
    device.send(huge).await.fails(422, "too_large");
    let beyond = json!([operation(
        "picture",
        "w",
        0,
        json!({ "data": "x".repeat(9_000_000) })
    )]);
    assert_eq!(device.send(beyond).await.status.as_u16(), 413);
    s.end().await;
}

#[tokio::test]
async fn an_impossible_request_writes_nothing() {
    let s = Service::new().await;
    let device = Device::new(&s, &s.member(A).await).await;
    device.agree("reviews").await;
    let missing = json!({ "key": Uuid::new_v4(), "kind": "subject", "id": "a", "base": 0 });
    for (refused, code) in [
        (operation("timetable", "a", 0, json!({})), "kind"),
        (
            operation("subject", "copie de maths.pdf", 0, json!({})),
            "id",
        ),
        (operation("subject", "a", -1, json!({})), "operations"),
        (missing, "body"),
    ] {
        let batch = json!([operation("subject", "bon", 0, json!({})), refused]);
        device.send(batch).await.fails(422, code);
    }
    assert_eq!(s.count("sync_objects").await, 0);
    let other = json!({ "epoch": Uuid::new_v4(), "operations": [] });
    device
        .call("POST", "operations", other)
        .await
        .fails(409, "epoch_changed");
    for after in ["-1", "1", "x"] {
        let path = format!("objects?epoch={}&after={after}", device.epoch().await);
        device
            .call("GET", &path, Value::Null)
            .await
            .fails(422, "cursor");
    }
    s.end().await;
}

/// T16 et N7 : ni un autre compte, ni un autre profil du même compte.
#[tokio::test]
async fn profiles_and_accounts_never_mix() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let b = s.member(B).await;
    let first = Device::new(&s, &a).await;
    let second = Device::new(&s, &a).await;
    for device in [&first, &second] {
        device.agree("reviews").await;
    }
    first
        .write("subject", "a", 0, json!({ "name": "ZZMATIERE" }))
        .await;
    assert_eq!(second.read(0).await.expect(200)["objects"], json!([]));
    assert_eq!(
        second.write("subject", "a", 0, json!({})).await,
        done("accepted", 1)
    );

    let epoch = first.epoch().await;
    let stranger = Device {
        service: &s,
        token: b.access.clone(),
        profile: first.profile.clone(),
    };
    let nobody = Device {
        service: &s,
        token: b.access.clone(),
        profile: Uuid::new_v4().to_string(),
    };
    let agreement = json!({ "usage": "reviews", "consent_version": "2026-12" });
    for (method, path, body) in [
        ("GET", "sync".to_string(), Value::Null),
        ("POST", "sync".into(), agreement),
        (
            "POST",
            "sync/withdrawal".into(),
            json!({ "usage": "reviews", "erase": true }),
        ),
        ("GET", format!("objects?epoch={epoch}&after=0"), Value::Null),
        (
            "POST",
            "operations".into(),
            json!({ "epoch": epoch, "operations": [] }),
        ),
    ] {
        let theirs = stranger.call(method, &path, body.clone()).await;
        let none = nobody.call(method, &path, body.clone()).await;
        assert_eq!((&theirs.headers, &theirs.body), (&none.headers, &none.body));
        theirs.fails(404, "not_found");
        for token in ["", "faux"] {
            let full = format!("/v1/profiles/{}/{path}", first.profile);
            s.call(method, &full, token, body.clone())
                .await
                .fails(401, "session_required");
        }
    }
    let export = async |token: &str| {
        let path = "/v1/account/export";
        s.call("GET", path, token, Value::Null).await.expect(200)
    };
    assert_eq!(export(&b.access).await["sync"], json!([]));
    let mine = export(&a.access).await;
    assert_eq!(mine["sync"].as_array().unwrap().len(), 2);
    assert_eq!(mine["sync"][0]["objects"], 1);
    assert!(
        mine["consents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["profile_id"] == json!(first.profile))
    );
    s.end().await;
}

#[tokio::test]
async fn erasing_a_profile_or_an_account_erases_its_objects() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let device = Device::new(&s, &a).await;
    let other = Device::new(&s, &a).await;
    for device in [&device, &other] {
        device.agree("reviews").await;
        device
            .write("subject", "a", 0, json!({ "name": "ZZMATIERE" }))
            .await;
    }
    let path = format!("/v1/profiles/{}", device.profile);
    s.call("DELETE", &path, &a.access, Value::Null)
        .await
        .expect(204);
    assert_eq!(s.count("sync_objects").await, 1);
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM consents WHERE purpose = 'sync_reviews' AND withdrawn_utc IS NULL",
    )
    .fetch_one(&s.db.pool)
    .await
    .unwrap();
    assert_eq!(open, 1);
    let body = json!({ "password": common::PASSWORD });
    s.call("POST", "/v1/account/deletion", &a.access, body)
        .await
        .expect(204);
    assert!(!s.dump().await.contains("ZZMATIERE"));
    assert_eq!(s.count("sync_operations").await, 0);
    s.end().await;
}

/// V8 : la base revient à l'état d'avant la suppression.
#[tokio::test]
async fn a_restored_backup_does_not_bring_a_deleted_object_back() {
    let s = Service::new().await;
    let a = s.member(A).await;
    let device = Device::new(&s, &a).await;
    device.agree("reviews").await;
    device
        .write("support", "a", 0, json!({ "front": "ZZTEXTE" }))
        .await;
    device
        .write("support", "b", 0, json!({ "front": "ZZPERDU" }))
        .await;
    device.write("support", "a", 1, Value::Null).await;
    let marks = purge::deletions(&s.app).await.unwrap();
    let epoch = device.epoch().await;
    for sql in [
        "UPDATE sync_objects SET content = '{\"front\":\"ZZTEXTE\"}' WHERE object_id = 'a'",
        "DELETE FROM sync_objects WHERE object_id = 'b'",
        "DELETE FROM deletions",
    ] {
        sqlx::query(sql).execute(&s.db.pool).await.unwrap();
    }
    purge::replay(&s.app, &marks).await.unwrap();
    assert!(!s.dump().await.contains("ZZTEXTE"));
    let tokens = Tokens::read(&s.log_in(A, common::PASSWORD).await.expect(201));
    let device = Device {
        token: tokens.access,
        ..device
    };
    // L'époque a changé : l'appareil relit tout et renvoie ce qui manque.
    assert_ne!(device.epoch().await, epoch);
    assert_eq!(
        device.write("support", "b", 0, json!({})).await.0,
        "accepted"
    );
    // Même la ligne disparue, la marque suffit.
    sqlx::query("DELETE FROM sync_objects WHERE object_id = 'a'")
        .execute(&s.db.pool)
        .await
        .unwrap();
    assert_eq!(
        device.write("support", "a", 0, json!({})).await,
        done("deleted", 0)
    );
    s.end().await;
}
