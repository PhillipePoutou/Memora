//! Libellés français des valeurs du cœur.
use crate::{
    draft::{Medicine, Stage},
    session::{DayPreparation, PlannedDay},
};
use chrono::{Datelike, NaiveDate};
use memora::domain::support::{Face, Piece};
use memora::domain::{
    average::OnTwenty,
    capacity::{DayLoad, TaskKind},
    engine::{Attempt, NextReview, Reason, Step},
    exam::{Exam, ExamDetails, ExamKind, ExamState, Outcome},
    group::Group,
    history::Ratio,
    planning::{Card, Entry, Mark},
    preferences::{CardSize, Theme},
    preparation::{ChapterPlan, Preparation, Slot},
    priority::Item,
    program::{CollegeGrade, LyceeGrade, LyceeTrack, MedicineStage, Program},
    redistribution::{Choice, Conflict, DayPlan, Move, Origin},
    reschedule::{self, Postponement},
    review::Finished,
    subject::PALETTE,
    timetable::{self as lesson, Hours, WeekLetter, Weekday},
};
use std::collections::HashMap;

pub fn stage(stage: Stage) -> &'static str {
    match stage {
        Stage::College => "Collège",
        Stage::Lycee => "Lycée",
        Stage::Medicine => "Médecine",
        Stage::Other => "Autre formation",
    }
}

pub fn college(grade: CollegeGrade) -> &'static str {
    match grade {
        CollegeGrade::Sixieme => "6e",
        CollegeGrade::Cinquieme => "5e",
        CollegeGrade::Quatrieme => "4e",
        CollegeGrade::Troisieme => "3e",
    }
}

pub fn lycee(grade: LyceeGrade) -> &'static str {
    match grade {
        LyceeGrade::Seconde => "Seconde",
        LyceeGrade::Premiere => "Première",
        LyceeGrade::Terminale => "Terminale",
    }
}

pub fn track(track: LyceeTrack) -> &'static str {
    match track {
        LyceeTrack::Generale => "Générale",
        LyceeTrack::Technologique => "Technologique",
        LyceeTrack::Professionnelle => "Professionnelle",
    }
}

pub fn medicine(choice: Medicine) -> &'static str {
    match choice {
        Medicine::Pass => "PASS",
        Medicine::Las => "LAS",
        Medicine::Year => "Année d’études",
    }
}

pub fn card_size(size: CardSize) -> &'static str {
    match size {
        CardSize::Compact => "Compacte",
        CardSize::Standard => "Standard",
        CardSize::Large => "Grande",
    }
}

pub fn theme(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "Sombre",
        Theme::Light => "Clair",
    }
}

pub fn program(program: &Program) -> String {
    let mut parts = Vec::new();
    match program {
        Program::College(grade) => {
            parts.extend(["Collège".to_owned(), college(*grade).to_owned()]);
        }
        Program::Lycee {
            grade,
            track: chosen,
            specialties,
        } => {
            parts.extend(["Lycée".to_owned(), lycee(*grade).to_owned()]);
            parts.extend(chosen.map(|t| track(t).to_owned()));
            parts.extend(specialties.iter().cloned());
        }
        Program::Medicine(stage) => {
            parts.push("Médecine".to_owned());
            parts.push(match stage {
                MedicineStage::Pass => "PASS".to_owned(),
                MedicineStage::Las => "LAS".to_owned(),
                MedicineStage::Year(year) => format!("année {year}"),
            });
        }
        Program::Other {
            course,
            year,
            modules,
        } => {
            parts.push(course.clone());
            parts.extend(year.iter().cloned());
            parts.extend(modules.iter().cloned());
        }
    }
    parts.join(" · ")
}

/// Noms des couleurs de départ, dans l'ordre de `PALETTE`.
pub const COLORS: [&str; PALETTE.len()] = [
    "Indigo",
    "Framboise",
    "Canard",
    "Orange",
    "Violet",
    "Vert",
    "Bleu",
    "Magenta",
];

pub fn short_date(date: NaiveDate) -> String {
    let (day, month, year) = (date.day(), date.month(), date.year());
    format!("{day:02}/{month:02}/{year:04}")
}

const DAYS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// « Décembre 2026 »
pub fn month(date: NaiveDate) -> String {
    let name = capitalized(MONTHS[date.month0() as usize]);
    format!("{name} {}", date.year())
}

