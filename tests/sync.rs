//! Synchronisation facultative (#44), contre un service fictif en mémoire qui suit le
//! contrat de `docs/serveur.md`. Données fictives seulement.
mod common;
#[path = "common/pictures.rs"]
mod pictures;

use chrono::NaiveDate;
use common::TempDb;
use memora::{
    analysis::{Assessed, FakeAnalyst, Purpose, Script},
    domain::{
        account::{AccountId, RemoteProfileId},
        archive::Reactivation,
        backup::{OnDuplicate, Pictures},
        capacity::Limit,
        course::{ChapterDetails, ChapterId, CourseDetails, CourseId, NotionDetails},
        cycle::{Cycle, CycleId, CycleState, Target},
        document::{Certainty, Change, DocumentId, NewPage, Untrusted},
        engine::Score,
        exam::{Exam, ExamDetails, ExamKind, Outcome, Scale},
        extraction::{AgeBand, State},
        marked_copy::{self, Decision, Fault as Loss, Suggestion},
        preferences::Preferences,
        profile::{ProfileDetails, ProfileId},
        program::{LyceeGrade, Program},
        school_import::{Choices, GradeChoice, Question, Report, SchoolId},
        sheet::{Block, Figure, Picture, Sheet, Span},
        subject::{PALETTE, SubjectDetails, SubjectId},
        support::{Content, Draft, Filter, Kind, Support},
        sync::{
            Dispute, Notice, Operation, Page, Position, Receipt, Received, RemoteState, Settings,
            Usage, Verdict,
        },
    },
    school::{self, FakeSource, Mark, Reading},
    storage::{Store, StoreError},
    usecases::{
        Error, accounts, backup, capacity, courses, disputes, documents, engine, exams,
        extractions, maintenance, marked_copies,
        mascot::Mascot,
        new_course, profiles, reschedule, review,
        school_import::{self, Import, Imported},
        sheets, subjects, supports,
        sync::{self, Failure, Remote, RemoteCopy, RemoteError, Synced},
    },
};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::BTreeSet;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;
const TEXT: &str = "2026-12";
const KEY: &str = "0d0d0d0d-0000-4000-8000-000000000001";

fn on(days: i64) -> i64 {
    J0 + days * 86_400
}

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

fn account(last: char) -> AccountId {
    AccountId::new(&format!("0f0f0f0f-0000-4000-8000-00000000000{last}")).unwrap()
}

fn remote() -> RemoteProfileId {
    RemoteProfileId::new("0e0e0e0e-0000-4000-8000-000000000001").unwrap()
}

#[derive(Default)]
struct Cloud {
    settings: Settings,
    name: String,
    epoch: i64,
    head: i64,
    /// Curseurs antérieurs refusés.
    purged: i64,
    objects: Objects,
    answered: HashMap<String, i64>,
    /// Marques d'effacement qui survivent à une base restaurée.
    erased: Vec<(String, String)>,
    /// Tout ce qui est parti d'un appareil, en texte.
    sent: String,
    calls: usize,
    page: usize,
    /// Place épuisée : seules les suppressions passent.
    full: bool,
    /// Limite d'usage atteinte : les envois sont remis à plus tard.
    limited: bool,
    largest: usize,
}

type Objects = BTreeMap<(String, String), (i64, Option<Value>)>;

impl Cloud {
    fn new() -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            name: "Élève".into(),
            page: 7,
            ..Self::default()
        }))
    }
    /// Remet une ancienne sauvegarde. Aucune révision n'est donnée deux fois.
    fn restore(&mut self, saved: Objects) {
        self.objects = saved;
        self.answered.clear();
        self.head += 1_000_000_000;
        self.epoch += 1;
    }
    fn count(&self, kind: &str) -> usize {
        let of = |((k, _), (_, content)): (&(String, String), &(i64, Option<Value>))| {
            k == kind && content.is_some()
        };
        self.objects.iter().filter(|o| of(*o)).count()
    }
}

/// Panne au n-ième appel : avant que le service ne le reçoive, ou après.
#[derive(Clone, Copy)]
enum Fault {
    Before(usize),
    After(usize),
}

struct Session<'a> {
    cloud: Rc<RefCell<Cloud>>,
    account: AccountId,
    fault: Option<Fault>,
    calls: usize,
    /// Ce qu'un autre appareil fait entre la lecture et l'envoi.
    meanwhile: Option<Box<dyn FnOnce() + 'a>>,
}

impl Session<'_> {
    fn new(cloud: &Rc<RefCell<Cloud>>) -> Self {
        Self {
            cloud: cloud.clone(),
            account: account('a'),
            fault: None,
            calls: 0,
            meanwhile: None,
        }
    }

    fn call<T>(
        &mut self,
        work: impl FnOnce(&mut Cloud) -> Result<T, RemoteError>,
    ) -> Result<T, RemoteError> {
        self.calls += 1;
        self.cloud.borrow_mut().calls += 1;
        if matches!(self.fault, Some(Fault::Before(at)) if at == self.calls) {
            return Err(RemoteError::Offline);
        }
        let answer = work(&mut self.cloud.borrow_mut());
        if matches!(self.fault, Some(Fault::After(at)) if at == self.calls) {
            return Err(RemoteError::Offline);
        }
        answer
    }
}

impl Remote for Session<'_> {
    fn account(&self) -> &AccountId {
        &self.account
    }
    fn state(&mut self, _: &RemoteProfileId) -> Result<RemoteState, RemoteError> {
        self.call(|cloud| {
            Ok(RemoteState {
                name: cloud.name.clone(),
                settings: cloud.settings,
                epoch: Some(cloud.epoch.to_string()),
            })
        })
    }
    fn notify(&mut self, _: &RemoteProfileId, notice: &Notice) -> Result<(), RemoteError> {
        self.call(|cloud| {
            match notice {
                Notice::Agree { usage, text } => {
                    if text != TEXT {
                        return Err(RemoteError::ConsentOutdated);
                    }
                    match usage {
                        Usage::Reviews => cloud.settings.reviews = true,
                        Usage::Documents => cloud.settings.documents = true,
                    }
                }
                Notice::Withdraw { usage, erase } => {
                    match usage {
                        Usage::Reviews => cloud.settings.reviews = false,
                        Usage::Documents => cloud.settings.documents = false,
                    }
                    if *usage == Usage::Reviews && *erase {
                        // Les suppressions déjà faites restent connues.
                        cloud.objects.retain(|_, (_, content)| content.is_none());
                        cloud.answered.clear();
                        cloud.epoch += 1;
                    }
                }
            }
            Ok(())
        })
    }
    fn rename(&mut self, _: &RemoteProfileId, name: &str) -> Result<(), RemoteError> {
        self.call(|cloud| {
            cloud.name = name.into();
            Ok(())
        })
    }
    fn pull(&mut self, _: &RemoteProfileId, from: &Position) -> Result<Page, RemoteError> {
        self.call(|cloud| {
            if !cloud.settings.reviews {
                return Err(RemoteError::Inactive);
            }
            if from.epoch != cloud.epoch.to_string() {
                return Err(RemoteError::EpochChanged);
            }
            if from.cursor > 0 && from.cursor < cloud.purged && !from.whole {
                return Err(RemoteError::CursorExpired);
            }
            let mut objects: Vec<_> = cloud
                .objects
                .iter()
                .filter(|(_, (revision, _))| *revision > from.cursor)
                .map(|((kind, id), (revision, content))| Received {
                    kind: kind.clone(),
                    id: id.clone(),
                    revision: *revision,
                    content: content.clone(),
                })
                .collect();
            objects.sort_by_key(|o| o.revision);
            let more = objects.len() > cloud.page;
            objects.truncate(cloud.page);
            let next = match (more, objects.last()) {
                (true, Some(last)) => last.revision,
                _ => cloud.head,
            };
            Ok(Page {
                objects,
                next,
                more,
            })
        })
    }
    fn push(
        &mut self,
        _: &RemoteProfileId,
        epoch: &str,
        operations: &[Operation],
    ) -> Result<Vec<Receipt>, RemoteError> {
        if let Some(work) = self.meanwhile.take() {
            work();
        }
        self.call(|cloud| {
            if !cloud.settings.reviews {
                return Err(RemoteError::Inactive);
            }
            if epoch != cloud.epoch.to_string() {
                return Err(RemoteError::EpochChanged);
            }
            // Un envoi trop gros est refusé en entier, comme au-delà de 8 Mio par le service.
            let size = |o: &Operation| o.content.as_ref().map_or(0, |c| c.to_string().len());
            let size = operations.iter().map(size).sum::<usize>();
            cloud.largest = cloud.largest.max(size);
            if cloud.limited {
                return Err(RemoteError::Later(60));
            }
            let full = cloud.full && operations.iter().any(|o| o.content.is_some());
            if size > 8 * 1024 * 1024 - 100_000 || operations.len() > 200 {
                return Err(RemoteError::Refused);
            }
            if full {
                return Err(RemoteError::Full);
            }
            let answer = |o: &Operation| {
                let content = o.content.as_ref().map(Value::to_string);
                cloud.sent.push_str(&format!(
                    "{} {} {}\n",
                    o.kind.name(),
                    o.id,
                    content.unwrap_or_default()
                ));
                let at = (o.kind.name().to_owned(), o.id.clone());
                if let Some(revision) = cloud.answered.get(&o.key) {
                    return (Verdict::Accepted, *revision);
                }
                let known = cloud.objects.get(&at).map(|(revision, _)| *revision);
                if known.is_none() && o.kind.name() != "picture" && cloud.erased.contains(&at) {
                    return (Verdict::Deleted, 0);
                }
                let revision = known.unwrap_or(0);
                if revision != o.base {
                    return (Verdict::Conflict, revision);
                }
                cloud.head += 1;
                cloud.objects.insert(at, (cloud.head, o.content.clone()));
                cloud.answered.insert(o.key.clone(), cloud.head);
                (Verdict::Accepted, cloud.head)
            };
            let answers: Vec<_> = operations.iter().map(answer).collect();
            let receipt = |(o, (verdict, revision)): (&Operation, (Verdict, i64))| Receipt {
                key: o.key.clone(),
                verdict,
                revision,
            };
            Ok(operations.iter().zip(answers).map(receipt).collect())
        })
    }
}

struct Device {
    db: TempDb,
    store: Store,
    owner: ProfileId,
}

impl Device {
    /// Premier appareil : profil créé ici puis rattaché.
    fn first() -> Self {
        let db = TempDb::new("sync-first");
        let store = Store::open(db.path()).unwrap();
        let details = ProfileDetails {
            name: "Élève".into(),
            program: Some(Program::Lycee {
                grade: LyceeGrade::Terminale,
                track: None,
                specialties: vec!["Spécialité fictive".into()],
            }),
            establishment: Some("ZZETABLISSEMENT".into()),
            time_zone: "Europe/Paris".parse().unwrap(),
            preferences: Preferences::default(),
        };
        let mine = profiles::create(&store, details).unwrap();
        let owner = mine.id;
        let request = accounts::confirm(&store, &owner, mine.version, &account('a')).unwrap();
        accounts::complete(&store, &owner, &request.request_key, &remote()).unwrap();
        Self { db, store, owner }
    }

    /// Autre appareil, qui ouvre le même profil.
    fn other() -> Self {
        let db = TempDb::new("sync-other");
        let store = Store::open(db.path()).unwrap();
        let zone = "Europe/Paris".parse().unwrap();
        let mine = sync::receive_profile(&store, &account('a'), &copy(), zone).unwrap();
        let owner = mine.id;
        Self { db, store, owner }
    }

    fn agree(self) -> Self {
        sync::agree(&self.store, &self.owner, Usage::Reviews, TEXT).unwrap();
        self
    }

