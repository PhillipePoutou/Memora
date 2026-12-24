//! Lecture et recréation d'un profil entier.
//!
//! Une archive est d'abord chargée dans une base neuve et provisoire : les
//! contraintes du schéma, les migrations suivantes et les lecteurs habituels la
//! jugent. Seul un contenu entièrement relu passe ensuite dans la vraie base.
//!
//! Tout passe ligne à ligne : la mémoire ne grandit pas avec les images.
use super::{
    Result, Store, StoreError, courses::step, migrations, profiles::PREFERENCE_KEYS, sync::relabel,
};
use crate::{
    domain::{
        backup::{
            self, Broken, Cell, Duplicate, Head, Item, Manifest, NotExported, OnDuplicate,
            Oversized, PARTS, PictureWeight, Pictures, Preview, Refusal, Summary, Tally,
        },
        course::{ChapterId, CourseId},
        cycle::CycleId,
        document::DocumentId,
        exam::ExamId,
        profile::{ProfileId, ProfileSummary},
        review::ReviewId,
        sheet::{Picture, cited_pictures},
        subject::{SubjectId, name_key},
        support::SupportId,
        timetable::SlotId,
    },
    usecases::{
        backup::{Backups, Failure, Restore, Source},
        capacity::Capacities,
        courses::Courses,
        engine::Engine,
        exams::Exams,
        history::Histories,
        preparations::Preparations,
        profiles::Profiles,
        redistribution::Redistributions,
        reminders::Reminders,
        review::Reviews,
        subjects::Subjects,
        supports::Supports,
        timetable::Timetables,
    },
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OptionalExtension, Statement, params_from_iter, types::Value};
use std::{
    collections::{HashMap, HashSet},
    io::{self, BufRead, BufReader, BufWriter, SeekFrom, Write},
};

/// Au-delà, un compteur ne vient pas de l'application, et le suivant finirait par
/// ne plus s'exporter.
const MAX_VERSION: i64 = 1_000_000_000;

#[derive(Clone, Copy)]
struct Spec {
    name: &'static str,
    /// Tout ce qui est exporté, hors propriétaire. Une colonne ajoutée par une
    /// migration n'y entre que par décision : aucun secret ne part par défaut.
    columns: &'static str,
    /// Table à `rowid`, dont l'ordre de création départage des listes.
    ordered: bool,
}

const fn table(name: &'static str, columns: &'static str) -> Spec {
    Spec {
        name,
        columns,
        ordered: true,
    }
}

const fn keyed(name: &'static str, columns: &'static str) -> Spec {
    Spec {
        name,
        columns,
        ordered: false,
    }
}

/// Forme des archives écrites au schéma donné. Une migration ajoute son numéro :
/// à côté du précédent si elle ne change ni table ni colonne, sinon avec une
/// liste neuve. Une liste livrée ne se modifie plus, les archives en dépendent.
fn shape(schema: i64) -> Option<&'static [Spec]> {
    match schema {
        15 => Some(SCHEMA_15),
        16 => Some(SCHEMA_16),
        17 => Some(SCHEMA_17),
        // Le schéma 19 n'ajoute que le rattachement à un compte, qui reste sur l'appareil.
        18 | 19 => Some(SCHEMA_18),
        20 => Some(SCHEMA_20),
        // Le schéma 22 n'ajoute que les brouillons de cours, qui restent sur l'appareil.
        21 | 22 => Some(SCHEMA_21),
        // Le schéma 24 n'ajoute que les copies corrigées, le 25 que les sujets blancs, le 26 que
        // les brouillons de supports, et le 27 que le rangement des exemples par enseignant et
        // année, le 28 que les suites d'une suppression de profil. Ils restent sur l'appareil
        // aussi.
        23..=28 => Some(SCHEMA_23),
        _ => None,
    }
}

/// Dans l'ordre où les clés étrangères permettent de les recréer. `active_profile`
/// décrit l'appareil, pas l'élève. `account_links` non plus n'est pas exportée : une
/// copie restaurée n'est rattachée à aucun compte.
const SCHEMA_15: &[Spec] = &[
    table(
        "profiles",
        "name version created_utc establishment time_zone",
    ),
    keyed(
        "profile_programs",
        "revision kind level track course since_utc",
    ),
    keyed("profile_program_items", "revision position label"),
    keyed("profile_preferences", "key value"),
    table(
        "subjects",
        "id version created_utc name color icon teacher coefficient difficulty",
    ),
    keyed("capacity_versions", "version"),
    keyed("weekly_limits", "weekday revisions"),
    keyed("leave_days", "day"),
    table(
        "chapters",
        "id subject_id version created_utc title description",
    ),
    table(
        "courses",
        "id chapter_id version created_utc title description day deadline",
    ),
    table(
        "notions",
        "id course_id version created_utc position title difficult",
    ),
    table(
        "cycles",
        "id chapter_id course_id notion_id start_day state version created_utc rule_version \
         step lost_step due_day",
    ),
    table("course_requests", "request_key course_id cycle_id"),
    table(
        "review_moves",
        "cycle_id cycle_version created_utc origin from_day to_day",
    ),
    table(
        "exams",
        "id subject_id version created_utc source kind day state teacher out_of coefficient \
         outcome score",
    ),
    table("exam_chapters", "exam_id chapter_id"),
    table(
        "cycle_results",
        "id cycle_id cycle_version created_utc day rule_version step threshold score due_day",
    ),
    table(
        "interval_adjustments",
        "cycle_id cycle_version observed percent window_days days",
    ),
    table(
        "reviews",
        "id cycle_id cycle_version version created_utc score request_key reason next_step \
         next_lost next_due",
    ),
    table("review_items", "review_id notion_id position title checked"),
    table("week_references", "monday letter"),
    table(
        "timetable_slots",
        "id subject_id version created_utc source weekday start_minute end_minute week \
         first_day last_day place",
    ),
    table(
        "timetable_exceptions",
        "slot_id day kind moved_day start_minute end_minute place",
    ),
    table("decks", "id subject_id version created_utc name"),
    table("supports", "id subject_id deck_id kind version created_utc"),
    table(
        "support_versions",
        "support_id version created_utc front back gaps",
    ),
    table("support_links", "support_id chapter_id course_id notion_id"),
];

