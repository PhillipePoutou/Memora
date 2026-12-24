//! Sujets blancs (MJ-IA-004) : format, composition, PDF, copie remplie et total indicatif.
//! Fournisseur fictif, sans réseau, données fictives seulement.
mod common;
#[path = "common/pictures.rs"]
mod pictures;

use common::TempDb;
use memora::{
    analysis::{Drafted, FakeAnalyst, Graded, Purpose, Script},
    domain::{
        average::Period,
        course::{ChapterDetails, ChapterId, CourseDetails, NotionDetails, NotionId},
        document::{Certainty, Change, DocumentId, NewPage, PageEdit, Untrusted, Zone},
        exam::{Exam, ExamDetails, ExamKind, Outcome, Scale},
        exam_format::{
            Ask, DISCLAIMER, Format, GENERIC, Hints, MAX_EXAMPLES, Origin, QuestionKind,
        },
        extraction::{About, AgeBand, Cause, Consent, LIFETIME_SECONDS, State},
        marked_copy::{Fault, Question},
        mock_exam::{FilledCopy, Indicative, Length, Level, Mark, MockExam, MockExamId, Settings},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{LyceeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::{Store, StoreError},
    usecases::{
        Error, averages, courses, documents, exams, extractions, marked_copies, mock_exams,
        profiles, subjects,
    },
};
use pictures::page;
use rusqlite::{Connection, types::Value};

const NOW: i64 = 1_797_854_400;
/// Trois questions, une heure. Son total de 10 points n'est jamais lu (#49).
const PAPER: &str = "Durée : 1 h\nNote : …/10\n1. Définir une suite arithmétique. (3 points)\n\
    2. Calculer le terme u10. (3 points)\n3. Démontrer que u est croissante. (4 points)";
const FILLED: &str = "1. Une liste de nombres\n2. Il vaut 21\n3.";

type Outcomes<T> = Result<T, Error<StoreError>>;

struct Desk {
    store: Store,
    owner: ProfileId,
    subject: SubjectId,
    chapter: ChapterId,
    notion: NotionId,
    db: TempDb,
}

fn pupil(store: &Store, name: &str) -> ProfileId {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::Lycee {
            grade: LyceeGrade::Terminale,
            track: None,
            specialties: Vec::new(),
        }),
        establishment: Some("ZZLYCEE".into()),
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    profiles::create(store, details).unwrap().id
}

fn scale(hundredths: u32) -> Scale {
    Scale::from_hundredths(hundredths).unwrap()
}

impl Desk {
    /// Une matière, un chapitre et une notion, analyse activée.
    fn new(test: &str) -> Self {
        let db = TempDb::new(test);
        let store = Store::open(db.path()).unwrap();
        let owner = pupil(&store, "ZZELEVE");
        let mut details = SubjectDetails::new("Mathématiques", PALETTE[0]);
        details.teacher = Some("ZZPROF".into());
        let subject = subjects::create(&store, &owner, details).unwrap().id;
        let details = ChapterDetails::new("Les suites");
        let chapter = courses::create_chapter(&store, &owner, &subject, details)
            .unwrap()
            .id;
        let details = CourseDetails::new("2026-12-14".parse().unwrap());
        let course = courses::create_course(&store, &owner, &chapter, details)
            .unwrap()
            .id;
        let notion = courses::add_notion(&store, &owner, &course, NotionDetails::new("Raison"))
            .unwrap()
            .id;
        let fake = FakeAnalyst::default();
        let age = Some(AgeBand::From15);
        extractions::enable(&store, Some(&fake), &owner, age, NOW).unwrap();
        Self {
            store,
            owner,
            subject,
            chapter,
            notion,
            db,
        }
    }

    /// Document d'une page, relu par l'élève si `text` est donné.
    fn document(&self, text: Option<&str>) -> DocumentId {
        let new = NewPage::new(&page(1)).unwrap();
        let id = documents::create(&self.store, &self.owner, Some("ZZTITRE"), &[new])
            .unwrap()
            .id;
        if let Some(text) = text {
            self.write(&id, 0, text);
        }
        id
    }

    fn write(&self, id: &DocumentId, version: i64, text: &str) {
        let page = documents::open(&self.store, &self.owner, id).unwrap().pages[0]
            .id
            .clone();
        let text = [(page, text.to_owned())];
        documents::write(&self.store, &self.owner, id, version, &text).unwrap();
    }

    fn mask(&self, id: &DocumentId) {
        let document = documents::open(&self.store, &self.owner, id).unwrap();
        let edit = PageEdit {
            crop: None,
            masks: vec![Zone {
                x: 0,
                y: 0,
                w: 5,
                h: 5,
            }],
        };
        let change = Change::Edit(document.pages[0].id.clone(), edit);
        documents::change(
            &self.store,
            &self.owner,
            id,
            document.version,
            change,
            NOW + 1,
        )
        .unwrap();
    }

    fn example(&self, text: &str) -> DocumentId {
        let id = self.document(Some(text));
        mock_exams::choose_example(&self.store, &self.owner, &self.subject, &id, NOW).unwrap();
        id
    }

    /// L'élève dit que les contrôles sont sur 10, sauf s'il a déjà dit autre chose.
    fn out_of_ten(&self) {
        let hints = mock_exams::hints(&self.store, &self.owner, &self.subject, NOW).unwrap();
        let total = hints.total.or(Some(scale(1000)));
        let hints = Hints { total, ..hints };
        mock_exams::set_hints(&self.store, &self.owner, &self.subject, hints, NOW).unwrap();
    }

    fn prepare(&self, settings: Settings) -> MockExam {
        self.out_of_ten();
        let chapters = [self.chapter.clone()];
        mock_exams::prepare(
            &self.store,
            &self.owner,
            &self.subject,
            &chapters,
            settings,
            NOW,
        )
        .unwrap()
    }

    fn consent(
        &self,
        fake: &FakeAnalyst,
        about: impl Into<About>,
        p: Purpose,
    ) -> Outcomes<Consent> {
        extractions::preview(&self.store, Some(fake), &self.owner, about, p).map(|p| p.accept())
    }

    fn request(&self, fake: &FakeAnalyst, about: impl Into<About>, purpose: Purpose) {
        let consent = self.consent(fake, about, purpose).unwrap();
        extractions::request(&self.store, &self.owner, &consent, NOW).unwrap();
    }

    fn advance(&self, fake: &FakeAnalyst, now: i64) -> Option<State> {
        extractions::advance(&self.store, Some(fake), &self.owner, &|| now)
            .unwrap()
            .map(|task| task.state)
    }

    fn compose(&self, id: &MockExamId, answer: Vec<Drafted>) -> Option<State> {
        let fake = FakeAnalyst::new([Script::Answer(answer.into())]);
        self.request(&fake, id, Purpose::Compose);
        self.advance(&fake, NOW)
    }

    fn format(&self) -> Format {
        self.format_at(NOW)
    }

    fn format_at(&self, now: i64) -> Format {
        mock_exams::format(&self.store, &self.owner, &self.subject, now).unwrap()
    }

    fn choose(&self, id: &DocumentId, now: i64) -> Outcomes<()> {
        mock_exams::choose_example(&self.store, &self.owner, &self.subject, id, now)
    }

    /// L'élève change le nom de son enseignant.
    fn taught_by(&self, teacher: Option<&str>) {
        let subject = (subjects::list(&self.store, &self.owner)
            .unwrap()
            .into_iter())
        .find(|subject| subject.id == self.subject)
        .unwrap();
        let mut details = subject.details;
        details.teacher = teacher.map(str::to_owned);
        subjects::update(
            &self.store,
            &self.owner,
            &subject.id,
            subject.version,
            details,
        )
        .unwrap();
    }

    fn exam(&self, day: &str, teacher: Option<&str>) -> Exam {
        let (subject, chapters) = (self.subject.clone(), vec![self.chapter.clone()]);
        let mut details = ExamDetails::new(subject, chapters, ExamKind::Test, day.parse().unwrap());
        details.teacher = teacher.map(str::to_owned);
        details.scale = Some(scale(2000));
        exams::create(&self.store, &self.owner, details).unwrap()
    }

    /// Vraie copie rattachée, avec les points obtenus sur 5 à chaque question.
    fn real_copy(&self, exam: &Exam, text: &str, points: &[u32], confirmed: bool) -> DocumentId {
        let id = self.document(Some(text));
        let copy = marked_copies::attach(&self.store, &self.owner, &id, &exam.id).unwrap();
        let blank = || Untrusted::new("");
        let questions: Vec<Question> = (points.iter())
            .map(|points| Question {
                label: blank(),
                answer: blank(),
                comment: blank(),
                explanation: blank(),
                points: Some(*points),
                scale: Some(scale(500)),
                notions: Vec::new(),
                fault: None,
                certainty: Certainty::Uncertain,
                confirmed,
            })
            .collect();
        marked_copies::correct(&self.store, &self.owner, &id, &copy.seen, &questions).unwrap();
        id
    }

    /// Sujet composé d'après un exemple.
    fn composed(&self) -> MockExam {
        self.example(PAPER);
        let mock = self.prepare(Settings::default());
        assert_eq!(self.compose(&mock.id, subject()), Some(State::Done));
        self.open(&mock.id)
    }

    fn open(&self, id: &MockExamId) -> MockExam {
        mock_exams::open(&self.store, &self.owner, id).unwrap()
    }

    fn filled(&self, id: &DocumentId) -> FilledCopy {
        mock_exams::filled(&self.store, &self.owner, id)
            .unwrap()
            .unwrap()
    }

    fn grade(&self, id: &DocumentId, answer: Vec<Graded>) -> Option<State> {
        let fake = FakeAnalyst::new([Script::Answer(answer.into())]);
        self.request(&fake, id, Purpose::Grade);
        self.advance(&fake, NOW)
    }

    fn sql(&self) -> Connection {
        Connection::open(self.db.path()).unwrap()
    }

    fn count(&self, table: &str) -> i64 {
        let query = format!("SELECT count(*) FROM {table}");
        self.sql().query_row(&query, [], |r| r.get(0)).unwrap()
    }

    /// Tout ce qui décrit les J et les évaluations.
    fn untouched(&self) -> Vec<Vec<Value>> {
        let db = self.sql();
        let mut found = Vec::new();
        for table in [
            "exams",
            "cycles",
            "cycle_results",
            "reviews",
            "review_moves",
        ] {
            let mut statement = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let width = statement.column_count();
            let mut rows = statement.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                found.push((0..width).map(|i| row.get(i).unwrap()).collect());
            }
        }
        found
    }
}