    fn try_sync(&self, session: &mut Session) -> Result<Synced, Failure<StoreError>> {
        sync::run(&self.store, session, &self.owner)
    }

    #[track_caller]
    fn sync(&self, cloud: &Rc<RefCell<Cloud>>) {
        assert_eq!(self.try_sync(&mut Session::new(cloud)), Ok(Synced::Done));
        assert_eq!(self.situation().waiting, 0);
    }

    fn situation(&self) -> memora::domain::sync::Situation {
        sync::situation(&self.store, &self.owner).unwrap()
    }

    fn sql(&self) -> Connection {
        Connection::open(self.db.path()).unwrap()
    }

    /// Tout ce qui doit être pareil partout, sans les identifiants de profil.
    fn dump(&self) -> String {
        let db = self.sql();
        let mut all = String::new();
        for (table, columns) in SHARED {
            let filter = match *table {
                "profiles" => "id",
                _ => "profile_id",
            };
            let list = columns.split(' ').collect::<Vec<_>>().join(", ");
            let sql = format!("SELECT {list} FROM {table} WHERE {filter} = ? ORDER BY {list}");
            let mut statement = db.prepare(&sql).unwrap();
            let mut rows = statement.query([self.owner.as_str()]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                all.push_str(table);
                for at in 0..columns.split(' ').count() {
                    all.push_str(&format!(" {:?}", row.get_ref(at).unwrap()));
                }
                all.push('\n');
            }
        }
        all
    }

    fn cycle(&self, id: &CycleId) -> Cycle {
        courses::cycle(&self.store, &self.owner, id).unwrap()
    }

    /// Fait la séance attendue le jour `day`.
    fn run(&self, cycle: &CycleId, day: i64, percent: i64) {
        let session = review::open(&self.store, &self.owner, cycle, on(day)).unwrap();
        let id = &session.review.id;
        let score = Score::new(percent).unwrap();
        let version = review::confirm_score(&self.store, &self.owner, id, score)
            .unwrap()
            .version;
        review::finish(&self.store, &self.owner, id, version, &session.key, on(day)).unwrap();
    }

    fn scores(&self, cycle: &CycleId) -> Vec<u8> {
        let attempts = engine::attempts(&self.store, &self.owner, cycle).unwrap();
        attempts.iter().map(|a| a.score.percent()).collect()
    }

    fn disputes(&self) -> Vec<Dispute> {
        disputes::list(&self.store, &self.owner).unwrap()
    }

    fn choose(&self, percent: u8) -> Result<Cycle, Error<StoreError>> {
        let dispute = &self.disputes()[0];
        let choices = &dispute.choices;
        let choice = choices
            .iter()
            .find(|c| c.attempt.score.percent() == percent);
        let choice = &choice.unwrap().id;
        disputes::choose(
            &self.store,
            &self.owner,
            &dispute.cycle,
            dispute.version,
            choice,
        )
    }
}

const SHARED: &[(&str, &str)] = &[
    ("profiles", "name time_zone"),
    (
        "profile_programs",
        "revision kind level track course since_utc",
    ),
    ("profile_program_items", "revision position label"),
    ("weekly_limits", "weekday revisions"),
    ("leave_days", "day"),
    (
        "subjects",
        "id created_utc name color icon coefficient difficulty",
    ),
    ("chapters", "id subject_id title description"),
    ("courses", "id chapter_id title description day deadline"),
    ("notions", "id course_id position title difficult"),
    ("decks", "id subject_id name"),
    ("exams", "id subject_id kind day state outcome score out_of"),
    ("exam_chapters", "exam_id chapter_id"),
    ("preparations", "id exam_id chapter_id day done_day"),
    (
        "cycles",
        "id chapter_id course_id notion_id start_day state version rule_version step lost_step due_day created_utc",
    ),
    (
        "cycle_results",
        "id cycle_id cycle_version day rule_version step threshold score due_day",
    ),
    (
        "interval_adjustments",
        "cycle_id cycle_version observed percent window_days days",
    ),
    (
        "review_moves",
        "cycle_id cycle_version origin from_day to_day",
    ),
    (
        "reviews",
        "id cycle_id cycle_version version score reason next_step next_lost next_due",
    ),
    ("review_items", "review_id notion_id position title checked"),
    ("cycle_disputes", "id cycle_id content"),
    ("settled_lines", "cycle_id line"),
    ("cycle_links", "cycle_id previous_id joined"),
    ("supports", "id subject_id deck_id kind version"),
    (
        "support_versions",
        "support_id version front back gaps blocks",
    ),
    ("support_links", "support_id chapter_id course_id notion_id"),
    ("support_parts", "support_id number data"),
];

fn copy() -> RemoteCopy {
    RemoteCopy {
        remote: remote(),
        request_key: KEY.into(),
        name: "Élève".into(),
    }
}

struct Lesson {
    subject: SubjectId,
    chapter: ChapterId,
    course: CourseId,
    cycle: CycleId,
}

fn lesson(device: &Device) -> Lesson {
    let (store, owner) = (&device.store, &device.owner);
    let details = SubjectDetails {
        teacher: Some("ZZENSEIGNANT".into()),
        ..SubjectDetails::new("Matière fictive", PALETTE[0])
    };
    let subject = subjects::create(store, owner, details).unwrap().id;
    let form = new_course::draft(store, owner, J0).unwrap();
    let form = memora::domain::new_course::NewCourse {
        subject: Some(subject.clone()),
        chapter: memora::domain::new_course::ChapterChoice::Titled("Chapitre fictif".into()),
        notions: vec![NotionDetails::new("Une"), NotionDetails::new("Deux")],
        ..form
    };
    let created = new_course::submit(store, owner, form).unwrap();
    Lesson {
        subject,
        chapter: created.course.chapter_id.clone(),
        course: created.course.id,
        cycle: created.cycle.id,
    }
}

/// Deux appareils à jour, avec un cours dont le J0 est fait.
fn pair() -> (Rc<RefCell<Cloud>>, Device, Device, Lesson) {
    let cloud = Cloud::new();
    let (a, b) = (Device::first().agree(), Device::other().agree());
    let lesson = lesson(&a);
    a.run(&lesson.cycle, 0, 80);
    a.sync(&cloud);
    b.sync(&cloud);
    assert_eq!(a.dump(), b.dump());
    (cloud, a, b, lesson)
}