/// Fiches en blocs (#48).
const SCHEMA_16: &[Spec] = &[
    table(
        "profiles",
        "name version created_utc establishment time_zone",
    ),
    keyed(
        "profile_programs",
        "revision kind level track course since_utc",
    ),
    keyed("profile_program_items", "revision position label"),
    keyed("profile_preferences", "key value"),
    table(
        "subjects",
        "id version created_utc name color icon teacher coefficient difficulty",
    ),
    keyed("capacity_versions", "version"),
    keyed("weekly_limits", "weekday revisions"),
    keyed("leave_days", "day"),
    table(
        "chapters",
        "id subject_id version created_utc title description",
    ),
    table(
        "courses",
        "id chapter_id version created_utc title description day deadline",
    ),
    table(
        "notions",
        "id course_id version created_utc position title difficult",
    ),
    table(
        "cycles",
        "id chapter_id course_id notion_id start_day state version created_utc rule_version \
         step lost_step due_day",
    ),
    table("course_requests", "request_key course_id cycle_id"),
    table(
        "review_moves",
        "cycle_id cycle_version created_utc origin from_day to_day",
    ),
    table(
        "exams",
        "id subject_id version created_utc source kind day state teacher out_of coefficient \
         outcome score",
    ),
    table("exam_chapters", "exam_id chapter_id"),
    table(
        "cycle_results",
        "id cycle_id cycle_version created_utc day rule_version step threshold score due_day",
    ),
    table(
        "interval_adjustments",
        "cycle_id cycle_version observed percent window_days days",
    ),
    table(
        "reviews",
        "id cycle_id cycle_version version created_utc score request_key reason next_step \
         next_lost next_due",
    ),
    table("review_items", "review_id notion_id position title checked"),
    table("week_references", "monday letter"),
    table(
        "timetable_slots",
        "id subject_id version created_utc source weekday start_minute end_minute week \
         first_day last_day place",
    ),
    table(
        "timetable_exceptions",
        "slot_id day kind moved_day start_minute end_minute place",
    ),
    table("decks", "id subject_id version created_utc name"),
    table("supports", "id subject_id deck_id kind version created_utc"),
    table(
        "support_versions",
        "support_id version created_utc front back gaps blocks",
    ),
    table("support_parts", "support_id number data"),
    table("support_links", "support_id chapter_id course_id notion_id"),
];

/// Préparations des contrôles (#19), après tout le reste.
const SCHEMA_17: &[Spec] = &{
    let mut all = [table(
        "preparations",
        "id exam_id chapter_id created_utc day done_day",
    ); SCHEMA_16.len() + 1];
    let mut index = 0;
    while index < SCHEMA_16.len() {
        all[index] = SCHEMA_16[index];
        index += 1;
    }
    all
};

/// Préférences de rappel (#33). La file programmée sur un appareil n'est pas
/// enregistrée.
const SCHEMA_18: &[Spec] = &{
    let mut all = [keyed("reminder_settings", "kind enabled minute"); SCHEMA_17.len() + 1];
    let mut index = 0;
    while index < SCHEMA_17.len() {
        all[index] = SCHEMA_17[index];
        index += 1;
    }
    all
};

/// Documents (#28), emportés sur demande seulement. L'activation de l'analyse, ses tâches
/// et ses effacements restent sur l'appareil : une copie restaurée n'envoie rien.
const SCHEMA_20: &[Spec] = &{
    const ADDED: [Spec; 4] = [
        table("documents", "id version content_version created_utc title"),
        table(
            "document_pages",
            "id document_id position width height edit data",
        ),
        table(
            "document_texts",
            "document_id origin version document_version created_utc",
        ),
        table(
            "document_passages",
            "document_id origin position page_id certainty text",
        ),
    ];
    let mut all = [ADDED[0]; SCHEMA_18.len() + ADDED.len()];
    let mut index = 0;
    while index < all.len() {
        all[index] = if index < SCHEMA_18.len() {
            SCHEMA_18[index]
        } else {
            ADDED[index - SCHEMA_18.len()]
        };
        index += 1;
    }
    all
};

/// Correspondances de l'import scolaire (#27). L'accord, la connexion et l'attente
/// décrivent l'appareil : un profil restauré est déconnecté.
const SCHEMA_21: &[Spec] = &{
    let added = [
        table("schools", "id created_utc source last_success_utc"),
        keyed("school_subjects", "school_id remote subject_id"),
        keyed(
            "school_lessons",
            "school_id remote subject_id slot_id day start_minute end_minute place cancelled \
             imposed",
        ),
        keyed("school_slots", "school_id slot_id followed"),
        keyed(
            "school_grades",
            "school_id remote subject_id exam_id day out_of coefficient outcome score",
        ),
    ];
    let mut all = [added[0]; SCHEMA_20.len() + 5];
    let mut index = 0;
    while index < all.len() {
        all[index] = if index < SCHEMA_20.len() {
            SCHEMA_20[index]
        } else {
            added[index - SCHEMA_20.len()]
        };
        index += 1;
    }
    all
};

/// Résultats contradictoires d'un même J, en attente d'un choix, et liens entre les cycles
/// d'une même cible (#44). Les réglages et le journal de synchronisation restent sur
/// l'appareil, avec les choix déjà faits.
const SCHEMA_23: &[Spec] = &{
    let mut all = [table("cycle_disputes", "id cycle_id content"); SCHEMA_21.len() + 2];
    all[SCHEMA_21.len() + 1] = keyed("cycle_links", "cycle_id previous_id joined");
    let mut index = 0;
    while index < SCHEMA_21.len() {
        all[index] = SCHEMA_21[index];
        index += 1;
    }
    all
};

/// Tables que l'élève choisit d'emporter ou non.
fn is_document(spec: &Spec) -> bool {
    spec.name.starts_with("document")
}