/// « mer. »
pub fn short_weekday(date: NaiveDate) -> String {
    let name = DAYS[date.weekday().num_days_from_monday() as usize];
    format!("{}.", name.chars().take(3).collect::<String>())
}

/// « lundi »
pub fn weekday(day: Weekday) -> &'static str {
    DAYS[day.num_days_from_monday() as usize]
}

pub fn week_letter(letter: WeekLetter) -> &'static str {
    match letter {
        WeekLetter::A => "Semaine A",
        WeekLetter::B => "Semaine B",
    }
}

fn span(hours: Hours) -> String {
    format!("{}–{}", hours.start(), hours.end())
}

/// « 08:00–09:00 · Maths · salle 12 », précédé de ce qui n'est pas habituel, en toutes
/// lettres : un cours annulé ou reporté ne se reconnaît pas qu'à la couleur.
pub fn lesson(entry: &lesson::Entry, date: NaiveDate) -> String {
    let place = entry
        .place
        .as_ref()
        .map_or(String::new(), |place| format!(" · {place}"));
    let usual = format!("{} · {}{place}", span(entry.hours), entry.subject_name);
    match entry.status {
        lesson::Status::Planned => usual,
        lesson::Status::Cancelled => format!("Annulé · {usual}"),
        lesson::Status::MovedAway { to, hours } => {
            let when = if to == date {
                String::new()
            } else {
                format!("le {} ", long_date(to))
            };
            format!("Reporté · {usual} : a lieu {when}à {}", span(hours))
        }
        lesson::Status::Moved { from, hours } => {
            let when = if from == date {
                String::new()
            } else {
                format!("le {} ", long_date(from))
            };
            format!("Déplacé · {usual} : prévu {when}à {}", span(hours))
        }
    }
}

pub fn long_date(date: NaiveDate) -> String {
    let weekday = DAYS[date.weekday().num_days_from_monday() as usize];
    let month = MONTHS[date.month0() as usize];
    let day = match date.day() {
        1 => "1er".into(),
        day => day.to_string(),
    };
    format!("{weekday} {day} {month} {}", date.year())
}

pub fn days(count: i64) -> String {
    format!("{count}\u{a0}jour{}", if count > 1 { "s" } else { "" })
}

/// « demain, jeudi 24 décembre 2026 »
pub fn day_from(today: NaiveDate, date: NaiveDate) -> String {
    let near = match (date - today).num_days() {
        0 => "aujourd’hui".into(),
        1 => "demain".into(),
        n if n > 1 => format!("dans {}", days(n)),
        n => format!("il y a {}", days(-n)),
    };
    format!("{near}, {}", long_date(date))
}

fn course(date: Option<NaiveDate>) -> String {
    date.map_or(String::new(), |date| {
        format!(" · cours du {}", short_date(date))
    })
}

/// Un J parmi ceux de son chapitre : « J3 · cours du 21/12/2026 ».
pub fn step_of(step: Step, date: Option<NaiveDate>) -> String {
    format!("{}{}", self::step(step), course(date))
}

/// « J3 », ou « J3 d’entretien » pour un J fini réactivé : les deux ne se confondent nulle
/// part.
pub fn step(step: Step) -> String {
    let maintenance = if step.rules().is_maintenance() {
        " d’entretien"
    } else {
        ""
    };
    format!("J{}{maintenance}", step.day())
}

/// Matière et chapitre : de quoi reconnaître un J sans rien révéler du cours.
fn chapter(card: &Card) -> String {
    format!("{} · {}", card.subject_name, card.chapter_title)
}

pub fn entry(entry: &Entry) -> String {
    let detail = match entry.mark {
        Mark::Done { score } => format!(" · {}\u{a0}%", score.percent()),
        Mark::Planned { recovering } => again(recovering).into(),
        Mark::Late {
            due,
            days: late,
            recovering,
        } => format!("{}{}", late_since(due, late), again(recovering)),
    };
    let (step, card) = (step(entry.step), &entry.card);
    let course = course(card.course_date);
    format!("{step} · {}{course}{detail}", chapter(card))
}

