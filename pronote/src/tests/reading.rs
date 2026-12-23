use super::{
    server::{Server, grade, lesson},
    source::Time,
};
use memora::school::{Grade, Lesson, Mark, Read, ReadError, Reading, SchoolSource, Unavailable};
use serde_json::{Value, json};

const FROM: &str = "2030-09-02";
const TO: &str = "2030-09-15";

fn items<T: std::fmt::Debug>(read: Read<T>) -> Vec<T> {
    match read {
        Ok(Reading::Available(items)) => items,
        other => panic!("liste attendue : {other:?}"),
    }
}

/// Lit avec une session neuve, donc comme après un redémarrage.
fn lessons(rows: Value) -> Read<Lesson> {
    let server = Server::new();
    server.inner().lessons = rows;
    let source = server.connect(&Time::new(), None).unwrap();
    source.lessons(FROM, TO)
}

fn grades(rows: Value) -> Read<Grade> {
    let server = Server::new();
    server.inner().grades = json!({"listeDevoirs": {"V": rows}});
    let source = server.connect(&Time::new(), None).unwrap();
    source.grades(FROM, TO)
}

#[test]
fn a_lesson_keeps_wall_clock_times_and_no_teacher() {
    let end = Some("02/09/2030 09:25:00");
    let read = items(lessons(json!([lesson(
        "1",
        "02/09/2030 08:30:00",
        end,
        "  Éd. \u{202e}Musicale\n "
    )])));
    let expected = Lesson {
        external_id: "2030-09-02T08:30|ed musicale".into(),
        subject_id: Some("ed musicale".into()),
        date: "2030-09-02".into(),
        start: "08:30".into(),
        end: "09:25".into(),
        place: Some("Salle 1".into()),
        cancelled: Some(false),
    };
    assert_eq!(read, [expected]);
}

/// Les identifiants `N` changent à chaque session : ils ne doivent pas compter.
#[test]
fn identifiers_survive_a_new_session() {
    let at = "02/09/2030 08:30:00";
    let end = Some("02/09/2030 09:25:00");
    let ids = |n: &str| {
        let lesson = items(lessons(json!([lesson(n, at, end, "MATHÉMATIQUES")])));
        let grade = items(grades(json!([grade(
            n,
            "03/09/2030",
            "MATHEMATIQUES",
            "12"
        )])));
        (lesson[0].external_id.clone(), grade[0].external_id.clone())
    };
    assert_eq!(ids("12#abc"), ids("98#xyz"));
}

#[test]
fn a_cancelled_lesson_keeps_its_identifier() {
    let row = lesson(
        "1",
        "02/09/2030 08:30:00",
        Some("02/09/2030 09:25:00"),
        "Maths",
    );
    let mut cancelled = row.clone();
    cancelled["estAnnule"] = json!(true);
    let mut unknown = row.clone();
    unknown["estAnnule"] = json!("oui");
    let read = |row: Value| items(lessons(json!([row]))).remove(0);
    let (before, after, odd) = (read(row), read(cancelled), read(unknown));
    assert_eq!(before.external_id, after.external_id);
    assert_eq!(after.cancelled, Some(true));
    assert_eq!(odd.cancelled, None);
}

#[test]
fn the_highest_variant_of_a_slot_wins() {
    let end = Some("02/09/2030 09:25:00");
    let mut old = lesson("1", "02/09/2030 08:30:00", end, "Maths");
    old["estAnnule"] = json!(true);
    let mut new = lesson("2", "02/09/2030 08:30:00", end, "Maths");
    new["P"] = json!(5);
    for rows in [json!([old, new]), json!([new, old])] {
        let read = items(lessons(rows));
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].cancelled, Some(false));
    }
}

#[test]
fn a_lesson_replaced_by_another_subject_is_uncertain() {
    let at = |n: &str, subject: &str| {
        let end = Some("02/09/2030 09:25:00");
        lesson(n, "02/09/2030 08:30:00", end, subject)
    };
    let mut english = at("2", "Anglais");
    english["P"] = json!(5);
    let read = items(lessons(json!([at("1", "Maths"), english])));
    let states: Vec<_> = read.iter().map(|l| l.cancelled).collect();
    assert_eq!(states, [Some(false), None]);
}

#[test]
fn a_missing_end_comes_from_the_grid_or_the_lesson_is_left_out() {
    let mut row = lesson("1", "02/09/2030 08:30:00", None, "Maths");
    row["duree"] = json!(2);
    assert_eq!(items(lessons(json!([row])))[0].end, "09:20");
    for duration in [
        json!(0),
        json!(-1),
        json!(i64::MAX),
        json!("2"),
        Value::Null,
    ] {
        row["duree"] = duration;
        assert_eq!(items(lessons(json!([row]))), []);
    }
}

