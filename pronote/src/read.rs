//! Traduction des réponses vers le port scolaire. Tout ce qui vient du serveur est
//! borné et nettoyé. Un élément incompris est ignoré : pour le port, une absence
//! ne vaut jamais suppression. Une liste mal formée fait échouer la lecture.
//!
//! Les identifiants `N` de Pronote changent à chaque session. Les identifiants
//! rendus ici sont donc calculés à partir du contenu.
use crate::{
    Error,
    session::{Function, Link, Session},
};
use chrono::{Days, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use memora::school::{Grade, Lesson, Mark};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Semaines lues au plus en une fois, une requête chacune.
const MAX_WEEKS: i64 = 8;
const MAX_ROWS: usize = 1000;
const MAX_TEXT: usize = 120;

/// Matières rencontrées : identifiant calculé, puis libellé.
pub(crate) type Subjects = BTreeMap<String, String>;

const SUBJECT: i64 = 16;
const ROOM: i64 = 17;

/// `None` : l'emploi du temps n'est pas ouvert à l'élève.
pub(crate) fn lessons(
    link: &Link,
    session: &mut Session,
    subjects: &mut Subjects,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Option<Vec<Lesson>>, Error> {
    if !session.allows(Function::Timetable) {
        return Ok(None);
    }
    let first = day(&session.general["PremierLundi"]).ok_or(Error::Content)?;
    let from = from.max(first);
    let week = |day: NaiveDate| (day - first).num_days() / 7;
    let mut found: BTreeMap<String, (i64, Lesson)> = BTreeMap::new();
    if from <= to {
        for number in week(from)..=week(to).min(week(from) + MAX_WEEKS - 1) {
            let data = json!({
                "ressource": session.student,
                "Ressource": session.student,
                "avecAbsencesEleve": false,
                "avecConseilDeClasse": true,
                "estEDTPermanence": false,
                "avecAbsencesRessource": true,
                "avecDisponibilites": true,
                "avecInfosPrefsGrille": true,
                "NumeroSemaine": number + 1,
                "numeroSemaine": number + 1,
            });
            let page = session.call(link, Function::Timetable, Some(data))?;
            for row in rows(&page["ListeCours"])? {
                let Some(lesson) = lesson(row, &session.general, subjects) else {
                    continue;
                };
                if lesson.date < from.to_string() || lesson.date > to.to_string() {
                    continue;
                }
                // Variantes d'un même créneau : Pronote montre celle de plus haut rang.
                let rank = row["P"].as_i64().unwrap_or(0);
                match found.get(&lesson.external_id) {
                    Some((other, _)) if *other >= rank => {}
                    _ => {
                        found.insert(lesson.external_id.clone(), (rank, lesson));
                    }
                }
            }
        }
    }
    Ok(Some(settle_variants(found.into_values().collect())))
}

/// À la même heure, une autre matière de rang plus haut remplace le cours sans que
/// Pronote le dise annulé : on ne sait plus s'il a lieu.
fn settle_variants(found: Vec<(i64, Lesson)>) -> Vec<Lesson> {
    let mut highest: BTreeMap<(String, String), i64> = BTreeMap::new();
    let slot = |lesson: &Lesson| (lesson.date.clone(), lesson.start.clone());
    for (rank, lesson) in &found {
        let top = highest.entry(slot(lesson)).or_insert(*rank);
        *top = (*top).max(*rank);
    }
    found
        .into_iter()
        .map(|(rank, mut lesson)| {
            if lesson.cancelled == Some(false) && rank < highest[&slot(&lesson)] {
                lesson.cancelled = None;
            }
            lesson
        })
        .collect()
}

fn lesson(row: &Value, general: &Value, subjects: &mut Subjects) -> Option<Lesson> {
    let start = moment(&row["DateDuCours"])?;
    let end = match moment(&row["DateDuCoursFin"]) {
        Some(end) => end,
        None => start.date().and_time(end_from_grid(row, general)?),
    };
    if end <= start || end.date() != start.date() {
        return None;
    }
    let contents = rows(&row["ListeContenus"]).ok()?;
    let labels = |kind: i64| {
        contents
            .iter()
            .filter(move |c| c["G"] == kind)
            .filter_map(|c| text(&c["L"]))
    };
    let subject_id = labels(SUBJECT).next().and_then(|l| remember(l, subjects));
    let rooms: Vec<String> = labels(ROOM).collect();
    let hour = |at: NaiveDateTime| format!("{:02}:{:02}", at.hour(), at.minute());
    let date = start.date().to_string();
    Some(Lesson {
        external_id: format!(
            "{date}T{}|{}",
            hour(start),
            subject_id.as_deref().unwrap_or_default()
        ),
        subject_id,
        date,
        start: hour(start),
        end: hour(end),
        place: text(&Value::String(rooms.join(", "))),
        // Pronote n'écrit pas un champ faux.
        cancelled: match &row["estAnnule"] {
            Value::Null => Some(false),
            flag => flag.as_bool(),
        },
    })
}

/// Heure de fin d'après la grille, quand le cours n'en donne pas (`place2time`
/// de pronotepy). Sans grille exploitable, aucune durée n'est inventée.
fn end_from_grid(row: &Value, general: &Value) -> Option<NaiveTime> {
    let grid = rows(&general["ListeHeuresFin"]).ok()?;
    let slots = i64::try_from(grid.len()).ok().filter(|n| *n >= 2)? - 1;
    let duration = row["duree"].as_i64().filter(|n| (1..=slots).contains(n))?;
    let place = row["place"].as_i64().filter(|n| *n >= 0)?;
    let mut last = place % slots + duration - 1;
    if last > slots + 1 {
        last %= slots;
    }
    let label = grid.iter().find(|slot| slot["G"] == last)?["L"].as_str()?;
    let (hour, minute) = label.trim().split_once('h')?;
    NaiveTime::from_hms_opt(hour.parse().ok()?, minute.parse().ok()?, 0)
}

/// Notes de la période courante seulement. `None` : non publiées pour cet élève.
pub(crate) fn grades(
    link: &Link,
    session: &mut Session,
    subjects: &mut Subjects,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Option<Vec<Grade>>, Error> {
    if !session.allows(Function::LatestGrades) {
        return Ok(None);
    }
    let Some(period) = period(&session.general, &session.student, to)? else {
        return Ok(None);
    };
    let query = json!({"Periode": {"N": period["N"], "L": period["L"]}});
    let page = session.call(link, Function::LatestGrades, Some(query))?;
    let published = ["listeDevoirs", "listeServices", "moyGenerale"];
    if published.iter().all(|name| page.get(name).is_none()) {
        return Ok(None);
    }
    for service in rows(&page["listeServices"])? {
        if let Some(label) = text(&service["L"]) {
            remember(label, subjects);
        }
    }
    let mut ranks: BTreeMap<String, u32> = BTreeMap::new();
    let mut found = Vec::new();
    for row in rows(&page["listeDevoirs"])? {
        let Some(grade) = grade(row, subjects, &mut ranks) else {
            continue;
        };
        if (from.to_string()..=to.to_string()).contains(&grade.date) {
            found.push(grade);
        }
    }
    Ok(Some(found))
}

fn grade(row: &Value, subjects: &mut Subjects, ranks: &mut BTreeMap<String, u32>) -> Option<Grade> {
    let subject_id = remember(text(&unbox(&row["service"])["L"])?, subjects)?;
    let date = day(&row["date"])?.to_string();
    // Compté avant tout filtre : une note encore illisible garde son rang.
    let key = format!("{date}|{subject_id}");
    let rank = ranks.entry(key.clone()).or_default();
    *rank += 1;
    let external_id = format!("{key}|{rank}");
    let mark = match mark(unbox(&row["note"]).as_str()?)? {
        Written::Points(value) => Mark::Points {
            value,
            out_of: number(&row["bareme"]).filter(|n| (0.01..=1000.0).contains(n))?,
        },
        Written::Absent => Mark::Absent,
        Written::Other => Mark::NotGraded,
    };
    Some(Grade {
        external_id,
        subject_id: Some(subject_id),
        date,
        mark,
        coefficient: number(&row["coefficient"]),
        bonus: row["estBonus"] == true,
        optional: row["estFacultatif"] == true,
    })
}

enum Written {
    Points(f64),
    Absent,
    Other,
}

/// Une note vide n'est pas encore donnée. Parmi les mentions, seule l'absence est
/// distinguée : dispense ou inaptitude toucheraient à la santé.
fn mark(written: &str) -> Option<Written> {
    let written = written.trim();
    if written.is_empty() {
        return None;
    }
    if let Some(value) = decimal(written) {
        return Some(Written::Points(value));
    }
    // Un nombre incompris n'est pas une mention : l'ignorer plutôt que l'effacer.
    if written.starts_with(|c: char| c.is_ascii_digit() || "+-,.".contains(c)) {
        return None;
    }
    // `|1` et `|6` : absent, sans puis avec zéro (pronotepy).
    let absent = ["|1", "|6"].contains(&written) || written.to_lowercase().starts_with("abs");
    Some(if absent {
        Written::Absent
    } else {
        Written::Other
    })
}

/// Période par défaut de l'onglet, sinon celle qui contient `today` (la fin de
/// l'intervalle demandé), sinon la dernière commencée.
fn period<'a>(
    general: &'a Value,
    student: &Value,
    today: NaiveDate,
) -> Result<Option<&'a Value>, Error> {
    let periods: Vec<&Value> = rows(&general["ListePeriodes"])?
        .iter()
        .filter(|p| !p["N"].is_null())
        .collect();
    let usual = rows(&student["listeOngletsPourPeriodes"])?
        .iter()
        .find(|tab| tab["G"].as_i64() == Function::LatestGrades.tab())
        .map(|tab| &unbox(&tab["periodeParDefaut"])["N"])
        .filter(|id| !id.is_null());
    if let Some(period) = periods.iter().find(|p| Some(&p["N"]) == usual) {
        return Ok(Some(period));
    }
    let started = periods
        .into_iter()
        .filter_map(|p| Some((day(&p["dateDebut"])?, p)))
        .filter(|(start, _)| *start <= today);
    // L'année entière commence comme son premier trimestre : la plus courte d'abord.
    Ok(started
        .max_by_key(|(start, p)| {
            let end = day(&p["dateFin"]).unwrap_or(*start);
            (end >= today, *start, std::cmp::Reverse(end))
        })
        .map(|(_, period)| period))
}

/// Pronote range souvent une valeur dans `{"_T": …, "V": …}`.
fn unbox(value: &Value) -> &Value {
    value.get("V").unwrap_or(value)
}

/// Liste absente : vide. Autre chose qu'une liste, ou trop de lignes : incompris.
fn rows(value: &Value) -> Result<&[Value], Error> {
    match unbox(value) {
        Value::Null => Ok(&[]),
        Value::Array(rows) if rows.len() <= MAX_ROWS => Ok(rows),
        _ => Err(Error::Content),
    }
}

/// Heure de l'établissement, sans aucune conversion de fuseau.
fn moment(value: &Value) -> Option<NaiveDateTime> {
    let written = unbox(value).as_str()?;
    let at = NaiveDateTime::parse_from_str(written, "%d/%m/%Y %H:%M:%S").ok()?;
    is_school_year(at.date()).then_some(at)
}

fn day(value: &Value) -> Option<NaiveDate> {
    let written = unbox(value).as_str()?.split(' ').next()?;
    NaiveDate::parse_from_str(written, "%d/%m/%Y")
        .ok()
        .filter(|day| is_school_year(*day))
}

/// Écarte les dates absurdes, qui fausseraient les calculs et le format AAAA-MM-JJ.
fn is_school_year(day: NaiveDate) -> bool {
    NaiveDate::from_ymd_opt(2000, 1, 1)
        .is_some_and(|first| day >= first && day < first + Days::new(36_525))
}

fn number(value: &Value) -> Option<f64> {
    match unbox(value) {
        Value::String(written) => decimal(written.trim()),
        Value::Number(n) => decimal(&n.to_string()),
        _ => None,
    }
}

/// `12,5` ou `12.5`, sans signe ni exposant, jusqu'à 1 000.
fn decimal(written: &str) -> Option<f64> {
    let plain = written.len() <= 12
        && written.starts_with(|c: char| c.is_ascii_digit())
        && written
            .bytes()
            .all(|b| b.is_ascii_digit() || b",.".contains(&b));
    let value: f64 = plain.then(|| written.replace(',', ".").parse().ok())??;
    (value <= 1000.0).then_some(value)
}

/// Une ligne lisible et courte, sans caractère de contrôle ni d'inversion du sens
/// de lecture.
fn text(value: &Value) -> Option<String> {
    let kept: String = value
        .as_str()?
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2069}' | '\u{feff}')
        })
        .take(4 * MAX_TEXT)
        .collect();
    let line = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let line: String = line.nfc().take(MAX_TEXT).collect();
    let line = line.trim_end();
    (!line.is_empty()).then(|| line.to_owned())
}

/// Retient la matière et rend son identifiant : le libellé sans casse, accents ni
/// ponctuation.
fn remember(label: String, subjects: &mut Subjects) -> Option<String> {
    let plain: String = label
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let id = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if id.is_empty() {
        return None;
    }
    subjects.entry(id.clone()).or_insert(label);
    Some(id)
}
