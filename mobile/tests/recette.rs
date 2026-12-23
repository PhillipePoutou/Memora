//! Recette (#55) : un même scénario joué par les cas d'usage du cœur, puis par la
//! liaison des clients mobiles. Les deux récits doivent être identiques, et égaux à ce
//! qu'annonce `tests/scenarios.md`. Données fictives, horloge et fuseau donnés.
use chrono::NaiveDateTime;
use futures_executor::block_on;
use memora::{
    domain::{
        color::Color,
        course::{ChapterId, CourseDetails, NotionDetails},
        cycle::CycleId,
        engine::{NextReview, Score},
        new_course::ChapterChoice as CoreChapter,
        planning::{Mark, View},
        preferences::Preferences as CorePreferences,
        profile::{ProfileDetails as CoreProfile, ProfileId},
        program::{CollegeGrade as CoreGrade, Program as CoreProgram},
        subject::{SubjectDetails as CoreSubject, SubjectId},
    },
    storage::Store,
    usecases::{group, new_course, planning, profiles, review, subjects},
};
use memora_mobile::*;
use std::{collections::BTreeMap, fs, path::PathBuf};

/// Secondes Unix d'un instant `AAAA-MM-JJTHH:MM:SS`, en UTC.
fn instant(utc: &str) -> i64 {
    utc.parse::<NaiveDateTime>().unwrap().and_utc().timestamp()
}

fn noon(date: &str) -> i64 {
    instant(&format!("{date}T12:00:00"))
}

/// Une case de la séance : le cours, le score annoncé et le nombre de cases cochées.
type Answer<'a> = (&'a str, i32, usize);

/// Ce qu'un élève fait, et ce qu'il en voit, en texte. Les identifiants diffèrent d'une
/// base à l'autre : les récits ne citent que les noms des cours.
trait Client {
    /// Un cours daté de `date`, saisi le même jour. Son J0 est prévu ce jour-là.
    fn add(&mut self, subject: &str, chapter: &str, name: &str, date: &str, notions: usize);
    /// Les J à faire, par chapitre.
    fn due(&mut self, at: i64) -> String;
    /// Ouvre la bulle d'un chapitre, note chaque J, coche, puis termine. `twice` rejoue
    /// chaque validation avec la même clé, comme un double clic ou une reprise.
    fn session(&mut self, at: i64, chapter: &str, answers: &[Answer], twice: bool) -> String;
    fn simulate(&mut self, at: i64, name: &str, score: i32) -> String;
    fn day(&mut self, at: i64, date: &str) -> String;
    /// Ferme la base puis la rouvre.
    fn reopen(&mut self);
}

fn step(day: i64, threshold: i64) -> String {
    format!("J{day}/{threshold}")
}

fn list(mut lines: Vec<String>) -> String {
    // L'ordre à égalité suit les identifiants, tirés au hasard.
    lines.sort();
    if lines.is_empty() {
        "rien".into()
    } else {
        lines.join(", ")
    }
}

fn core_step(step: memora::domain::engine::Step) -> String {
    self::step(step.day().into(), step.threshold().percent().into())
}

fn mobile_step(step: Step) -> String {
    self::step(step.day.into(), step.threshold.into())
}

fn core_next(next: Option<NextReview>) -> String {
    let Some(next) = next else {
        return "fini".into();
    };
    let lost = next.lost.map(|lost| format!(" perdu J{}", lost.day()));
    let lost = lost.unwrap_or_default();
    format!("{} le {}{lost}", core_step(next.step), next.due)
}

fn mobile_next(next: Option<memora_mobile::NextReview>) -> String {
    let Some(next) = next else {
        return "fini".into();
    };
    let lost = next.lost.map(|lost| format!(" perdu J{}", lost.day));
    let lost = lost.unwrap_or_default();
    format!("{} le {}{lost}", mobile_step(next.step), next.due)
}

/// Dossier d'une base, effacé à la fin même en cas d'échec.
struct TempDir(PathBuf);