/// La même entrée, sans l'étape ni le chapitre, affichés à part.
pub fn entry_detail(entry: &Entry) -> String {
    let detail = match entry.mark {
        Mark::Done { score } => format!(" · terminé, {}\u{a0}%", score.percent()),
        Mark::Planned { recovering } => again(recovering).into(),
        Mark::Late {
            due,
            days: late,
            recovering,
        } => format!("{}{}", late_since(due, late), again(recovering)),
    };
    let course = course(entry.card.course_date);
    format!("{}{course}{detail}", entry.card.subject_name)
}

/// Un groupe en deux temps, pour un bouton large : le chapitre, puis la matière et les J.
pub fn group_lines(group: &Group) -> (String, String) {
    let Some(first) = group.items.first() else {
        return Default::default();
    };
    let each = group.items.iter().map(|item| {
        let step = step_of(item.step, item.card.course_date);
        format!("{step}{}", lateness(item))
    });
    let each = each.collect::<Vec<_>>().join(" ; ");
    let title = first.card.chapter_title.clone();
    (title, format!("{} · {each}", first.card.subject_name))
}

fn again(retry: bool) -> &'static str {
    if retry { " · reprise" } else { "" }
}

fn late_since(due: NaiveDate, late: i64) -> String {
    let (due, late) = (short_date(due), days(late));
    format!(" · prévu le {due}, en retard de {late}")
}

fn lateness(item: &Item) -> String {
    let late = match item.measures.days_late {
        0 => String::new(),
        late => late_since(item.due, late),
    };
    format!("{late}{}", again(item.retry))
}

fn single(item: &Item) -> String {
    let (step, course) = (step(item.step), course(item.card.course_date));
    let (chapter, late) = (chapter(&item.card), lateness(item));
    format!("{step} · {chapter}{course}{late}")
}

/// Une bulle : son J, ou tous ceux du chapitre.
pub fn group(group: &Group) -> String {
    match group.items.as_slice() {
        [item] => single(item),
        items => {
            let title = items.first().map(|item| chapter(&item.card));
            let each = items.iter().map(|item| {
                format!(
                    "{}{}",
                    step_of(item.step, item.card.course_date),
                    lateness(item)
                )
            });
            format!(
                "{} · {}\u{a0}J : {}",
                title.unwrap_or_default(),
                items.len(),
                each.collect::<Vec<_>>().join(" ; ")
            )
        }
    }
}

/// L'étape d'une bulle, en peu de place : « J3 · retard 2 j », ou « 2 J » pour un chapitre.
pub fn short_step(group: &Group) -> String {
    let maintained = group.items.iter();
    let maintained = maintained.filter(|item| item.step.rules().is_maintenance());
    let step = match (group.items.as_slice(), maintained.count()) {
        ([item], 0) => format!("J{}", item.step.day()),
        ([item], _) => format!("J{} · entretien", item.step.day()),
        (items, 0) => format!("{}\u{a0}J", items.len()),
        (items, n) if n == items.len() => format!("{n}\u{a0}J · entretien"),
        (items, n) => format!("{}\u{a0}J, dont {n} d’entretien", items.len()),
    };
    let late = group.items.iter().map(|item| item.measures.days_late);
    match late.max().filter(|late| *late > 0) {
        Some(late) => format!("{step} · retard {late}\u{a0}j"),
        None => step,
    }
}

/// « 1 J terminé sur 6 »
pub fn progress(done: usize, total: usize) -> String {
    let s = if done > 1 { "s" } else { "" };
    format!("{done}\u{a0}J terminé{s} sur {total}")
}

/// Nombre de préparations à faire dans cette charge.
pub fn preparations(load: &DayLoad) -> usize {
    let kinds = load.tasks.iter().map(|task| task.kind);
    kinds.filter(|k| *k == TaskKind::Preparation).count()
}

/// « 2 J et 1 préparation ». `preparations` est compris dans `total`.
pub fn amount(total: usize, preparations: usize) -> String {
    let s = if preparations > 1 { "s" } else { "" };
    match (total.saturating_sub(preparations), preparations) {
        (reviews, 0) => format!("{reviews}\u{a0}J"),
        (0, _) => format!("{preparations}\u{a0}préparation{s}"),
        (reviews, _) => format!("{reviews}\u{a0}J et {preparations}\u{a0}préparation{s}"),
    }
}