/// Chacun relit ce que l'autre a envoyé, puis plus rien ne bouge.
#[track_caller]
fn converge(cloud: &Rc<RefCell<Cloud>>, a: &Device, b: &Device) {
    for device in [a, b, a, b] {
        device.sync(cloud);
    }
    assert_eq!(a.dump(), b.dump());
    for device in [a, b] {
        // Journal vidé, et profil que la sauvegarde sait relire en entier.
        let left = "SELECT (SELECT count(*) FROM sync_operations)
            + (SELECT count(*) FROM sync_inbox) + (SELECT count(*) FROM sync_changes)";
        let left: i64 = device.sql().query_row(left, [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
        let file = device.db.path().with_extension("memora");
        let _ = std::fs::remove_file(&file);
        backup::export(&device.store, &device.owner, J0, Pictures::Included, &file).unwrap();
        let mut file = backup::open::<()>(&file).unwrap();
        backup::inspect(&device.store, &mut file).unwrap();
    }
    let head = cloud.borrow().head;
    a.sync(cloud);
    b.sync(cloud);
    assert_eq!(cloud.borrow().head, head, "plus rien à échanger");
}

/// Cartes puis fiches.
fn library(store: &Store, owner: &ProfileId) -> Vec<Support> {
    let of = |kind| supports::library(store, owner, kind, &Filter::default()).unwrap();
    [of(Kind::Card), of(Kind::Sheet)].concat()
}

fn card(front: &str) -> Content {
    Content::Card {
        front: front.into(),
        back: "Verso".into(),
    }
}

/// PNG dont seule la structure compte.
fn picture(seed: u32) -> Picture {
    sized_picture(seed, 8)
}

fn sized_picture(seed: u32, size: usize) -> Picture {
    let chunk = |name: &[u8], data: &[u8]| {
        let length = u32::try_from(data.len()).unwrap().to_be_bytes();
        [&length[..], name, data, &[0; 4]].concat()
    };
    let header = [
        &seed.to_be_bytes()[..],
        &1u32.to_be_bytes(),
        &[8, 2, 0, 0, 0],
    ]
    .concat();
    let png = [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(b"IHDR", &header),
        chunk(b"IDAT", &vec![7; size]),
        chunk(b"IEND", &[]),
    ];
    Picture::new(&png.concat()).unwrap()
}

fn sheet(title: &str, seeds: &[u32]) -> Sheet {
    let mut blocks = vec![Block::Text(vec![Span::plain(title)])];
    blocks.extend(seeds.iter().map(|seed| {
        Block::Illustration(Figure {
            picture: picture(*seed),
            alt: "Image fictive".into(),
            caption: String::new(),
        })
    }));
    Sheet {
        title: title.into(),
        blocks,
    }
}

#[test]
fn an_attached_profile_sends_nothing_before_its_own_agreement() {
    let cloud = Cloud::new();
    let a = Device::first();
    lesson(&a);
    let mut session = Session::new(&cloud);
    assert_eq!(a.try_sync(&mut session), Ok(Synced::Off));
    assert_eq!(cloud.borrow().calls, 0);
    let shown = a.situation();
    assert_eq!((shown.settings, shown.waiting), (Settings::default(), 0));
    // Rien n'est même noté.
    let noted: i64 = a
        .sql()
        .query_row("SELECT count(*) FROM sync_changes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(noted, 0);

    // L'accord sur les copies seul ne lance rien non plus.
    sync::agree(&a.store, &a.owner, Usage::Documents, TEXT).unwrap();
    assert_eq!(a.try_sync(&mut session), Ok(Synced::Off));
    assert!(cloud.borrow().sent.is_empty() && cloud.borrow().objects.is_empty());

    // Un profil non rattaché ne peut pas donner d'accord.
    accounts::detach(&a.store, &a.owner).unwrap();
    let refused = sync::agree(&a.store, &a.owner, Usage::Reviews, TEXT);
    assert_eq!(refused, Err(Error::Conflict));
    assert_eq!(a.try_sync(&mut session), Ok(Synced::Off));
}

#[test]
fn every_kind_of_data_reaches_the_other_device() {
    let (cloud, a, b, l) = pair();
    let (store, owner) = (&a.store, &a.owner);
    let deck = supports::create_deck(store, owner, &l.subject, "Paquet").unwrap();
    let draft = Draft {
        subject_id: l.subject.clone(),
        deck_id: Some(deck.id.clone()),
        content: card("Recto"),
        links: vec![Target::Course(l.course.clone())],
    };
    let made = supports::create(store, owner, draft).unwrap();
    supports::edit(store, owner, &made.id, made.version, card("Recto corrigé")).unwrap();
    let links = [Target::Chapter(l.chapter.clone())];
    sheets::create(store, owner, &l.subject, sheet("Fiche", &[1, 2]), &links).unwrap();
    let exam = ExamDetails::new(
        l.subject.clone(),
        vec![l.chapter.clone()],
        ExamKind::Test,
        date("2027-01-15"),
    );
    exams::create(store, owner, exam).unwrap();
    let mut limits = capacity::settings(store, owner).unwrap();
    limits
        .capacity
        .set_weekly(chrono::Weekday::Mon, Some(Limit::new(3)));
    capacity::save(store, owner, limits.version, &limits.capacity).unwrap();
    a.run(&l.cycle, 1, 80);
    converge(&cloud, &a, &b);
    let dump = b.dump();
    for table in [
        "weekly_limits",
        "decks",
        "exams",
        "exam_chapters",
        "reviews",
        "review_items",
        "support_versions",
        "support_links",
        "support_parts",
    ] {
        assert!(dump.contains(&format!("{table} ")), "{table}");
    }
    let all = library(&b.store, &b.owner);
    assert_eq!(all.len(), 2);

    // Ce qui ne part jamais n'est nulle part dans les envois.
    let sent = &cloud.borrow().sent;
    assert!(!sent.contains("ZZ"));
    assert!(!sent.contains("request_key") && !sent.contains("teacher"));
    // Et l'appareil d'origine l'a gardé.
    let kept = subjects::get(&a.store, &a.owner, &l.subject).unwrap();
    assert_eq!(kept.details.teacher.as_deref(), Some("ZZENSEIGNANT"));
}

#[test]
fn identical_results_converge_without_duplicate() {
    let (cloud, a, b, l) = pair();
    a.run(&l.cycle, 1, 70);
    b.run(&l.cycle, 1, 70);
    converge(&cloud, &a, &b);
    assert_eq!(a.scores(&l.cycle), [80, 70]);
    assert!(a.disputes().is_empty() && b.disputes().is_empty());
    // Une séance de plus sur l'un prolonge la même histoire.
    a.run(&l.cycle, 5, 80);
    b.sync(&cloud);
    converge(&cloud, &a, &b);
    assert_eq!(b.scores(&l.cycle).len(), 3);
}

#[test]
fn different_results_wait_for_a_choice_then_give_one_score_and_one_date() {
    for kept in [40, 90] {
        let (cloud, a, b, l) = pair();
        a.run(&l.cycle, 1, 40);
        b.run(&l.cycle, 1, 90);
        converge(&cloud, &a, &b);
        for device in [&a, &b] {
            assert_eq!(device.situation().disputes, 1);
            let disputes = device.disputes();
            let dispute = &disputes[0];
            assert_eq!(dispute.subject_name, "Matière fictive");
            assert_eq!(dispute.chapter_title, "Chapitre fictif");
            let shown =
                |c: &memora::domain::sync::Choice| (c.current, c.attempt.score.percent(), c.later);
            let shown: Vec<_> = dispute.choices.iter().map(shown).collect();
            // Le premier reçu reste en vigueur.
            assert_eq!(shown, [(true, 40, 0), (false, 90, 0)]);
            assert!(dispute.choices[0].due < dispute.choices[1].due);
            assert_eq!(device.scores(&l.cycle), [80, 40]);
        }

        let chosen = b.choose(kept).unwrap();
        assert!(b.disputes().is_empty());
        converge(&cloud, &a, &b);
        for device in [&a, &b] {
            assert_eq!(device.scores(&l.cycle), [80, kept]);
            assert_eq!(device.cycle(&l.cycle).due, chosen.due);
            assert_eq!(device.situation().disputes, 0);
        }
        // La date est celle que donne le moteur sur un appareil seul.
        let alone = Device::first();
        let same = lesson(&alone);
        alone.run(&same.cycle, 0, 80);
        alone.run(&same.cycle, 1, kept.into());
        let expected = alone.cycle(&same.cycle);
        assert_eq!(
            (chosen.due, chosen.step, chosen.lost),
            (expected.due, expected.step, expected.lost)
        );
        // Et la suite continue partout.
        let next = (chosen.due.unwrap() - date("2026-12-21")).num_days();
        a.run(&l.cycle, next, 100);
        converge(&cloud, &a, &b);
        assert_eq!(b.scores(&l.cycle), [80, kept, 100]);
    }
}

#[test]
fn a_dispute_blocks_nothing_and_the_same_choice_twice_is_one() {
    let (cloud, a, b, l) = pair();
    a.run(&l.cycle, 1, 40);
    b.run(&l.cycle, 1, 90);
    converge(&cloud, &a, &b);
    // Une séance de plus avant de choisir.
    a.run(&l.cycle, 2, 80);
    converge(&cloud, &a, &b);
    let choices = &b.disputes()[0].choices;
    assert_eq!((choices[0].later, choices[1].later), (1, 0));
    // Une version périmée est refusée, un choix inconnu aussi.
    let dispute = &b.disputes()[0];
    let choose = |version, id: &str| disputes::choose(&b.store, &b.owner, &l.cycle, version, id);
    let stale = choose(dispute.version - 1, &dispute.choices[0].id);
    assert_eq!(stale, Err(Error::Conflict));
    assert_eq!(choose(dispute.version, "zz"), Err(Error::NotFound));

    // Le même choix fait hors ligne des deux côtés.
    a.choose(90).unwrap();
    b.choose(90).unwrap();
    converge(&cloud, &a, &b);
    assert_eq!(a.scores(&l.cycle), [80, 90]);
    assert!(a.disputes().is_empty());
}

#[test]
fn opposite_choices_and_a_late_device_lose_nothing() {
    let (cloud, a, b, l) = pair();
    let late = Device::other().agree();
    late.sync(&cloud);
    late.run(&l.cycle, 1, 40);
    a.run(&l.cycle, 1, 40);
    b.run(&l.cycle, 1, 90);
    converge(&cloud, &a, &b);
    a.choose(40).unwrap();
    b.choose(90).unwrap();
    converge(&cloud, &a, &b);
    assert_eq!(
        a.situation().disputes,
        1,
        "la question est posée de nouveau"
    );
    a.choose(90).unwrap();
    converge(&cloud, &a, &b);
    // Le troisième appareil arrive avec le résultat déjà écarté.
    late.sync(&cloud);
    converge(&cloud, &a, &late);
    assert_eq!(late.scores(&l.cycle), [80, 90]);
    assert!(late.disputes().is_empty());
}

#[test]
fn a_move_and_a_result_on_two_devices_keep_the_result() {
    let (cloud, a, b, l) = pair();
    a.run(&l.cycle, 1, 80);
    converge(&cloud, &a, &b);
    let due = a.cycle(&l.cycle).due.unwrap();
    let days = (due - date("2026-12-21")).num_days();
    let to = due + chrono::Days::new(1);
    let shown = reschedule::preview(&a.store, &a.owner, &l.cycle, to, on(2)).unwrap();
    reschedule::confirm(&a.store, &a.owner, &shown, true, on(2)).unwrap();
    // Seul, le déplacement passe.
    converge(&cloud, &a, &b);
    assert_eq!(b.cycle(&l.cycle).due, Some(to));
    // Un autre déplacement, pendant qu'une séance est faite ailleurs.
    let further = to + chrono::Days::new(1);
    let shown = reschedule::preview(&a.store, &a.owner, &l.cycle, further, on(2)).unwrap();
    reschedule::confirm(&a.store, &a.owner, &shown, true, on(2)).unwrap();
    b.run(&l.cycle, days + 1, 90);
    converge(&cloud, &a, &b);
    assert_eq!(a.scores(&l.cycle), [80, 80, 90]);
    assert!(a.disputes().is_empty());
}

/// Corrige la date du cours sur cet appareil.
fn redate(device: &Device, course: &CourseId, day: &str) {
    let shown = courses::course(&device.store, &device.owner, course).unwrap();
    let details = CourseDetails {
        date: date(day),
        ..shown.details
    };
    courses::update_course(&device.store, &device.owner, course, shown.version, details).unwrap();
}

/// Deux appareils à jour, avec un cours daté par erreur dans le futur.
fn future_pair() -> (Rc<RefCell<Cloud>>, Device, Device, Lesson) {
    let cloud = Cloud::new();
    let (a, b) = (Device::first().agree(), Device::other().agree());
    let l = lesson(&a);
    redate(&a, &l.course, "2027-01-20");
    a.sync(&cloud);
    b.sync(&cloud);
    assert_eq!(b.cycle(&l.cycle).due, Some(date("2027-01-20")));
    (cloud, a, b, l)
}

#[test]
fn a_corrected_course_date_keeps_the_day_chosen_elsewhere_if_it_still_holds() {
    let cases = [true, false].into_iter().flat_map(|first| {
        // Une date choisie après le nouveau J0 reste, une date antérieure non.
        [
            (first, "2027-01-25", "2027-01-25"),
            (first, "2027-01-24", "2027-02-10"),
        ]
    });
    for (first, chosen, corrected) in cases {
        let (cloud, a, b, l) = future_pair();
        redate(&a, &l.course, corrected);
        // L'autre appareil, sans le savoir, déplace le J erroné.
        let shown = reschedule::preview(&b.store, &b.owner, &l.cycle, date(chosen), on(0));
        reschedule::confirm(&b.store, &b.owner, &shown.unwrap(), true, on(0)).unwrap();
        if first {
            a.sync(&cloud);
            converge(&cloud, &b, &a);
        } else {
            b.sync(&cloud);
            converge(&cloud, &a, &b);
        }
        let cycle = a.cycle(&l.cycle);
        let due = date(chosen).max(date(corrected));
        assert_eq!(
            (cycle.start, cycle.due),
            (date(corrected), Some(due)),
            "{first}"
        );
    }
}

#[test]
fn a_session_validated_elsewhere_keeps_its_j0() {
    let (cloud, a, b, l) = pair();
    redate(&a, &l.course, "2026-12-10");
    converge(&cloud, &a, &b);
    assert_eq!(b.cycle(&l.cycle).start, date("2026-12-21"));
    // Corrigé hors ligne alors qu'un autre appareil n'a que ce J0 à faire.
    let (cloud, a, b, l) = future_pair();
    redate(&a, &l.course, "2026-12-21");
    let late = (date("2027-01-20") - date("2026-12-21")).num_days();
    b.run(&l.cycle, late, 80);
    converge(&cloud, &a, &b);
    assert_eq!(a.scores(&l.cycle), [80]);
    assert_eq!(a.cycle(&l.cycle).start, date("2027-01-20"));
    assert!(a.disputes().is_empty());
}

#[test]
fn a_cut_at_any_moment_loses_and_duplicates_nothing() {
    // Combien d'appels fait l'échange complet.
    let scenario = |fault: Option<Fault>| {
        let (cloud, a, b, l) = pair();
        a.run(&l.cycle, 1, 40);
        let links = [Target::Course(l.course.clone())];
        sheets::create(&a.store, &a.owner, &l.subject, sheet("Fiche", &[1]), &links).unwrap();
        a.sync(&cloud);
        b.run(&l.cycle, 1, 90);
        for front in ["Un", "Deux", "Trois"] {
            let draft = Draft {
                subject_id: l.subject.clone(),
                deck_id: None,
                content: card(front),
                links: Vec::new(),
            };
            supports::create(&b.store, &b.owner, draft).unwrap();
        }
        cloud.borrow_mut().page = 2;
        let mut session = Session::new(&cloud);
        session.fault = fault;
        session.meanwhile = Some(Box::new(|| {
            a.run(&l.cycle, 2, 80);
            a.sync(&cloud);
        }));
        let first = b.try_sync(&mut session);
        let calls = session.calls;
        if fault.is_some() {
            assert_eq!(first, Err(Failure::Remote(RemoteError::Offline)));
            // Arrêt brutal : la base est relue depuis le disque, et la séance suivante
            // se fait sans attendre le service.
            let store = Store::open(b.db.path()).unwrap();
            assert!(courses::cycle(&store, &b.owner, &l.cycle).is_ok());
            let again = sync::run(&store, &mut Session::new(&cloud), &b.owner);
            assert_eq!(again, Ok(Synced::Done));
        }
        converge(&cloud, &a, &b);
        assert_eq!(a.situation().disputes, 1);
        assert_eq!(cloud.borrow().count("support"), 4);
        assert_eq!(cloud.borrow().count("cycle"), 1);
        let library = library(&a.store, &a.owner);
        assert_eq!(library.len(), 4);
        calls
    };
    let calls = scenario(None);
    assert!(calls >= 6);
    for at in 1..=calls {
        scenario(Some(Fault::Before(at)));
        scenario(Some(Fault::After(at)));
    }
}

#[test]
fn an_operation_is_repeated_as_it_was_even_if_the_object_changed_since() {
    let (cloud, a, b, l) = pair();
    let rename = |title: &str| {
        let chapter = courses::chapter(&a.store, &a.owner, &l.chapter).unwrap();
        let details = ChapterDetails {
            title: title.into(),
            ..chapter.details
        };
        courses::update_chapter(&a.store, &a.owner, &l.chapter, chapter.version, details).unwrap();
    };
    rename("Premier");
    let mut session = Session::new(&cloud);
    // Lecture de l'état, page, puis envoi dont la réponse se perd.
    session.fault = Some(Fault::After(3));
    assert!(a.try_sync(&mut session).is_err());
    rename("Second");
    converge(&cloud, &a, &b);
    let title = |d: &Device| courses::chapter(&d.store, &d.owner, &l.chapter).unwrap();
    assert_eq!(title(&b).details.title, "Second");
    let sent = &cloud.borrow().sent;
    assert_eq!(sent.matches("Premier").count(), 2);
    assert_eq!(cloud.borrow().count("chapter"), 1);
}

#[test]
fn a_text_changed_on_both_devices_is_kept_twice() {
    let (cloud, a, b, l) = pair();
    let (store, owner) = (&a.store, &a.owner);
    let made = sheets::create(store, owner, &l.subject, sheet("Fiche", &[1]), &[]).unwrap();
    let draft = Draft {
        subject_id: l.subject.clone(),
        deck_id: None,
        content: card("Recto"),
        links: Vec::new(),
    };
    let plain = supports::create(store, owner, draft).unwrap();
    converge(&cloud, &a, &b);
    let edit = |d: &Device, title: &str, seeds: &[u32]| {
        sheets::save(
            &d.store,
            &d.owner,
            &made.id,
            made.version,
            sheet(title, seeds),
        )
        .unwrap();
    };
    edit(&a, "Version A", &[1, 2]);
    edit(&b, "Version B", &[3]);
    // Un côté réécrit la carte, l'autre la relie à un cours : rien à dupliquer.
    supports::edit(
        &a.store,
        &a.owner,
        &plain.id,
        plain.version,
        card("Corrigé"),
    )
    .unwrap();
    let target = Target::Course(l.course.clone());
    supports::attach(&b.store, &b.owner, &plain.id, &target).unwrap();
    converge(&cloud, &a, &b);
    let library = library(&b.store, &b.owner);
    assert_eq!(library.len(), 3);
    let mut titles: Vec<_> = library
        .iter()
        .filter(|s| s.id != plain.id)
        .map(|s| sheets::open(&a.store, &a.owner, &s.id).unwrap().sheet)
        .map(|s| (s.title.clone(), s.blocks.len()))
        .collect();
    titles.sort();
    assert_eq!(titles, [("Version A".into(), 3), ("Version B".into(), 2)]);
    let both = supports::support(&a.store, &a.owner, &plain.id).unwrap();
    let front = supports::history(&a.store, &a.owner, &plain.id).unwrap();
    assert_eq!((front.len(), both.links), (2, vec![target]));
}

#[test]
fn a_deletion_reaches_every_device_and_its_pictures_leave() {
    let (cloud, a, b, l) = pair();
    let (store, owner) = (&a.store, &a.owner);
    let first = sheets::create(store, owner, &l.subject, sheet("Une", &[1, 2]), &[]).unwrap();
    sheets::create(store, owner, &l.subject, sheet("Deux", &[2]), &[]).unwrap();
    let deck = supports::create_deck(store, owner, &l.subject, "Paquet").unwrap();
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("picture"), 2);
    supports::delete(store, owner, &first.id, first.version).unwrap();
    supports::delete_deck(store, owner, &deck.id, deck.version).unwrap();
    // Pendant ce temps, l'autre range une carte dans ce paquet.
    let draft = Draft {
        subject_id: l.subject.clone(),
        deck_id: Some(deck.id.clone()),
        content: card("Recto"),
        links: Vec::new(),
    };
    let card = supports::create(&b.store, &b.owner, draft).unwrap();
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("picture"), 1);
    let gone = supports::support(&b.store, &b.owner, &first.id);
    assert_eq!(gone.err(), Some(Error::NotFound));
    let kept = supports::support(&a.store, &a.owner, &card.id).unwrap();
    assert_eq!(kept.deck_id, None);
    // Une image supprimée peut revenir dans une autre fiche.
    sheets::create(store, owner, &l.subject, sheet("Trois", &[1]), &[]).unwrap();
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("picture"), 2);
}