fn drafted(kind: QuestionKind, statement: &str, answer: &str, points: u32) -> Drafted {
    Drafted {
        kind,
        statement: Untrusted::new(statement),
        choices: Vec::new(),
        answer: Untrusted::new(answer),
        explanation: Untrusted::new(&format!("ZZPOURQUOI {answer}")),
        points,
        notions: vec![0],
    }
}

/// Trois questions pour 10 points.
fn subject() -> Vec<Drafted> {
    use QuestionKind::{Exercise, Recall};
    vec![
        drafted(
            Recall,
            "Qu’appelle-t-on raison (r) d’une suite ?",
            "ZZREPONSE1 éàç",
            300,
        ),
        drafted(
            Exercise,
            "Résoudre x² ≤ √2 dans ℝ, où u₁₀ ≠ −α.",
            "ZZREPONSE2",
            300,
        ),
        drafted(
            Exercise,
            "Montrer que v décroît.",
            "ZZREPONSE3 parce que",
            400,
        ),
    ]
}

fn graded(question: usize, answer: &str, points: u32) -> Graded {
    Graded {
        question,
        answer: Untrusted::new(answer),
        points: Some(points),
        explanation: Untrusted::new("Explication fictive"),
        fault: Some(Fault::Memory),
        certainty: Certainty::Sure,
    }
}

fn marks() -> Vec<Graded> {
    vec![
        graded(0, "une liste de nombres", 150),
        graded(1, "Il vaut 21", 300),
        graded(2, "", 0),
    ]
}

/// Chaînes d'un PDF non compressé : textes affichés, octets WinAnsi compris, puis
/// métadonnées en UTF-16.
fn strings(pdf: &[u8]) -> String {
    let mut found = String::new();
    let mut bytes = pdf.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        if byte == b'(' {
            while let Some(byte) = bytes.next() {
                match byte {
                    b')' => break,
                    b'\\' => {
                        let next = bytes.next().unwrap();
                        if next.is_ascii_digit() {
                            let mut code = u32::from(next - b'0');
                            for _ in 0..2 {
                                code = code * 8 + u32::from(bytes.next().unwrap() - b'0');
                            }
                            found.push(char::from_u32(code).unwrap());
                        } else {
                            found.push(char::from(next));
                        }
                    }
                    other => found.push(char::from(other)),
                }
            }
            found.push('\n');
        } else if byte == b'<' && bytes.peek().is_some_and(u8::is_ascii_hexdigit) {
            let hex: Vec<u8> = bytes.by_ref().take_while(|b| *b != b'>').collect();
            let units: Vec<u16> = (hex.chunks(4))
                .map(|unit| u16::from_str_radix(std::str::from_utf8(unit).unwrap(), 16).unwrap())
                .collect();
            found.push_str(&String::from_utf16_lossy(&units));
            found.push('\n');
        }
    }
    found
}

/// Critère du ticket : rien du corrigé dans le fichier de l'élève, sous aucune forme.
#[test]
fn the_student_file_holds_no_answer_anywhere() {
    let desk = Desk::new("mock-pdf");
    let mock = desk.composed();
    let (student, answers) = (mock.student_pdf().unwrap(), mock.answer_pdf().unwrap());
    let (seen, corrected) = (strings(&student), strings(&answers));
    // Le lecteur de l'essai voit bien le texte, accents et métadonnées compris.
    for present in [
        "Sujet blanc",
        "Qu\u{92}appelle-t-on raison (r)",
        "Question 3 (4 points)",
    ] {
        assert!(seen.contains(present), "{present}");
    }
    assert!(corrected.contains("ZZREPONSE1 éàç") && corrected.contains("ZZPOURQUOI"));
    assert!(corrected.contains("Corrigé du sujet blanc"));
    // Aucun flux compressé ne peut cacher quoi que ce soit.
    let raw: String = student.iter().map(|b| char::from(*b)).collect();
    assert!(!raw.contains("/Filter") && !raw.contains("/EmbeddedFile"));
    let utf16 =
        |text: &str| -> String { text.encode_utf16().map(|u| format!("{u:04X}")).collect() };
    for secret in [
        "ZZREPONSE",
        "ZZPOURQUOI",
        "Corrigé",
        "Réponse attendue",
        "ZZELEVE",
        "ZZPROF",
    ] {
        for text in [&raw, &seen] {
            assert!(!text.contains(secret), "{secret}");
            assert!(!text.contains(&utf16(secret)), "{secret}");
        }
    }
    // Changer les réponses ne change pas un octet du sujet : rien n'en dépend.
    let mut other = mock.clone();
    for question in &mut other.questions {
        question.answer = Untrusted::new(&"Autre réponse, bien plus longue. ".repeat(40));
        question.explanation = Untrusted::new("");
    }
    assert_eq!(other.student_pdf().unwrap(), student);
    assert_ne!(other.answer_pdf().unwrap(), answers);
}

#[test]
fn both_files_are_a4_with_room_to_answer() {
    let desk = Desk::new("mock-a4");
    let mock = desk.composed();
    let text = |pdf: Vec<u8>| pdf.into_iter().map(char::from).collect::<String>();
    let (student, answers) = (
        text(mock.student_pdf().unwrap()),
        text(mock.answer_pdf().unwrap()),
    );
    for file in [&student, &answers] {
        assert!(file.contains("/MediaBox [0 0 595.276 841.890]"));
        assert!(file.contains("/PrintScaling /None"));
        assert!(file.contains("(Sujet d'entra\\356nement : il ne pr\\351dit pas"));
    }
    // 4 lignes pour 3 points de cours, puis 8 et 10 pour les exercices.
    assert_eq!(
        (
            student.matches(" l S\n").count(),
            answers.matches(" l S\n").count()
        ),
        (22, 0)
    );

    // Choix à cocher, et caractère que les polices n'ont pas.
    let mut odd = mock.clone();
    odd.questions[0].kind = QuestionKind::TrueFalse;
    let boxes = text(odd.student_pdf().unwrap()).matches(" re S\n").count();
    assert_eq!(boxes, 2);
    odd.questions[0].statement = Untrusted::new("Перевести");
    assert_eq!(odd.student_pdf(), Err(Invalid::Unprintable));
    odd.questions.clear();
    assert_eq!(odd.answer_pdf(), Err(Invalid::NoQuestion));
}

/// Fichiers à regarder ou à imprimer, dans le dossier que donne `MEMORA_PDF_DIR`.
#[test]
#[ignore = "écrit deux fichiers à contrôler à l'œil"]
fn write_sample_files() {
    let dir = std::path::PathBuf::from(std::env::var("MEMORA_PDF_DIR").unwrap());
    let desk = Desk::new("mock-sample");
    let mut mock = desk.composed();
    let mut choice = mock.questions[0].clone();
    choice.kind = QuestionKind::Choice;
    choice.statement = Untrusted::new(
        "Une suite géométrique de raison q = 1/2 et de premier terme u₀ = 8 converge. \
         Quelle est sa limite quand n → +∞ ? Cocher la bonne case.",
    );
    choice.choices = ["0", "8 × ½", "+∞"].map(Untrusted::new).into();
    mock.questions.push(choice);
    let mut essay = mock.questions[2].clone();
    essay.kind = QuestionKind::Essay;
    essay.points = scale(800);
    mock.questions.push(essay);
    std::fs::write(dir.join("sujet.pdf"), mock.student_pdf().unwrap()).unwrap();
    std::fs::write(dir.join("corrige.pdf"), mock.answer_pdf().unwrap()).unwrap();
}

