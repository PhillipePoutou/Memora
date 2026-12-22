//! Libellés français des valeurs du cœur.
use crate::draft::{Medicine, Stage};
use memora::domain::{
    preferences::{CardSize, Theme},
    program::{CollegeGrade, LyceeGrade, LyceeTrack, MedicineStage, Program},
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

/// Une phrase commence par une majuscule et finit par un point.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    let end = if text.ends_with('.') { "" } else { "." };
    format!("{}{}{end}", first.unwrap_or_default(), letters.as_str())
}