#[test]
fn two_cycles_opened_for_the_same_course_become_one() {
    for (first, second) in [(70, 70), (40, 90)] {
        let (cloud, a, b, l) = pair();
        let details = CourseDetails {
            title: Some("Second cours".into()),
            ..CourseDetails::new(date("2026-12-21"))
        };
        let course = courses::create_course(&a.store, &a.owner, &l.chapter, details).unwrap();
        converge(&cloud, &a, &b);
        let target = Target::Course(course.id);
        let open = |d: &Device| {
            courses::open_cycle(&d.store, &d.owner, &target, date("2026-12-21"))
                .unwrap()
                .id
        };
        let (mine, theirs) = (open(&a), open(&b));
        a.run(&mine, 0, first);
        b.run(&theirs, 0, second);
        converge(&cloud, &a, &b);
        let active = |d: &Device| {
            let all = courses::cycles(&d.store, &d.owner, &target).unwrap();
            assert_eq!(all.len(), 1);
            assert_eq!(all[0].state, CycleState::Active);
            all[0].id.clone()
        };
        assert_eq!(active(&a), mine.clone().min_by_text(theirs.clone()));
        assert_eq!(active(&b), active(&a));
        let expected = usize::from(first != second);
        assert_eq!(a.situation().disputes, expected);
        assert_eq!(cloud.borrow().count("cycle"), 2);
    }
}

trait MinByText {
    fn min_by_text(self, other: Self) -> Self;
}

impl MinByText for CycleId {
    fn min_by_text(self, other: Self) -> Self {
        if self.as_str() < other.as_str() {
            self
        } else {
            other
        }
    }
}

#[test]
fn an_expired_session_and_a_foreign_account_change_nothing() {
    let (cloud, a, _, l) = pair();
    a.run(&l.cycle, 1, 80);
    let before = a.dump();
    let mut foreign = Session::new(&cloud);
    foreign.account = account('b');
    assert_eq!(a.try_sync(&mut foreign), Err(Failure::WrongAccount));
    assert_eq!(foreign.calls, 0);

    /// Session refusée par le service.
    struct Expired(AccountId);
    impl Remote for Expired {
        fn account(&self) -> &AccountId {
            &self.0
        }
        fn state(&mut self, _: &RemoteProfileId) -> Result<RemoteState, RemoteError> {
            Err(RemoteError::SessionExpired)
        }
        fn notify(&mut self, _: &RemoteProfileId, _: &Notice) -> Result<(), RemoteError> {
            Err(RemoteError::SessionExpired)
        }
        fn rename(&mut self, _: &RemoteProfileId, _: &str) -> Result<(), RemoteError> {
            Err(RemoteError::SessionExpired)
        }
        fn pull(&mut self, _: &RemoteProfileId, _: &Position) -> Result<Page, RemoteError> {
            Err(RemoteError::SessionExpired)
        }
        fn push(
            &mut self,
            _: &RemoteProfileId,
            _: &str,
            _: &[Operation],
        ) -> Result<Vec<Receipt>, RemoteError> {
            Err(RemoteError::SessionExpired)
        }
    }
    let expired = sync::run(&a.store, &mut Expired(account('a')), &a.owner);
    assert_eq!(expired, Err(Failure::Remote(RemoteError::SessionExpired)));
    assert_eq!(a.dump(), before);
    a.run(&l.cycle, 5, 80);
    a.sync(&cloud);
}

#[test]
fn stopping_is_immediate_and_reaches_the_other_devices() {
    let (cloud, a, b, l) = pair();
    sync::stop(&a.store, &a.owner, Usage::Reviews, true).unwrap();
    a.run(&l.cycle, 1, 80);
    let sent = cloud.borrow().sent.len();
    // Hors ligne d'abord : le retrait attend, rien ne part.
    let mut offline = Session::new(&cloud);
    offline.fault = Some(Fault::Before(1));
    assert!(a.try_sync(&mut offline).is_err());
    assert_eq!(a.try_sync(&mut Session::new(&cloud)), Ok(Synced::Off));
    assert_eq!(cloud.borrow().sent.len(), sent);
    assert!(cloud.borrow().objects.is_empty(), "copie effacée");
    // Plus aucun appel ensuite.
    let calls = cloud.borrow().calls;
    assert_eq!(a.try_sync(&mut Session::new(&cloud)), Ok(Synced::Off));
    assert_eq!(cloud.borrow().calls, calls);

    // L'autre appareil s'arrête aussi, sans rien perdre.
    let before = b.dump();
    assert_eq!(b.try_sync(&mut Session::new(&cloud)), Ok(Synced::Withdrawn));
    assert!(!b.situation().settings.reviews);
    assert_eq!(b.dump(), before);

    // Reprendre renvoie tout, une seule fois.
    let (a, b) = (a.agree(), b.agree());
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("cycle"), 1);
    assert_eq!(b.scores(&l.cycle), [80, 80]);
}

/// Supprimé pendant que le service était vidé, ou restauré d'avant sa création : l'objet ne
/// revient pas de l'autre appareil. Une image déjà supprimée peut servir de nouveau.
#[test]
fn a_deletion_during_an_erasure_or_a_restoration_reaches_the_other_device() {
    for erased in [true, false] {
        let (cloud, a, b, l) = pair();
        let (store, owner) = (&a.store, &a.owner);
        let make = |pictures: &[u32]| {
            let content = sheet("Fiche", pictures);
            sheets::create(store, owner, &l.subject, content, &[]).unwrap()
        };
        let old = make(&[1]);
        let gone = make(&[2]);
        converge(&cloud, &a, &b);
        supports::delete(store, owner, &old.id, old.version).unwrap();
        converge(&cloud, &a, &b);
        assert_eq!(cloud.borrow().count("picture"), 1);
        if erased {
            sync::stop(store, owner, Usage::Reviews, true).unwrap();
            assert_eq!(a.try_sync(&mut Session::new(&cloud)), Ok(Synced::Off));
            assert_eq!(b.try_sync(&mut Session::new(&cloud)), Ok(Synced::Withdrawn));
        } else {
            let mut cloud = cloud.borrow_mut();
            cloud.objects.retain(|_, (_, content)| content.is_none());
            cloud.answered.clear();
            cloud.epoch += 1;
        }
        supports::delete(store, owner, &gone.id, gone.version).unwrap();
        let kept = make(&[1]);
        if erased {
            for device in [&a, &b] {
                sync::agree(&device.store, &device.owner, Usage::Reviews, TEXT).unwrap();
            }
        }
        converge(&cloud, &a, &b);
        for device in [&a, &b] {
            let found = |id| supports::support(&device.store, &device.owner, id).map(|_| ());
            assert_eq!(found(&gone.id), Err(Error::NotFound), "{erased}");
            assert_eq!(found(&kept.id), Ok(()));
        }
        assert_eq!(cloud.borrow().count("picture"), 1);
    }
}

#[test]
fn an_outdated_agreement_must_be_given_again() {
    let cloud = Cloud::new();
    let a = Device::first();
    sync::agree(&a.store, &a.owner, Usage::Reviews, "2020-01").unwrap();
    let refused = a.try_sync(&mut Session::new(&cloud));
    assert_eq!(refused, Err(Failure::Remote(RemoteError::ConsentOutdated)));
    assert!(!a.situation().settings.reviews);
    assert!(cloud.borrow().sent.is_empty());
    a.agree().sync(&cloud);
}