/// Observations comptées et reliées à leurs documents (#49), à part des hypothèses.
#[test]
fn the_format_keeps_its_sources_and_says_what_it_supposes() {
    let desk = Desk::new("mock-format");
    let format = || mock_exams::format(&desk.store, &desk.owner, &desk.subject, NOW).unwrap();
    let generic = format();
    assert!(generic.is_generic());
    assert_eq!(
        generic.asks(),
        [Ask::Kinds, Ask::Questions, Ask::Total, Ask::Minutes]
    );
    // Ce que l'élève dit remplace l'hypothèse, sans devenir une observation.
    let hints = Hints {
        kinds: vec![QuestionKind::Essay],
        minutes: Some(55),
        ..Hints::default()
    };
    mock_exams::set_hints(&desk.store, &desk.owner, &desk.subject, hints.clone(), NOW).unwrap();
    assert_eq!(
        mock_exams::hints(&desk.store, &desk.owner, &desk.subject, NOW),
        Ok(hints)
    );
    let said = format();
    assert!(said.is_generic());
    assert_eq!(said.kinds[0].origin, Origin::Declared);
    assert_eq!(said.asks(), [Ask::Questions, Ask::Total]);
    let bad = Hints {
        questions: Some(31),
        ..Hints::default()
    };
    assert_eq!(
        mock_exams::set_hints(&desk.store, &desk.owner, &desk.subject, bad, NOW),
        Err(Error::Invalid(Invalid::MockSettings))
    );

    let first = desk.example(PAPER);
    let second = desk.example("Contrôle\n1. Citer deux suites. (4 points)\n2. Tracer. (6 points)");
    let blank = desk.document(None);
    mock_exams::choose_example(&desk.store, &desk.owner, &desk.subject, &blank, NOW).unwrap();
    let seen = format();
    assert!(!seen.is_generic());
    assert_eq!(seen.examples, [second.clone(), first.clone()]);
    assert_eq!(seen.unread, [blank]);
    // « Note : …/10 » n'est pas lu : 20 reste une hypothèse (#49).
    assert_eq!(seen.total[0].value, scale(2000));
    assert_eq!(seen.total[0].origin, Origin::Supposed);
    assert_eq!(seen.frequency(&seen.total[0]), None);
    assert!(seen.notice().is_some());
    assert_eq!(seen.minutes[0].value, 60);
    assert_eq!(
        seen.minutes[0].origin,
        Origin::Observed(vec![first.clone()])
    );
    assert_eq!(seen.asks(), [Ask::Total]);
    desk.out_of_ten();
    assert_eq!(format().total[0].origin, Origin::Declared);
    assert_eq!((format().asks(), format().notice()), (vec![], None));

    // Un exemple retiré, changé ou supprimé ne compte plus.
    desk.mask(&first);
    assert!(format().unread.contains(&first));
    documents::delete(&desk.store, &desk.owner, &second, NOW).unwrap();
    assert_eq!(format().examples, []);
    assert_eq!(
        mock_exams::drop_example(&desk.store, &desk.owner, &first, NOW),
        Ok(true)
    );
    assert_eq!(
        mock_exams::drop_example(&desk.store, &desk.owner, &first, NOW),
        Ok(false)
    );
}

#[test]
fn a_marked_copy_teaches_its_scale() {
    let desk = Desk::new("mock-from-copy");
    let kind = ExamKind::Test;
    let day = "2026-12-20".parse().unwrap();
    let mut details = ExamDetails::new(desk.subject.clone(), vec![desk.chapter.clone()], kind, day);
    details.scale = Some(scale(4000));
    let exam = exams::create(&desk.store, &desk.owner, details).unwrap();
    let id = desk.example("Note : …/8\n1. Citer. 3/4\n2. Calculer. 2/4");
    marked_copies::attach(&desk.store, &desk.owner, &id, &exam.id).unwrap();
    let format = mock_exams::format(&desk.store, &desk.owner, &desk.subject, NOW).unwrap();
    assert_eq!(format.total[0].value, scale(4000));
    assert_eq!(format.total[0].origin, Origin::Observed(vec![id]));
}

/// Une évaluation sans barème : ni sa copie ni son texte ne donnent de total (#49).
#[test]
fn a_copy_without_a_scale_shows_no_total() {
    let desk = Desk::new("mock-no-scale");
    let day = "2026-12-20".parse().unwrap();
    let chapters = vec![desk.chapter.clone()];
    let details = ExamDetails::new(desk.subject.clone(), chapters, ExamKind::Test, day);
    let exam = exams::create(&desk.store, &desk.owner, details).unwrap();
    let copy = desk.real_copy(&exam, &format!("Note : …/20\n{REAL}"), &[500; 4], true);
    desk.choose(&copy, NOW).unwrap();
    let seen = desk.format();
    assert_eq!(
        seen.questions[0].origin,
        Origin::Observed(vec![copy.clone()])
    );
    assert_eq!(seen.total[0].origin, Origin::Supposed);
    desk.composed();
    let found = mock_exams::compare(&desk.store, &desk.owner, &copy).unwrap();
    assert_eq!(found.unwrap().total.real, None);
}

/// Un sujet fait quand le total se lisait encore dans un texte reste tel quel. Rien n'en
/// passe au format ni au sujet suivants (#49).
#[test]
fn a_total_once_read_in_a_text_stays_in_its_old_subject() {
    let desk = Desk::new("mock-old-total");
    let mock = desk.composed();
    let example = mock.plan.format.examples[0].clone();
    let changed = desk.sql().execute(
        "UPDATE mock_exams SET plan = json_set(plan, '$.seen_total[0][1]', json(?))",
        [format!("{{\"observed\":[\"{}\"]}}", example.as_str())],
    );
    assert_eq!(changed, Ok(1));
    let old = desk.open(&mock.id);
    let origin = |mock: &MockExam| mock.plan.format.total[0].origin.clone();
    assert_eq!(origin(&old), Origin::Observed(vec![example]));
    assert_eq!(old.questions, mock.questions);

    let hints = Hints::default();
    mock_exams::set_hints(&desk.store, &desk.owner, &desk.subject, hints, NOW).unwrap();
    let seen = desk.format();
    assert_eq!(seen.total.len(), 1);
    assert_eq!(seen.total[0].origin, Origin::Supposed);
    assert_eq!(seen.total[0].value, scale(2000));
    let chapters = [desk.chapter.clone()];
    let settings = Settings::default();
    let (store, owner) = (&desk.store, &desk.owner);
    let next = mock_exams::prepare(store, owner, &desk.subject, &chapters, settings, NOW).unwrap();
    assert_eq!(origin(&next), Origin::Supposed);
    assert_eq!(next.plan.total, scale(2000));
    assert!(next.plan.format.notice().is_some());
    assert_eq!(desk.open(&mock.id), old);
}

#[test]
fn only_difficulty_and_length_can_be_set() {
    let desk = Desk::new("mock-settings");
    let hints = Hints {
        questions: Some(8),
        ..Hints::default()
    };
    mock_exams::set_hints(&desk.store, &desk.owner, &desk.subject, hints, NOW).unwrap();
    for (length, count) in [
        (Length::Usual, 8),
        (Length::Light, 6),
        (Length::Dense, 10),
        (Length::Questions(3), 3),
    ] {
        let level = Level::Harder;
        let mock = desk.prepare(Settings { level, length });
        assert_eq!((mock.plan.questions, mock.plan.level), (count, level));
        assert_eq!(mock.plan.notions, std::slice::from_ref(&desk.notion));
        assert_eq!(desk.open(&mock.id), mock);
    }
    let prepare = |chapters: &[ChapterId], length| {
        let settings = Settings {
            length,
            ..Settings::default()
        };
        let (store, owner) = (&desk.store, &desk.owner);
        mock_exams::prepare(store, owner, &desk.subject, chapters, settings, NOW).map(|_| ())
    };
    let chapter = [desk.chapter.clone()];
    for count in [0, 31] {
        let refused = Err(Error::Invalid(Invalid::MockSettings));
        assert_eq!(prepare(&chapter, Length::Questions(count)), refused);
    }
    assert_eq!(
        prepare(&[], Length::Usual),
        Err(Error::Invalid(Invalid::NoChapter))
    );
    let details = SubjectDetails::new("Histoire", PALETTE[1]);
    let other = subjects::create(&desk.store, &desk.owner, details)
        .unwrap()
        .id;
    let details = ChapterDetails::new("Rome");
    let rome = courses::create_chapter(&desk.store, &desk.owner, &other, details).unwrap();
    assert_eq!(
        prepare(&[rome.id], Length::Usual),
        Err(Error::Invalid(Invalid::ChapterSubject))
    );
}