/// Liens que les clés étrangères ne suffisent pas à garantir. Chaque requête ne
/// rend une ligne que si la règle est rompue.
const BROKEN_LINKS: &[&str] = &[
    // Une évaluation et ses chapitres sont de la même matière.
    "SELECT 1 FROM exam_chapters l
     JOIN exams e ON e.profile_id = l.profile_id AND e.id = l.exam_id
     JOIN chapters h ON h.profile_id = l.profile_id AND h.id = l.chapter_id
     WHERE h.subject_id <> e.subject_id",
    // Un support ne se lie que dans sa matière.
    "SELECT 1 FROM support_links l
     JOIN supports s ON s.profile_id = l.profile_id AND s.id = l.support_id
     LEFT JOIN notions n ON n.profile_id = l.profile_id AND n.id = l.notion_id
     LEFT JOIN courses c ON c.profile_id = l.profile_id
         AND c.id = coalesce(l.course_id, n.course_id)
     JOIN chapters h ON h.profile_id = l.profile_id
         AND h.id = coalesce(l.chapter_id, c.chapter_id)
     WHERE h.subject_id <> s.subject_id",
    // La rédaction courante d'un support existe, et aucune ne la dépasse.
    "SELECT 1 FROM supports s
     WHERE s.version IS NOT (SELECT max(v.version) FROM support_versions v
         WHERE v.profile_id = s.profile_id AND v.support_id = s.id)",
    // Blocs et images n'appartiennent qu'aux fiches (#48).
    "SELECT 1 FROM support_versions v
     JOIN supports s ON s.profile_id = v.profile_id AND s.id = v.support_id
     WHERE v.blocks IS NOT NULL AND s.kind <> 'sheet'",
    "SELECT 1 FROM support_parts p
     JOIN supports s ON s.profile_id = p.profile_id AND s.id = p.support_id
     WHERE s.kind <> 'sheet'",
    // Une version de cycle déjà prise bloquerait la séance suivante.
    "SELECT 1 FROM cycle_results r
     JOIN cycles y ON y.profile_id = r.profile_id AND y.id = r.cycle_id
     WHERE r.cycle_version >= y.version",
    "SELECT 1 FROM reviews r
     JOIN cycles y ON y.profile_id = r.profile_id AND y.id = r.cycle_id
     WHERE r.cycle_version > y.version
         OR (r.request_key IS NOT NULL AND r.cycle_version = y.version)",
    // La checklist d'une séance porte des notions de la cible de son cycle.
    "SELECT 1 FROM review_items i
     JOIN reviews r ON r.profile_id = i.profile_id AND r.id = i.review_id
     JOIN cycles y ON y.profile_id = r.profile_id AND y.id = r.cycle_id
     JOIN notions n ON n.profile_id = i.profile_id AND n.id = i.notion_id
     JOIN courses c ON c.profile_id = n.profile_id AND c.id = n.course_id
     WHERE coalesce(y.notion_id <> n.id, y.course_id <> c.id, y.chapter_id <> c.chapter_id)",
    // Une saisie rapide a ouvert le cycle du cours qu'elle a créé.
    "SELECT 1 FROM course_requests q
     JOIN cycles y ON y.profile_id = q.profile_id AND y.id = q.cycle_id
     WHERE y.course_id IS NOT q.course_id",
    // Un déplacement ouvre une version : au-delà, il bloquerait le suivant.
    "SELECT 1 FROM review_moves m
     JOIN cycles y ON y.profile_id = m.profile_id AND y.id = m.cycle_id
     WHERE m.cycle_version >= y.version",
    // La checklist n'est prise qu'à la confirmation du score.
    "SELECT 1 FROM review_items i
     JOIN reviews r ON r.profile_id = i.profile_id AND r.id = i.review_id
     WHERE r.score IS NULL",
    // Une séance terminée a son résultat.
    "SELECT 1 FROM reviews r
     WHERE r.request_key IS NOT NULL AND NOT EXISTS(SELECT 1 FROM cycle_results c
         WHERE c.profile_id = r.profile_id AND c.cycle_id = r.cycle_id
             AND c.cycle_version = r.cycle_version)",
    // Un contrôle annulé n'a aucune préparation. Celles à faire précèdent leur
    // contrôle, qui attend encore son résultat, et portent sur un de ses chapitres.
    "SELECT 1 FROM preparations p
     JOIN exams e ON e.profile_id = p.profile_id AND e.id = p.exam_id
     WHERE e.state = 'cancelled' OR (p.done_day IS NULL AND (
         e.outcome IS NOT NULL OR p.day >= e.day OR NOT EXISTS(
             SELECT 1 FROM exam_chapters l WHERE l.profile_id = p.profile_id
                 AND l.exam_id = p.exam_id AND l.chapter_id = p.chapter_id)))",
    // Un texte ne peut pas venir d'un état du document encore à venir.
    "SELECT 1 FROM document_texts t
     JOIN documents d ON d.profile_id = t.profile_id AND d.id = t.document_id
     WHERE t.document_version > d.content_version",
];

/// Colonnes qui désignent un objet.
fn is_identifier(column: &str) -> bool {
    column == "id" || column.ends_with("_id")
}

/// Forme des identifiants que la base génère.
fn is_generated(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Ce qui interrompt une lecture ou une écriture d'archive.
enum Stop {
    Store(StoreError),
    Broken(Broken),
    /// À l'export seulement : un texte est à raccourcir.
    TooLong(Oversized),
}

impl From<StoreError> for Stop {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<rusqlite::Error> for Stop {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(error.into())
    }
}

impl From<Broken> for Stop {
    fn from(broken: Broken) -> Self {
        Self::Broken(broken)
    }
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        Self::Broken(refusal.into())
    }
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        Self::Broken(error.into())
    }
}