/// `mixed` : la charge ne compte pas que des J.
fn excess(count: usize, mixed: bool) -> String {
    match count {
        0 => String::new(),
        count if mixed => format!(", {count} de trop"),
        count => format!(", {count}\u{a0}J de trop"),
    }
}

/// « 3 J à faire, plafond de 2, 1 J de trop ». Sans plafond et plafond nul se
/// distinguent toujours.
pub fn load(load: &DayLoad) -> String {
    let limit = match load.capacity {
        None => "sans limite".into(),
        Some(_) if load.is_unavailable() => "jour indisponible".into(),
        Some(limit) => format!("plafond de {}", limit.revisions()),
    };
    let preparations = preparations(load);
    let todo = match load.tasks.len() {
        0 => "aucun J ni préparation à faire".into(),
        count => format!("{} à faire", amount(count, preparations)),
    };
    format!("{todo}, {limit}{}", excess(load.excess(), preparations > 0))
}

/// Charge d'un jour du planning, en toutes lettres.
pub fn planned(planned: &PlannedDay) -> String {
    let done = match done(planned) {
        0 => None,
        1 => Some("1\u{a0}J terminé".into()),
        count => Some(format!("{count}\u{a0}J terminés")),
    };
    let todo = planned.load.as_ref().map(load);
    let parts: Vec<_> = done.into_iter().chain(todo).collect();
    match parts.is_empty() {
        true => "aucun J terminé".into(),
        false => parts.join(", "),
    }
}

pub fn done(planned: &PlannedDay) -> usize {
    let entries = planned.day.entries.iter();
    entries
        .filter(|entry| matches!(entry.mark, Mark::Done { .. }))
        .count()
}

/// Un déplacement proposé : dates avant et après, puis raison.
pub fn moved(change: &Move) -> String {
    let (from, to) = (long_date(change.from), long_date(change.to));
    let cause = sentence(&change.cause.to_string());
    format!("{} : du {from} au {to}. {cause}", single(&change.item))
}

/// Un J que la proposition ne déplace pas, et ce qui le retient.
pub fn choice(choice: &Choice) -> String {
    let free = match choice.first_free {
        Some(day) => format!("Premier jour libre : {}.", long_date(day)),
        None => "Aucun jour libre à proposer.".into(),
    };
    format!("{} : {}. {free}", single(&choice.item), choice.blocker)
}

pub fn conflict(conflict: &Conflict) -> String {
    let limit = match conflict.limit.revisions() {
        0 => "jour indisponible".into(),
        limit => format!("plafond de {limit}"),
    };
    let day = capitalized(&long_date(conflict.date));
    format!(
        "{day} : {limit}{}",
        excess(conflict.excess, conflict.preparations > 0)
    )
}

/// Charge d'un jour avant et après la proposition.
pub fn day_plan(plan: &DayPlan) -> String {
    let limit = match plan.limit.map(|limit| limit.revisions()) {
        None => "sans limite".into(),
        Some(0) => "jour indisponible".into(),
        Some(limit) => format!("plafond de {limit}"),
    };
    let room = match plan.room() {
        None => "",
        Some(0) => ", aucune place restante",
        Some(1) => ", 1 place restante",
        Some(count) => &format!(", {count} places restantes"),
    };
    let day = capitalized(&long_date(plan.date));
    let before = amount(plan.before, plan.preparations);
    let after = match plan.preparations {
        0 => plan.after.to_string(),
        preparations => amount(plan.after, preparations),
    };
    format!("{day} : {before} avant, {after} après, {limit}{room}.")
}

/// Pourquoi la suite est celle-là.
pub fn reason(finished: &Finished) -> String {
    let threshold = finished.attempt.step.threshold().percent();
    match finished.reason {
        Reason::Learned => "Apprentissage initial fait : premier rappel le lendemain.".into(),
        Reason::Forgotten => "À 0\u{a0}%, la reprise repart de J1 dès le lendemain.".into(),
        Reason::BelowThreshold => {
            format!("Sous le seuil de {threshold}\u{a0}% : même palier le lendemain.")
        }
        Reason::Recovering => "Reprise en cours : palier suivant le lendemain.".into(),
        Reason::Passed => {
            let adapted = finished.adjustment;
            let adapted = adapted.is_some_and(|a| (a.percent, a.window) != (100, 0));
            let interval = if adapted {
                "à un intervalle adapté à tes résultats et à tes autres J"
            } else {
                "à son intervalle"
            };
            format!("Seuil de {threshold}\u{a0}% atteint : palier suivant {interval}.")
        }
        Reason::Finished => "Dernier palier validé : ce J est fini.".into(),
    }
}