#[test]
fn a_restored_service_is_filled_again_without_duplicate() {
    let (cloud, a, b, l) = pair();
    a.run(&l.cycle, 1, 80);
    b.sync(&cloud);
    a.sync(&cloud);
    {
        // Sauvegarde ancienne remise en place : la moitié des objets manque.
        let mut cloud = cloud.borrow_mut();
        let half = cloud.head / 2;
        let mut saved = cloud.objects.clone();
        saved.retain(|_, (revision, _)| *revision <= half);
        cloud.restore(saved);
    }
    let before = a.dump();
    converge(&cloud, &a, &b);
    assert_eq!(a.dump(), before);
}

#[test]
fn after_a_very_long_absence_missing_objects_wait_for_a_choice() {
    for keep in [true, false] {
        let (cloud, a, b, l) = pair();
        let draft = |front: &str| Draft {
            subject_id: l.subject.clone(),
            deck_id: None,
            content: card(front),
            links: Vec::new(),
        };
        let old = supports::create(&a.store, &a.owner, draft("Ancienne")).unwrap();
        converge(&cloud, &a, &b);
        supports::delete(&a.store, &a.owner, &old.id, old.version).unwrap();
        a.sync(&cloud);
        {
            // Un an après, la marque de suppression est partie.
            let mut cloud = cloud.borrow_mut();
            cloud.purged = cloud.head;
            cloud.objects.retain(|_, (_, content)| content.is_some());
        }
        supports::create(&b.store, &b.owner, draft("Nouvelle")).unwrap();
        b.sync(&cloud);
        assert_eq!(b.situation().missing, 1);
        let missing = sync::missing(&b.store, &b.owner).unwrap();
        assert_eq!(missing[0].label, "Ancienne");
        sync::resolve_missing(&b.store, &b.owner, keep).unwrap();
        converge(&cloud, &a, &b);
        assert_eq!(b.situation().missing, 0);
        let library = library(&a.store, &a.owner);
        assert_eq!(library.len(), 1 + usize::from(keep));
    }
}

#[test]
fn data_from_a_newer_version_is_left_untouched() {
    let (service, a, _, _) = pair();
    let before = a.dump();
    let future = serde_json::json!({ "v": 2, "row": {} });
    for (kind, content) in [("subject", &future), ("zznouveau", &future)] {
        let mut cloud = service.borrow_mut();
        cloud.head += 1;
        let head = cloud.head;
        let at = (kind.to_owned(), "zz".to_owned());
        cloud.objects.insert(at, (head, Some(content.clone())));
        drop(cloud);
        let newer = a.try_sync(&mut Session::new(&service));
        assert_eq!(newer, Err(Failure::Newer));
        assert_eq!(a.dump(), before);
    }
}

#[test]
fn two_profiles_of_one_device_never_mix() {
    let (cloud, a, _, _) = pair();
    let details = ProfileDetails {
        name: "ZZAUTRE".into(),
        program: Some(Program::Lycee {
            grade: LyceeGrade::Seconde,
            track: None,
            specialties: Vec::new(),
        }),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let other = profiles::create(&a.store, details).unwrap().id;
    let subject = SubjectDetails::new("ZZMATIERE", PALETTE[1]);
    subjects::create(&a.store, &other, subject).unwrap();
    a.sync(&cloud);
    assert!(!cloud.borrow().sent.contains("ZZ"));
    let elsewhere = sync::run(&a.store, &mut Session::new(&cloud), &other);
    assert_eq!(elsewhere, Ok(Synced::Off));
    let unknown = ProfileId::new("zz");
    assert_eq!(sync::situation(&a.store, &unknown), Err(Error::NotFound));
    assert!(disputes::list(&a.store, &other).unwrap().is_empty());
    // Le même profil distant ne s'ouvre pas deux fois ici.
    let zone = "Europe/Paris".parse().unwrap();
    let twice = sync::receive_profile(&a.store, &account('a'), &copy(), zone);
    assert_eq!(twice.err(), Some(Error::Conflict));
}

/// Le service rend des objets dans leur état de la veille : personne ne recule.
#[test]
fn an_older_state_from_a_restored_service_erases_nothing() {
    let (cloud, a, b, l) = pair();
    let draft = Draft {
        subject_id: l.subject.clone(),
        deck_id: None,
        content: card("Lundi"),
        links: Vec::new(),
    };
    let text = supports::create(&a.store, &a.owner, draft).unwrap();
    converge(&cloud, &a, &b);
    let monday = cloud.borrow().objects.clone();
    // Mardi, connu du seul premier appareil, puis des deux.
    a.run(&l.cycle, 1, 90);
    supports::edit(&a.store, &a.owner, &text.id, text.version, card("Mardi")).unwrap();
    let rename = |device: &Device, title: &str| {
        let shown = courses::course(&device.store, &device.owner, &l.course).unwrap();
        let details = CourseDetails {
            title: Some(title.into()),
            ..shown.details.clone()
        };
        courses::update_course(
            &device.store,
            &device.owner,
            &l.course,
            shown.version,
            details,
        )
        .unwrap();
    };
    rename(&a, "Titre de mardi");
    a.sync(&cloud);
    for late in [true, false] {
        if !late {
            converge(&cloud, &a, &b);
        }
        let before = a.dump();
        cloud.borrow_mut().restore(monday.clone());
        // En retard, l'autre appareil remplit le service le premier avec l'état de lundi.
        b.sync(&cloud);
        converge(&cloud, &a, &b);
        assert_eq!(a.scores(&l.cycle), [80, 90], "{late}");
        assert_eq!(a.dump(), before, "{late}");
        assert_eq!(library(&a.store, &a.owner).len(), 1, "aucune copie inutile");
    }
    // Une vraie écriture faite après la restauration est suivie.
    cloud.borrow_mut().restore(monday);
    b.sync(&cloud);
    rename(&b, "Titre de mercredi");
    b.run(&l.cycle, 5, 70);
    converge(&cloud, &b, &a);
    assert_eq!(a.scores(&l.cycle), [80, 90, 70]);
    let shown = courses::course(&a.store, &a.owner, &l.course).unwrap();
    assert_eq!(shown.details.title.as_deref(), Some("Titre de mercredi"));
}

/// Service vidé, puis rempli d'abord par un appareil qui n'avait pas les derniers résultats.
#[test]
fn a_late_device_refilling_an_erased_service_loses_nothing() {
    let (cloud, a, b, l) = pair();
    let draft = Draft {
        subject_id: l.subject.clone(),
        deck_id: None,
        content: card("Lundi"),
        links: Vec::new(),
    };
    let text = supports::create(&a.store, &a.owner, draft).unwrap();
    converge(&cloud, &a, &b);
    a.run(&l.cycle, 1, 90);
    supports::edit(&a.store, &a.owner, &text.id, text.version, card("Mardi")).unwrap();
    a.sync(&cloud);
    sync::stop(&a.store, &a.owner, Usage::Reviews, true).unwrap();
    assert_eq!(a.try_sync(&mut Session::new(&cloud)), Ok(Synced::Off));
    assert_eq!(b.try_sync(&mut Session::new(&cloud)), Ok(Synced::Withdrawn));
    let before = a.dump();
    let (b, a) = (b.agree(), a.agree());
    b.sync(&cloud);
    converge(&cloud, &a, &b);
    assert_eq!(a.scores(&l.cycle), [80, 90]);
    assert_eq!(a.dump(), before);
}

/// Douze grandes images : plusieurs envois, chacun sous la limite, même coupés.
#[test]
fn a_sheet_full_of_large_pictures_goes_in_several_sends() {
    let (cloud, a, b, l) = pair();
    let mut full = sheet("Grande", &[]);
    full.blocks.extend((1..=12).map(|seed| {
        Block::Illustration(Figure {
            picture: sized_picture(seed, 690 * 1024),
            alt: "Image fictive".into(),
            caption: String::new(),
        })
    }));
    let made = sheets::create(&a.store, &a.owner, &l.subject, full, &[]).unwrap();
    let mut cut = Session::new(&cloud);
    cut.fault = Some(Fault::After(5));
    assert!(a.try_sync(&mut cut).is_err());
    let some = cloud.borrow().count("picture");
    assert!((1..12).contains(&some), "{some}");
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("picture"), 12);
    assert!(cloud.borrow().largest <= 2 * 1024 * 1024 + 1024);

    // Supprimée au milieu de son envoi, elle ne laisse aucune image derrière elle.
    supports::delete(&a.store, &a.owner, &made.id, made.version).unwrap();
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("picture"), 0);
    let mut other = sheet("Autre", &[]);
    other.blocks.extend((21..=26).map(|seed| {
        Block::Illustration(Figure {
            picture: sized_picture(seed, 690 * 1024),
            alt: "Image fictive".into(),
            caption: String::new(),
        })
    }));
    let made = sheets::create(&a.store, &a.owner, &l.subject, other, &[]).unwrap();
    let mut cut = Session::new(&cloud);
    cut.fault = Some(Fault::After(4));
    assert!(a.try_sync(&mut cut).is_err());
    assert!(cloud.borrow().count("picture") > 0);
    supports::delete(&a.store, &a.owner, &made.id, made.version).unwrap();
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("picture"), 0);
}

/// Service plein : la lecture continue, supprimer fait de la place, puis tout repart.
#[test]
fn a_refused_send_blocks_neither_reading_nor_deleting() {
    let (cloud, a, b, l) = pair();
    let old = sheets::create(&a.store, &a.owner, &l.subject, sheet("Vieille", &[1]), &[]).unwrap();
    converge(&cloud, &a, &b);
    b.run(&l.cycle, 1, 70);
    b.sync(&cloud);
    cloud.borrow_mut().full = true;
    sheets::create(&a.store, &a.owner, &l.subject, sheet("Neuve", &[2]), &[]).unwrap();
    let refused = Err(Failure::Remote(RemoteError::Full));
    assert_eq!(a.try_sync(&mut Session::new(&cloud)), refused);
    assert_eq!(a.scores(&l.cycle), [80, 70]);
    assert!(a.situation().waiting > 0);
    supports::delete(&a.store, &a.owner, &old.id, old.version).unwrap();
    assert_eq!(a.try_sync(&mut Session::new(&cloud)), refused);
    assert_eq!(cloud.borrow().count("picture"), 0);
    cloud.borrow_mut().full = false;
    converge(&cloud, &a, &b);
    assert_eq!(library(&b.store, &b.owner).len(), 1);
}

/// Limite d'usage atteinte pendant l'envoi : l'échange s'arrête aussitôt, sans insister ni
/// rien perdre, et la suite part au suivant.
#[test]
fn a_limited_service_is_asked_again_only_later() {
    let (cloud, a, b, l) = pair();
    a.run(&l.cycle, 1, 60);
    cloud.borrow_mut().limited = true;
    let later = Err(Failure::Remote(RemoteError::Later(60)));
    assert_eq!(a.try_sync(&mut Session::new(&cloud)), later);
    assert_eq!(a.scores(&l.cycle), [80, 60]);
    assert!(a.situation().waiting > 0);
    // L'élève continue pendant l'attente, et supprimer ne fait pas insister non plus.
    let made = sheets::create(&a.store, &a.owner, &l.subject, sheet("Neuve", &[2]), &[]).unwrap();
    assert_eq!(a.try_sync(&mut Session::new(&cloud)), later);
    cloud.borrow_mut().limited = false;
    converge(&cloud, &a, &b);
    assert_eq!(b.scores(&l.cycle), [80, 60]);
    assert_eq!(library(&b.store, &b.owner)[0].id, made.id);
}