/// I2 et I4 : l'aperçu montre tout ce qui part, et seuls les exemples choisis partent.
#[test]
fn only_the_chosen_examples_leave() {
    let desk = Desk::new("mock-sent");
    desk.example(PAPER);
    desk.document(Some("ZZNONCHOISI"));
    let mock = desk.prepare(Settings::default());
    // Choisi après la préparation : il n'en fait pas partie.
    desk.example("ZZTROPTARD");
    let fake = FakeAnalyst::new([Script::Answer(subject().into())]);
    let shown = extractions::preview(
        &desk.store,
        Some(&fake),
        &desk.owner,
        &mock.id,
        Purpose::Compose,
    )
    .unwrap();
    assert!(fake.sent().is_empty());
    let brief = shown.brief().unwrap().clone();
    assert_eq!((brief.questions, brief.total), (3, scale(1000)));
    let chapters = ["Les suites".to_owned()];
    assert_eq!(
        (&*brief.subject, &brief.chapters[..]),
        ("Mathématiques", &chapters[..])
    );
    // Ni le professeur, ni l'établissement, ni l'élève.
    assert!(!format!("{brief:?}").contains("ZZ"));
    let (texts, notions) = (shown.texts().to_vec(), shown.notions().to_vec());
    extractions::request(&desk.store, &desk.owner, &shown.accept(), NOW).unwrap();
    assert_eq!(desk.advance(&fake, NOW), Some(State::Done));
    let sent = fake.sent().remove(0);
    assert_eq!((&sent.texts, &sent.notions), (&texts, &notions));
    assert_eq!(
        (sent.brief, sent.paper.len(), sent.pages.len()),
        (Some(brief), 0, 0)
    );
    assert_eq!(notions, ["Raison"]);
    let all: String = texts.iter().map(Untrusted::as_untrusted).collect();
    assert_eq!(all, PAPER);
    assert_eq!(fake.kept(), Vec::<String>::new());
    // Un sujet composé ne l'est pas deux fois.
    let again = desk.consent(&fake, &mock.id, Purpose::Compose);
    assert_eq!(again.unwrap_err(), Error::Invalid(Invalid::MockComposed));
    // Une demande qui ne va pas avec son objet n'existe pas.
    let wrong = desk.consent(&fake, &mock.id, Purpose::Transcribe);
    assert_eq!(wrong.unwrap_err(), Error::NotFound);
}

/// Le barème est recompté, et une réponse douteuse est refusée en entier.
#[test]
fn a_subject_that_does_not_add_up_is_refused_whole() {
    let desk = Desk::new("mock-refused");
    desk.example(PAPER);
    let mock = desk.prepare(Settings::default());
    let changed = |change: &dyn Fn(&mut Vec<Drafted>)| {
        let mut raw = subject();
        change(&mut raw);
        raw
    };
    let refused = Some(State::Failed(Cause::Incompatible));
    for raw in [
        Vec::new(),
        changed(&|raw| raw[0].points = 299),
        changed(&|raw| raw.truncate(2)),
        changed(&|raw| raw[1].notions = vec![1]),
        changed(&|raw| raw[1].kind = QuestionKind::Essay),
        changed(&|raw| raw[1].answer = Untrusted::new(" ")),
        changed(&|raw| raw[1].statement = Untrusted::new("Réponse : 12. Trouver 12.")),
        changed(&|raw| {
            let copy = "Démontrer que u est croissante. (4 points)";
            raw[1].statement = Untrusted::new(copy);
        }),
    ] {
        assert_eq!(desk.compose(&mock.id, raw), refused);
        assert!(desk.open(&mock.id).questions.is_empty());
    }
    // Une réponse d'un autre type aussi. Puis un sujet juste passe.
    let fake = FakeAnalyst::new([Script::Answer(marks().into())]);
    desk.request(&fake, &mock.id, Purpose::Compose);
    assert_eq!(desk.advance(&fake, NOW), refused);
    assert_eq!(desk.compose(&mock.id, subject()), Some(State::Done));
    let made = desk.open(&mock.id);
    let sum: u32 = made.questions.iter().map(|q| q.points.hundredths()).sum();
    assert_eq!(sum, made.plan.total.hundredths());
    assert_eq!(
        made.questions[0].notions,
        std::slice::from_ref(&desk.notion)
    );
}

#[test]
fn without_example_the_subject_says_it_is_generic() {
    let desk = Desk::new("mock-generic");
    let mock = desk.prepare(Settings::default());
    let fake = FakeAnalyst::default();
    desk.request(&fake, &mock.id, Purpose::Compose);
    assert_eq!(desk.advance(&fake, NOW), Some(State::Done));
    assert!(fake.sent()[0].texts.is_empty());
    let mock = desk.open(&mock.id);
    assert!(mock.plan.format.is_generic());
    let seen = strings(&mock.student_pdf().unwrap());
    assert!(seen.contains(GENERIC) && seen.contains(DISCLAIMER));
    assert!(!strings(&desk.composed().student_pdf().unwrap()).contains(GENERIC));
}

/// I6 : masquer ou supprimer un exemple arrête la composition, réponse comprise.
#[test]
fn a_changed_or_deleted_example_stops_the_subject() {
    for delete in [false, true] {
        let desk = Desk::new("mock-source");
        let example = desk.example(PAPER);
        let mock = desk.prepare(Settings::default());
        let fake = FakeAnalyst::new([Script::Later(subject().into())]);
        desk.request(&fake, &mock.id, Purpose::Compose);
        assert_eq!(desk.advance(&fake, NOW), Some(State::Waiting));
        if delete {
            documents::delete(&desk.store, &desk.owner, &example, NOW + 1).unwrap();
        } else {
            desk.mask(&example);
        }
        let state = extractions::status(&desk.store, &desk.owner, &mock.id).unwrap();
        assert_eq!(state.map(|task| task.state), Some(State::Cancelled));
        assert_eq!(desk.advance(&fake, NOW + 3600), None);
        assert_eq!((fake.kept(), fake.erased().len()), (Vec::new(), 1));
        assert!(desk.open(&mock.id).questions.is_empty());
        let cause = if delete {
            Invalid::MissingExample
        } else {
            Invalid::UnverifiedTranscript
        };
        let again = desk.consent(&fake, &mock.id, Purpose::Compose);
        assert_eq!(again.unwrap_err(), Error::Invalid(cause));
    }
}

/// Texte réécrit après l'accord : l'ancien accord ne vaut plus.
#[test]
fn a_rewritten_example_needs_a_new_consent() {
    let desk = Desk::new("mock-rewritten");
    let example = desk.example(PAPER);
    let mock = desk.prepare(Settings::default());
    let fake = FakeAnalyst::default();
    desk.request(&fake, &mock.id, Purpose::Compose);
    desk.write(&example, 1, "1. Autre texte");
    let changed = Some(State::Failed(Cause::Changed));
    assert_eq!(desk.advance(&fake, NOW), changed);
    assert!(fake.sent().is_empty());
}

/// Une coupure ou un arrêt ne fait ni second envoi, ni sujet perdu.
#[test]
fn a_lost_answer_is_found_again_after_a_restart() {
    let desk = Desk::new("mock-lost");
    desk.example(PAPER);
    let mock = desk.prepare(Settings::default());
    let fake = FakeAnalyst::new([Script::Lost(subject().into())]);
    desk.request(&fake, &mock.id, Purpose::Compose);
    assert_eq!(desk.advance(&fake, NOW), Some(State::Sending));
    let Desk {
        store, owner, db, ..
    } = desk;
    drop(store);
    let store = Store::open(db.path()).unwrap();
    let clock = || NOW + 3600;
    let task = extractions::advance(&store, Some(&fake), &owner, &clock).unwrap();
    assert_eq!(task.map(|task| task.state), Some(State::Done));
    assert_eq!(fake.sent().len(), 1);
    let mock = mock_exams::open(&store, &owner, &mock.id).unwrap();
    assert_eq!(mock.questions.len(), 3);
    assert_eq!(
        extractions::next_due(&store, Some(&fake), &owner, NOW),
        Ok(None)
    );
}

/// Critère du ticket : correction question par question, total indicatif refait par le
/// code, et rien dans les notes, les moyennes ni les J (I10).
#[test]
fn a_filled_copy_is_corrected_apart_from_real_grades() {
    let desk = Desk::new("mock-graded");
    let mock = desk.composed();
    let day = "2026-12-20".parse().unwrap();
    let kind = ExamKind::Mock;
    let mut details = ExamDetails::new(desk.subject.clone(), vec![desk.chapter.clone()], kind, day);
    details.scale = Some(scale(2000));
    details.outcome = Some(Outcome::Score(1400));
    exams::create(&desk.store, &desk.owner, details).unwrap();
    let averages =
        || averages::averages(&desk.store, &desk.owner, Period::Month, None, NOW).unwrap();
    let before = (desk.untouched(), averages());

    let id = desk.document(None);
    let copy = mock_exams::attach(&desk.store, &desk.owner, &mock.id, &id).unwrap();
    assert_eq!(copy.total(), Indicative::ToVerify(vec![0, 1, 2]));
    let fake = FakeAnalyst::default();
    let early = desk.consent(&fake, &id, Purpose::Grade);
    assert_eq!(
        early.unwrap_err(),
        Error::Invalid(Invalid::UnverifiedTranscript)
    );
    desk.write(&id, 0, FILLED);
    let shown =
        extractions::preview(&desk.store, Some(&fake), &desk.owner, &id, Purpose::Grade).unwrap();
    assert_eq!(shown.texts()[0].as_untrusted(), FILLED);
    assert_eq!(shown.paper().len(), 3);
    assert!(shown.pages().is_empty() && shown.brief().is_none());

    assert_eq!(desk.grade(&id, marks()), Some(State::Done));
    let copy = desk.filled(&id);
    let found = &copy.current().unwrap().marks;
    let points: Vec<_> = found.iter().map(|mark| mark.points).collect();
    assert_eq!(points, [Some(150), Some(300), Some(0)]);
    assert!(found.iter().all(|mark| !mark.explanation.is_blank()));
    let (points, out_of) = (450, scale(1000));
    assert_eq!(copy.total(), Indicative::Complete { points, out_of });
    assert_eq!(copy.mock.questions[1].answer.as_untrusted(), "ZZREPONSE2");
    assert_eq!((desk.untouched(), averages()), before);
    assert_eq!(
        mock_exams::copies(&desk.store, &desk.owner, &mock.id),
        Ok(vec![id])
    );
}