/// Sépare le refus de l'archive, qui est une réponse, de la panne.
fn answer<T>(
    result: std::result::Result<T, Stop>,
) -> std::result::Result<std::result::Result<T, Refusal>, Failure<StoreError>> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(Stop::Broken(Broken::Refused(refusal))) => Ok(Err(refusal)),
        Err(Stop::Broken(Broken::File(kind))) => Err(Failure::File(kind)),
        Err(Stop::Store(error)) => Err(Failure::Storage(error)),
        // La lecture ne le produit pas : une ligne trop longue y est refusée.
        Err(Stop::TooLong(_)) => Ok(Err(Refusal::TooLarge)),
    }
}

fn names(spec: &Spec) -> Vec<String> {
    spec.columns.split_whitespace().map(str::to_owned).collect()
}

/// Lecture d'une table pour un profil. Les tables ordonnées se parcourent dans leur
/// ordre, sans index : un tri garderait toutes les images en mémoire.
fn select(spec: &Spec) -> String {
    let key = if spec.name == "profiles" {
        "id"
    } else {
        "profile_id"
    };
    let (scan, order) = if spec.ordered {
        (" NOT INDEXED", " ORDER BY rowid")
    } else {
        ("", "")
    };
    let columns = names(spec).join(", ");
    format!(
        "SELECT {columns} FROM {}{scan} WHERE {key} = ?{order}",
        spec.name
    )
}

/// Passe à `each` les lignes d'un profil, une à une, colonnes dans l'ordre de la
/// forme.
fn each_row(
    db: &Connection,
    spec: &Spec,
    owner: &str,
    mut each: impl FnMut(Vec<Cell>) -> std::result::Result<(), Stop>,
) -> std::result::Result<(), Stop> {
    let columns = names(spec);
    let mut statement = db.prepare(&select(spec))?;
    let mut rows = statement.query([owner])?;
    while let Some(row) = rows.next()? {
        let cells = (0..columns.len())
            .map(|index| match row.get::<_, Value>(index)? {
                Value::Null => Ok(Cell::Null),
                Value::Integer(n) => Ok(Cell::Integer(n)),
                Value::Text(text) => Ok(Cell::Text(text)),
                _ => Err(StoreError::Unreadable("valeur à exporter")),
            })
            .collect::<Result<Vec<_>>>()?;
        let ignored = spec.name == "profile_preferences"
            && !matches!(&cells[0], Cell::Text(key) if PREFERENCE_KEYS.contains(&&**key));
        if !ignored {
            each(cells)?;
        }
    }
    Ok(())
}

/// Requête d'ajout au nom d'un propriétaire. Les noms viennent des formes, jamais
/// de l'archive sans y avoir été retrouvés.
fn insert<'db>(
    db: &'db Connection,
    table: &str,
    columns: &[String],
) -> rusqlite::Result<Statement<'db>> {
    let key = if table == "profiles" {
        "id"
    } else {
        "profile_id"
    };
    db.prepare(&format!(
        "INSERT INTO {table}({key}, {}) VALUES (?{})",
        columns.join(", "),
        ", ?".repeat(columns.len())
    ))
}

fn add(statement: &mut Statement<'_>, owner: &str, row: Vec<Cell>) -> rusqlite::Result<()> {
    let owner = Value::Text(owner.to_owned());
    let values = row.into_iter().map(|cell| match cell {
        Cell::Null => Value::Null,
        Cell::Integer(n) => Value::Integer(n),
        Cell::Text(text) => Value::Text(text),
    });
    statement.execute(params_from_iter(std::iter::once(owner).chain(values)))?;
    Ok(())
}

/// Forme enregistrée de la vignette qui remplace une image.
fn absent() -> String {
    STANDARD.encode(Picture::absent().bytes())
}

/// Images que citent les fiches telles qu'elles sont aujourd'hui, par fiche et
/// numéro, une fois par emplacement. Les autres sont celles que l'élève a
/// retirées.
fn current_pictures(db: &Connection, owner: &str) -> Result<HashMap<(String, i64), usize>> {
    let mut sheets = db.prepare(
        "SELECT v.support_id, v.blocks FROM supports s
         JOIN support_versions v ON v.profile_id = s.profile_id AND v.support_id = s.id
             AND v.version = s.version
         WHERE s.profile_id = ? AND v.blocks IS NOT NULL",
    )?;
    let mut part = db.prepare(
        "SELECT data FROM support_parts
         WHERE profile_id = ? AND support_id = ? AND number = ?",
    )?;
    let mut rows = sheets.query([owner])?;
    // Un compte par image, et non une entrée par citation.
    let mut cited = HashMap::new();
    while let Some(row) = rows.next()? {
        let (support, blocks): (String, String) = (row.get(0)?, row.get(1)?);
        let mut failure = None;
        let numbers = cited_pictures(&blocks, &mut |number| {
            part.query_row(rusqlite::params![owner, support, number], |r| r.get(0))
                .optional()
                .unwrap_or_else(|error| {
                    failure = Some(error);
                    None
                })
        });
        if let Some(error) = failure {
            return Err(error.into());
        }
        for number in numbers {
            *cited.entry((support.clone(), number)).or_default() += 1;
        }
    }
    Ok(cited)
}

/// Poids des images courantes, chacune une fois, et nombre d'emplacements qui
/// montrent une vignette à la place.
fn census(db: &Connection, owner: &str) -> Result<(PictureWeight, usize)> {
    let absent = absent();
    let mut length = db.prepare(
        "SELECT length(data), data = ?4 FROM support_parts
         WHERE profile_id = ?1 AND support_id = ?2 AND number = ?3",
    )?;
    let (mut weight, mut missing) = (PictureWeight::default(), 0);
    // Une image citée des centaines de fois n'est mesurée qu'une fois.
    for ((support, number), citations) in current_pictures(db, owner)? {
        let found: Option<(u64, bool)> = length
            .query_row(rusqlite::params![owner, support, number, absent], |r| {
                Ok((r.get::<_, i64>(0)?.unsigned_abs(), r.get(1)?))
            })
            .optional()?;
        match found {
            Some((_, true)) => missing += citations,
            Some((bytes, false)) => {
                weight.count += 1;
                weight.bytes += bytes;
            }
            None => {}
        }
    }
    Ok((weight, missing))
}

