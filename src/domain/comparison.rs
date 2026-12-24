//! Une vraie copie validée face au dernier sujet blanc (#49) : de quoi voir ce que le
//! prochain devrait changer. Rien ici ne modifie un sujet, un format ou un réglage, et rien
//! ne dit ce que sera le prochain contrôle.
use super::{
    document::DocumentId,
    exam::Scale,
    exam_format::{QuestionKind, Sample},
    marked_copy::{MarkedCopy, Total},
    mock_exam::{FilledCopy, Indicative, Level, MockExam, MockExamId},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair<T> {
    /// Dans la vraie copie.
    pub real: T,
    /// Dans le sujet blanc.
    pub mock: T,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub copy: DocumentId,
    pub mock: MockExamId,
    /// Types reconnus. Vide pour la copie si son texte n'en montre aucun.
    pub kinds: Pair<Vec<QuestionKind>>,
    pub questions: Pair<usize>,
    /// Barème de chaque question, dans l'ordre. Absent s'il reste à vérifier.
    pub points: Pair<Vec<Option<Scale>>>,
    /// Pour la copie, le barème de son évaluation. Absent s'il n'est pas renseigné.
    pub total: Pair<Option<Scale>>,
    pub minutes: Pair<Option<u32>>,
    /// Difficulté observée : part des points obtenus par l'élève, en pourcentage arrondi par
    /// défaut. Absente tant qu'un total reste à vérifier, ou si aucun sujet blanc rempli
    /// n'est corrigé.
    pub success: Pair<Option<u8>>,
    /// Difficulté demandée pour le sujet blanc.
    pub level: Level,
}

fn percent(points: u32, out_of: Scale) -> Option<u8> {
    let percent = u64::from(points) * 100 / u64::from(out_of.hundredths());
    u8::try_from(percent).ok()
}

impl Comparison {
    /// `sample` est lu du texte de la copie, `filled` la dernière copie corrigée du sujet.
    pub(crate) fn new(
        copy: &MarkedCopy,
        sample: Sample,
        mock: &MockExam,
        filled: Option<&FilledCopy>,
    ) -> Self {
        let asked = copy.current();
        let mut kinds: Vec<QuestionKind> = Vec::new();
        for kind in QuestionKind::ALL {
            if mock.questions.iter().any(|q| q.kind == kind) {
                kinds.push(kind);
            }
        }
        Self {
            copy: copy.document.clone(),
            mock: mock.id.clone(),
            kinds: Pair {
                real: sample.kinds,
                mock: kinds,
            },
            questions: Pair {
                real: asked.len(),
                mock: mock.questions.len(),
            },
            points: Pair {
                real: (asked.iter())
                    .map(|q| q.mark().map(|(_, scale)| scale))
                    .collect(),
                mock: mock.questions.iter().map(|q| Some(q.points)).collect(),
            },
            total: Pair {
                real: copy.exam.details.scale,
                mock: Some(mock.plan.total),
            },
            minutes: Pair {
                real: sample.minutes,
                mock: mock.plan.minutes,
            },
            success: Pair {
                real: match copy.total() {
                    Total::Certain { points, scale } => percent(points, scale),
                    Total::ToVerify => None,
                },
                mock: filled.and_then(|filled| match filled.total() {
                    Indicative::Complete { points, out_of } => percent(points, out_of),
                    Indicative::ToVerify(_) => None,
                }),
            },
            level: mock.plan.level,
        }
    }

    /// Types vus dans la copie, que le sujet blanc n'avait pas.
    pub fn missing_kinds(&self) -> Vec<QuestionKind> {
        let known = |kind: &QuestionKind| !self.kinds.mock.contains(kind);
        self.kinds.real.iter().copied().filter(known).collect()
    }

    /// Types du sujet blanc que la copie ne montre pas. Vide si aucun n'y est reconnu : rien
    /// ne dit alors qu'ils étaient de trop.
    pub fn unseen_kinds(&self) -> Vec<QuestionKind> {
        if self.kinds.real.is_empty() {
            return Vec::new();
        }
        let seen = |kind: &QuestionKind| !self.kinds.real.contains(kind);
        self.kinds.mock.iter().copied().filter(seen).collect()
    }
}