/// T20 : ce qui n'est pas prouvé par la copie bloque le total, jusqu'à ce que l'élève
/// confirme.
#[test]
fn t20_a_doubtful_mark_gives_no_total_until_the_student_confirms() {
    let desk = Desk::new("mock-doubt");
    let mock = desk.composed();
    let id = desk.document(Some(FILLED));
    mock_exams::attach(&desk.store, &desk.owner, &mock.id, &id).unwrap();
    let mut raw = marks();
    raw[1].answer = Untrusted::new("Phrase absente de la copie");
    raw.remove(0);
    assert_eq!(desk.grade(&id, raw), Some(State::Done));
    let copy = desk.filled(&id);
    assert_eq!(copy.total(), Indicative::ToVerify(vec![0, 1]));

    let correct =
        |seen, marks: &[Mark]| mock_exams::correct(&desk.store, &desk.owner, &id, seen, marks);
    let mut fixed = copy.current().unwrap().marks.clone();
    fixed[0].points = Some(100);
    let kept = correct(&copy.seen, &fixed).unwrap();
    assert_eq!(kept.total(), Indicative::ToVerify(vec![0, 1]));
    // Changer une note sûre sans la confirmer la rend douteuse.
    fixed[2].points = Some(400);
    let kept = correct(&kept.seen, &fixed).unwrap();
    assert_eq!(kept.total(), Indicative::ToVerify(vec![0, 1, 2]));
    for mark in &mut fixed {
        mark.confirmed = true;
    }
    assert_eq!(correct(&copy.seen, &fixed), Err(Error::Conflict));
    let done = correct(&kept.seen, &fixed).unwrap();
    let out_of = scale(1000);
    assert_eq!(
        done.total(),
        Indicative::Complete {
            points: 800,
            out_of
        }
    );
    // L'analyse reste à part.
    assert_eq!(done.proposed.as_ref().unwrap().marks[1].points, Some(300));

    fixed[0].points = Some(301);
    assert_eq!(
        correct(&done.seen, &fixed),
        Err(Error::Invalid(Invalid::Score))
    );
    let short = correct(&done.seen, &fixed[..2]);
    assert_eq!(short, Err(Error::Invalid(Invalid::NoQuestion)));

    // Texte réécrit : plus aucun total, sans rien effacer.
    desk.write(&id, 1, "1. Autre");
    let stale = desk.filled(&id);
    assert_eq!(stale.total(), Indicative::ToVerify(vec![0, 1, 2]));
    assert!(stale.written.is_some_and(|grading| grading.outdated));
}

#[test]
fn a_copy_is_corrected_by_hand_without_any_analysis() {
    let desk = Desk::new("mock-hand");
    let mock = desk.composed();
    let id = desk.document(None);
    let copy = mock_exams::attach(&desk.store, &desk.owner, &mock.id, &id).unwrap();
    let marks: Vec<Mark> = [100, 200, 400]
        .map(|points| Mark {
            points: Some(points),
            confirmed: true,
            ..Mark::blank()
        })
        .into();
    let done = mock_exams::correct(&desk.store, &desk.owner, &id, &copy.seen, &marks).unwrap();
    let out_of = scale(1000);
    assert_eq!(
        done.total(),
        Indicative::Complete {
            points: 700,
            out_of
        }
    );
}

#[test]
fn a_changed_copy_throws_the_answer_away() {
    let desk = Desk::new("mock-copy-changed");
    let mock = desk.composed();
    let id = desk.document(Some(FILLED));
    let attach = || mock_exams::attach(&desk.store, &desk.owner, &mock.id, &id).unwrap();
    attach();
    let fake = FakeAnalyst::new([Script::Later(marks().into())]);
    desk.request(&fake, &id, Purpose::Grade);
    assert_eq!(desk.advance(&fake, NOW), Some(State::Waiting));
    // Détachée puis rattachée : ce n'est plus le même rattachement.
    assert_eq!(mock_exams::detach(&desk.store, &desk.owner, &id), Ok(true));
    attach();
    let changed = Some(State::Failed(Cause::Changed));
    assert_eq!(desk.advance(&fake, NOW + 3600), changed);
    assert_eq!(desk.filled(&id).proposed, None);
    assert!(fake.kept().is_empty());
}

/// Une copie de sujet blanc n'est ni une vraie copie ni un exemple, et inversement.
#[test]
fn mock_and_real_copies_never_mix() {
    let desk = Desk::new("mock-mix");
    let mock = desk.composed();
    let filled = desk.document(Some(FILLED));
    mock_exams::attach(&desk.store, &desk.owner, &mock.id, &filled).unwrap();
    let day = "2026-12-20".parse().unwrap();
    let details = ExamDetails::new(
        desk.subject.clone(),
        vec![desk.chapter.clone()],
        ExamKind::Test,
        day,
    );
    let exam = exams::create(&desk.store, &desk.owner, details).unwrap();
    let refused = Error::Invalid(Invalid::FilledMockCopy);
    let real = |id| marked_copies::attach(&desk.store, &desk.owner, id, &exam.id);
    assert_eq!(real(&filled).unwrap_err(), refused);
    let example = |id| mock_exams::choose_example(&desk.store, &desk.owner, &desk.subject, id, NOW);
    assert_eq!(example(&filled).unwrap_err(), refused);
    let marked = desk.document(Some("1. 2/4"));
    real(&marked).unwrap();
    let chosen = desk.example("1. Citer");
    for id in [&marked, &chosen] {
        let attached = mock_exams::attach(&desk.store, &desk.owner, &mock.id, id);
        assert_eq!(
            attached.unwrap_err(),
            Error::Invalid(Invalid::DocumentInUse)
        );
    }
    // Un sujet sans question ne se remplit pas.
    let empty = desk.prepare(Settings::default());
    let other = desk.document(None);
    let attached = mock_exams::attach(&desk.store, &desk.owner, &empty.id, &other);
    assert_eq!(attached.unwrap_err(), Error::Invalid(Invalid::NoQuestion));
}

#[test]
fn deleting_a_subject_takes_its_corrections_and_running_tasks() {
    let desk = Desk::new("mock-delete");
    let mock = desk.composed();
    let id = desk.document(Some(FILLED));
    mock_exams::attach(&desk.store, &desk.owner, &mock.id, &id).unwrap();
    desk.grade(&id, marks());
    let fake = FakeAnalyst::new([Script::Later(marks().into())]);
    desk.request(&fake, &id, Purpose::Grade);
    assert_eq!(desk.advance(&fake, NOW), Some(State::Waiting));
    mock_exams::delete(&desk.store, &desk.owner, &mock.id, NOW + 1).unwrap();
    for table in ["mock_exams", "mock_sources", "mock_copies", "mock_gradings"] {
        assert_eq!(desk.count(table), 0, "{table}");
    }
    assert_eq!(desk.advance(&fake, NOW + LIFETIME_SECONDS), None);
    assert!(fake.kept().is_empty());
    assert!(documents::open(&desk.store, &desk.owner, &id).is_ok());
    let gone = mock_exams::delete(&desk.store, &desk.owner, &mock.id, NOW);
    assert_eq!(gone, Err(Error::NotFound));
}

/// Garde-fou de la base : l'application ne supprime aucune matière aujourd'hui. Si une
/// cascade emportait une tâche, ce qui a pu partir resterait à effacer.
#[test]
fn a_task_lost_with_its_subject_is_still_erased() {
    let desk = Desk::new("mock-cascade");
    let details = SubjectDetails::new("Histoire", PALETTE[1]);
    let other = subjects::create(&desk.store, &desk.owner, details)
        .unwrap()
        .id;
    let mock = desk.prepare(Settings::default());
    let fake = FakeAnalyst::new([Script::Later(subject().into())]);
    desk.request(&fake, &mock.id, Purpose::Compose);
    assert_eq!(desk.advance(&fake, NOW), Some(State::Waiting));
    let db = desk.sql();
    db.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    // Seule la commande change de matière : le chapitre retiendrait l'autre.
    db.execute("UPDATE mock_exams SET subject_id = ?", [other.as_str()])
        .unwrap();
    db.execute("DELETE FROM subjects WHERE id = ?", [other.as_str()])
        .unwrap();
    assert_eq!(
        (desk.count("extractions"), desk.count("mock_exams")),
        (0, 0)
    );
    assert_eq!(desk.advance(&fake, NOW + 1), None);
    assert!(fake.kept().is_empty());
}

