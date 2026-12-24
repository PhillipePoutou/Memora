//! Photo du cahier (#29) : le brouillon de cours tiré du texte d'un document.
//!
//! Le texte lu est une donnée. Il est découpé en lignes par des règles fixes, et rien
//! de ce qu'il dit n'est exécuté : au pire, un titre ou une notion est à corriger.
use super::{
    course::{Chapter, ChapterDetails, Course, CourseDetails, NotionDetails},
    document::{Certainty, DocumentId, PageId, Passage, Untrusted},
    new_course::{ChapterChoice, NewCourse, RequestKey},
    subject::{Subject, SubjectId, name_key, spaced},
};
use chrono::NaiveDate;
use std::{collections::HashSet, fmt};
use unicode_segmentation::UnicodeSegmentation;

/// Un brouillon laissé sans changement aussi longtemps est effacé.
pub const LIFETIME_SECONDS: i64 = 30 * 24 * 3600;
/// Bornes de ce qui est proposé. Provisoires (docs/decisions.md).
pub const MAX_NOTIONS: usize = 30;
pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_SUMMARY_CHARS: usize = 500;
/// Lignes du début où chercher le nom d'une matière.
const SUBJECT_LINES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftNotion {
    pub details: NotionDetails,
    /// Tirée d'un passage lu avec un doute, à vérifier.
    pub doubtful: bool,
}

/// Ce que l'élève corrige. Il peut rester incomplet jusqu'à sa validation.
#[derive(Clone, PartialEq, Eq)]
pub struct DraftForm {
    pub subject: Option<SubjectId>,
    /// Lue dans un passage incertain.
    pub subject_doubtful: bool,
    pub chapter: ChapterChoice,
    pub chapter_doubtful: bool,
    /// Le résumé est la description du cours. La date est celle du J0.
    pub course: CourseDetails,
    pub summary_doubtful: bool,
    pub notions: Vec<DraftNotion>,
}

/// Le texte tiré d'une copie reste hors des mises au point.
impl fmt::Debug for DraftForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DraftForm")
            .field("subject", &self.subject)
            .field("notions", &self.notions.len())
            .finish_non_exhaustive()
    }
}

/// Passage incertain ou illisible du texte d'origine, à montrer à côté du brouillon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doubt {
    pub page: PageId,
    pub certainty: Certainty,
    pub text: Untrusted,
}

/// État du brouillon et du document tel que l'élève l'a vu, à joindre à la modification
/// ou à l'acceptation suivante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub(crate) key: RequestKey,
    pub(crate) version: i64,
    pub(crate) pages: i64,
    /// Texte à jour du document, vide sans lui.
    pub(crate) text: String,
}

/// Brouillon enregistré. Ni cours ni J tant qu'il n'est pas accepté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseDraft {
    pub document: DocumentId,
    pub version: i64,
    /// État vu, à rendre avec la suite.
    pub seen: Seen,
    /// Clé « Nouveau J » de ce brouillon : quoi qu'il arrive, il ne crée qu'un cours.
    pub key: RequestKey,
    pub updated_utc: i64,
    /// Pages ou texte changés depuis : le brouillon peut ne plus leur correspondre.
    pub outdated: bool,
    /// Le cours est créé. Le brouillon ne change plus.
    pub accepted: bool,
    pub form: DraftForm,
    pub doubts: Vec<Doubt>,
}

impl CourseDraft {
    /// Ce qui est remis au service « Nouveau J ».
    pub fn new_course(&self) -> NewCourse {
        NewCourse {
            key: self.key.clone(),
            subject: self.form.subject.clone(),
            chapter: self.form.chapter.clone(),
            course: self.form.course.clone(),
            notions: (self.form.notions.iter())
                .map(|notion| notion.details.clone())
                .collect(),
        }
    }
}

struct Line {
    text: String,
    doubtful: bool,
}

fn after<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let head = line.get(..word.len())?;
    let rest = &line[word.len()..];
    let whole = !rest.starts_with(char::is_alphabetic);
    (head.to_lowercase() == word && whole).then_some(rest)
}