/// Mène le J jusqu'à sa dernière séance, faite seulement sur `a`. Rend son jour.
fn finish(cloud: &Rc<RefCell<Cloud>>, a: &Device, b: &Device, cycle: &CycleId) -> i64 {
    loop {
        a.sync(cloud);
        b.sync(cloud);
        let due = a.cycle(cycle).due.unwrap();
        let day = (due - date("2026-12-21")).num_days();
        a.run(cycle, day, 100);
        if a.cycle(cycle).state == CycleState::Archived {
            return day;
        }
    }
}

fn resume(device: &Device, cycle: &CycleId, day: i64) -> Cycle {
    let done = device.cycle(cycle);
    let request = Reactivation {
        cycle_id: cycle.clone(),
        target: done.target.clone(),
        version: done.version,
    };
    maintenance::reactivate(&device.store, &device.owner, &request, on(day)).unwrap()
}

/// Dernière séance à 100 % ici et 40 % là, puis J repris ici avant le choix. Quel que soit
/// l'appareil qui synchronise le premier, les deux cycles restent séparés.
#[test]
fn a_dispute_on_a_resumed_course_can_be_settled_and_saved() {
    for (kept, a_first, again) in [
        (40, true, false),
        (100, false, false),
        (40, false, true),
        (100, true, true),
    ] {
        let (cloud, a, b, l) = pair();
        let last = finish(&cloud, &a, &b, &l.cycle);
        b.run(&l.cycle, last, 40);
        let mut resumed = resume(&a, &l.cycle, last + 1);
        if again {
            a.run(&resumed.id, last + 1, 80);
            resumed = a.cycle(&resumed.id);
        }
        let results = a.scores(&l.cycle).len();
        // `converge` sauvegarde aussi chaque profil.
        if a_first {
            converge(&cloud, &a, &b);
        } else {
            converge(&cloud, &b, &a);
        }
        for device in [&a, &b] {
            assert_eq!(device.situation().disputes, 1);
            assert_eq!(device.disputes()[0].choices.len(), 2);
            assert_eq!(device.cycle(&resumed.id).due, resumed.due);
        }
        b.choose(kept).unwrap();
        converge(&cloud, &a, &b);
        for device in [&a, &b] {
            assert_eq!(device.scores(&l.cycle).last(), Some(&kept));
            assert_eq!(device.scores(&l.cycle).len(), results);
            assert_eq!(device.situation().disputes, 0);
            assert_eq!(device.cycle(&l.cycle).due, None);
            assert_eq!(device.cycle(&resumed.id).due, resumed.due);
            assert_eq!(device.scores(&resumed.id).len(), usize::from(again));
        }
    }
}

/// L'ancien cycle, prolongé ailleurs, arrive après celui qui le reprend. L'ordre des
/// identifiants est tiré au hasard : plusieurs essais couvrent les deux.
#[test]
fn a_resumed_course_is_kept_whatever_the_order_of_arrival() {
    for _ in 0..4 {
        let (cloud, a, b, l) = pair();
        let last = finish(&cloud, &a, &b, &l.cycle);
        b.run(&l.cycle, last, 40);
        converge(&cloud, &a, &b);
        // Le choix rouvre l'ancien cycle, repris au même moment sur l'autre appareil.
        b.choose(40).unwrap();
        b.sync(&cloud);
        let resumed = resume(&a, &l.cycle, last + 1);
        // Seul le nouveau cycle passe, l'ancien est en conflit, puis la connexion coupe.
        let day = (b.cycle(&l.cycle).due.unwrap() - date("2026-12-21")).num_days();
        let mut cut = Session::new(&cloud);
        cut.meanwhile = Some(Box::new(|| {
            b.run(&l.cycle, day, 40);
            b.sync(&cloud);
        }));
        cut.fault = Some(Fault::Before(4));
        let _ = a.try_sync(&mut cut);
        drop(cut);
        converge(&cloud, &b, &a);
        for device in [&a, &b] {
            assert_eq!(device.cycle(&resumed.id).due, resumed.due);
            assert_eq!(device.cycle(&l.cycle).due, None);
            assert_eq!(device.scores(&l.cycle).last(), Some(&40));
        }
        // Une sauvegarde restaurée ailleurs retrouve quel cycle reprend l'autre.
        let file = a.db.path().with_extension("memora");
        let db = TempDb::new("sync-restored");
        let store = Store::open(db.path()).unwrap();
        let mut file = backup::open::<()>(&file).unwrap();
        backup::restore(&store, &mut file, OnDuplicate::Refuse).unwrap();
        let links = |path: &std::path::Path| -> Vec<(String, String)> {
            let db = Connection::open(path).unwrap();
            let mut found = db
                .prepare("SELECT cycle_id, previous_id FROM cycle_links")
                .unwrap();
            let found = found.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
            found.map(Result::unwrap).collect()
        };
        assert_eq!(links(&db.path()).len(), 1);
        assert_eq!(links(&db.path()), links(&a.db.path()));
    }
}

/// Le même J fini est repris sur les deux appareils, puis l'un d'eux, resté hors ligne,
/// quitte l'entretien pour un nouvel apprentissage. L'autre entretien, sous un autre
/// identifiant, est la suite du sien : le nouveau départ garde sa date.
#[test]
fn a_relearning_survives_the_union_of_two_resumed_cycles() {
    let mut orders = BTreeSet::new();
    for turn in 0..24 {
        let (cloud, a, b, l) = pair();
        let last = finish(&cloud, &a, &b, &l.cycle);
        a.sync(&cloud);
        b.sync(&cloud);
        let theirs = resume(&b, &l.cycle, last + 1);
        let mine = resume(&a, &l.cycle, last + 1);
        b.sync(&cloud);
        a.run(&mine.id, last + 1, 70);
        a.sync(&cloud);
        for day in 1..=3 {
            b.run(&theirs.id, last + day, 10);
        }
        let offer = maintenance::relearning(&b.store, &b.owner, &theirs.id).unwrap();
        let new = maintenance::relearn(&b.store, &b.owner, &offer.unwrap(), on(last + 4)).unwrap();
        let late = Device::other().agree();
        if turn % 2 == 0 {
            late.sync(&cloud);
        }
        converge(&cloud, &b, &a);
        late.sync(&cloud);
        converge(&cloud, &late, &b);
        a.sync(&cloud);
        for device in [&a, &b, &late] {
            let all = courses::cycles(&device.store, &device.owner, &new.target).unwrap();
            assert_eq!(all.len(), 3, "{turn}");
            assert_eq!(device.cycle(&new.id).due, new.due, "{turn}");
            assert!(device.scores(&new.id).is_empty());
            assert_eq!(device.disputes().len(), 1);
        }
        orders.insert(mine.id.as_str() < theirs.id.as_str());
        if orders.len() == 2 && turn >= 3 {
            return;
        }
    }
    panic!("un seul ordre d'identifiants essayé");
}

/// L'entretien est quitté ici pour un nouvel apprentissage, et poursuivi là-bas.
#[test]
fn a_relearning_accepted_on_one_device_is_kept() {
    for a_first in [true, false] {
        let (cloud, a, b, l) = pair();
        let late = Device::other().agree();
        let last = finish(&cloud, &a, &b, &l.cycle);
        let upkeep = resume(&a, &l.cycle, last + 1);
        for day in 1..=3 {
            a.run(&upkeep.id, last + day, 10);
        }
        converge(&cloud, &a, &b);
        late.sync(&cloud);
        let offer = maintenance::relearning(&a.store, &a.owner, &upkeep.id).unwrap();
        let offer = offer.unwrap();
        let new = maintenance::relearn(&a.store, &a.owner, &offer, on(last + 4)).unwrap();
        b.run(&upkeep.id, last + 4, 80);
        if a_first {
            converge(&cloud, &a, &b);
        } else {
            converge(&cloud, &b, &a);
        }
        late.sync(&cloud);
        converge(&cloud, &late, &a);
        b.sync(&cloud);
        for device in [&a, &b, &late] {
            assert_eq!(device.cycle(&new.id).due, new.due, "{a_first}");
            assert_eq!(device.cycle(&upkeep.id).due, None);
            assert_eq!(device.scores(&upkeep.id), [10, 10, 10, 80]);
        }
    }
}

#[test]
fn the_oldest_revisions_of_a_very_long_sheet_stay_on_their_device() {
    let (cloud, a, b, l) = pair();
    let long = |n: usize| {
        let mut page = sheet("Longue", &[]);
        page.blocks = (0..18)
            .map(|_| Block::Text(vec![Span::plain(format!("{n} {}", "a".repeat(9_000)))]))
            .collect();
        page
    };
    let mut made = sheets::create(&a.store, &a.owner, &l.subject, long(0), &[]).unwrap();
    for n in 1..16 {
        made = sheets::save(&a.store, &a.owner, &made.id, made.version, long(n)).unwrap();
    }
    let versions = |d: &Device| -> i64 {
        let sql = "SELECT count(*) FROM support_versions";
        d.sql().query_row(sql, [], |r| r.get(0)).unwrap()
    };
    a.sync(&cloud);
    b.sync(&cloud);
    assert_eq!(versions(&a), 16);
    assert!((1..16).contains(&versions(&b)));
    let links = [Target::Course(l.course.clone())];
    supports::attach(&b.store, &b.owner, &made.id, &links[0]).unwrap();
    for device in [&b, &a, &b, &a] {
        device.sync(&cloud);
    }
    assert_eq!(versions(&a), 16);
    let linked = supports::support(&a.store, &a.owner, &made.id).unwrap();
    assert_eq!(linked.links, links);
}

/// Fiche créée puis supprimée après la sauvegarde que le service a restaurée : elle ne
/// revient pas d'un appareil en retard, mais son image peut servir ailleurs.
#[test]
fn a_restored_service_refuses_what_was_deleted_since() {
    let (cloud, a, b, l) = pair();
    let before = cloud.borrow().objects.clone();
    let make = |title: &str| {
        let content = sheet(title, &[1]);
        sheets::create(&a.store, &a.owner, &l.subject, content, &[]).unwrap()
    };
    let gone = make("Supprimée");
    converge(&cloud, &a, &b);
    supports::delete(&a.store, &a.owner, &gone.id, gone.version).unwrap();
    a.sync(&cloud);
    {
        let mut cloud = cloud.borrow_mut();
        let deleted = cloud.objects.iter().filter(|(_, (_, c))| c.is_none());
        cloud.erased = deleted.map(|(at, _)| at.clone()).collect();
        assert_eq!(cloud.erased.len(), 2);
        cloud.restore(before);
    }
    // L'autre appareil l'a encore et essaie de la renvoyer.
    b.sync(&cloud);
    let found = supports::support(&b.store, &b.owner, &gone.id);
    assert_eq!(found.err(), Some(Error::NotFound));
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("picture"), 0);
    let kept = make("Neuve");
    converge(&cloud, &a, &b);
    assert_eq!(cloud.borrow().count("picture"), 1);
    assert!(supports::support(&b.store, &b.owner, &kept.id).is_ok());
}

/// Ce que Pronote rendrait : une matière, un cours et ces notes, `(rang, note sur 20)`.
fn pronote(grades: &[(usize, f64)]) -> FakeSource {
    let subject = || Some("ZZMATIERE".to_owned());
    let grade = |(rank, value): &(usize, f64)| school::Grade {
        external_id: format!("ZZNOTE{rank}"),
        subject_id: subject(),
        date: "2026-12-18".into(),
        mark: Mark::Points {
            value: *value,
            out_of: 20.0,
        },
        coefficient: Some(1.0),
        bonus: false,
        optional: false,
    };
    FakeSource {
        lessons: Ok(Reading::Available(vec![school::Lesson {
            external_id: "ZZCOURS".into(),
            subject_id: subject(),
            date: "2026-12-21".into(),
            start: "08:00".into(),
            end: "09:00".into(),
            place: Some("ZZSALLE".into()),
            cancelled: Some(false),
        }])),
        grades: Ok(Reading::Available(grades.iter().map(grade).collect())),
        subjects: Ok(Reading::Available(vec![school::Subject {
            external_id: "ZZMATIERE".into(),
            label: "MATIERE FICTIVE".into(),
        }])),
        ..FakeSource::demo()
    }
}