/// I11 et T16 : un autre profil n'atteint rien, et ses exemples ne servent jamais ici.
#[test]
fn t16_another_profile_reaches_no_subject() {
    let desk = Desk::new("mock-t16");
    let mock = desk.composed();
    let filled = desk.document(Some(FILLED));
    let copy = mock_exams::attach(&desk.store, &desk.owner, &mock.id, &filled).unwrap();
    let example = mock.plan.format.examples[0].clone();
    let (store, other) = (&desk.store, pupil(&desk.store, "Autre"));
    let fake = FakeAnalyst::default();
    extractions::enable(store, Some(&fake), &other, Some(AgeBand::From15), NOW).unwrap();
    let missing = || Error::NotFound;
    let subject = &desk.subject;
    assert_eq!(mock_exams::open(store, &other, &mock.id), Err(missing()));
    assert_eq!(
        mock_exams::of_subject(store, &other, subject),
        Err(missing())
    );
    assert_eq!(
        mock_exams::format(store, &other, subject, NOW),
        Err(missing())
    );
    assert_eq!(
        mock_exams::set_hints(store, &other, subject, Hints::default(), NOW),
        Err(missing())
    );
    assert_eq!(
        mock_exams::choose_example(store, &other, subject, &example, NOW),
        Err(missing())
    );
    assert_eq!(
        mock_exams::drop_example(store, &other, &example, NOW),
        Ok(false)
    );
    assert_eq!(
        mock_exams::attach(store, &other, &mock.id, &filled),
        Err(missing())
    );
    assert_eq!(mock_exams::detach(store, &other, &filled), Ok(false));
    assert_eq!(mock_exams::filled(store, &other, &filled), Err(missing()));
    assert_eq!(mock_exams::copies(store, &other, &mock.id), Err(missing()));
    assert_eq!(
        mock_exams::correct(store, &other, &filled, &copy.seen, &[]),
        Err(missing())
    );
    assert_eq!(
        mock_exams::delete(store, &other, &mock.id, NOW),
        Err(missing())
    );
    let chapters = [desk.chapter.clone()];
    let settings = Settings::default();
    let made = mock_exams::prepare(store, &other, subject, &chapters, settings, NOW);
    assert_eq!(made, Err(missing()));
    let grade = extractions::preview(store, Some(&fake), &other, &filled, Purpose::Grade);
    assert_eq!(grade, Err(missing()));
    let compose = extractions::preview(store, Some(&fake), &other, &mock.id, Purpose::Compose);
    assert_eq!(compose, Err(missing()));

    // Sa propre matière part d'un format vide.
    let details = SubjectDetails::new("Mathématiques", PALETTE[0]);
    let own = subjects::create(store, &other, details).unwrap().id;
    assert!(
        mock_exams::format(store, &other, &own, NOW)
            .unwrap()
            .is_generic()
    );
    assert_eq!(
        mock_exams::choose_example(store, &other, &own, &example, NOW),
        Err(missing())
    );
    assert_eq!(desk.open(&mock.id), mock);
    assert_eq!(desk.filled(&filled), copy);
}

#[test]
fn a_page_removed_takes_the_corrections_and_examples_are_bounded() {
    let desk = Desk::new("mock-page");
    let mock = desk.composed();
    let id = desk.document(Some(FILLED));
    mock_exams::attach(&desk.store, &desk.owner, &mock.id, &id).unwrap();
    desk.grade(&id, marks());
    let new = NewPage::new(&page(2)).unwrap();
    let document = documents::open(&desk.store, &desk.owner, &id).unwrap();
    let first = document.pages[0].id.clone();
    let change = |version, change| {
        documents::change(&desk.store, &desk.owner, &id, version, change, NOW).unwrap()
    };
    let document = change(document.version, Change::Add(vec![new]));
    assert_eq!(desk.count("mock_gradings"), 1);
    change(document.version, Change::Remove(first));
    assert_eq!(desk.count("mock_gradings"), 0);

    for _ in 1..MAX_EXAMPLES {
        desk.example("1. Citer");
    }
    let one_more = desk.document(None);
    let chosen =
        mock_exams::choose_example(&desk.store, &desk.owner, &desk.subject, &one_more, NOW);
    assert_eq!(chosen, Err(Error::Invalid(Invalid::TooManyExamples)));
}

/// Un sujet accepté s'imprime. Sinon il est refusé, avec sa propre cause.
#[test]
fn a_subject_that_cannot_be_printed_is_refused() {
    let desk = Desk::new("mock-unprintable");
    desk.example(PAPER);
    let mock = desk.prepare(Settings::default());
    for (statement, answer) in [("Montrer que (AB) ∥ (CD).", "a"), ("Traduire.", "мир")] {
        let mut raw = subject();
        raw[1].statement = Untrusted::new(statement);
        raw[1].answer = Untrusted::new(answer);
        let refused = Some(State::Failed(Cause::Unprintable));
        assert_eq!(desk.compose(&mock.id, raw), refused);
        assert!(desk.open(&mock.id).questions.is_empty());
    }
    let mut raw = subject();
    raw[1].statement = Untrusted::new("Situer le XIXᵉ siècle.");
    assert_eq!(desk.compose(&mock.id, raw), Some(State::Done));
    assert!(desk.open(&mock.id).student_pdf().is_ok());
}

/// Un exemple retiré, ou donné à une autre matière, ne part plus : ce qui courait s'arrête
/// aussitôt, même déjà chez le fournisseur.
#[test]
fn a_dropped_example_does_not_leave() {
    for moved in [false, true] {
        for sent in [false, true] {
            let desk = Desk::new("mock-dropped");
            let example = desk.example(PAPER);
            let mock = desk.prepare(Settings::default());
            let fake = FakeAnalyst::new([Script::Later(subject().into())]);
            desk.request(&fake, &mock.id, Purpose::Compose);
            if sent {
                assert_eq!(desk.advance(&fake, NOW), Some(State::Waiting));
            }
            let (store, owner) = (&desk.store, &desk.owner);
            // Le choisir de nouveau pour la même matière ne change rien.
            mock_exams::choose_example(store, owner, &desk.subject, &example, NOW).unwrap();
            let state = || {
                let task = extractions::status(store, owner, &mock.id).unwrap();
                task.map(|task| task.state)
            };
            assert!(state().is_some_and(State::is_running));
            if moved {
                let details = SubjectDetails::new("Histoire", PALETTE[1]);
                let other = subjects::create(store, owner, details).unwrap().id;
                mock_exams::choose_example(store, owner, &other, &example, NOW).unwrap();
            } else {
                mock_exams::drop_example(store, owner, &example, NOW).unwrap();
            }
            assert_eq!(state(), Some(State::Cancelled));
            assert_eq!(desk.advance(&fake, NOW + 3600), None);
            assert_eq!(fake.sent().len(), usize::from(sent));
            assert_eq!(fake.erased().len(), usize::from(sent));
            let again = desk.consent(&fake, &mock.id, Purpose::Compose);
            assert_eq!(again.unwrap_err(), Error::Invalid(Invalid::MissingExample));
        }
    }
}

/// Une réponse se compare à ce qui est parti. Si un exemple a été réécrit pendant
/// l'attente, elle est jetée.
#[test]
fn an_example_rewritten_while_waiting_throws_the_answer_away() {
    let desk = Desk::new("mock-rewritten-late");
    let example = desk.example(PAPER);
    let mock = desk.prepare(Settings::default());
    let fake = FakeAnalyst::new([Script::Later(subject().into())]);
    desk.request(&fake, &mock.id, Purpose::Compose);
    assert_eq!(desk.advance(&fake, NOW), Some(State::Waiting));
    desk.write(&example, 1, "1. Autre texte");
    let changed = Some(State::Failed(Cause::Changed));
    assert_eq!(desk.advance(&fake, NOW + 3600), changed);
    assert!(desk.open(&mock.id).questions.is_empty());
    assert!(fake.kept().is_empty());
}

/// Supprimer un sujet arrête sa correction, pas la lecture de la photo, qui reste.
#[test]
fn deleting_a_subject_leaves_the_photo_being_read() {
    let desk = Desk::new("mock-photo");
    let mock = desk.composed();
    let id = desk.document(Some(FILLED));
    mock_exams::attach(&desk.store, &desk.owner, &mock.id, &id).unwrap();
    let fake = FakeAnalyst::default();
    desk.request(&fake, &id, Purpose::Transcribe);
    mock_exams::delete(&desk.store, &desk.owner, &mock.id, NOW).unwrap();
    let task = extractions::status(&desk.store, &desk.owner, &id).unwrap();
    assert_eq!(task.map(|task| task.state), Some(State::Queued));
}

