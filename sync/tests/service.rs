//! Enchaînement complet (#44) : deux appareils, le vrai client et le vrai service sur
//! PostgreSQL. Données fictives seulement.
#[path = "../../server/tests/common/mod.rs"]
mod common;

use chrono::NaiveDate;
use common::{DAY, PASSWORD, Service};
use memora::{
    domain::{
        course::NotionDetails,
        cycle::{Cycle, CycleId},
        document::NewPage,
        engine::Score,
        new_course::{ChapterChoice, NewCourse},
        preferences::Preferences,
        profile::{ProfileDetails, ProfileId},
        program::{LyceeGrade, Program},
        school_import::Choices,
        sheet::{Block, Figure, Picture, Sheet, Span},
        subject::{PALETTE, SubjectDetails, SubjectId},
        sync::Usage,
    },
    school::{self, FakeSource, Mark, Reading},
    storage::{Store, StoreError},
    usecases::{
        accounts, courses, disputes, documents, engine, exams, new_course, profiles, review,
        school_import::{self, Import},
        sheets, subjects, supports,
        sync::{self, Failure, RemoteError, Synced},
    },
};
use memora_server::config::Rules;
use memora_sync::{
    Address, Client, Https, Request, Response, Tokens, Transport, Unreachable, Vault,
};
use std::{
    cell::{Cell, RefCell},
    net::SocketAddr,
    path::PathBuf,
};
use tokio::runtime::Runtime;

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;
const EMAIL: &str = "eleve-a@exemple.test";
const TEXT: &str = "2026-12";
/// Vraie image PNG unie, de 8 sur 8.
const PAGE: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x08, 0x08, 0x02, 0x00, 0x00, 0x00, 0x4b, 0x6d, 0x29,
    0xdc, 0x00, 0x00, 0x00, 0x11, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x60, 0x3c, 0x71, 0x02,
    0x2b, 0x62, 0x18, 0x5a, 0x12, 0x00, 0xfa, 0x42, 0x64, 0x41, 0x0f, 0x9b, 0x5e, 0x85, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn on(days: i64) -> i64 {
    J0 + days * 86_400
}

/// Le vrai service, joint par le réseau local de la machine.
struct Running {
    runtime: Runtime,
    service: Service,
    address: Address,
}

impl Running {
    fn new() -> Self {
        Self::with(Rules::default())
    }

    fn with(rules: Rules) -> Self {
        let runtime = Runtime::new().unwrap();
        let (service, port) = runtime.block_on(async {
            let service = Service::with(rules).await;
            service.member(EMAIL).await;
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let router = memora_server::http::router(service.app.clone());
            let router = router.into_make_service_with_connect_info::<SocketAddr>();
            tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            (service, port)
        });
        Self {
            runtime,
            service,
            address: Address::loopback(port),
        }
    }

    fn dump(&self) -> String {
        self.runtime.block_on(self.service.dump())
    }

    fn count(&self, table: &'static str) -> i64 {
        self.runtime.block_on(self.service.count(table))
    }

    fn end(self) {
        self.runtime.block_on(self.service.end());
    }
}

#[derive(Default)]
struct Memory(RefCell<Option<Tokens>>);

impl Vault for Memory {
    fn load(&self) -> Option<Tokens> {
        self.0.borrow().clone()
    }
    fn save(&self, tokens: &Tokens) -> bool {
        *self.0.borrow_mut() = Some(tokens.clone());
        true
    }
    fn forget(&self) {
        *self.0.borrow_mut() = None;
    }
}

/// Vrai transport, qui perd la réponse de la n-ième demande et garde ce qui est parti.
struct Line {
    https: Https,
    calls: Cell<usize>,
    lost: Cell<usize>,
    sent: RefCell<String>,
}