impl Device {
    fn connect_school(&self) -> SchoolId {
        let (store, owner) = (&self.store, &self.owner);
        let school = school_import::declare_consent(store, owner, None, J0).unwrap();
        school_import::connected(store, owner, &school.id).unwrap();
        school.id
    }

    fn import(&self, school: &SchoolId, grades: &[(usize, f64)], choices: &Choices) -> Import {
        let batch = school_import::fetch(&pronote(grades), date("2026-12-21")).unwrap();
        school_import::import(&self.store, &self.owner, school, &batch, choices, J0).unwrap()
    }

    fn imported(&self, school: &SchoolId, grades: &[(usize, f64)]) -> Report {
        match self.import(school, grades, &Choices::default()) {
            Import::Done(report) => report,
            Import::ToDecide(trial) => panic!("{:?}", trial.questions),
        }
    }

    fn exams(&self) -> Vec<Exam> {
        let (from, to) = (date("2026-09-01"), date("2027-08-31"));
        exams::agenda(&self.store, &self.owner, from, to).unwrap()
    }
}

/// N2, documents de #28 et import de #27 : ni nom, ni page, ni texte, ni tâche, ni
/// identifiant de l'établissement ne part, que les copies soient activées ou non.
#[test]
fn documents_and_the_school_connection_never_leave() {
    let (cloud, a, b, _) = pair();
    let (store, owner) = (&a.store, &a.owner);
    let page = pictures::page(1);
    let pages = [NewPage::new(&page).unwrap()];
    let document = documents::create(store, owner, Some("ZZCOPIE"), &pages).unwrap();
    let text = [(document.pages[0].id.clone(), "ZZTEXTE".to_owned())];
    documents::write(store, owner, &document.id, 0, &text).unwrap();
    a.sql()
        .execute_batch(&format!(
            "INSERT INTO extraction_access(profile_id, grant_key, since_utc, notice)
             VALUES ('{0}', 'ZZACCES', 0, 1);
             INSERT INTO extractions(profile_id, request_key, document_id, purpose, analyst,
                 notice, digest, consented_utc, next_utc)
             VALUES ('{0}', 'ZZCLE', '{1}', 'transcribe', 'ZZSERVICE', 1, 'ZZEMPREINTE', 0, 0);
             INSERT INTO course_drafts(profile_id, document_id, request_key, updated_utc,
                 document_version, content)
             VALUES ('{0}', '{1}', 'ZZCLEBROUILLON', 0, 1, '{{\"title\":\"ZZBROUILLON\"}}');
             INSERT INTO extraction_erasures(profile_id, request_key, analyst, reference,
                 since_utc, next_utc) VALUES ('{0}', 'ZZCLE', 'ZZSERVICE', 'ZZREFERENCE', 0, 0)",
            owner.as_str(),
            document.id.as_str()
        ))
        .unwrap();
    let school = a.connect_school();
    a.imported(&school, &[(0, 15.0)]);
    let data: String = a
        .sql()
        .query_row("SELECT data FROM document_pages", [], |r| r.get(0))
        .unwrap();

    for copies in [false, true] {
        if copies {
            sync::agree(store, owner, Usage::Documents, TEXT).unwrap();
        }
        let version = documents::list(store, owner).unwrap()[0].version;
        let title = Change::Title(Some(format!("ZZCOPIE {copies}")));
        documents::change(store, owner, &document.id, version, title, J0).unwrap();
        converge(&cloud, &a, &b);
        let cloud = cloud.borrow();
        let kept = format!("{}{:?}", cloud.sent, cloud.objects);
        for absent in ["ZZ", document.id.as_str(), school.as_str(), &data] {
            assert!(!kept.contains(absent), "{absent}");
        }
        assert_eq!(cloud.count("document"), 0);
    }
    // La note importée, elle, est arrivée comme une note saisie.
    assert_eq!(b.exams().len(), 1);
    // Et rien de tout cela n'existe sur l'autre appareil.
    for table in [
        "documents",
        "extractions",
        "course_drafts",
        "schools",
        "school_grades",
        "timetable_slots",
    ] {
        let count = format!("SELECT count(*) FROM {table}");
        let count: i64 = b.sql().query_row(&count, [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0, "{table}");
    }
}

/// Pronote connecté sur les deux appareils : la note arrivée par la synchronisation est
/// reconnue par l'import suivant.
#[test]
fn a_grade_imported_on_two_devices_is_counted_once() {
    let (cloud, a, b, l) = pair();
    let (here, there) = (a.connect_school(), b.connect_school());
    // Deux notes égales le même jour sont bien deux notes.
    let read = [(0, 15.0), (1, 15.0)];
    a.imported(&here, &read);
    converge(&cloud, &a, &b);
    let report = b.imported(&there, &read);
    assert_eq!((report.grades_added, report.grades_linked), (0, 2));
    converge(&cloud, &a, &b);
    assert_eq!((a.exams().len(), b.exams().len()), (2, 2));

    // Une note de plus, lue d'abord par l'autre appareil.
    let read = [(0, 15.0), (1, 15.0), (2, 8.0)];
    assert_eq!(b.imported(&there, &read).grades_added, 1);
    converge(&cloud, &a, &b);
    // Corrigée par l'élève avant l'import suivant : la question est posée.
    let exam = b
        .exams()
        .into_iter()
        .find(|e| matches!(e.details.outcome, Some(Outcome::Score(points)) if points == 800));
    let exam = exam.unwrap();
    let mut details = exam.details.clone();
    details.outcome = Some(Outcome::Score(900));
    details.chapters = vec![l.chapter.clone()];
    exams::update(&b.store, &b.owner, &exam.id, exam.version, details).unwrap();
    converge(&cloud, &a, &b);
    let Import::ToDecide(trial) = a.import(&here, &read, &Choices::default()) else {
        panic!("question attendue");
    };
    let [
        Question::Grade {
            remote, candidates, ..
        },
    ] = &trial.questions[..]
    else {
        panic!("{:?}", trial.questions);
    };
    assert_eq!(candidates, std::slice::from_ref(&exam.id));
    let mut choices = Choices::default();
    choices
        .grades
        .insert(remote.clone(), GradeChoice::Same(exam.id.clone()));
    assert!(matches!(a.import(&here, &read, &choices), Import::Done(_)));
    converge(&cloud, &a, &b);
    assert_eq!((a.exams().len(), b.exams().len()), (3, 3));

    // Retirée d'un côté, elle ne revient par l'import d'aucun des deux.
    let exam = a.exams().into_iter().find(|e| e.id == exam.id).unwrap();
    exams::delete(&a.store, &a.owner, &exam.id, exam.version).unwrap();
    converge(&cloud, &a, &b);
    a.imported(&here, &read);
    b.imported(&there, &read);
    converge(&cloud, &a, &b);
    assert_eq!(a.exams().len(), 2);

    // La déconnexion avec effacement retire les notes importées partout.
    school_import::disconnect(&a.store, &a.owner, &here, Imported::Erase).unwrap();
    converge(&cloud, &a, &b);
    assert_eq!((a.exams().len(), b.exams().len()), (0, 0));
}

/// Matière créée par l'import sur les deux appareils avant tout échange : elle est en
/// double, mais une note lue ensuite par les deux n'est comptée qu'une fois.
#[test]
fn a_subject_imported_twice_does_not_double_later_grades() {
    let cloud = Cloud::new();
    let (a, b) = (Device::first().agree(), Device::other().agree());
    let (here, there) = (a.connect_school(), b.connect_school());
    a.imported(&here, &[]);
    b.imported(&there, &[]);
    converge(&cloud, &a, &b);
    let subjects = subjects::list(&a.store, &a.owner).unwrap();
    assert_eq!(subjects.len(), 2);

    a.imported(&here, &[(0, 15.0)]);
    converge(&cloud, &a, &b);
    let report = b.imported(&there, &[(0, 15.0)]);
    assert_eq!((report.grades_added, report.grades_linked), (0, 1));
    // La source la corrige : l'évaluation suit, dans sa matière, sur les deux appareils.
    b.imported(&there, &[(0, 16.0)]);
    converge(&cloud, &a, &b);
    a.imported(&here, &[(0, 16.0)]);
    converge(&cloud, &a, &b);
    let exams = b.exams();
    assert_eq!(exams.len(), 1);
    assert_eq!(exams[0].details.outcome, Some(Outcome::Score(1600)));
}

/// Le second appareil passe le premier : son profil, qui n'a encore que le nom, n'efface ni
/// le niveau ni le fuseau de l'appareil d'origine.
#[test]
fn the_other_device_may_synchronize_first() {
    let profile = |device: &Device| profiles::switch(&device.store, &device.owner).unwrap();
    // Sans rien changer, puis après avoir corrigé son nom avant ou après l'accord.
    for renamed in [None, Some(false), Some(true)] {
        let cloud = Cloud::new();
        let (a, b) = (Device::first().agree(), Device::other());
        let before = profile(&a).details;
        assert!(before.program.is_some());
        // Il n'est pas réglé sur le même fuseau.
        b.sql()
            .execute("UPDATE profiles SET time_zone = 'Europe/London'", [])
            .unwrap();
        let rename = |b: &Device| {
            let mine = profile(b);
            let details = ProfileDetails {
                name: "Autre nom".into(),
                ..mine.details
            };
            profiles::update(&b.store, &b.owner, mine.version, details).unwrap();
        };
        if renamed == Some(false) {
            rename(&b);
        }
        let b = b.agree();
        if renamed == Some(true) {
            rename(&b);
        }
        b.sync(&cloud);
        converge(&cloud, &a, &b);
        for device in [&a, &b] {
            let after = profile(device).details;
            assert_eq!(after.program, before.program);
            assert!(renamed.is_some() || after.time_zone == before.time_zone);
        }
    }
}

/// Trois résultats pour le même J : un choix fait devant deux d'entre eux n'écarte pas le
/// troisième, arrivé depuis.
#[test]
fn a_choice_never_discards_a_result_that_was_not_shown() {
    let (cloud, a, b, l) = pair();
    let c = Device::other().agree();
    c.sync(&cloud);
    a.run(&l.cycle, 1, 40);
    b.run(&l.cycle, 1, 90);
    c.run(&l.cycle, 1, 55);
    converge(&cloud, &a, &b);
    let shown = a.disputes().remove(0);
    assert_eq!(shown.choices.len(), 2);
    c.sync(&cloud);
    a.sync(&cloud);
    let choice = &shown.choices[0].id;
    let late = disputes::choose(&a.store, &a.owner, &shown.cycle, shown.version, choice);
    assert_eq!(late.unwrap_err(), Error::Conflict);
    assert_eq!(a.disputes()[0].choices.len(), 3);
    a.choose(55).unwrap();
    a.sync(&cloud);
    c.sync(&cloud);
    converge(&cloud, &a, &b);
    c.sync(&cloud);
    for device in [&a, &b, &c] {
        assert_eq!(device.scores(&l.cycle), [80, 55]);
        assert!(device.disputes().is_empty());
        assert_eq!(device.cycle(&l.cycle).due, a.cycle(&l.cycle).due);
    }
}

/// Deux notes égales le même jour, de coefficients différents : chacune garde le sien, même
/// si l'autre appareil n'en a lu qu'une.
#[test]
fn equal_grades_of_different_weights_are_not_mixed() {
    let (cloud, a, b, _) = pair();
    let (here, there) = (a.connect_school(), b.connect_school());
    a.imported(&here, &[(1, 15.0)]);
    converge(&cloud, &a, &b);
    let mut source = pronote(&[(0, 15.0), (1, 15.0)]);
    if let Ok(Reading::Available(grades)) = &mut source.grades {
        grades[0].coefficient = Some(2.0);
    }
    let batch = school_import::fetch(&source, date("2026-12-21")).unwrap();
    let choices = Choices::default();
    let done = school_import::import(&b.store, &b.owner, &there, &batch, &choices, J0).unwrap();
    let Import::Done(report) = done else {
        panic!("aucune question attendue");
    };
    assert_eq!((report.grades_added, report.grades_linked), (1, 1));
    converge(&cloud, &a, &b);
    let mut weights: Vec<_> = a
        .exams()
        .iter()
        .map(|e| e.details.coefficient.unwrap().hundredths())
        .collect();
    weights.sort_unstable();
    assert_eq!(weights, [100, 200]);
}

/// Un réglage fait sur le profil reçu, avant l'accord, n'est pas perdu au premier échange.
#[test]
fn a_preference_set_before_the_agreement_survives() {
    let cloud = Cloud::new();
    let (a, b) = (Device::first().agree(), Device::other());
    b.store.save_mascot(&b.owner, false).unwrap();
    let b = b.agree();
    a.sync(&cloud);
    converge(&cloud, &a, &b);
    assert_eq!(b.store.load_mascot(&b.owner).unwrap(), Some(false));
    assert_eq!(a.store.load_mascot(&a.owner).unwrap(), Some(false));
}

/// Une copie très basse, saisie à la main : deux questions de cours sur les notions de
/// `course`, à comparer aux auto-évaluations du cycle.
fn low_copy(device: &Device, course: &CourseId, exam: &Exam, today: i64) -> DocumentId {
    let (store, owner) = (&device.store, &device.owner);
    let page = NewPage::new(&pictures::page(1)).unwrap();
    let document = documents::create(store, owner, Some("ZZCOPIE"), &[page]).unwrap();
    let copy = marked_copies::attach(store, owner, &document.id, &exam.id).unwrap();
    let notion = courses::notions(store, owner, course).unwrap()[0]
        .id
        .clone();
    let question = marked_copy::Question {
        label: Untrusted::new("ZZQUESTION"),
        answer: Untrusted::new("ZZREPONSE"),
        comment: Untrusted::new("ZZANNOTATION"),
        explanation: Untrusted::new("ZZEXPLICATION"),
        points: Some(100),
        scale: Some(Scale::from_hundredths(1000).unwrap()),
        notions: vec![notion],
        fault: Some(Loss::Memory),
        certainty: Certainty::Sure,
        confirmed: true,
    };
    let questions = [question.clone(), question];
    marked_copies::correct(store, owner, &document.id, &copy.seen, &questions).unwrap();
    assert_eq!(suggested(device, &document.id, today).len(), 1);
    document.id
}

fn suggested(device: &Device, document: &DocumentId, day: i64) -> Vec<Suggestion> {
    marked_copies::suggestions(&device.store, &device.owner, document, on(day)).unwrap()
}

fn planned(device: &Device, l: &Lesson, day: i64) -> Exam {
    let day = date("2026-12-21") + chrono::TimeDelta::days(day);
    let chapters = vec![l.chapter.clone()];
    let details = ExamDetails::new(l.subject.clone(), chapters, ExamKind::Test, day);
    exams::create(&device.store, &device.owner, details).unwrap()
}

fn answered(device: &Device) -> Vec<String> {
    let db = device.sql();
    let mut all = db.prepare("SELECT cycle_id FROM copy_decisions").unwrap();
    let rows = all.query_map([], |r| r.get(0)).unwrap();
    rows.map(|id| id.unwrap()).collect()
}

/// Révise le cycle à 90 % jusqu'au J15 attendu, et rend le jour de la dernière séance.
fn learn(device: &Device, cycle: &CycleId) -> i64 {
    let mut day = 0;
    loop {
        let current = device.cycle(cycle);
        if current.step.day() >= 15 {
            return day;
        }
        day = (current.due.unwrap() - date("2026-12-21")).num_days();
        device.run(cycle, day, 90);
    }
}

/// Deux cycles réunis par la synchronisation : l'un disparaît malgré la réponse donnée
/// pour lui, et la réponse vaut pour celui qui reste. La proposition ne revient pas.
#[test]
fn an_answer_about_a_copy_follows_its_cycle_into_the_union() {
    let (cloud, a, b, l) = pair();
    let details = CourseDetails {
        title: Some("Second cours".into()),
        ..CourseDetails::new(date("2026-12-21"))
    };
    let course = courses::create_course(&a.store, &a.owner, &l.chapter, details).unwrap();
    let notion = NotionDetails::new("Trois");
    courses::add_notion(&a.store, &a.owner, &course.id, notion).unwrap();
    converge(&cloud, &a, &b);
    let target = Target::Course(course.id.clone());
    let [mine, theirs] = [&a, &b].map(|d| {
        courses::open_cycle(&d.store, &d.owner, &target, date("2026-12-21"))
            .unwrap()
            .id
    });
    let last = learn(&a, &mine);
    assert_eq!(learn(&b, &theirs), last);
    // Chaque appareil a sa copie, et sa réponse : un refus ici, une avance là.
    let today = last + 2;
    let mut copies = Vec::new();
    for (device, accepted) in [(&a, false), (&b, true)] {
        let exam = planned(device, &l, last + 1);
        let document = low_copy(device, &course.id, &exam, today);
        let shown = suggested(device, &document, today).remove(0);
        let answer = match accepted {
            true => marked_copies::accept,
            false => marked_copies::refuse,
        };
        let (store, owner) = (&device.store, &device.owner);
        let given = answer(store, owner, &document, &shown, on(today)).unwrap();
        assert_eq!(matches!(given, Decision::Accepted { .. }), accepted);
        copies.push((device, document, given));
    }
    assert_eq!(answered(&a), [mine.as_str()]);
    assert_eq!(answered(&b), [theirs.as_str()]);

    converge(&cloud, &a, &b);
    let kept = mine.clone().min_by_text(theirs.clone());
    for (device, document, given) in &copies {
        let all = courses::cycles(&device.store, &device.owner, &target).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, kept);
        assert_eq!(answered(device), [kept.as_str()]);
        let again = suggested(device, document, today);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].gap.cycle, kept);
        assert_eq!(again[0].decision, Some(*given));
        assert_eq!(again[0].adaptation, None);
    }
}