/// Annuler la lecture d'un exemple n'arrête pas le sujet composé d'après lui.
#[test]
fn cancelling_a_document_leaves_the_subject_running() {
    let desk = Desk::new("mock-cancel");
    let example = desk.example(PAPER);
    let mock = desk.prepare(Settings::default());
    let fake = FakeAnalyst::default();
    desk.request(&fake, &mock.id, Purpose::Compose);
    let cancel = |about: About| extractions::cancel(&desk.store, &desk.owner, about, NOW);
    assert_eq!(cancel((&example).into()), Ok(false));
    assert_eq!(cancel((&mock.id).into()), Ok(true));
}

/// Un exemple déplacé devient le dernier choisi de sa nouvelle matière.
#[test]
fn a_moved_example_is_the_last_chosen() {
    let desk = Desk::new("moved");
    let (store, owner) = (&desk.store, &desk.owner);
    let moved = desk.example("Contrôle\n1. Citer\n2. Tracer");
    let details = SubjectDetails::new("Histoire", PALETTE[1]);
    let other = subjects::create(store, owner, details).unwrap().id;
    let there = desk.document(Some("Contrôle\n1. Citer"));
    for id in [&there, &moved] {
        mock_exams::choose_example(store, owner, &other, id, NOW).unwrap();
    }
    let seen = mock_exams::format(store, owner, &other, NOW).unwrap();
    assert_eq!(seen.examples, [moved.clone(), there.clone()]);
    assert_eq!(seen.questions[0].value, 2);
    // Choisi de nouveau dans la même matière aussi.
    mock_exams::choose_example(store, owner, &other, &there, NOW).unwrap();
    let seen = mock_exams::format(store, owner, &other, NOW).unwrap();
    assert_eq!(seen.examples, [there, moved]);
    assert_eq!(seen.questions[0].value, 1);
}

/// Une copie corrigée admet plus de questions qu'un sujet blanc.
#[test]
fn a_long_example_is_brought_back_to_the_limit() {
    let desk = Desk::new("mock-long");
    let day = "2026-12-20".parse().unwrap();
    let chapters = vec![desk.chapter.clone()];
    let details = ExamDetails::new(desk.subject.clone(), chapters, ExamKind::Test, day);
    let exam = exams::create(&desk.store, &desk.owner, details).unwrap();
    let id = desk.example("1. Citer.");
    marked_copies::attach(&desk.store, &desk.owner, &id, &exam.id).unwrap();
    let copy = marked_copies::open(&desk.store, &desk.owner, &id)
        .unwrap()
        .unwrap();
    let blank = || Untrusted::new("");
    let question = Question {
        label: Untrusted::new("1"),
        answer: blank(),
        comment: blank(),
        explanation: blank(),
        points: None,
        scale: None,
        notions: Vec::new(),
        fault: None,
        certainty: Certainty::Sure,
        confirmed: true,
    };
    let questions: Vec<Question> = (1..=45)
        .map(|label| Question {
            label: Untrusted::new(&label.to_string()),
            ..question.clone()
        })
        .collect();
    marked_copies::correct(&desk.store, &desk.owner, &id, &copy.seen, &questions).unwrap();
    let format = mock_exams::format(&desk.store, &desk.owner, &desk.subject, NOW).unwrap();
    assert_eq!(format.questions[0].value, 45);
    for length in [Length::Light, Length::Usual, Length::Dense] {
        let level = Level::Same;
        assert_eq!(desk.prepare(Settings { level, length }).plan.questions, 30);
    }
}

const REAL: &str = "Durée : 2 h\n1. Rédiger un argument.\n2. Calculer.\n3. Calculer.\n4. Calculer.";

/// Critère du ticket : un contrôle réel change le profil suivant, jamais les anciens sujets.
/// Retiré, il n'y laisse rien. Sans exemple, le format redevient générique.
#[test]
fn a_real_exam_refines_the_next_subject_and_leaves_the_old_ones() {
    let desk = Desk::new("refine-next");
    let old = desk.composed();
    let first = old.plan.format.examples[0].clone();
    let copy = desk.real_copy(&desk.exam("2026-12-18", None), REAL, &[500; 4], true);
    // Rien ne change tant que l'élève ne la choisit pas.
    assert_eq!(desk.format(), old.plan.format);
    desk.choose(&copy, NOW).unwrap();
    let seen = desk.format();
    assert_eq!(seen.examples, [copy.clone(), first.clone()]);
    // À égalité, le dernier choisi l'emporte. L'ancien reste compté, avec sa source.
    assert_eq!(
        (seen.questions[0].value, seen.total[0].value),
        (4, scale(2000))
    );
    assert_eq!(
        seen.questions[1].origin,
        Origin::Observed(vec![first.clone()])
    );
    assert_eq!(seen.frequency(&seen.questions[0]), Some((1, 2)));
    let essay = seen.kinds.iter().find(|f| f.value == QuestionKind::Essay);
    assert_eq!(essay.unwrap().origin, Origin::Observed(vec![copy.clone()]));
    let next = desk.prepare(Settings::default());
    assert_eq!((next.plan.questions, next.plan.minutes), (4, Some(120)));
    assert_eq!(desk.open(&old.id), old);

    let drop = |id| mock_exams::drop_example(&desk.store, &desk.owner, id, NOW).unwrap();
    assert!(drop(&first));
    let left = desk.format();
    assert!(!format!("{left:?}").contains(first.as_str()));
    assert_eq!((left.questions.len(), left.total.len()), (1, 1));
    assert!(drop(&copy));
    let none = desk.format();
    assert!(none.is_generic() && none.examples.is_empty());
    assert_eq!(none.notice(), Some(GENERIC));
    assert!(desk.prepare(Settings::default()).plan.format.is_generic());
    assert_eq!(desk.open(&old.id), old);
    assert_eq!(desk.open(&next.id), next);
}

/// Un format ne mélange ni deux enseignants, ni deux années.
#[test]
fn the_format_is_kept_apart_by_teacher_and_school_year() {
    let desk = Desk::new("refine-scope");
    let example = desk.example(PAPER);
    let hints = Hints {
        minutes: Some(55),
        ..Hints::default()
    };
    let (store, owner, subject) = (&desk.store, &desk.owner, &desk.subject);
    mock_exams::set_hints(store, owner, subject, hints.clone(), NOW).unwrap();
    let mine = desk.format();
    assert_eq!(mine.examples, std::slice::from_ref(&example));

    // Écrit autrement, c'est le même enseignant.
    desk.taught_by(Some("Zzprôf."));
    assert_eq!(desk.format().examples, std::slice::from_ref(&example));
    for teacher in [Some("ZZAUTRE"), None] {
        desk.taught_by(teacher);
        let other = desk.format();
        assert!(other.is_generic(), "{teacher:?}");
        assert_eq!(other.aside, std::slice::from_ref(&example));
        assert_eq!(
            mock_exams::hints(store, owner, subject, NOW),
            Ok(Hints::default())
        );
    }
    desk.taught_by(Some("ZZPROF"));
    assert_eq!(mock_exams::hints(store, owner, subject, NOW), Ok(hints));
    assert_eq!(desk.format(), mine);

    // Le 31 juillet 2027 à Paris, puis le 1er août.
    let august = 1_817_071_200;
    assert_eq!(desk.format_at(august - 1).examples.len(), 1);
    let next_year = desk.format_at(august);
    assert!(next_year.is_generic());
    assert_eq!(next_year.aside, std::slice::from_ref(&example));
    // L'élève peut le reprendre pour la nouvelle année : il quitte alors l'ancienne.
    desk.choose(&example, august).unwrap();
    assert_eq!(
        desk.format_at(august).examples,
        std::slice::from_ref(&example)
    );
    assert_eq!(desk.format().aside, std::slice::from_ref(&example));
}

/// Une copie corrigée suit l'enseignant et la date de son évaluation.
#[test]
fn a_marked_copy_follows_its_exam() {
    let desk = Desk::new("refine-exam");
    let old = desk.real_copy(&desk.exam("2026-05-18", None), REAL, &[500; 4], true);
    let other = desk.exam("2026-12-18", Some("ZZREMPLACE"));
    let other = desk.real_copy(&other, REAL, &[500; 4], true);
    for id in [&old, &other] {
        desk.choose(id, NOW).unwrap();
    }
    let seen = desk.format();
    assert!(seen.is_generic());
    assert_eq!(seen.aside, [other.clone(), old]);
    desk.taught_by(Some("ZZREMPLACE"));
    assert_eq!(desk.format().examples, [other]);
}

/// Dix exemples par enseignant et par année, pas par matière.
#[test]
fn past_examples_leave_room_for_the_new_teacher() {
    let desk = Desk::new("refine-room");
    for _ in 0..MAX_EXAMPLES {
        desk.example("1. Citer");
    }
    let more = desk.document(Some("1. Citer"));
    let full = Err(Error::Invalid(Invalid::TooManyExamples));
    assert_eq!(desk.choose(&more, NOW), full);
    desk.taught_by(Some("ZZAUTRE"));
    desk.choose(&more, NOW).unwrap();
    assert_eq!(desk.format().examples, [more]);
}