impl Transport for &Line {
    fn send(&self, request: &Request) -> Result<Response, Unreachable> {
        self.calls.set(self.calls.get() + 1);
        let mut sent = self.sent.borrow_mut();
        sent.push_str(request.url());
        sent.push_str(request.body().unwrap_or_default());
        let answer = self.https.send(request);
        if self.calls.get() == self.lost.get() {
            return Err(Unreachable);
        }
        answer
    }
}

/// Un appareil : sa base sur disque, sa session et sa connexion.
struct Device {
    folder: PathBuf,
    store: Store,
    owner: ProfileId,
    vault: Memory,
    line: Line,
    address: Address,
}

impl Device {
    fn open(
        running: &Running,
        make: impl FnOnce(&Store, &mut Client<&Memory, &Line>) -> ProfileId,
    ) -> Self {
        let folder = std::env::temp_dir().join(format!("memora-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let store = Store::open(folder.join("test.sqlite")).unwrap();
        let (vault, line) = (
            Memory::default(),
            Line {
                https: Https::new(),
                calls: Cell::new(0),
                lost: Cell::new(0),
                sent: RefCell::default(),
            },
        );
        let mut client = Client::with(running.address.clone(), &vault, &line);
        client.log_in(EMAIL, PASSWORD, "Appareil factice").unwrap();
        let owner = make(&store, &mut client);
        drop(client);
        Self {
            folder,
            store,
            owner,
            vault,
            line,
            address: running.address.clone(),
        }
    }

    /// Profil créé ici, puis rattaché au compte.
    fn first(running: &Running) -> Self {
        Self::open(running, |store, client| {
            let details = ProfileDetails {
                name: "Élève".into(),
                program: Some(Program::Lycee {
                    grade: LyceeGrade::Terminale,
                    track: None,
                    specialties: Vec::new(),
                }),
                establishment: Some("ZZETABLISSEMENT".into()),
                time_zone: "Europe/Paris".parse().unwrap(),
                preferences: Preferences::default(),
            };
            let mine = profiles::create(store, details).unwrap();
            let account =
                memora::usecases::sync::Remote::account(&client.remote().unwrap()).clone();
            let request = accounts::confirm(store, &mine.id, mine.version, &account).unwrap();
            let remote = client.attach(&request).unwrap();
            assert_eq!(client.attach(&request).unwrap(), remote);
            accounts::complete(store, &mine.id, &request.request_key, &remote).unwrap();
            mine.id
        })
    }

    /// Autre appareil : il ouvre le profil trouvé sur le compte.
    fn other(running: &Running) -> Self {
        Self::open(running, |store, client| {
            let copies = client.profiles().unwrap();
            assert_eq!(copies.len(), 1);
            let account =
                memora::usecases::sync::Remote::account(&client.remote().unwrap()).clone();
            let zone = "Europe/Paris".parse().unwrap();
            sync::receive_profile(store, &account, &copies[0], zone)
                .unwrap()
                .id
        })
    }

    fn agree(&self, usage: Usage) {
        sync::agree(&self.store, &self.owner, usage, TEXT).unwrap();
    }

    fn try_sync(&self) -> Result<Synced, Failure<StoreError>> {
        let mut client = Client::with(self.address.clone(), &self.vault, &self.line);
        let mut remote = client.remote().expect("session ouverte");
        sync::run(&self.store, &mut remote, &self.owner)
    }

    #[track_caller]
    fn sync(&self) {
        assert_eq!(self.try_sync(), Ok(Synced::Done));
        let left = sync::situation(&self.store, &self.owner).unwrap();
        assert_eq!((left.waiting, left.missing), (0, 0));
    }

    fn run(&self, cycle: &CycleId, day: i64, percent: i64) {
        let session = review::open(&self.store, &self.owner, cycle, on(day)).unwrap();
        let id = &session.review.id;
        let score = Score::new(percent).unwrap();
        let review = review::confirm_score(&self.store, &self.owner, id, score).unwrap();
        let key = &session.key;
        review::finish(&self.store, &self.owner, id, review.version, key, on(day)).unwrap();
    }

    fn cycle(&self, id: &CycleId) -> Cycle {
        courses::cycle(&self.store, &self.owner, id).unwrap()
    }

    fn scores(&self, cycle: &CycleId) -> Vec<u8> {
        let attempts = engine::attempts(&self.store, &self.owner, cycle).unwrap();
        attempts.iter().map(|a| a.score.percent()).collect()
    }

    fn course(&self) -> (SubjectId, CycleId) {
        let details = SubjectDetails {
            teacher: Some("ZZENSEIGNANT".into()),
            ..SubjectDetails::new("Matière fictive", PALETTE[0])
        };
        let subject = subjects::create(&self.store, &self.owner, details)
            .unwrap()
            .id;
        let form = NewCourse {
            subject: Some(subject.clone()),
            chapter: ChapterChoice::Titled("Chapitre fictif".into()),
            notions: vec![NotionDetails::new("Une")],
            ..new_course::draft(&self.store, &self.owner, J0).unwrap()
        };
        let created = new_course::submit(&self.store, &self.owner, form).unwrap();
        (subject, created.cycle.id)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // Sous Windows, le fichier encore ouvert reste : dossier temporaire du système.
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn converge(a: &Device, b: &Device) {
    for device in [a, b, a, b] {
        device.sync();
    }
}

#[test]
fn two_devices_disagree_then_one_choice_gives_the_same_score_and_date() {
    let running = Running::new();
    let (a, b) = (Device::first(&running), Device::other(&running));
    let (_, cycle) = a.course();
    // Rattaché au compte, mais sans accord : aucune demande.
    let calls = a.line.calls.get();
    assert_eq!(a.try_sync(), Ok(Synced::Off));
    assert_eq!(a.line.calls.get(), calls);
    assert_eq!(running.count("sync_objects"), 0);

    a.agree(Usage::Reviews);
    b.agree(Usage::Reviews);
    a.run(&cycle, 0, 80);
    a.sync();
    b.sync();
    assert_eq!(b.scores(&cycle), [80]);

    // Deux validations identiques hors ligne n'en font qu'une.
    a.run(&cycle, 1, 80);
    b.run(&cycle, 1, 80);
    converge(&a, &b);
    assert_eq!(
        (a.scores(&cycle), b.scores(&cycle)),
        (vec![80, 80], vec![80, 80])
    );
    assert!(disputes::list(&a.store, &a.owner).unwrap().is_empty());

    // Le même J à 40 % ici et à 90 % là : les deux sont gardés.
    let due = a.cycle(&cycle).due.unwrap();
    let day = (due - "2026-12-21".parse::<NaiveDate>().unwrap()).num_days();
    a.run(&cycle, day, 40);
    b.run(&cycle, day, 90);
    converge(&a, &b);
    for device in [&a, &b] {
        let disputes = disputes::list(&device.store, &device.owner).unwrap();
        let choices = &disputes[0].choices;
        let scores: Vec<_> = choices.iter().map(|c| c.attempt.score.percent()).collect();
        assert_eq!(scores, [40, 90]);
    }

    // Un seul score actif et une seule échéance après le choix, partout.
    let dispute = disputes::list(&b.store, &b.owner).unwrap().remove(0);
    let choice = &dispute.choices[1].id;
    disputes::choose(&b.store, &b.owner, &cycle, dispute.version, choice).unwrap();
    converge(&a, &b);
    assert_eq!(a.scores(&cycle), [80, 80, 90]);
    assert_eq!(b.scores(&cycle), [80, 80, 90]);
    let (mine, theirs) = (a.cycle(&cycle), b.cycle(&cycle));
    assert_eq!(
        (mine.due, mine.step, mine.version),
        (theirs.due, theirs.step, theirs.version)
    );
    assert!(mine.due > Some(due));
    assert!(disputes::list(&a.store, &a.owner).unwrap().is_empty());
    running.end();
}

#[test]
fn a_lost_answer_at_any_moment_duplicates_nothing() {
    let running = Running::new();
    let (a, b) = (Device::first(&running), Device::other(&running));
    a.agree(Usage::Reviews);
    b.agree(Usage::Reviews);
    let (subject, cycle) = a.course();
    let mut days = 0;
    a.run(&cycle, days, 100);
    let mut losses = 0;
    // Chaque tour perd la réponse d'une demande plus loin dans l'échange.
    for at in 1..=8 {
        let title = format!("Matière {at}");
        subjects::create(&a.store, &a.owner, SubjectDetails::new(&title, PALETTE[1])).unwrap();
        a.line.lost.set(a.line.calls.get() + at);
        match a.try_sync() {
            Err(Failure::Remote(RemoteError::Offline)) => losses += 1,
            other => assert_eq!(other, Ok(Synced::Done)),
        }
        a.line.lost.set(0);
        // L'élève continue sans attendre.
        days =
            (a.cycle(&cycle).due.unwrap() - "2026-12-21".parse::<NaiveDate>().unwrap()).num_days();
        if at == 3 {
            a.run(&cycle, days, 100);
        }
        a.sync();
        b.sync();
    }
    assert!(losses >= 4, "{losses}");
    let names = |d: &Device| {
        let all = subjects::list(&d.store, &d.owner).unwrap();
        let mut names: Vec<_> = all.into_iter().map(|s| s.details.name).collect();
        names.sort();
        names
    };
    assert_eq!(names(&a).len(), 9);
    assert_eq!(names(&b), names(&a));
    assert_eq!(b.scores(&cycle), a.scores(&cycle));
    assert!(subjects::get(&b.store, &b.owner, &subject).is_ok());
    running.end();
}

#[test]
fn reviews_alone_send_no_document_and_nothing_withheld() {
    let running = Running::new();
    let a = Device::first(&running);
    a.agree(Usage::Reviews);
    let (subject, cycle) = a.course();
    a.run(&cycle, 0, 80);
    let png = [
        &b"\x89PNG\r\n\x1a\n"[..],
        &[0, 0, 0, 13],
        b"IHDR",
        &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0, 0, 0, 0],
        &[0, 0, 0, 1],
        b"IDAT",
        &[7, 0, 0, 0, 0],
        &[0, 0, 0, 0],
        b"IEND",
        &[0, 0, 0, 0],
    ];
    let sheet = Sheet {
        title: "Fiche fictive".into(),
        blocks: vec![
            Block::Text(vec![Span::plain("Texte")]),
            Block::Illustration(Figure {
                picture: Picture::new(&png.concat()).unwrap(),
                alt: "Image fictive".into(),
                caption: String::new(),
            }),
        ],
    };
    sheets::create(&a.store, &a.owner, &subject, sheet, &[]).unwrap();
    a.sync();
    let sent = a.line.sent.borrow().clone();
    assert!(sent.contains("Fiche fictive") && sent.contains("Chapitre fictif"));
    for never in [
        "ZZETABLISSEMENT",
        "ZZENSEIGNANT",
        "teacher",
        "establishment",
    ] {
        assert!(
            !sent.contains(never) && !running.dump().contains(never),
            "{never}"
        );
    }
    assert!(!sent.contains(r#""kind":"document""#));
    // Même refusé ici, l'accord sur les copies n'a jamais été demandé au service.
    assert!(!sent.contains(r#""usage":"documents""#));

    // Le retrait avec effacement vide le service, pas l'appareil.
    sync::stop(&a.store, &a.owner, Usage::Reviews, true).unwrap();
    assert_eq!(a.try_sync(), Ok(Synced::Off));
    assert_eq!(running.count("sync_objects"), 0);
    assert_eq!(a.scores(&cycle), [80]);
    running.end();
}

/// Documents (#28) et connexion à Pronote (#27) : rien n'arrive au service, copies activées
/// ou non. La note importée, elle, suit l'accord sur les J.
#[test]
fn documents_and_the_school_connection_never_reach_the_service() {
    let running = Running::new();
    let (a, b) = (Device::first(&running), Device::other(&running));
    a.agree(Usage::Reviews);
    b.agree(Usage::Reviews);
    let (store, owner) = (&a.store, &a.owner);
    let pages = [NewPage::new(PAGE).unwrap()];
    let document = documents::create(store, owner, Some("ZZCOPIE"), &pages).unwrap();
    let text = [(document.pages[0].id.clone(), "ZZTEXTE".to_owned())];
    documents::write(store, owner, &document.id, 0, &text).unwrap();

    let school = school_import::declare_consent(store, owner, None, J0).unwrap();
    school_import::connected(store, owner, &school.id).unwrap();
    let source = FakeSource {
        lessons: Ok(Reading::Available(vec![school::Lesson {
            external_id: "ZZCOURS".into(),
            subject_id: Some("ZZMATIERE".into()),
            date: "2026-12-21".into(),
            start: "08:00".into(),
            end: "09:00".into(),
            place: Some("ZZSALLE".into()),
            cancelled: Some(false),
        }])),
        grades: Ok(Reading::Available(vec![school::Grade {
            external_id: "ZZNOTE".into(),
            subject_id: Some("ZZMATIERE".into()),
            date: "2026-12-18".into(),
            mark: Mark::Points {
                value: 15.0,
                out_of: 20.0,
            },
            coefficient: None,
            bonus: false,
            optional: false,
        }])),
        subjects: Ok(Reading::Available(vec![school::Subject {
            external_id: "ZZMATIERE".into(),
            label: "Matière importée".into(),
        }])),
        ..FakeSource::demo()
    };
    let day = "2026-12-21".parse().unwrap();
    let batch = school_import::fetch(&source, day).unwrap();
    let done =
        school_import::import(store, owner, &school.id, &batch, &Choices::default(), J0).unwrap();
    assert!(matches!(done, Import::Done(_)));

    for copies in [false, true] {
        if copies {
            a.agree(Usage::Documents);
        }
        converge(&a, &b);
        let everything = format!("{}{}", a.line.sent.borrow(), running.dump());
        for never in [
            "ZZCOPIE",
            "ZZTEXTE",
            "ZZCOURS",
            "ZZMATIERE",
            "ZZNOTE",
            "ZZSALLE",
            document.id.as_str(),
            school.id.as_str(),
        ] {
            assert!(!everything.contains(never), "{never}");
        }
        assert!(!everything.contains(r#""kind":"document""#));
    }
    let (from, to) = ("2026-12-01".parse().unwrap(), day);
    let exams = exams::agenda(&b.store, &b.owner, from, to).unwrap();
    assert_eq!(exams.len(), 1);
    assert!(documents::list(&b.store, &b.owner).unwrap().is_empty());
    assert!(
        school_import::schools(&b.store, &b.owner)
            .unwrap()
            .is_empty()
    );
    running.end();
}

#[test]
fn an_expired_or_revoked_session_leaves_the_reviews_alone() {
    let running = Running::new();
    let a = Device::first(&running);
    a.agree(Usage::Reviews);
    let (_, cycle) = a.course();
    a.sync();
    // L'accès a expiré : il est renouvelé sans rien demander.
    running.service.advance(DAY);
    a.run(&cycle, 0, 80);
    a.sync();
    // La session entière a expiré.
    running.service.advance(100 * DAY);
    a.run(&cycle, 1, 80);
    let expired = Err(Failure::Remote(RemoteError::SessionExpired));
    assert_eq!(a.try_sync(), expired);
    assert!(a.vault.load().is_none());
    assert_eq!(a.scores(&cycle), [80, 80]);
    // Une nouvelle connexion reprend où tout s'était arrêté.
    let mut client = Client::with(running.address.clone(), &a.vault, &a.line);
    client.log_in(EMAIL, PASSWORD, "Appareil factice").unwrap();
    drop(client);
    a.sync();
    assert_eq!(a.scores(&cycle), [80, 80]);
    running.end();
}

/// Une fiche de douze grandes images dépasse à elle seule la taille d'un envoi.
#[test]
fn a_sheet_full_of_large_pictures_reaches_the_other_device() {
    let running = Running::new();
    let a = Device::first(&running);
    a.agree(Usage::Reviews);
    let (subject, _) = a.course();
    let picture = |seed: u8| {
        let data = vec![seed; 690 * 1024];
        let png = [
            &b"\x89PNG\r\n\x1a\n"[..],
            &[0, 0, 0, 13],
            b"IHDR",
            &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0, 0, 0, 0],
            &u32::try_from(data.len()).unwrap().to_be_bytes(),
            b"IDAT",
            &data,
            &[0; 4],
            &[0; 4],
            b"IEND",
            &[0; 4],
        ];
        Block::Illustration(Figure {
            picture: Picture::new(&png.concat()).unwrap(),
            alt: "Image fictive".into(),
            caption: String::new(),
        })
    };
    let sheet = Sheet {
        title: "Grande fiche".into(),
        blocks: (1..=12).map(picture).collect(),
    };
    let made = sheets::create(&a.store, &a.owner, &subject, sheet, &[]).unwrap();
    a.sync();
    let b = Device::other(&running);
    b.agree(Usage::Reviews);
    b.sync();
    let read = |device: &Device| sheets::open(&device.store, &device.owner, &made.id).unwrap();
    assert!(read(&a) == read(&b));
    running.end();
}

/// Compte plein, puis limite de débit : l'appareil garde tout, l'élève continue, et le reste
/// part dès que c'est possible.
#[test]
fn a_full_or_limited_service_loses_nothing() {
    let running = Running::with(Rules {
        account_bytes: 30_000,
        sync_requests: 60,
        ..Rules::default()
    });
    let (a, b) = (Device::first(&running), Device::other(&running));
    a.agree(Usage::Reviews);
    b.agree(Usage::Reviews);
    let (subject, cycle) = a.course();
    a.sync();
    b.sync();
    let large = Sheet {
        title: "Grande".into(),
        blocks: vec![Block::Text(vec![Span::plain("a".repeat(40_000))])],
    };
    let sheet = sheets::create(&a.store, &a.owner, &subject, large, &[]).unwrap();
    assert_eq!(a.try_sync(), Err(Failure::Remote(RemoteError::Full)));
    assert!(sync::situation(&a.store, &a.owner).unwrap().waiting > 0);
    a.run(&cycle, 0, 80);
    assert_eq!(a.scores(&cycle), [80]);
    supports::delete(&a.store, &a.owner, &sheet.id, sheet.version).unwrap();
    a.sync();
    b.sync();
    assert_eq!(b.scores(&cycle), [80]);

    // Trop de demandes : le même client se tait jusqu'au délai donné.
    let mut client = Client::with(a.address.clone(), &a.vault, &a.line);
    let mut remote = client.remote().unwrap();
    let stopped = (0..60).find_map(|_| sync::run(&a.store, &mut remote, &a.owner).err());
    let Some(Failure::Remote(RemoteError::Later(wait))) = stopped else {
        panic!("{stopped:?}");
    };
    assert!((1..=300).contains(&wait));
    let calls = a.line.calls.get();
    a.run(&cycle, 1, 90);
    let again = sync::run(&a.store, &mut remote, &a.owner);
    assert!(matches!(again, Err(Failure::Remote(RemoteError::Later(_)))));
    assert_eq!(a.line.calls.get(), calls);
    // Le service avance au-delà de la fenêtre.
    running.service.advance(400);
    a.sync();
    b.sync();
    assert_eq!(b.scores(&cycle), [80, 90]);
    running.end();
}