pub fn next_review(today: NaiveDate, next: Option<NextReview>) -> String {
    match next {
        Some(next) => {
            let (step, due) = (step(next.step), day_from(today, next.due));
            format!("Prochaine échéance : {step}, {due}.")
        }
        None => "Aucune autre échéance pour ce cours.".into(),
    }
}

pub fn exam_kind(kind: ExamKind) -> &'static str {
    match kind {
        ExamKind::Test => "Contrôle",
        ExamKind::Quiz => "Interrogation",
        ExamKind::Oral => "Oral",
        ExamKind::Homework => "Devoir maison",
        ExamKind::Mock => "Examen blanc",
        ExamKind::Exam => "Examen",
        ExamKind::Other => "Autre évaluation",
    }
}

pub const EXAM_KINDS: [ExamKind; 7] = [
    ExamKind::Test,
    ExamKind::Quiz,
    ExamKind::Oral,
    ExamKind::Homework,
    ExamKind::Mock,
    ExamKind::Exam,
    ExamKind::Other,
];

/// « Contrôle de Maths : Fractions, Aires »
pub fn exam(exam: &Exam, subject: &str, chapters: &[&str]) -> String {
    let kind = exam_kind(exam.details.kind);
    let cancelled = match exam.details.state {
        ExamState::Cancelled => " · annulé",
        ExamState::Planned => "",
    };
    format!("{kind} · {subject} : {}{cancelled}", chapters.join(", "))
}

/// Où en est une préparation acceptée.
pub fn preparation_state(preparation: &Preparation, today: NaiveDate) -> String {
    let planned = long_date(preparation.date);
    match (preparation.done, preparation.day(today)) {
        (Some(done), _) => format!("faite le {}", long_date(done)),
        (None, Some(day)) if day == preparation.date => format!("à faire le {planned}"),
        (None, Some(_)) => format!("à faire aujourd’hui, prévue le {planned}"),
        (None, None) => format!("non faite, prévue le {planned}"),
    }
}

/// Les J du chapitre prévus le même jour, qui font seuls avancer leur cycle.
fn advancing(steps: &[Step]) -> String {
    let steps = steps.iter().map(|step| {
        format!(
            " Le {} prévu ce jour reste à faire : lui seul fait avancer son cycle.",
            self::step(*step)
        )
    });
    steps.collect()
}

/// Une préparation du jour.
pub fn preparation(found: &DayPreparation) -> String {
    let scheduled = &found.scheduled;
    let preparation = &scheduled.preparation;
    let done = if preparation.done.is_some() {
        "Faite : préparation"
    } else {
        "Préparation"
    };
    format!(
        "{done} · {} · {} · contrôle du {}.{}",
        scheduled.subject_name,
        scheduled.chapter_title,
        short_date(preparation.exam_date),
        advancing(&found.advancing)
    )
}

/// La même, sans le chapitre ni « Préparation », affichés à part.
pub fn preparation_detail(found: &DayPreparation) -> String {
    let scheduled = &found.scheduled;
    let done = match scheduled.preparation.done {
        Some(_) => " · faite",
        None => "",
    };
    format!(
        "{} · contrôle du {}{done}.{}",
        scheduled.subject_name,
        short_date(scheduled.preparation.exam_date),
        advancing(&found.advancing)
    )
}

/// Ce qui décide du nombre de préparations d'un chapitre.
pub fn need(plan: &ChapterPlan) -> String {
    let wanted = plan.need.wanted();
    let mut text = format!("{wanted} préparation{} voulue{}", s(wanted), s(wanted));
    let difficult = plan.need.difficult.count;
    if difficult > 0 {
        let many = s(difficult as usize);
        text += &format!(", {difficult} notion{many} difficile{many}");
    }
    let fragile = plan.need.fragile.count;
    if fragile > 0 {
        text += &format!(", {fragile}\u{a0}J sous son seuil");
    }
    if plan.done > 0 {
        text += &format!(", {} déjà faite{}", plan.done, s(plan.done));
    }
    text + "."
}

