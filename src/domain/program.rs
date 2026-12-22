use super::profile::Invalid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollegeGrade {
    Sixieme,
    Cinquieme,
    Quatrieme,
    Troisieme,
}

impl CollegeGrade {
    pub const ALL: [Self; 4] = [
        Self::Sixieme,
        Self::Cinquieme,
        Self::Quatrieme,
        Self::Troisieme,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyceeGrade {
    Seconde,
    Premiere,
    Terminale,
}

impl LyceeGrade {
    pub const ALL: [Self; 3] = [Self::Seconde, Self::Premiere, Self::Terminale];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyceeTrack {
    Generale,
    Technologique,
    Professionnelle,
}

impl LyceeTrack {
    pub const ALL: [Self; 3] = [Self::Generale, Self::Technologique, Self::Professionnelle];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MedicineStage {
    Pass,
    Las,
    /// Année d'études, à partir de 1.
    Year(u8),
}

/// Niveau et filière déclarés, modifiables à tout moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    College(CollegeGrade),
    Lycee {
        grade: LyceeGrade,
        /// Absente tant que l'élève ne l'a pas précisée.
        track: Option<LyceeTrack>,
        specialties: Vec<String>,
    },
    Medicine(MedicineStage),
    Other {
        course: String,
        year: Option<String>,
        modules: Vec<String>,
    },
}

impl Program {
    pub(super) fn normalized(self) -> Result<Self, Invalid> {
        Ok(match self {
            Self::Medicine(MedicineStage::Year(0)) => return Err(Invalid::StudyYear),
            Self::Lycee {
                grade,
                track,
                specialties,
            } => Self::Lycee {
                grade,
                track,
                specialties: labels(specialties),
            },
            Self::Other {
                course,
                year,
                modules,
            } => Self::Other {
                course: text(&course).ok_or(Invalid::EmptyCourse)?,
                year: year.as_deref().and_then(text),
                modules: labels(modules),
            },
            other => other,
        })
    }
}

/// Texte sans espaces autour, ou rien s'il est vide.
pub(super) fn text(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Conserve l'ordre saisi, sans libellé vide ni répété.
fn labels(values: Vec<String>) -> Vec<String> {
    let mut kept = Vec::new();
    for label in values.iter().filter_map(|v| text(v)) {
        if !kept.contains(&label) {
            kept.push(label);
        }
    }
    kept
}