#[test]
fn hostile_lessons_are_left_out_without_losing_the_others() {
    let good = lesson(
        "1",
        "03/09/2030 08:00:00",
        Some("03/09/2030 09:00:00"),
        "Maths",
    );
    let at = |start: &str, end: &str| lesson("2", start, Some(end), "Maths");
    let mut contents = good.clone();
    contents["ListeContenus"] = json!("x");
    let rows = json!([
        null,
        7,
        "x",
        [],
        {},
        at("31/02/2030 08:00:00", "31/02/2030 09:00:00"),
        at("02/09/999999 08:00:00", "02/09/999999 09:00:00"),
        at("02/09/2030 09:00:00", "02/09/2030 08:00:00"),
        at("02/09/2030 09:00:00", "03/09/2030 08:00:00"),
        contents,
        good,
    ]);
    assert_eq!(items(lessons(rows)).len(), 1);
    // Une réponse qui n'a pas la forme d'une liste n'est pas une liste vide.
    assert_eq!(lessons(json!({"V": "x"})), Err(ReadError::Incompatible));
    let many = Value::Array(vec![Value::Null; 1001]);
    assert_eq!(lessons(many), Err(ReadError::Incompatible));

    // La session reste bonne : inutile de se reconnecter.
    let server = Server::new();
    server.inner().lessons = json!("x");
    let time = Time::new();
    let source = server.connect(&time, None).unwrap();
    time.advance(std::time::Duration::from_secs(300));
    assert_eq!(source.lessons(FROM, TO), Err(ReadError::Incompatible));
    assert!(source.grades(FROM, TO).is_ok());
    assert_eq!(server.inner().logins, 1);
}

#[test]
fn labels_are_bounded() {
    let long = "é".repeat(100_000);
    let end = Some("02/09/2030 09:25:00");
    let server = Server::new();
    server.inner().lessons = json!([lesson("1", "02/09/2030 08:30:00", end, &long)]);
    let source = server.connect(&Time::new(), None).unwrap();
    items(source.lessons(FROM, TO));
    assert_eq!(items(source.subjects())[0].label.chars().count(), 120);
}

#[test]
fn a_range_asks_for_its_weeks_and_eight_at_most() {
    let server = Server::new();
    let source = server.connect(&Time::new(), None).unwrap();
    let asked = |from: &str, to: &str| {
        server.inner().payloads.clear();
        items(source.lessons(from, to));
        let weeks: Vec<i64> = server
            .inner()
            .payloads
            .iter()
            .map(|(_, p)| p["data"]["NumeroSemaine"].as_i64().unwrap())
            .collect();
        weeks
    };
    assert_eq!(asked("2030-09-08", "2030-09-09"), [1, 2]);
    assert_eq!(asked("2030-08-01", "2030-09-02"), [1]);
    assert_eq!(asked("2030-07-01", "2030-08-01"), [0; 0]);
    assert_eq!(asked("2030-09-09", "2030-09-02"), [0; 0]);
    assert_eq!(asked("2030-09-02", "9999-12-31").len(), 8);
    assert_eq!(source.lessons("hier", TO), Err(ReadError::Incompatible));
}

#[test]
fn grades_keep_mentions_apart_from_zero() {
    let mut half = grade("1", "03/09/2030", "Maths", "8,5");
    half["bareme"] = json!({"V": "10"});
    half["coefficient"] = json!("0,5");
    half["estBonus"] = json!(true);
    let rows = json!([
        half,
        grade("2", "04/09/2030", "Maths", "0"),
        grade("3", "05/09/2030", "Maths", "Abs"),
        grade("4", "06/09/2030", "Maths", "|1"),
        grade("5", "07/09/2030", "Maths", "|4"),
        grade("6", "08/09/2030", "Maths", ""),
        grade("7", "09/09/2030", "Maths", "1e3"),
        grade("8", "20/09/2030", "Maths", "12"),
    ]);
    let read = items(grades(rows));
    let marks: Vec<&Mark> = read.iter().map(|g| &g.mark).collect();
    let points = |value, out_of| Mark::Points { value, out_of };
    assert_eq!(
        marks,
        [
            &points(8.5, 10.0),
            &points(0.0, 20.0),
            &Mark::Absent,
            &Mark::Absent,
            &Mark::NotGraded,
        ]
    );
    assert_eq!((read[0].coefficient, read[0].bonus), (Some(0.5), true));
    assert_eq!((read[1].coefficient, read[1].optional), (Some(1.0), false));
}