pub fn slot(slot: &Slot) -> String {
    let kept = if slot.kept.is_some() {
        "déjà acceptée, inchangée"
    } else {
        "nouvelle"
    };
    let steps: Vec<_> = slot.advancing.iter().map(|(_, step)| *step).collect();
    format!(
        "Préparation le {}, {kept}.{}",
        long_date(slot.date),
        advancing(&steps)
    )
}

fn s(count: usize) -> &'static str {
    if count > 1 { "s" } else { "" }
}

/// Ce que la date choisie pour un J contredit.
pub fn move_conflict(conflict: &reschedule::Conflict) -> String {
    use reschedule::Conflict;
    match *conflict {
        Conflict::Unavailable => "Ce jour est indisponible.".into(),
        Conflict::OverLimit {
            planned,
            preparations,
            limit,
        } => format!(
            "Avec ce J, {} ce jour, pour un plafond de {limit}.",
            amount(planned, preparations)
        ),
        Conflict::Exam(date) => format!(
            "La révision n’aurait plus lieu avant le contrôle du {}.",
            long_date(date)
        ),
        Conflict::Deadline(date) => format!(
            "La révision n’aurait plus lieu avant la date « à savoir pour le » : {}.",
            long_date(date)
        ),
    }
}

/// D'où vient la date actuelle d'un J déplacé. Revenu à la date de Memora, il ne se dit
/// pas reporté d'un jour au même.
pub fn postponed(moved: &Postponement) -> String {
    let (date, engine) = (long_date(moved.date), long_date(moved.engine));
    let by = match moved.origin {
        Origin::Manual => "Date que tu as choisie",
        Origin::Redistribution => "Date issue d’une répartition que tu as acceptée",
    };
    if moved.date == moved.engine {
        format!("{by} : {date}, celle que Memora avait prévue.")
    } else {
        format!("{by} : {date}. Memora avait prévu le {engine}.")
    }
}

/// Des centièmes en clair : « 15 », « 14,5 », « 14,33 ».
pub fn decimal(hundredths: u32) -> String {
    let (units, rest) = (hundredths / 100, hundredths % 100);
    match rest {
        0 => units.to_string(),
        rest if rest % 10 == 0 => format!("{units},{}", rest / 10),
        rest => format!("{units},{rest:02}"),
    }
}

pub fn on_twenty(value: OnTwenty) -> String {
    format!("{} sur 20", decimal(value.hundredths()))
}

/// Ce qui est connu d'un contrôle au-delà de sa date. Vide si rien n'est saisi ; une absence
/// ne porte aucun nombre.
pub fn exam_marks(details: &ExamDetails) -> String {
    let teacher = details.teacher.iter().map(|t| format!("enseignant : {t}"));
    let scale = details.scale.map(|s| decimal(s.hundredths()));
    let outcome = match details.outcome {
        Some(Outcome::Score(points)) => scale
            .as_ref()
            .map(|scale| format!("note : {} sur {scale}", decimal(points))),
        Some(Outcome::Absent) => Some("absence : aucune note".into()),
        Some(Outcome::NotGraded) => Some("rendu sans note".into()),
        None => None,
    };
    let scored = matches!(details.outcome, Some(Outcome::Score(_)));
    let scale = scale.filter(|_| !scored).map(|s| format!("barème : {s}"));
    let coefficient = details.coefficient;
    let coefficient = coefficient.map(|c| format!("coefficient {}", decimal(c.hundredths())));
    let parts: Vec<_> = teacher
        .chain(scale)
        .chain(coefficient)
        .chain(outcome)
        .collect();
    match parts.is_empty() {
        true => String::new(),
        false => sentence(&parts.join(" · ")),
    }
}

/// Une séance passée : palier, score déclaré et seuil appliqué. Un J0 est un apprentissage,
/// qui ne se réussit ni ne s'échoue.
pub fn attempt(attempt: &Attempt) -> String {
    let score = attempt.score.percent();
    let step_name = step(attempt.step);
    if attempt.step.is_learning() {
        return format!("{step_name} : {score}\u{a0}%, apprentissage");
    }
    let threshold = attempt.step.threshold().percent();
    let verdict = if attempt.passed() {
        "réussi"
    } else {
        "sous le seuil"
    };
    format!("{step_name} : {score}\u{a0}% pour un seuil de {threshold}\u{a0}%, {verdict}")
}