/// Documents, et place de leurs pages.
fn document_census(db: &Connection, owner: &str) -> Result<PictureWeight> {
    let (count, bytes): (i64, i64) = db.query_row(
        "SELECT (SELECT count(*) FROM documents WHERE profile_id = ?1),
                (SELECT coalesce(sum(length(data)), 0) FROM document_pages WHERE profile_id = ?1)",
        [owner],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(PictureWeight {
        count: usize::try_from(count).unwrap_or_default(),
        bytes: bytes.unsigned_abs(),
    })
}

/// Nomme l'élément d'une ligne trop longue, pour que l'élève le retrouve.
fn oversized(db: &Connection, spec: &Spec, row: &[Cell]) -> Result<Oversized> {
    let text = |column: &str| match names(spec).iter().position(|c| c == column) {
        Some(at) => match &row[at] {
            Cell::Text(text) => text.as_str(),
            _ => "",
        },
        None => "",
    };
    let (item, label) = match spec.name {
        "profiles" => (Item::Profile, text("name")),
        "profile_program_items" => (Item::Profile, text("label")),
        "subjects" => (Item::Subject, text("name")),
        "chapters" => (Item::Chapter, text("title")),
        "courses" => (Item::Course, text("title")),
        "notions" | "review_items" => (Item::Notion, text("title")),
        "exams" => (Item::Exam, text("day")),
        "timetable_slots" => (Item::Lesson, text("first_day")),
        "timetable_exceptions" => (Item::Lesson, text("day")),
        "decks" => (Item::Deck, text("name")),
        "support_versions" => {
            // Le recto d'aujourd'hui, même si c'est une ancienne rédaction.
            let (kind, front): (String, String) = db.query_row(
                "SELECT s.kind, substr(v.front, 1, 40) FROM supports s
                 JOIN support_versions v ON v.profile_id = s.profile_id
                     AND v.support_id = s.id AND v.version = s.version
                 WHERE s.id = ?",
                [text("support_id")],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let item = if kind == "sheet" {
                Item::Sheet
            } else {
                Item::Card
            };
            return Ok(Oversized { item, label: front });
        }
        _ => (Item::Other, ""),
    };
    Ok(Oversized {
        item,
        label: label.chars().take(40).collect(),
    })
}

/// Écrit le profil en deux passes sur la même lecture : le manifeste, qui précède
/// les données, demande leurs tailles et leurs sommes. `false` s'il n'existe pas.
fn write_archive(
    db: &Connection,
    owner: &str,
    now_utc: i64,
    pictures: Pictures,
    out: &mut dyn Write,
) -> std::result::Result<bool, Stop> {
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
        [owner],
        |r| r.get(0),
    )?;
    if !exists {
        return Ok(false);
    }
    let schema = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let kept = match pictures {
        Pictures::Included | Pictures::WithDocuments => current_pictures(db, owner)?
            .into_keys()
            .collect::<HashSet<_>>(),
        Pictures::Omitted => HashSet::new(),
    };
    let left = |spec: &Spec| is_document(spec) && pictures != Pictures::WithDocuments;
    let absent = absent();
    // Images non emportées remplacées ; un bloc inconnu, du JSON, reste entier.
    let carried = |spec: &Spec, mut row: Vec<Cell>| {
        if spec.name == PARTS
            && let [Cell::Text(support), Cell::Integer(number), Cell::Text(data)] = &mut row[..]
            && !data.starts_with('{')
            && !kept.contains(&(support.clone(), *number))
        {
            data.clone_from(&absent);
        }
        match backup::record(spec.name, &row) {
            // Seule une ligne trop longue est refusée ainsi.
            Err(Refusal::TooLarge) => Err(Stop::TooLong(oversized(db, spec, &row)?)),
            other => Ok(other?),
        }
    };
    let mut tallies = Vec::new();
    for spec in current()? {
        let mut tally = Tally::new(spec.name, names(spec));
        if !left(spec) {
            each_row(db, spec, owner, |row| {
                tally.add(&carried(spec, row)?);
                Ok(())
            })?;
        }
        tallies.push(tally);
    }
    let header = backup::header(schema, now_utc, tallies)?;
    let mut out = BufWriter::new(out);
    out.write_all(&header)?;
    for spec in current()?.iter().filter(|spec| !left(spec)) {
        each_row(db, spec, owner, |row| {
            Ok(out.write_all(carried(spec, row)?.as_bytes())?)
        })?;
    }
    out.flush()?;
    Ok(true)
}

/// Forme que cette version écrit.
fn current() -> Result<&'static [Spec]> {
    shape(migrations::LATEST).ok_or(StoreError::UnsupportedSchema(migrations::LATEST))
}

/// Une panne de l'appareil reste une erreur : seul le reste accuse l'archive.
fn refused<T>(error: StoreError) -> Result<std::result::Result<T, Refusal>> {
    use rusqlite::ErrorCode::{
        CannotOpen, DiskFull, OutOfMemory, PermissionDenied, ReadOnly, SystemIoFailure,
    };
    match &error {
        StoreError::Sqlite(rusqlite::Error::SqliteFailure(cause, _))
            if matches!(
                cause.code,
                CannotOpen | DiskFull | OutOfMemory | PermissionDenied | ReadOnly | SystemIoFailure
            ) =>
        {
            Err(error)
        }
        _ => Ok(Err(Refusal::Inconsistent)),
    }
}

/// Archive chargée et vérifiée, à jour du schéma courant.
struct Staged {
    store: Store,
    owner: ProfileId,
    name: String,
    created_utc: i64,
    bytes: u64,
}

/// Lit tout le fichier, et refuse ce qui est abîmé avant d'en rien charger. La
/// forme annoncée est jugée d'abord : seules les lignes d'une table connue sont
/// lues.
fn verify(input: &mut impl BufRead) -> std::result::Result<Manifest, Stop> {
    let manifest = backup::manifest(input)?;
    let Some(specs) = shape(manifest.schema) else {
        return Err(Refusal::UnknownVersion.into());
    };
    if !expected_shape(&manifest, specs) {
        return Err(Refusal::Inconsistent.into());
    }
    for head in &manifest.tables {
        backup::section(input, head, |_| Ok::<_, Broken>(()))?;
    }
    backup::end(input)?;
    Ok(manifest)
}