/// Un cycle que le service ne connaît plus se retire, même après une réponse.
#[test]
fn an_answer_about_a_copy_does_not_hold_back_an_erased_cycle() {
    let (cloud, a, b, l) = pair();
    let last = learn(&b, &l.cycle);
    let exam = planned(&b, &l, last + 1);
    let document = low_copy(&b, &l.course, &exam, last + 2);
    let shown = suggested(&b, &document, last + 2).remove(0);
    marked_copies::refuse(&b.store, &b.owner, &document, &shown, on(last + 2)).unwrap();
    b.sync(&cloud);
    planned(&a, &l, last + 9);
    a.sync(&cloud);
    {
        let mut cloud = cloud.borrow_mut();
        cloud.purged = cloud.head;
        let at = ("cycle".to_owned(), l.cycle.as_str().to_owned());
        assert!(cloud.objects.remove(&at).is_some());
    }
    assert_eq!(answered(&b), [l.cycle.as_str()]);
    b.sync(&cloud);
    assert_eq!(b.situation().missing, 1);
    sync::resolve_missing(&b.store, &b.owner, false).unwrap();
    assert_eq!(answered(&b), Vec::<String>::new());
    let target = Target::Course(l.course.clone());
    assert_eq!(courses::cycles(&b.store, &b.owner, &target), Ok(vec![]));
    assert_eq!(suggested(&b, &document, last + 2), []);
}

/// N2 et #30 : copie, transcription, analyse, corrections et réponse restent ici, que les
/// copies soient activées ou non. Seul un J avancé part, comme tout déplacement.
#[test]
fn a_marked_copy_and_its_analysis_never_leave() {
    let (cloud, a, b, l) = pair();
    let (store, owner) = (&a.store, &a.owner);
    let last = learn(&a, &l.cycle);
    let today = last + 2;
    let exam = planned(&a, &l, last + 1);
    let id = low_copy(&a, &l.course, &exam, today);
    let page = documents::open(store, owner, &id).unwrap().pages[0]
        .id
        .clone();
    let text = [(page.clone(), "ZZTRANSCRIPTION 1/10 puis 2/10".to_owned())];
    documents::write(store, owner, &id, 0, &text).unwrap();
    let read = |points| Assessed {
        label: Untrusted::new("ZZLECTURE"),
        answer: Untrusted::new("ZZLU"),
        comment: Untrusted::new("ZZNOTE"),
        explanation: Untrusted::new("ZZPOURQUOI"),
        points: Some(points),
        out_of: Some(1000),
        notions: vec![0],
        fault: Some(Loss::Memory),
        certainty: Certainty::Sure,
    };
    let fake = FakeAnalyst::new([Script::Answer(vec![read(100), read(200)].into())]);
    let now = on(today);
    extractions::enable(store, Some(&fake), owner, Some(AgeBand::From15), now).unwrap();
    let consent = extractions::preview(store, Some(&fake), owner, &id, Purpose::Assess)
        .unwrap()
        .accept();
    extractions::request(store, owner, &consent, now).unwrap();
    let task = extractions::advance(store, Some(&fake), owner, &|| now).unwrap();
    assert_eq!(task.map(|task| task.state), Some(State::Done));
    let copy = marked_copies::open(store, owner, &id).unwrap().unwrap();
    assert_eq!(copy.current()[0].label.as_untrusted(), "ZZLECTURE");
    marked_copies::correct(store, owner, &id, &copy.seen, copy.current()).unwrap();
    let shown = suggested(&a, &id, today).remove(0);
    marked_copies::accept(store, owner, &id, &shown, now).unwrap();

    let one = |sql: &str| -> String { a.sql().query_row(sql, [], |r| r.get(0)).unwrap() };
    let private = [
        "ZZ".to_owned(),
        id.as_str().to_owned(),
        page.as_str().to_owned(),
        one("SELECT copy_key FROM copies"),
        one("SELECT request_key FROM extraction_copies"),
        one("SELECT data FROM document_pages"),
    ];
    for copies in [false, true] {
        if copies {
            sync::agree(store, owner, Usage::Documents, TEXT).unwrap();
        }
        let copy = marked_copies::open(store, owner, &id).unwrap().unwrap();
        marked_copies::correct(store, owner, &id, &copy.seen, copy.current()).unwrap();
        converge(&cloud, &a, &b);
        let cloud = cloud.borrow();
        let left = format!("{}{:?}", cloud.sent, cloud.objects);
        for absent in &private {
            assert!(!left.contains(absent.as_str()), "{absent}");
        }
        assert_eq!(cloud.count("document"), 0);
    }
    assert_eq!(b.cycle(&l.cycle).due, a.cycle(&l.cycle).due);
    for table in [
        "documents",
        "document_texts",
        "copies",
        "copy_questions",
        "copy_decisions",
        "extractions",
        "extraction_copies",
    ] {
        let count = format!("SELECT count(*) FROM {table}");
        let [here, there] = [&a, &b]
            .map(|device| -> i64 { device.sql().query_row(&count, [], |r| r.get(0)).unwrap() });
        assert!(here > 0 && there == 0, "{table} : {here}, {there}");
    }
}