impl TempDir {
    fn new(test: &str) -> Self {
        let name = format!("memora-recette-{test}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn base(&self) -> String {
        self.0.join("test.sqlite").to_str().unwrap().to_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct Names {
    subjects: BTreeMap<String, String>,
    cycles: BTreeMap<String, String>,
    chapters: BTreeMap<String, String>,
}

impl Names {
    fn course(&self, cycle: &str) -> &str {
        self.cycles.iter().find(|(_, id)| *id == cycle).unwrap().0
    }

    fn chapter(&self, id: &str) -> &str {
        self.chapters.iter().find(|(_, c)| *c == id).unwrap().0
    }
}

struct Core {
    // Fermée avant que le dossier soit effacé.
    store: Option<Store>,
    dir: TempDir,
    owner: ProfileId,
    names: Names,
}

impl Core {
    fn new(test: &str, zone: &str) -> Self {
        let dir = TempDir::new(&format!("{test}-coeur"));
        let store = Store::open(dir.base()).unwrap();
        let details = CoreProfile {
            name: "Élève fictif".into(),
            program: Some(CoreProgram::College(CoreGrade::Troisieme)),
            establishment: None,
            time_zone: zone.parse().unwrap(),
            preferences: CorePreferences::default(),
        };
        let owner = profiles::create(&store, details).unwrap().id;
        Self {
            store: Some(store),
            dir,
            owner,
            names: Names::default(),
        }
    }

    fn store(&self) -> &Store {
        self.store.as_ref().unwrap()
    }
}

impl Client for Core {
    fn add(&mut self, subject: &str, chapter: &str, name: &str, date: &str, notions: usize) {
        let store = self.store.as_ref().unwrap();
        let id = self
            .names
            .subjects
            .entry(subject.into())
            .or_insert_with(|| {
                let details = CoreSubject::new(subject, Color::rgb(0, 0, 0));
                let created = subjects::create(store, &self.owner, details).unwrap();
                created.id.as_str().to_owned()
            });
        let mut form = new_course::draft(store, &self.owner, noon(date)).unwrap();
        form.subject = Some(SubjectId::new(id.clone()));
        form.chapter = CoreChapter::Titled(chapter.into());
        form.course = CourseDetails {
            title: Some(name.into()),
            ..CourseDetails::new(date.parse().unwrap())
        };
        form.notions = (1..=notions)
            .map(|n| NotionDetails::new(format!("Notion {n}")))
            .collect();
        let created = new_course::submit(store, &self.owner, form).unwrap();
        let cycle = created.cycle.id.as_str().to_owned();
        let chapter_id = created.course.chapter_id.as_str().to_owned();
        self.names.cycles.insert(name.into(), cycle);
        self.names.chapters.insert(chapter.into(), chapter_id);
    }

    fn due(&mut self, at: i64) -> String {
        let due = group::due(self.store(), &self.owner, at).unwrap();
        let lines = due.groups.into_iter().map(|group| {
            let items = group.items.into_iter().map(|item| {
                let name = self.names.course(item.card.cycle_id.as_str());
                format!("{name} {} du {}", core_step(item.step), item.due)
            });
            let chapter = self.names.chapter(group.chapter.as_str());
            format!("{chapter} [{}]", list(items.collect()))
        });
        list(lines.collect())
    }

    fn session(&mut self, at: i64, chapter: &str, answers: &[Answer], twice: bool) -> String {
        let store = self.store();
        let owner = &self.owner;
        let chapter = ChapterId::new(self.names.chapters[chapter].clone());
        let opened = group::open(store, owner, &chapter, at).unwrap();
        let mut lines = Vec::new();
        for &(name, score, checked) in answers {
            let cycle = &self.names.cycles[name];
            let mut sections = opened.sections.iter();
            let session = sections
                .find(|s| s.review.cycle_id.as_str() == cycle)
                .unwrap();
            let id = &session.review.id;
            let Ok(score) = Score::new(score.into()) else {
                lines.push(format!("{name} {score} refusé"));
                continue;
            };
            let scored = group::confirm_score(store, owner, &chapter, id, score, at).unwrap();
            let mut sections = scored.sections.into_iter();
            let mut current = sections.find(|s| s.review.id == *id).unwrap().review;
            let blank = current.progress();
            for item in current.items.clone().iter().take(checked) {
                current = review::check(store, owner, id, &item.notion_id, true).unwrap();
            }
            let finish =
                || review::finish(store, owner, id, current.version, &session.key, at).unwrap();
            let done = finish();
            if twice {
                assert_eq!(finish(), done);
            }
            let cases = blank.map(|blank| {
                let after = current.progress().unwrap();
                format!(" cases {blank} puis {after} %")
            });
            lines.push(format!(
                "{name} {} {} % {:?}, {}{}",
                core_step(done.attempt.step),
                done.attempt.score.percent(),
                done.reason,
                core_next(done.next),
                cases.unwrap_or_default(),
            ));
        }
        lines.join(" ; ")
    }

    fn simulate(&mut self, at: i64, name: &str, score: i32) -> String {
        let cycle = CycleId::new(self.names.cycles[name].clone());
        let score = Score::new(score.into()).unwrap();
        let found = planning::simulate(self.store(), &self.owner, &cycle, None, score, at).unwrap();
        let first = found.projection.first();
        let first = first.map(|p| format!("{} le {}", core_step(p.step), p.date));
        format!(
            "{:?}, {}, puis {}",
            found.transition.reason,
            core_next(found.transition.next),
            first.unwrap_or_else(|| "rien".into())
        )
    }

    fn day(&mut self, at: i64, date: &str) -> String {
        let date = date.parse().unwrap();
        let days = planning::view(self.store(), &self.owner, View::Day, date, at).unwrap();
        let entries = days.into_iter().flat_map(|day| day.entries);
        let lines = entries.map(|entry| {
            let name = self.names.course(entry.card.cycle_id.as_str());
            let mark = match entry.mark {
                Mark::Done { score } => format!("fait {} %", score.percent()),
                Mark::Planned { .. } => "prévu".into(),
                Mark::Late { days, .. } => format!("en retard de {days} j"),
            };
            format!("{name} {} {mark}", core_step(entry.step))
        });
        list(lines.collect())
    }

    fn reopen(&mut self) {
        drop(self.store.take());
        self.store = Some(Store::open(self.dir.base()).unwrap());
    }
}

struct Mobile {
    memora: Option<Memora>,
    dir: TempDir,
    owner: String,
    names: Names,
}

fn open(path: String) -> Memora {
    block_on(Memora::open(path, contract_version())).unwrap()
}

impl Mobile {
    fn new(test: &str, zone: &str) -> Self {
        let dir = TempDir::new(&format!("{test}-liaison"));
        let memora = open(dir.base());
        let details = ProfileDetails {
            name: "Élève fictif".into(),
            program: Some(Program::College(CollegeGrade::Troisieme)),
            establishment: None,
            time_zone: zone.into(),
            preferences: Preferences::default(),
        };
        let owner = block_on(memora.create_profile(details)).unwrap().id;
        Self {
            memora: Some(memora),
            dir,
            owner,
            names: Names::default(),
        }
    }

    fn memora(&self) -> &Memora {
        self.memora.as_ref().unwrap()
    }
}

impl Client for Mobile {
    fn add(&mut self, subject: &str, chapter: &str, name: &str, date: &str, notions: usize) {
        let memora = self.memora.as_ref().unwrap();
        let owner = self.owner.clone();
        let id = self
            .names
            .subjects
            .entry(subject.into())
            .or_insert_with(|| {
                let details = SubjectDetails {
                    name: subject.into(),
                    color: "#000000".into(),
                    icon: "generic".into(),
                    teacher: None,
                    coefficient_hundredths: 100,
                    difficulty: None,
                };
                let created = memora.create_subject(owner.clone(), details);
                block_on(created).unwrap().id
            });
        let mut form = block_on(memora.draft_course(owner.clone(), noon(date))).unwrap();
        form.subject_id = Some(id.clone());
        form.chapter = ChapterChoice::Titled {
            title: chapter.into(),
        };
        form.title = Some(name.into());
        form.date = date.into();
        form.notions = (1..=notions)
            .map(|n| NewNotion {
                title: format!("Notion {n}"),
                difficult: false,
            })
            .collect();
        let created = block_on(memora.create_course(owner, form)).unwrap();
        self.names.cycles.insert(name.into(), created.cycle.id);
        self.names
            .chapters
            .insert(chapter.into(), created.chapter_id);
    }

    fn due(&mut self, at: i64) -> String {
        let groups = block_on(self.memora().due_groups(self.owner.clone(), at)).unwrap();
        let lines = groups.into_iter().map(|group| {
            let items = group.reviews.into_iter().map(|item| {
                let name = self.names.course(&item.card.cycle_id);
                format!("{name} {} du {}", mobile_step(item.step), item.due)
            });
            let chapter = self.names.chapter(&group.chapter_id);
            format!("{chapter} [{}]", list(items.collect()))
        });
        list(lines.collect())
    }

    fn session(&mut self, at: i64, chapter: &str, answers: &[Answer], twice: bool) -> String {
        let memora = self.memora();
        let owner = || self.owner.clone();
        let chapter = self.names.chapters[chapter].clone();
        let opened = block_on(memora.open_group(owner(), chapter.clone(), at)).unwrap();
        let mut lines = Vec::new();
        for &(name, score, checked) in answers {
            let cycle = &self.names.cycles[name];
            let mut sessions = opened.sessions.iter();
            let session = sessions.find(|s| s.review.cycle_id == *cycle).unwrap();
            let id = session.review.id.clone();
            let scored = memora.confirm_score(owner(), chapter.clone(), id.clone(), score, at);
            let scored = match block_on(scored) {
                Ok(scored) => scored,
                Err(MemoraError::Invalid {
                    input: InvalidInput::RecallScore,
                    ..
                }) => {
                    lines.push(format!("{name} {score} refusé"));
                    continue;
                }
                Err(other) => panic!("{other:?}"),
            };
            let mut sessions = scored.sessions.into_iter();
            let mut current = sessions.find(|s| s.review.id == id).unwrap().review;
            let blank = current.progress;
            for item in current.items.clone().iter().take(checked) {
                let notion = item.notion_id.clone();
                current = block_on(memora.check_notion(owner(), id.clone(), notion, true)).unwrap();
            }
            let finish = || {
                let key = session.key.clone();
                let done = memora.finish_review(owner(), id.clone(), current.version, key, at);
                block_on(done).unwrap()
            };
            let done = finish();
            if twice {
                assert_eq!(finish(), done);
            }
            let cases = blank.map(|blank| {
                let after = current.progress.unwrap();
                format!(" cases {blank} puis {after} %")
            });
            lines.push(format!(
                "{name} {} {} % {:?}, {}{}",
                mobile_step(done.attempt.step),
                done.attempt.score,
                done.reason,
                mobile_next(done.next),
                cases.unwrap_or_default(),
            ));
        }
        lines.join(" ; ")
    }

    fn simulate(&mut self, at: i64, name: &str, score: i32) -> String {
        let cycle = self.names.cycles[name].clone();
        let found = self
            .memora()
            .simulate(self.owner.clone(), cycle, None, score, at);
        let found = block_on(found).unwrap();
        let first = found.projection.first();
        let first = first.map(|p| format!("{} le {}", mobile_step(p.step), p.date));
        format!(
            "{:?}, {}, puis {}",
            found.outcome.reason,
            mobile_next(found.outcome.next),
            first.unwrap_or_else(|| "rien".into())
        )
    }

    fn day(&mut self, at: i64, date: &str) -> String {
        let owner = self.owner.clone();
        let days = self
            .memora()
            .planning(owner, PlanningView::Day, date.into(), at);
        let entries = block_on(days).unwrap().into_iter().flat_map(|d| d.entries);
        let lines = entries.map(|entry| {
            let name = self.names.course(&entry.card.cycle_id);
            let mark = match entry.mark {
                PlanningMark::Done { score } => format!("fait {score} %"),
                PlanningMark::Planned { .. } => "prévu".into(),
                PlanningMark::Late { days, .. } => format!("en retard de {days} j"),
            };
            format!("{name} {} {mark}", mobile_step(entry.step))
        });
        list(lines.collect())
    }

    fn reopen(&mut self) {
        block_on(self.memora.take().unwrap().shutdown());
        self.memora = Some(open(self.dir.base()));
    }
}

/// Joue le scénario des deux côtés et rend leur récit commun.
fn both(test: &str, zone: &str, scenario: impl Fn(&mut dyn Client) -> Vec<String>) -> Vec<String> {
    let core = scenario(&mut Core::new(test, zone));
    let mobile = scenario(&mut Mobile::new(test, zone));
    assert_eq!(core, mobile, "cœur à gauche, liaison à droite");
    core
}

/// Un cours « A » daté du 21 décembre 2026, noté aux dates données.
fn walk(test: &str, reviews: &[(&str, i32)]) -> Vec<String> {
    both(test, "Europe/Paris", |c| {
        c.add("Maths", "Fractions", "A", "2026-12-21", 0);
        let answer = |&(date, score): &(&str, i32)| {
            c.session(noon(date), "Fractions", &[("A", score, 0)], false)
        };
        reviews.iter().map(answer).collect()
    })
}

/// J0 puis J1 au seuil : le J3 est prévu le 24.
const TO_J3: [(&str, i32); 2] = [("2026-12-21", 0), ("2026-12-22", 50)];

/// Jusqu'au J15, prévu le 5 janvier.
const TO_J15: [(&str, i32); 4] = [
    ("2026-12-21", 0),
    ("2026-12-22", 50),
    ("2026-12-24", 60),
    ("2026-12-28", 70),
];

fn after<'a>(start: &[(&'a str, i32)], then: &[(&'a str, i32)]) -> Vec<(&'a str, i32)> {
    [start, then].concat()
}

#[test]
fn t01_j0_at_zero_leads_to_tomorrow_without_a_failure() {
    let told = walk("t01", &[("2026-12-21", 0)]);
    assert_eq!(told, ["A J0/0 0 % Learned, J1/50 le 2026-12-22"]);
}

#[test]
fn t02_j3_is_retried_daily_until_its_threshold() {
    let told = walk(
        "t02",
        &after(
            &TO_J3,
            &[("2026-12-24", 40), ("2026-12-25", 55), ("2026-12-26", 60)],
        ),
    );
    assert_eq!(
        told[2..],
        [
            "A J3/60 40 % BelowThreshold, J3/60 le 2026-12-25",
            "A J3/60 55 % BelowThreshold, J3/60 le 2026-12-26",
            // J9 compté depuis le cours du 21.
            "A J3/60 60 % Passed, J7/70 le 2026-12-30",
        ]
    );
}

#[test]
fn t03_j3_passed_on_day_6_leads_to_day_10() {
    let told = walk("t03", &after(&TO_J3, &[("2026-12-27", 60)]));
    assert_eq!(told[2], "A J3/60 60 % Passed, J7/70 le 2026-12-31");
}

#[test]
fn t04_zero_at_j15_is_climbed_again_day_by_day() {
    let told = walk(
        "t04",
        &after(
            &TO_J15,
            &[("2027-01-05", 0), ("2027-01-06", 55), ("2027-01-07", 65)],
        ),
    );
    assert_eq!(
        told[4..],
        [
            "A J15/80 0 % Forgotten, J1/50 le 2027-01-06 perdu J15",
            "A J1/50 55 % Recovering, J3/60 le 2027-01-07 perdu J15",
            "A J3/60 65 % Recovering, J7/70 le 2027-01-08 perdu J15",
        ]
    );
}

#[test]
fn t05_j100_waits_for_its_threshold_then_finishes() {
    let climb = [
        ("2027-01-05", 80),
        ("2027-01-20", 90),
        ("2027-02-19", 95),
        ("2027-03-31", 85),
        ("2027-04-01", 97),
    ];
    let told = walk("t05", &after(&TO_J15, &climb));
    assert_eq!(
        told[7..],
        [
            "A J100/97 85 % BelowThreshold, J100/97 le 2027-04-01",
            "A J100/97 97 % Finished, fini",
        ]
    );
}

#[test]
fn t06_a_perfect_j3_goes_to_j8_unless_that_day_is_busier() {
    for (test, busy, due) in [("t06-libre", false, "29"), ("t06-charge", true, "28")] {
        let told = both(test, "Europe/Paris", |c| {
            c.add("Maths", "Fractions", "A", "2026-12-21", 0);
            if busy {
                // Un J0 attend le 29, soit huit jours après le cours.
                c.add("Arts", "Perspective", "B", "2026-12-29", 0);
            }
            after(&TO_J3, &[("2026-12-24", 100)])
                .iter()
                .map(|&(date, score)| c.session(noon(date), "Fractions", &[("A", score, 0)], false))
                .collect()
        });
        let expected = format!("A J3/60 100 % Passed, J7/70 le 2026-12-{due}");
        assert_eq!(told[2], expected);
    }
}

#[test]
fn t10_two_courses_of_a_chapter_share_a_bubble_and_go_their_own_way() {
    let told = both("t10", "Europe/Paris", |c| {
        c.add("Maths", "Fractions", "A", "2026-12-21", 0);
        c.add("Maths", "Fractions", "B", "2026-12-21", 0);
        let mut told = Vec::new();
        for (date, score) in TO_J3 {
            let answers = [("A", score, 0), ("B", score, 0)];
            told.push(c.session(noon(date), "Fractions", &answers, false));
        }
        told.push(c.due(noon("2026-12-24")));
        let answers = [("A", 40, 0), ("B", 90, 0)];
        told.push(c.session(noon("2026-12-24"), "Fractions", &answers, false));
        told.push(c.day(noon("2026-12-24"), "2026-12-25"));
        told.push(c.day(noon("2026-12-24"), "2026-12-29"));
        told
    });
    assert_eq!(
        told[2..],
        [
            "Fractions [A J3/60 du 2026-12-24, B J3/60 du 2026-12-24]",
            "A J3/60 40 % BelowThreshold, J3/60 le 2026-12-25 ; \
             B J3/60 90 % Passed, J7/70 le 2026-12-29",
            "A J3/60 prévu",
            "B J7/70 prévu",
        ]
    );
}

#[test]
fn t11_two_boxes_of_five_leave_the_score_alone_and_start_blank_again() {
    let told = both("t11", "Europe/Paris", |c| {
        c.add("Maths", "Fractions", "A", "2026-12-21", 5);
        vec![
            c.session(noon("2026-12-21"), "Fractions", &[("A", 80, 2)], false),
            c.session(noon("2026-12-22"), "Fractions", &[("A", 60, 0)], false),
        ]
    });
    assert_eq!(
        told,
        [
            "A J0/0 80 % Learned, J1/50 le 2026-12-22 cases 0 puis 40 %",
            "A J1/50 60 % Passed, J3/60 le 2026-12-24 cases 0 puis 0 %",
        ]
    );
}

#[test]
fn t12_a_simulation_at_zero_then_a_closing_leaves_everything_as_before() {
    let told = both("t12", "Europe/Paris", |c| {
        c.add("Maths", "Fractions", "A", "2026-12-21", 0);
        for (date, score) in TO_J3 {
            c.session(noon(date), "Fractions", &[("A", score, 0)], false);
        }
        let at = noon("2026-12-24");
        let before = [c.due(at), c.day(at, "2026-12-24"), c.day(at, "2026-12-25")];
        let simulated = c.simulate(at, "A", 0);
        c.reopen();
        let after = [c.due(at), c.day(at, "2026-12-24"), c.day(at, "2026-12-25")];
        assert_eq!(before, after);
        let mut told = vec![simulated];
        told.extend(after);
        told
    });
    assert_eq!(
        told,
        [
            "Forgotten, J1/50 le 2026-12-25 perdu J3, puis J3/60 le 2026-12-26",
            "Fractions [A J3/60 du 2026-12-24]",
            "A J3/60 prévu",
            "rien",
        ]
    );
}

#[test]
fn t13_a_validation_sent_twice_leaves_one_session_and_one_review_ahead() {
    let told = both("t13", "Europe/Paris", |c| {
        c.add("Maths", "Fractions", "A", "2026-12-21", 0);
        let at = noon("2026-12-21");
        let done = c.session(at, "Fractions", &[("A", 80, 0)], true);
        vec![done, c.day(at, "2026-12-21"), c.day(at, "2026-12-22")]
    });
    assert_eq!(
        told,
        [
            "A J0/0 80 % Learned, J1/50 le 2026-12-22",
            "A J0/0 fait 80 %",
            "A J1/50 prévu",
        ]
    );
}

/// Heure d'été le 28 mars 2027, heure d'hiver le 31 octobre 2027 à Paris.
#[test]
fn t19_tomorrow_stays_the_next_civil_date_across_clock_changes() {
    for (test, zone, now, today, tomorrow) in [
        (
            "t19-veille-ete",
            "Europe/Paris",
            "2027-03-27T22:30:00",
            "2027-03-27",
            "2027-03-28",
        ),
        (
            "t19-ete",
            "Europe/Paris",
            "2027-03-27T23:30:00",
            "2027-03-28",
            "2027-03-29",
        ),
        (
            "t19-hiver",
            "Europe/Paris",
            "2027-10-30T22:30:00",
            "2027-10-31",
            "2027-11-01",
        ),
        (
            "t19-antilles",
            "America/Guadeloupe",
            "2027-10-30T22:30:00",
            "2027-10-30",
            "2027-10-31",
        ),
    ] {
        let told = both(test, zone, |c| {
            c.add("Maths", "Fractions", "A", today, 0);
            vec![c.session(instant(now), "Fractions", &[("A", 0, 0)], false)]
        });
        let expected = format!("A J0/0 0 % Learned, J1/50 le {tomorrow}");
        assert_eq!(told, [expected], "{test}");
    }
}

#[test]
fn t21_without_any_review_the_day_rests() {
    let told = both("t21", "Europe/Paris", |c| {
        let at = noon("2026-12-21");
        let empty = [c.due(at), c.day(at, "2026-12-21")];
        // Un cours à venir ne crée ni J du jour ni séance.
        c.add("Maths", "Fractions", "A", "2027-01-12", 0);
        let later = [c.due(at), c.day(at, "2026-12-21")];
        let mut told = [empty, later].concat();
        told.push(c.day(at, "2027-01-12"));
        told
    });
    assert_eq!(told, ["rien", "rien", "rien", "rien", "A J0/0 prévu"]);
}

/// Trois échecs au J3 d'un autre cours, puis un J3 réussi en maths.
#[test]
fn t22_only_the_history_of_the_same_subject_shortens_an_interval() {
    for (test, subject, due) in [("t22-autre", "Arts", "31"), ("t22-meme", "Maths", "30")] {
        let told = both(test, "Europe/Paris", |c| {
            c.add(subject, "Passé", "B", "2026-12-21", 0);
            let failures = [("2026-12-24", 40), ("2026-12-25", 40), ("2026-12-26", 40)];
            for (date, score) in after(&TO_J3, &failures) {
                c.session(noon(date), "Passé", &[("B", score, 0)], false);
            }
            c.add("Maths", "Fractions", "A", "2026-12-24", 0);
            [("2026-12-24", 0), ("2026-12-25", 50), ("2026-12-27", 60)]
                .iter()
                .map(|&(date, score)| c.session(noon(date), "Fractions", &[("A", score, 0)], false))
                .collect()
        });
        let expected = format!("A J3/60 60 % Passed, J7/70 le 2026-12-{due}");
        assert_eq!(told[2], expected);
    }
}

#[test]
fn q01_one_point_under_each_threshold_retries_and_the_threshold_passes() {
    let reviews = [
        ("2026-12-21", 100),
        ("2026-12-22", 49),
        ("2026-12-23", 50),
        ("2026-12-25", 59),
        ("2026-12-26", 60),
        ("2026-12-30", 69),
        ("2026-12-31", 70),
        ("2027-01-08", 79),
        ("2027-01-09", 80),
        ("2027-01-24", 89),
        ("2027-01-25", 90),
        ("2027-02-24", 94),
        ("2027-02-25", 95),
        ("2027-04-06", 96),
        ("2027-04-07", 97),
    ];
    let told = walk("q01", &reviews);
    assert_eq!(
        told[1..],
        [
            "A J1/50 49 % BelowThreshold, J1/50 le 2026-12-23",
            "A J1/50 50 % Passed, J3/60 le 2026-12-25",
            "A J3/60 59 % BelowThreshold, J3/60 le 2026-12-26",
            "A J3/60 60 % Passed, J7/70 le 2026-12-30",
            "A J7/70 69 % BelowThreshold, J7/70 le 2026-12-31",
            "A J7/70 70 % Passed, J15/80 le 2027-01-08",
            "A J15/80 79 % BelowThreshold, J15/80 le 2027-01-09",
            "A J15/80 80 % Passed, J30/90 le 2027-01-24",
            "A J30/90 89 % BelowThreshold, J30/90 le 2027-01-25",
            "A J30/90 90 % Passed, J60/95 le 2027-02-24",
            "A J60/95 94 % BelowThreshold, J60/95 le 2027-02-25",
            "A J60/95 95 % Passed, J100/97 le 2027-04-06",
            "A J100/97 96 % BelowThreshold, J100/97 le 2027-04-07",
            "A J100/97 97 % Finished, fini",
        ]
    );
}

#[test]
fn q02_a_second_zero_keeps_the_lost_step() {
    let told = walk(
        "q02",
        &after(&TO_J15, &[("2027-01-05", 0), ("2027-01-06", 0)]),
    );
    assert_eq!(
        told[4..],
        [
            "A J15/80 0 % Forgotten, J1/50 le 2027-01-06 perdu J15",
            "A J1/50 0 % Forgotten, J1/50 le 2027-01-07 perdu J15",
        ]
    );
}

#[test]
fn q03_leap_years_keep_their_29_february() {
    for (test, year, first, second) in [
        ("q03-2027", "2027", "2027-03-01", "2027-03-03"),
        ("q03-2028", "2028", "2028-02-29", "2028-03-02"),
    ] {
        let start = format!("{year}-02-28");
        let told = both(test, "Europe/Paris", |c| {
            c.add("Maths", "Fractions", "A", &start, 0);
            [(start.as_str(), 0), (first, 50)]
                .iter()
                .map(|&(date, score)| c.session(noon(date), "Fractions", &[("A", score, 0)], false))
                .collect()
        });
        assert_eq!(
            told,
            [
                format!("A J0/0 0 % Learned, J1/50 le {first}"),
                format!("A J1/50 50 % Passed, J3/60 le {second}"),
            ]
        );
    }
}

#[test]
fn q04_a_score_out_of_bounds_writes_nothing() {
    let told = both("q04", "Europe/Paris", |c| {
        c.add("Maths", "Fractions", "A", "2026-12-21", 0);
        let at = noon("2026-12-21");
        let mut told = Vec::new();
        for score in [-1, 101] {
            told.push(c.session(at, "Fractions", &[("A", score, 0)], false));
        }
        told.push(c.due(at));
        told.push(c.session(at, "Fractions", &[("A", 100, 0)], false));
        told
    });
    assert_eq!(
        told,
        [
            "A -1 refusé",
            "A 101 refusé",
            "Fractions [A J0/0 du 2026-12-21]",
            "A J0/0 100 % Learned, J1/50 le 2026-12-22",
        ]
    );
}