/// Ajoute les lignes d'une table à la base provisoire, au nom de `owner`.
fn load_table(
    db: &Connection,
    input: &mut impl BufRead,
    head: &Head,
    owner: &str,
) -> std::result::Result<(), Stop> {
    let mut statement = insert(db, &head.name, &head.columns)?;
    backup::section(input, head, |row| {
        if !generated(&head.columns, &row) {
            return Err(Stop::from(Refusal::Inconsistent));
        }
        Ok(add(&mut statement, owner, row)?)
    })
}

impl Staged {
    fn load(input: &mut dyn Source) -> std::result::Result<Self, Stop> {
        let bytes = input.seek(SeekFrom::End(0))?;
        input.rewind()?;
        let manifest = verify(&mut BufReader::new(&mut *input))?;
        // Base sur disque que SQLite efface à sa fermeture : la mémoire ne
        // grandit pas avec les images.
        let mut db = Connection::open("")?;
        db.pragma_update(None, "foreign_keys", true)?;
        migrations::run_first(&mut db, manifest.schema as usize)?;
        // Le profil ne vient jamais de l'archive.
        let owner = new_id(&db)?;
        input.rewind()?;
        let mut input = BufReader::new(input);
        let filled = (|| -> std::result::Result<(), Stop> {
            // Les noms vérifiés sont les seuls à entrer dans les requêtes : un
            // fichier changé entre les deux lectures est refusé.
            if backup::manifest(&mut input)? != manifest {
                return Err(Refusal::Corrupted.into());
            }
            let tx = db.unchecked_transaction()?;
            for head in &manifest.tables {
                load_table(&tx, &mut input, head, &owner)?;
            }
            tx.commit()?;
            Ok(migrations::run(&mut db)?)
        })();
        match filled {
            Err(Stop::Store(error)) => return Err(rejected(error)),
            other => other?,
        }
        let store = Store(db);
        let owner = ProfileId::new(owner);
        match check(&store, &owner) {
            Ok(Some(name)) => Ok(Self {
                store,
                owner,
                name,
                created_utc: manifest.created_utc,
                bytes,
            }),
            Ok(None) => Err(Refusal::Inconsistent.into()),
            Err(error) => Err(rejected(error)),
        }
    }

    fn summary(&self) -> Result<Summary> {
        let db = &self.store.0;
        let count = |table: &str| -> Result<usize> {
            let query = format!("SELECT count(*) FROM {table}");
            let count: i64 = db.query_row(&query, [], |r| r.get(0))?;
            Ok(usize::try_from(count).unwrap_or_default())
        };
        let (pictures, absent_pictures) = census(db, self.owner.as_str())?;
        Ok(Summary {
            profile_name: self.name.clone(),
            created_utc: self.created_utc,
            bytes: self.bytes,
            subjects: count("subjects")?,
            chapters: count("chapters")?,
            courses: count("courses")?,
            cycles: count("cycles")?,
            results: count("cycle_results")?,
            exams: count("exams")?,
            supports: count("supports")?,
            pictures,
            absent_pictures,
            documents: document_census(db, self.owner.as_str())?,
        })
    }

    /// Passe à `each` chaque valeur d'une colonne `id`, avec sa table.
    fn identifiers(&self, mut each: impl FnMut(&str, &str) -> Result<()>) -> Result<()> {
        for spec in current()? {
            if spec.columns.split_whitespace().any(|column| column == "id") {
                let mut statement = self.store.0.prepare(&format!(
                    "SELECT id FROM {} WHERE id IS NOT NULL",
                    spec.name
                ))?;
                let mut rows = statement.query([])?;
                while let Some(row) = rows.next()? {
                    each(spec.name, &row.get::<_, String>(0)?)?;
                }
            }
        }
        Ok(())
    }
}

/// Identifiants bien formés.
fn generated(columns: &[String], row: &[Cell]) -> bool {
    columns.iter().zip(row).all(|(column, cell)| {
        !is_identifier(column)
            || match cell {
                Cell::Null => true,
                Cell::Text(id) => is_generated(id),
                Cell::Integer(_) => false,
            }
    })
}

/// Une panne reste une panne ; le reste accuse l'archive.
fn rejected(error: StoreError) -> Stop {
    match refused::<()>(error) {
        Ok(_) => Refusal::Inconsistent.into(),
        Err(error) => error.into(),
    }
}

/// Exactement les tables et colonnes de son schéma, et un seul profil.
fn expected_shape(manifest: &Manifest, specs: &[Spec]) -> bool {
    let mut seen = HashSet::new();
    let known = manifest.tables.iter().all(|table| {
        let Some(spec) = specs.iter().find(|spec| spec.name == table.name) else {
            return false;
        };
        let allowed: Vec<&str> = spec.columns.split_whitespace().collect();
        let mut columns = HashSet::new();
        seen.insert(spec.name)
            && table
                .columns
                .iter()
                .all(|c| allowed.contains(&c.as_str()) && columns.insert(c.as_str()))
            && columns.len() == allowed.len()
            && (spec.name != "profiles" || table.rows == 1)
    });
    known && seen.len() == specs.len()
}