/// « 1 sur 2 (50 %) ». Sans rien à mesurer, aucun pourcentage et surtout pas zéro.
pub fn ratio(ratio: Ratio) -> String {
    match ratio.percent() {
        Some(percent) => format!("{} sur {} ({percent}\u{a0}%)", ratio.count, ratio.total),
        None => "pas encore de mesure".into(),
    }
}

pub fn mean_score(score: Option<u8>) -> String {
    match score {
        Some(score) => format!("{score}\u{a0}%"),
        None => "pas encore de score".into(),
    }
}

/// Distingue les noms répétés par leur rang, pour que deux boutons ne se confondent pas.
pub fn distinct(names: Vec<String>) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let names = names.into_iter().map(|name| {
        let rank = seen.entry(name.clone()).or_default();
        *rank += 1;
        match *rank {
            1 => name,
            rank => format!("{name} ({rank})"),
        }
    });
    names.collect()
}

/// Règles de calcul des moyennes, telles que le cœur les applique (#21).
pub const AVERAGE_RULES: [&str; 6] = [
    "Moyenne d’une matière : ses notes ramenées sur 20, pondérées par leur coefficient.",
    "Moyenne générale : les moyennes des matières notées sur la durée, pondérées par le \
     coefficient actuel de la matière.",
    "Une note sans coefficient est laissée de côté.",
    "Une absence ou un devoir rendu sans note ne comptent pas, et ne valent jamais zéro.",
    "Arrondi au centième, le demi vers le haut, sur le résultat seulement.",
    "Les durées de un, trois et douze mois glissent : elles ne suivent ni le mois civil, ni le \
     trimestre, ni l’année scolaire. Chaque point est la moyenne des notes de la durée jusqu’à \
     ce jour.",
];

pub fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    format!("{}{}", first.unwrap_or_default(), letters.as_str())
}

/// Une phrase commence par une majuscule et finit par un point.
pub fn sentence(text: &str) -> String {
    let end = if text.ends_with('.') { "" } else { "." };
    format!("{}{end}", capitalized(text))
}

/// Texte à trous avant révélation. En toutes lettres : un lecteur d'écran peut taire des
/// points.
pub fn pieces(pieces: &[Piece]) -> String {
    let pieces = pieces.iter().map(|piece| match piece {
        Piece::Text(text) => text.as_str(),
        Piece::Gap => "[trou]",
    });
    pieces.collect()
}

/// Début d'un texte, sur une ligne, pour nommer un bouton.
pub fn excerpt(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(60) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

/// Une carte ou une fiche, sans rien de ce qu'une carte cache.
pub fn support(face: &Face) -> String {
    match face {
        Face::Card { front } => format!("Carte : {}", excerpt(front)),
        Face::Cloze { pieces: parts } => format!("Texte à trous : {}", excerpt(&pieces(parts))),
        Face::Sheet { title, .. } => format!("Fiche : {}", excerpt(title)),
    }
}

/// La même, en deux temps pour un bouton large : son texte, puis sa sorte.
pub fn support_lines(face: &Face) -> (String, &'static str) {
    match face {
        Face::Card { front } => (excerpt(front), "Carte"),
        Face::Cloze { pieces: parts } => (excerpt(&pieces(parts)), "Texte à trous"),
        Face::Sheet { title, .. } => (excerpt(title), "Fiche"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_read_as_french() {
        let date = |d: &str| d.parse::<NaiveDate>().unwrap();
        let today = date("2026-12-31");
        for (day, text) in [
            ("2026-12-31", "aujourd’hui, jeudi 31 décembre 2026"),
            ("2027-01-01", "demain, vendredi 1er janvier 2027"),
            ("2027-08-01", "dans 213\u{a0}jours, dimanche 1er août 2027"),
        ] {
            assert_eq!(day_from(today, date(day)), text);
        }
        assert_eq!(short_date(date("2027-01-02")), "02/01/2027");
        assert_eq!(days(1), "1\u{a0}jour");
    }
}