/// Ce qui suit « Matière : » ou « Matiere : ».
fn subject_line(line: &str) -> Option<&str> {
    let rest = after(line, "matière").or_else(|| after(line, "matiere"))?;
    rest.trim_start().strip_prefix(':').map(str::trim)
}

/// Titre d'une ligne « Chapitre 3 : … ». Sans rien après le numéro, la ligne entière.
fn chapter_line(line: &str) -> Option<&str> {
    let rest = after(line, "chapitre").or_else(|| after(line, "chap."))?;
    let rest = rest.trim_start();
    // Un numéro est suivi d'autre chose qu'une lettre : « Vecteurs » n'en est pas un.
    let after_number =
        rest.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, 'I' | 'V' | 'X'));
    let rest = if after_number.starts_with(char::is_alphabetic) {
        rest
    } else {
        after_number
    };
    let title = rest.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—' | '.' | ')')
    });
    Some(if title.is_empty() { line } else { title })
}

/// Élément d'une liste : puce, ou numéro suivi d'un point ou d'une parenthèse.
fn bullet(line: &str) -> Option<&str> {
    let mark = ['-', '•', '*', '–', '—', '·', '▪', '→']
        .into_iter()
        .find_map(|mark| line.strip_prefix(mark));
    let numbered = || {
        let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = line.len() - rest.len();
        (1..=2)
            .contains(&digits)
            .then(|| rest.strip_prefix(['.', ')']))
            .flatten()
    };
    mark.or_else(numbered)
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map(str::trim)
}

/// Au plus `max` caractères, coupés entre deux mots si possible. Un caractère affiché
/// n'est jamais fendu, et ses accents empilés comptent dans la borne.
pub(crate) fn cut(text: &str, max: usize) -> String {
    let mut count = 0;
    let Some((end, _)) = text.grapheme_indices(true).find(|(_, grapheme)| {
        count += grapheme.chars().count();
        count > max
    }) else {
        return text.to_owned();
    };
    let kept = &text[..end];
    let kept = kept.rsplit_once(' ').map_or(kept, |(before, _)| before);
    kept.trim_end().to_owned()
}

/// Première proposition, à partir du texte d'un document et des matières du profil.
/// Rien n'est créé : une matière absente reste à choisir.
pub fn propose(passages: &[Passage], subjects: &[Subject], date: NaiveDate) -> DraftForm {
    let lines: Vec<Line> = (passages.iter())
        .filter(|passage| passage.certainty != Certainty::Illegible)
        .flat_map(|passage| {
            let doubtful = passage.certainty != Certainty::Sure;
            (passage.text.as_untrusted().lines()).map(move |line| Line {
                text: spaced(line.trim().trim_start_matches('#')),
                doubtful,
            })
        })
        .filter(|line| !Untrusted::new(&line.text).is_blank())
        .collect();

    let named = |name: &str| {
        let key = name_key(name);
        (subjects.iter()).find(|subject| name_key(&subject.details.name) == key)
    };
    let mut subject = None;
    let mut heading: Option<&Line> = None;
    let mut chapter: Option<(&str, bool)> = None;
    let mut prose: Vec<&Line> = Vec::new();
    let mut notions = Vec::new();
    let mut seen = HashSet::new();
    for (position, line) in lines.iter().enumerate() {
        let text = line.text.as_str();
        let header = position < SUBJECT_LINES;
        let labelled = subject_line(text);
        let found = match labelled {
            Some(name) => named(name),
            None if header => named(text),
            None => None,
        };
        // Loin de l'en-tête, « Matière : » peut parler d'autre chose : la ligne reste.
        if subject.is_none()
            && let Some(found) = found
        {
            subject = Some((found, line.doubtful));
        } else if labelled.is_some() && header {
        } else if chapter.is_none()
            && let Some(title) = chapter_line(text)
        {
            chapter = Some((title, line.doubtful));
        } else if let Some(item) = bullet(text) {
            let title = cut(item, MAX_TITLE_CHARS);
            if !title.is_empty() && notions.len() < MAX_NOTIONS && seen.insert(name_key(&title)) {
                notions.push(DraftNotion {
                    details: NotionDetails::new(title),
                    doubtful: line.doubtful,
                });
            }
        } else if heading.is_none()
            && prose.is_empty()
            && notions.is_empty()
            && text.graphemes(true).count() <= MAX_TITLE_CHARS
            && !text.ends_with(['.', '!', '?'])
        {
            heading = Some(line);
        } else {
            prose.push(line);
        }
    }
    // Une ligne « Chapitre » l'emporte : la première ligne fait alors partie du résumé.
    if chapter.is_some()
        && let Some(line) = heading.take()
    {
        prose.insert(0, line);
    }
    let (title, chapter_doubtful) = chapter
        .or_else(|| heading.map(|line| (line.text.as_str(), line.doubtful)))
        .unwrap_or(("", false));
    let joined: Vec<&str> = prose.iter().map(|line| line.text.as_str()).collect();
    let summary = cut(&joined.join(" "), MAX_SUMMARY_CHARS);
    let mut course = CourseDetails::new(date);
    course.description = (!summary.is_empty()).then_some(summary);
    DraftForm {
        subject: subject.map(|(subject, _)| subject.id.clone()),
        subject_doubtful: subject.is_some_and(|(_, doubtful)| doubtful),
        chapter: ChapterChoice::Titled(cut(title, MAX_TITLE_CHARS)),
        chapter_doubtful,
        course,
        summary_doubtful: prose.iter().any(|line| line.doubtful),
        notions,
    }
}