/// SQLite accepte un texte dans une colonne entière : des colonnes que personne
/// ne relit aussitôt garderaient la valeur.
fn mistyped(db: &Connection) -> Result<bool> {
    for spec in current()? {
        for column in spec.columns.split_whitespace() {
            let query = format!(
                "SELECT EXISTS(SELECT 1 FROM {0} WHERE typeof({column}) NOT IN ('null',
                     (SELECT lower(type) FROM pragma_table_info('{0}') WHERE name = '{column}')))",
                spec.name
            );
            if db.query_row(&query, [], |r| r.get(0))? {
                return Ok(true);
            }
            if matches!(
                column,
                "version"
                    | "cycle_version"
                    | "content_version"
                    | "document_version"
                    | "revision"
                    | "position"
                    | "number"
            ) {
                let query = format!(
                    "SELECT EXISTS(SELECT 1 FROM {} WHERE {column} > {MAX_VERSION})",
                    spec.name
                );
                if db.query_row(&query, [], |r| r.get(0))? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// Vérifie les liens, puis relit tout ce que l'application lira. Rend le nom du
/// profil, ou rien si une règle est rompue.
fn check(store: &Store, owner: &ProfileId) -> Result<Option<String>> {
    for query in BROKEN_LINKS {
        if store
            .0
            .query_row(query, [], |_| Ok(()))
            .optional()?
            .is_some()
        {
            return Ok(None);
        }
    }
    if mistyped(&store.0)? {
        return Ok(None);
    }
    let ids = |table: &str| -> Result<Vec<String>> {
        let mut statement = store.0.prepare(&format!("SELECT id FROM {table}"))?;
        let rows = statement.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    };
    let Some(profile) = store.load(owner)? else {
        return Ok(None);
    };
    store.program_history(owner)?;
    store.load_capacity(owner)?;
    store.load_reminders(owner)?;
    store.load_weeks(owner)?;
    store.list_slots(owner)?;
    store.list_subjects(owner)?;
    store.list_decks(owner, None)?;
    for id in ids("subjects")? {
        store.load_history(owner, &SubjectId::new(id), None)?;
    }
    for id in ids("chapters")? {
        store.load_chapter(owner, &ChapterId::new(id))?;
    }
    for id in ids("courses")? {
        let id = CourseId::new(id);
        store.load_course(owner, &id)?;
        store.list_notions(owner, &id)?;
    }
    for id in ids("cycles")? {
        let id = CycleId::new(id);
        store.load_cycle(owner, &id)?;
        store.list_attempts(owner, &id)?;
        store.list_moves(owner, &id)?;
    }
    // La suite d'une séance n'est relue qu'au rejeu de sa validation.
    let mut decided = store.0.prepare(
        "SELECT y.rule_version, r.next_step, r.next_lost FROM reviews r
         JOIN cycles y ON y.profile_id = r.profile_id AND y.id = r.cycle_id",
    )?;
    let mut rows = decided.query([])?;
    while let Some(row) = rows.next()? {
        let rules = row.get(0)?;
        for column in [1, 2] {
            if let Some(day) = row.get(column)? {
                step(rules, day)?;
            }
        }
    }
    for id in ids("reviews")? {
        store.load_review(owner, &ReviewId::new(id))?;
    }
    for id in ids("exams")? {
        let id = ExamId::new(id);
        store.load_exam(owner, &id)?;
        store.list_preparations(owner, &id)?;
    }
    for id in ids("timetable_slots")? {
        store.load_slot(owner, &SlotId::new(id))?;
    }
    store.check_schools(owner)?;
    for id in ids("supports")? {
        let id = SupportId::new(id);
        store.check_support(owner, &id)?;
        store.check_sheet(owner, &id)?;
    }
    for id in ids("documents")? {
        store.check_document(owner, &DocumentId::new(id))?;
    }
    store.check_disputes(owner)?;
    Ok(Some(profile.details.name))
}

fn new_id(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?)
}

/// Profils de même nom ou possédant déjà des objets de l'archive.
fn duplicates(db: &Connection, staged: &Staged) -> Result<Vec<Duplicate>> {
    let mut shared: HashMap<String, usize> = HashMap::new();
    staged.identifiers(|table, id| {
        let owner: Option<String> = db
            .prepare_cached(&format!("SELECT profile_id FROM {table} WHERE id = ?"))?
            .query_row([id], |r| r.get(0))
            .optional()?;
        if let Some(owner) = owner {
            *shared.entry(owner).or_default() += 1;
        }
        Ok(())
    })?;
    let name = name_key(&staged.name);
    let mut statement = db.prepare("SELECT id, name FROM profiles ORDER BY created_utc, rowid")?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let existing: String = row.get(1)?;
        let same_name = name_key(&existing) == name;
        let shared = shared.get(&id).copied().unwrap_or(0);
        if same_name || shared > 0 {
            found.push(Duplicate {
                profile: ProfileId::new(id),
                name: existing,
                same_name,
                shared,
            });
        }
    }
    Ok(found)
}

/// Recopie le profil vérifié sous un nouveau propriétaire. Avec `renumber`, chaque
/// objet reçoit un nouvel identifiant, reporté sur ses liens.
fn copy(
    db: &Connection,
    staged: &Staged,
    owner: &str,
    renumber: bool,
) -> std::result::Result<(), Stop> {
    let mut renamed = HashMap::new();
    if renumber {
        staged.identifiers(|_, id| {
            renamed.insert(id.to_owned(), new_id(db)?);
            Ok(())
        })?;
    }
    for spec in current()? {
        let columns = names(spec);
        let mut statement = insert(db, spec.name, &columns)?;
        each_row(&staged.store.0, spec, staged.owner.as_str(), |mut row| {
            for (column, cell) in columns.iter().zip(&mut row) {
                if let Cell::Text(id) = cell
                    && is_identifier(column)
                    && let Some(new) = renamed.get(id)
                {
                    id.clone_from(new);
                }
            }
            if renumber
                && spec.name == "cycle_disputes"
                && let Some(Cell::Text(line)) = row.last_mut()
            {
                *line = relabel(line, &renamed)?;
            }
            Ok(add(&mut statement, owner, row)?)
        })?;
    }
    Ok(())
}

impl Store {
    /// Ajoute le profil vérifié à la base, sauf doublons à montrer d'abord.
    fn adopt(&self, staged: Staged, choice: OnDuplicate) -> std::result::Result<Restore, Stop> {
        // Recherche des doublons et écriture sous le même verrou.
        let tx = self.writing()?;
        let found = duplicates(&tx, &staged)?;
        if !found.is_empty() && choice == OnDuplicate::Refuse {
            return Ok(Restore::Duplicates(Box::new(Preview {
                summary: staged.summary()?,
                duplicates: found,
            })));
        }
        let owner = new_id(&tx)?;
        let renumber = found.iter().any(|duplicate| duplicate.shared > 0);
        copy(&tx, &staged, &owner, renumber)?;
        tx.commit()?;
        Ok(Restore::Done(ProfileSummary {
            id: ProfileId::new(owner),
            name: staged.name,
        }))
    }
}