#[test]
fn two_grades_of_the_same_day_and_subject_stay_apart() {
    let day = "03/09/2030";
    let ids = |rows| -> Vec<String> {
        items(grades(rows))
            .into_iter()
            .map(|g| g.external_id)
            .collect()
    };
    let both = ids(json!([
        grade("1", day, "Maths", "12"),
        grade("2", day, "Maths", "15")
    ]));
    assert_eq!(both, ["2030-09-03|maths|1", "2030-09-03|maths|2"]);
    // Une note encore vide garde sa place : la suivante ne change pas de numéro.
    let second = ids(json!([
        grade("1", day, "Maths", ""),
        grade("2", day, "Maths", "15")
    ]));
    assert_eq!(second, both[1..]);
}

#[test]
fn hostile_grades_are_left_out() {
    let day = "03/09/2030";
    let mut no_scale = grade("1", day, "Maths", "12");
    no_scale["bareme"] = json!({"V": "0"});
    let mut no_date = grade("2", day, "Maths", "12");
    no_date["date"] = json!({"V": "demain"});
    let rows = json!([
        null,
        {},
        no_scale,
        no_date,
        grade("3", day, "\u{202e}", "12")
    ]);
    assert_eq!(items(grades(rows)), []);
}

#[test]
fn what_the_school_does_not_publish_is_not_an_empty_list() {
    let server = Server::new();
    server.inner().user["listeOnglets"] = json!([49]);
    let source = server.connect(&Time::new(), None).unwrap();
    let hidden = Ok(Reading::Unavailable(Unavailable::NotShared));
    assert_eq!(source.lessons(FROM, TO), hidden);
    assert_eq!(
        source.grades(FROM, TO),
        Ok(Reading::Unavailable(Unavailable::NotShared))
    );
    assert_eq!(
        server.count("PageEmploiDuTemps") + server.count("DernieresNotes"),
        0
    );

    let server = Server::new();
    server.inner().grades = json!({});
    let source = server.connect(&Time::new(), None).unwrap();
    assert_eq!(
        source.grades(FROM, TO),
        Ok(Reading::Unavailable(Unavailable::NotShared))
    );
    assert_eq!(
        source.averages(),
        Ok(Reading::Unavailable(Unavailable::NotSupported))
    );
}

#[test]
fn the_current_period_is_read() {
    let period = |n: &str, from: &str, to: &str| json!({"N": n, "L": n, "dateDebut": {"V": from}, "dateFin": {"V": to}});
    let server = Server::new();
    server.inner().general["ListePeriodes"] = json!([
        period("annee", "02/09/2030", "04/07/2031"),
        period("t1", "02/09/2030", "29/11/2030"),
        period("t2", "30/11/2030", "28/02/2031"),
    ]);
    let source = server.connect(&Time::new(), None).unwrap();
    let asked = |to: &str| {
        items(source.grades(FROM, to));
        let inner = server.inner();
        inner.payloads.last().unwrap().1["data"]["Periode"]["N"].clone()
    };
    assert_eq!(asked("2030-09-15"), "t1");
    assert_eq!(asked("2030-12-15"), "t2");
    drop(source);
    server.inner().user["ressource"]["listeOngletsPourPeriodes"] =
        json!({"V": [{"G": 198, "periodeParDefaut": {"V": {"N": "t2"}}}]});
    let source = server.connect(&Time::new(), None).unwrap();
    items(source.grades(FROM, TO));
    let asked = server.inner().payloads.last().unwrap().1["data"]["Periode"]["N"].clone();
    assert_eq!(asked, "t2");
}

#[test]
fn subjects_come_from_lessons_and_grades() {
    let server = Server::new();
    let end = Some("02/09/2030 09:25:00");
    server.inner().lessons = json!([lesson("1", "02/09/2030 08:30:00", end, "Mathématiques")]);
    server.inner().grades = json!({
        "listeDevoirs": {"V": [grade("1", "03/09/2030", "MATHEMATIQUES", "12")]},
        "listeServices": {"V": [{"L": "Latin"}]},
    });
    let source = server.connect(&Time::new(), None).unwrap();
    assert_eq!(items(source.subjects()), []);
    items(source.lessons(FROM, TO));
    items(source.grades(FROM, TO));
    let found: Vec<_> = items(source.subjects())
        .into_iter()
        .map(|s| (s.external_id, s.label))
        .collect();
    let pair = |id: &str, label: &str| (id.to_owned(), label.to_owned());
    assert_eq!(
        found,
        [
            pair("latin", "Latin"),
            pair("mathematiques", "Mathématiques")
        ]
    );
}