/// Une évaluation déplacée dans l'année n'y fait pas entrer un onzième exemple.
#[test]
fn a_moved_exam_never_exceeds_the_limit() {
    let desk = Desk::new("refine-moved");
    let exam = desk.exam("2026-05-18", None);
    let old = desk.real_copy(&exam, REAL, &[500; 4], true);
    desk.choose(&old, NOW).unwrap();
    let recent: Vec<_> = (0..MAX_EXAMPLES)
        .map(|_| desk.example("1. Citer"))
        .collect();
    let mut details = exam.details.clone();
    details.date = "2026-12-18".parse().unwrap();
    exams::update(&desk.store, &desk.owner, &exam.id, exam.version, details).unwrap();
    let seen = desk.format();
    assert_eq!(seen.examples.len(), MAX_EXAMPLES);
    assert!(recent.iter().all(|id| seen.examples.contains(id)));
    assert_eq!(seen.aside, [old]);
    let sent = desk.prepare(Settings::default()).plan.format.examples;
    assert_eq!(sent, seen.examples);
}

/// Un sujet de Memora n'apprend jamais rien au profil, par aucun chemin.
#[test]
fn a_subject_made_by_memora_never_feeds_the_format() {
    let desk = Desk::new("refine-own");
    desk.example(PAPER);
    let mock = desk.prepare(Settings::default());
    let long = |text, answer, points| drafted(QuestionKind::Exercise, text, answer, points);
    let raw = vec![
        long(
            "Déterminer la limite de la suite géométrique donnée ici",
            "ZZR1",
            300,
        ),
        long(
            "Montrer que cette nouvelle suite décroît vers zéro lentement",
            "ZZR2",
            300,
        ),
        long(
            "Simplifier la somme des dix premiers termes obtenus",
            "ZZR3",
            400,
        ),
    ];
    assert_eq!(desk.compose(&mock.id, raw), Some(State::Done));
    let before = desk.format();
    let refused = Err(Error::Invalid(Invalid::FilledMockCopy));

    // Photo jamais rattachée : reconnue à la phrase imprimée, ou aux énoncés.
    let printed = desk.document(Some(&format!("1. Citer (20 points)\n{DISCLAIMER}")));
    let statements = "Q1. Déterminer la limite de la suite\ngéométrique donnée ici : 4\n\
        Q2. Montrer que cette nouvelle suite décroît vers zéro lentement. Oui";
    let copied = desk.document(Some(statements));
    for id in [&printed, &copied] {
        assert_eq!(desk.choose(id, NOW), refused);
    }
    // Rempli, rattaché, puis détaché : il n'a gardé que les réponses.
    let filled = desk.document(Some(FILLED));
    mock_exams::attach(&desk.store, &desk.owner, &mock.id, &filled).unwrap();
    assert_eq!(desk.choose(&filled, NOW), refused);
    mock_exams::detach(&desk.store, &desk.owner, &filled).unwrap();
    assert_eq!(desk.choose(&filled, NOW), refused);
    // Choisi avant d'être lu : écarté dès que son texte le trahit.
    let late = desk.document(None);
    desk.choose(&late, NOW).unwrap();
    assert_eq!(desk.format().unread, std::slice::from_ref(&late));
    desk.write(&late, 0, statements);
    let seen = desk.format();
    assert_eq!(seen.generated, std::slice::from_ref(&late));
    assert_eq!(
        (&seen.examples, &seen.questions),
        (&before.examples, &before.questions)
    );
    // Rattaché à une vraie évaluation, il ne se compare pas non plus.
    let exam = desk.exam("2026-12-18", None);
    marked_copies::attach(&desk.store, &desk.owner, &late, &exam.id).unwrap();
    let compared = mock_exams::compare(&desk.store, &desk.owner, &late);
    assert_eq!(compared, Err(Error::Invalid(Invalid::FilledMockCopy)));
    // Le sujet supprimé, ses copies restent reconnues.
    mock_exams::delete(&desk.store, &desk.owner, &mock.id, NOW).unwrap();
    for id in [&printed, &copied, &filled] {
        assert_eq!(desk.choose(id, NOW), refused);
    }
    assert_eq!(desk.format().generated, [late]);
}

/// Une copie validée se compare au dernier sujet blanc, sans rien changer.
#[test]
fn a_validated_copy_is_compared_to_the_last_subject() {
    let desk = Desk::new("refine-compare");
    let compare = |id: &DocumentId| mock_exams::compare(&desk.store, &desk.owner, id);
    let exam = desk.exam("2026-12-18", None);
    let copy = desk.real_copy(&exam, REAL, &[500, 250, 250, 0], true);
    assert_eq!(compare(&copy), Ok(None));
    let mock = desk.composed();
    // Préparé ensuite, mais sans question : ce n'est pas encore un sujet.
    desk.prepare(Settings::default());
    let doubtful = desk.real_copy(&exam, REAL, &[500; 4], false);
    let refused = Err(Error::Invalid(Invalid::UnvalidatedCopy));
    assert_eq!(compare(&doubtful), refused);
    let loose = desk.document(Some(REAL));
    assert_eq!(compare(&loose), Err(Error::Invalid(Invalid::NoMarkedCopy)));

    let (before, format) = (desk.untouched(), desk.format());
    let found = compare(&copy).unwrap().unwrap();
    assert_eq!((&found.copy, &found.mock), (&copy, &mock.id));
    assert_eq!((found.questions.real, found.questions.mock), (4, 3));
    assert_eq!(
        (found.total.real, found.total.mock),
        (Some(scale(2000)), Some(scale(1000)))
    );
    assert_eq!(
        (found.minutes.real, found.minutes.mock),
        (Some(120), Some(60))
    );
    assert_eq!(found.points.real, [Some(scale(500)); 4]);
    assert_eq!(found.points.mock, [300, 300, 400].map(|p| Some(scale(p))));
    assert_eq!(found.missing_kinds(), [QuestionKind::Essay]);
    assert_eq!(found.unseen_kinds(), [QuestionKind::Recall]);
    // 10 points sur 20. Le sujet blanc n'est pas corrigé : rien n'est supposé.
    assert_eq!((found.success.real, found.success.mock), (Some(50), None));
    let filled = desk.document(Some(FILLED));
    mock_exams::attach(&desk.store, &desk.owner, &mock.id, &filled).unwrap();
    assert_eq!(desk.grade(&filled, marks()), Some(State::Done));
    assert_eq!(compare(&copy).unwrap().unwrap().success.mock, Some(45));
    assert_eq!((desk.untouched(), desk.format()), (before, format));
    assert_eq!(desk.open(&mock.id), mock);

    // Un autre enseignant, ou une autre année : pas de comparaison.
    for exam in [
        desk.exam("2026-12-18", Some("ZZAUTRE")),
        desk.exam("2026-05-18", None),
    ] {
        let other = desk.real_copy(&exam, REAL, &[500; 4], true);
        assert_eq!(compare(&other), Ok(None));
    }
}

/// Critère du ticket : même matière et même enseignant, mais rien ne passe d'un élève à
/// l'autre.
#[test]
fn another_student_of_the_same_teacher_sees_nothing() {
    let desk = Desk::new("refine-isolation");
    let mock = desk.composed();
    let copy = desk.real_copy(&desk.exam("2026-12-18", None), REAL, &[500; 4], true);
    desk.choose(&copy, NOW).unwrap();
    let before = desk.format();
    let (store, other) = (&desk.store, pupil(&desk.store, "Autre"));
    let mut details = SubjectDetails::new("Mathématiques", PALETTE[0]);
    details.teacher = Some("ZZPROF".into());
    let own = subjects::create(store, &other, details).unwrap().id;
    let format = mock_exams::format(store, &other, &own, NOW).unwrap();
    assert!(format.is_generic());
    let hidden = [
        &format.examples,
        &format.unread,
        &format.aside,
        &format.generated,
    ];
    assert!(hidden.iter().all(|list| list.is_empty()));
    assert_eq!(
        mock_exams::hints(store, &other, &own, NOW),
        Ok(Hints::default())
    );
    let missing = || Error::NotFound;
    assert_eq!(mock_exams::compare(store, &other, &copy), Err(missing()));
    assert_eq!(
        mock_exams::format(store, &other, &desk.subject, NOW),
        Err(missing())
    );
    assert_eq!(
        mock_exams::choose_example(store, &other, &own, &copy, NOW),
        Err(missing())
    );
    assert_eq!(
        mock_exams::drop_example(store, &other, &copy, NOW),
        Ok(false)
    );

    // Le sujet de l'un ne fait pas écarter la copie de l'autre : rien ne le trahit.
    let new = NewPage::new(&page(1)).unwrap();
    let id = documents::create(store, &other, None, &[new]).unwrap().id;
    let page = documents::open(store, &other, &id).unwrap().pages[0]
        .id
        .clone();
    let text: Vec<&str> = (mock.questions.iter())
        .map(|q| q.statement.as_untrusted())
        .collect();
    documents::write(store, &other, &id, 0, &[(page, text.join("\n"))]).unwrap();
    mock_exams::choose_example(store, &other, &own, &id, NOW).unwrap();
    let format = mock_exams::format(store, &other, &own, NOW).unwrap();
    assert_eq!((format.examples, format.generated), (vec![id], vec![]));
    assert_eq!(desk.format(), before);
}
