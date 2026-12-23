//! Service complet sur une base PostgreSQL neuve par test. Données fictives seulement.
#![allow(dead_code)]
use axum::{
    Router,
    body::Body,
    extract::ConnectInfo,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use memora_server::{
    App,
    config::Rules,
    crypto::{Key, Passwords},
    db, http,
    mail::{MemoryMailer, Message},
    turns::Turns,
};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection, PgPool, postgres::PgConnectOptions};
use std::{
    net::SocketAddr,
    str::FromStr,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
};
use tower::ServiceExt;
use uuid::Uuid;

pub const DAY: i64 = 24 * 60 * 60;
pub const START: i64 = 1_800_000_000;
pub const PASSWORD: &str = "phrase-factice-ZZSECRET";
pub const KEY: &str = "0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f";

fn server_url() -> String {
    std::env::var("MEMORA_TEST_DATABASE_URL")
        .expect("MEMORA_TEST_DATABASE_URL doit désigner un PostgreSQL jetable (docs/serveur.md)")
}

/// Base à part, supprimée par `drop`.
pub struct TestDb {
    pub name: String,
    pub pool: PgPool,
}

impl TestDb {
    pub async fn new() -> Self {
        let name = format!("memora_test_{}", Uuid::new_v4().simple());
        admin(format!("CREATE DATABASE {name}")).await;
        let pool = db::connect(Self::options(&name), Rules::default().connections)
            .await
            .unwrap();
        Self { name, pool }
    }
    pub fn options(name: &str) -> PgConnectOptions {
        let options = PgConnectOptions::from_str(&server_url()).unwrap();
        options.database(name)
    }
    pub fn url(&self) -> String {
        let url = server_url();
        let (server, _) = url.rsplit_once('/').unwrap();
        format!("{server}/{}", self.name)
    }
    pub async fn drop(self) {
        self.pool.close().await;
        admin(format!("DROP DATABASE {} WITH (FORCE)", self.name)).await;
    }
}

pub async fn admin(sql: String) {
    let mut db = PgConnection::connect(&server_url()).await.unwrap();
    // Nom tiré par le test, jamais reçu.
    let sql = sqlx::AssertSqlSafe(sql);
    sqlx::query(sql).execute(&mut db).await.unwrap();
}

pub struct Service {
    pub db: TestDb,
    pub app: App,
    pub mails: Arc<MemoryMailer>,
    now: Arc<AtomicI64>,
    router: Router,
}

pub struct Reply {
    pub status: StatusCode,
    pub body: Value,
    pub headers: axum::http::HeaderMap,
}

impl Reply {
    #[track_caller]
    pub fn expect(self, status: u16) -> Value {
        assert_eq!(self.status.as_u16(), status, "{}", self.body);
        self.body
    }
    #[track_caller]
    pub fn fails(self, status: u16, code: &str) {
        assert_eq!(self.expect(status), json!({ "error": code }));
    }
}

#[derive(Clone, Debug)]
pub struct Tokens {
    pub account: String,
    pub session: String,
    pub access: String,
    pub refresh: String,
}

impl Tokens {
    pub fn read(body: &Value) -> Self {
        let text = |key: &str| body[key].as_str().unwrap().to_string();
        Self {
            account: text("account_id"),
            session: text("session_id"),
            access: text("access_token"),
            refresh: text("refresh_token"),
        }
    }
}

impl Service {
    pub async fn new() -> Self {
        Self::with(Rules::default()).await
    }

    pub async fn with(rules: Rules) -> Self {
        let db = TestDb::new().await;
        db::migrate(&db.pool).await.unwrap();
        let now = Arc::new(AtomicI64::new(START));
        let mails = Arc::new(MemoryMailer::default());
        let app = App {
            db: db.pool.clone(),
            turns: Turns::new(&rules),
            rules: Arc::new(rules),
            key: Arc::new(Key::from_hex(KEY).unwrap()),
            passwords: Passwords::new(2).unwrap(),
            mailer: mails.clone(),
            clock: {
                let now = now.clone();
                Arc::new(move || now.load(Ordering::SeqCst))
            },
        };
        let router = http::router(app.clone());
        Self {
            db,
            app,
            mails,
            now,
            router,
        }
    }