impl Backups for Store {
    type Error = StoreError;

    fn picture_weight(&self, owner: &ProfileId) -> Result<Option<PictureWeight>> {
        let tx = self.reading()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
            [owner.as_str()],
            |r| r.get(0),
        )?;
        if !exists {
            return Ok(None);
        }
        Ok(Some(census(&tx, owner.as_str())?.0))
    }

    fn document_weight(&self, owner: &ProfileId) -> Result<Option<PictureWeight>> {
        let tx = self.reading()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
            [owner.as_str()],
            |r| r.get(0),
        )?;
        if !exists {
            return Ok(None);
        }
        document_census(&tx, owner.as_str()).map(Some)
    }

    fn export_profile(
        &self,
        owner: &ProfileId,
        now_utc: i64,
        pictures: Pictures,
        out: &mut dyn Write,
    ) -> std::result::Result<Option<std::result::Result<(), NotExported>>, Failure<StoreError>>
    {
        let written = (|| {
            let tx = self.reading()?;
            write_archive(&tx, owner.as_str(), now_utc, pictures, out)
        })();
        let written = match written {
            Err(Stop::TooLong(cause)) => return Ok(Some(Err(NotExported::TooLong(cause)))),
            other => answer(other)?,
        };
        Ok(match written {
            Ok(true) => Some(Ok(())),
            Ok(false) => None,
            Err(refusal) => Some(Err(NotExported::Refused(refusal))),
        })
    }

    fn check_archive(
        &self,
        input: &mut dyn Source,
    ) -> std::result::Result<std::result::Result<Summary, Refusal>, Failure<StoreError>> {
        answer(Staged::load(input).and_then(|staged| Ok(staged.summary()?)))
    }

    fn inspect_archive(
        &self,
        input: &mut dyn Source,
    ) -> std::result::Result<std::result::Result<Preview, Refusal>, Failure<StoreError>> {
        answer(Staged::load(input).and_then(|staged| {
            let tx = self.reading()?;
            Ok(Preview {
                duplicates: duplicates(&tx, &staged)?,
                summary: staged.summary()?,
            })
        }))
    }

    fn restore_archive(
        &self,
        input: &mut dyn Source,
        choice: OnDuplicate,
    ) -> std::result::Result<Restore, Failure<StoreError>> {
        let restored = Staged::load(input).and_then(|staged| self.adopt(staged, choice));
        Ok(answer(restored)?.unwrap_or_else(Restore::Refused))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque schéma livré a sa forme, égale à ses tables et colonnes. Une table ou
    /// une colonne ajoutée doit être exportée, ou exclue ici par son nom : sinon
    /// elle se perdrait sans bruit.
    #[test]
    fn every_schema_since_the_first_archive_has_its_exact_shape() {
        // Aucune version publiée n'a écrit d'archive avant ce schéma.
        for schema in 15..=migrations::LATEST {
            let mut db = Connection::open_in_memory().unwrap();
            migrations::run_first(&mut db, schema as usize).unwrap();
            let names = |sql: &str, value: &str| -> Vec<String> {
                let mut statement = db.prepare(sql).unwrap();
                let rows = statement.query_map([value], |r| r.get(0)).unwrap();
                rows.map(|name| name.unwrap()).collect()
            };
            let specs = shape(schema).expect("forme d'archive manquante");
            let mut tables = names(
                "SELECT name FROM sqlite_schema
                 WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name <> ?",
                "active_profile",
            );
            // Ce qui ne concerne que cet appareil et son compte, ou un profil supprimé (#130). L'analyse (#28) et les
            // brouillons de cours (#29) y restent aussi, comme les copies corrigées
            // (#30), les sujets blancs (#31) et les brouillons de supports (#32).
            tables.retain(|table| {
                ![
                    "account_links",
                    "settled_lines",
                    "course_drafts",
                    "profile_removals",
                    "orphan_erasures",
                ]
                .contains(&table.as_str())
                    && !table.starts_with("sync_")
                    && !table.starts_with("extraction")
                    && !table.starts_with("cop")
                    && !table.starts_with("mock_")
                    && !table.starts_with("format_")
                    && !table.starts_with("support_draft")
            });
            let mut listed: Vec<String> = specs.iter().map(|spec| spec.name.to_owned()).collect();
            tables.sort();
            listed.sort();
            assert_eq!(listed, tables);
            for spec in specs {
                let owner = if spec.name == "profiles" {
                    "id"
                } else {
                    "profile_id"
                };
                let mut columns = names(
                    &format!("SELECT name FROM pragma_table_info(?) WHERE name <> '{owner}'"),
                    spec.name,
                );
                let mut listed: Vec<String> =
                    spec.columns.split_whitespace().map(str::to_owned).collect();
                if spec.name == "schools" {
                    // État de l'appareil, jamais exporté.
                    listed.extend(["consent_utc", "connected", "retry_utc"].map(str::to_owned));
                }
                columns.sort();
                listed.sort();
                assert_eq!(listed, columns, "{}", spec.name);
            }
        }
    }

    #[test]
    fn no_table_is_sorted_in_memory_to_be_read() {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run(&mut db).unwrap();
        for spec in current().unwrap() {
            let query = format!("EXPLAIN QUERY PLAN {}", select(spec));
            let mut statement = db.prepare(&query).unwrap();
            let rows = statement
                .query_map(["a"], |r| r.get::<_, String>(3))
                .unwrap();
            let plan: Vec<String> = rows.map(|row| row.unwrap()).collect();
            assert!(
                !plan.iter().any(|step| step.contains("TEMP B-TREE")),
                "{plan:?}"
            );
        }
    }
}