/// Cours de ces chapitres qui portent déjà le titre du brouillon, quelle que soit leur
/// date. `chapters` sont ceux de la matière choisie, avec leurs cours.
pub fn same_courses(
    chapter: &ChapterChoice,
    course: &CourseDetails,
    chapters: &[(Chapter, Vec<Course>)],
) -> Vec<Course> {
    let title = match chapter {
        ChapterChoice::Titled(title) => Some(title),
        ChapterChoice::Existing(id) => (chapters.iter())
            .find(|(chapter, _)| chapter.id == *id)
            .map(|(chapter, _)| &chapter.details.title),
    };
    let Some(title) = title else {
        return Vec::new();
    };
    let draft = ChapterDetails::new(title.as_str());
    let course = course.clone().normalized();
    let wanted = name_key(course.title_in(&draft));
    (chapters.iter())
        .flat_map(|(chapter, courses)| {
            (courses.iter())
                .filter(|other| name_key(other.details.title_in(&chapter.details)) == wanted)
                .cloned()
        })
        .collect()
}

/// Passages à montrer comme douteux.
pub fn doubts(passages: &[Passage]) -> Vec<Doubt> {
    (passages.iter())
        .filter(|passage| passage.certainty != Certainty::Sure)
        .map(|passage| Doubt {
            page: passage.page.clone(),
            certainty: passage.certainty,
            text: passage.text.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_sorted_by_their_shape_only() {
        for (line, title) in [
            ("Chapitre 3 : Les suites", Some("Les suites")),
            ("CHAP. IV - Les ions", Some("Les ions")),
            ("Chapitre Vecteurs", Some("Vecteurs")),
            ("Chapitre 2", Some("Chapitre 2")),
            ("Chapiteau", None),
        ] {
            assert_eq!(chapter_line(line), title, "{line}");
        }
        for (line, item) in [
            ("- Raison", Some("Raison")),
            ("12) Somme", Some("Somme")),
            ("2. Limite", Some("Limite")),
            ("-3 est négatif", None),
            ("2024. Une date", None),
            ("3,5 mètres", None),
        ] {
            assert_eq!(bullet(line), item, "{line}");
        }
        assert_eq!(subject_line("Matière : SVT"), Some("SVT"));
        assert_eq!(cut("un deux trois", 9), "un deux");
        assert_eq!(cut("été", 3), "été");
        assert_eq!(cut(&format!("a{}", "\u{301}".repeat(1000)), 200), "");
    }
}