    /// Après un changement de `app`.
    pub fn rebuild(&mut self) {
        self.router = http::router(self.app.clone());
    }

    pub fn advance(&self, seconds: i64) {
        self.now.fetch_add(seconds, Ordering::SeqCst);
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            headers: parts.headers,
        }
    }

    /// `token` et `body` vides : ni session, ni corps.
    pub async fn call(&self, method: &str, path: &str, token: &str, body: Value) -> Reply {
        self.send(request(method, path, token, &body, "192.0.2.1"))
            .await
    }

    pub async fn sign_up(&self, email: &str, password: &str) -> Reply {
        let body = json!({
            "email": email, "password": password, "age_band": "15_or_over",
            "consent_version": self.app.rules.consent_version,
        });
        self.call("POST", "/v1/accounts", "", body).await
    }

    /// Dernier message reçu par cette adresse.
    pub fn last_mail(&self, email: &str) -> Option<Message> {
        let sent = self.mails.0.lock().unwrap();
        let last = sent.iter().rev().find(|(to, _)| to == email);
        last.map(|(_, message)| message.clone())
    }

    pub fn signup_token(&self, email: &str) -> String {
        match self.last_mail(email) {
            Some(Message::ConfirmSignup { token }) => token,
            other => panic!("aucun jeton : {other:?}"),
        }
    }

    pub async fn confirm(&self, token: &str, password: &str) -> Reply {
        let body = json!({ "token": token, "password": password });
        self.call("POST", "/v1/accounts/confirm", "", body).await
    }

    pub async fn log_in(&self, email: &str, password: &str) -> Reply {
        let body = json!({ "email": email, "password": password, "label": "Appareil factice" });
        self.call("POST", "/v1/sessions", "", body).await
    }

    /// Compte confirmé, avec une première session.
    pub async fn member(&self, email: &str) -> Tokens {
        self.sign_up(email, PASSWORD).await.expect(202);
        let token = self.signup_token(email);
        self.confirm(&token, PASSWORD).await.expect(204);
        Tokens::read(&self.log_in(email, PASSWORD).await.expect(201))
    }

    pub async fn refresh(&self, token: &str) -> Reply {
        let body = json!({ "refresh_token": token });
        self.call("POST", "/v1/sessions/refresh", "", body).await
    }

    pub async fn attach(&self, token: &str, name: &str) -> Value {
        let body = json!({ "request_key": Uuid::new_v4(), "name": name });
        self.call("POST", "/v1/profiles", token, body)
            .await
            .expect(201)
    }

    pub async fn count(&self, table: &'static str) -> i64 {
        let sql = sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}"));
        sqlx::query_scalar(sql)
            .fetch_one(&self.db.pool)
            .await
            .unwrap()
    }

    /// Contenu entier de la base en texte, pour y chercher une donnée marquée.
    pub async fn dump(&self) -> String {
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT table_name::text FROM information_schema.tables WHERE table_schema = 'public'",
        )
        .fetch_all(&self.db.pool)
        .await
        .unwrap();
        assert!(tables.len() > 5);
        let mut all = String::new();
        for table in tables {
            let sql = format!("SELECT coalesce(string_agg(t::text, E'\n'), '') FROM {table} t");
            let rows: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .fetch_one(&self.db.pool)
                .await
                .unwrap();
            all.push_str(&rows);
        }
        all
    }

    pub async fn end(self) {
        self.db.drop().await;
    }
}

pub fn request(method: &str, path: &str, token: &str, body: &Value, from: &str) -> Request<Body> {
    let mut request = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).unwrap())
        .uri(path);
    if !token.is_empty() {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let content = if body.is_null() {
        Body::empty()
    } else {
        request = request.header(header::CONTENT_TYPE, "application/json");
        Body::from(body.to_string())
    };
    let mut request = request.body(content).unwrap();
    let peer = SocketAddr::new(from.parse().unwrap(), 40_000);
    request.extensions_mut().insert(ConnectInfo(peer));
    request
}
