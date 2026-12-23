//! Libellés français des valeurs du cœur.
use crate::draft::{Medicine, Stage};
use chrono::{Datelike, NaiveDate};
use memora::domain::{
    engine::{Attempt, NextReview, Reason},
    planning::{Card, Entry, Mark},
    preferences::{CardSize, Theme},
    program::{CollegeGrade, LyceeGrade, LyceeTrack, MedicineStage, Program},
    subject::PALETTE,
};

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

pub fn long_date(date: NaiveDate) -> String {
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

/// De quoi reconnaître un J sans rien révéler du cours.
fn card(card: &Card) -> String {
    let course = card.course_date;
    let course = course.map(|date| format!(" · cours du {}", short_date(date)));
    format!(
        "{} · {}{}",
        card.subject_name,
        card.chapter_title,
        course.unwrap_or_default()
    )
}

pub fn entry(entry: &Entry) -> String {
    let detail = match entry.mark {
        Mark::Done { score } => format!(" · {}\u{a0}%", score.percent()),
        Mark::Late {
            due, days: late, ..
        } => {
            let (due, late) = (short_date(due), days(late));
            format!(" · prévu le {due}, en retard de {late}")
        }
        Mark::Planned { .. } => String::new(),
    };
    let recovering = match entry.mark {
        Mark::Late { recovering, .. } | Mark::Planned { recovering } => recovering,
        Mark::Done { .. } => false,
    };
    let recovering = if recovering { " · reprise" } else { "" };
    format!(
        "J{} · {}{detail}{recovering}",
        entry.step.day(),
        card(&entry.card)
    )
}

/// Pourquoi la suite est celle-là.
pub fn reason(reason: Reason, attempt: &Attempt) -> String {
    let threshold = attempt.step.threshold().percent();
    match reason {
        Reason::Learned => "Apprentissage initial fait : premier rappel le lendemain.".into(),
        Reason::Forgotten => "À 0\u{a0}%, la reprise repart de J1 dès le lendemain.".into(),
        Reason::BelowThreshold => {
            format!("Sous le seuil de {threshold}\u{a0}% : même palier le lendemain.")
        }
        Reason::Recovering => "Reprise en cours : palier suivant le lendemain.".into(),
        Reason::Passed => {
            format!("Seuil de {threshold}\u{a0}% atteint : palier suivant à son intervalle.")
        }
        Reason::Finished => "Dernier palier validé : ce J est fini.".into(),
    }
}

pub fn next_review(today: NaiveDate, next: Option<NextReview>) -> String {
    match next {
        Some(next) => {
            let (step, due) = (next.step.day(), day_from(today, next.due));
            format!("Prochaine échéance : J{step}, {due}.")
        }
        None => "Aucune autre échéance pour ce cours.".into(),
    }
}

/// Une phrase commence par une majuscule et finit par un point.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    let end = if text.ends_with('.') { "" } else { "." };
    format!("{}{}{end}", first.unwrap_or_default(), letters.as_str())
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
