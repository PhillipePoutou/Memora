//! Lecture et recréation d'un profil entier.
//!
//! Une archive est d'abord chargée dans une base neuve en mémoire : les
//! contraintes du schéma, les migrations suivantes et les lecteurs habituels la
//! jugent. Seul un contenu entièrement relu passe ensuite dans la vraie base.
use super::{Result, Store, StoreError, courses::step, migrations, profiles::PREFERENCE_KEYS};
use crate::{
    domain::{
        backup::{Archive, Cell, Duplicate, Export, OnDuplicate, Preview, Refusal, Summary, Table},
        course::{ChapterId, CourseId},
        cycle::CycleId,
        exam::ExamId,
        profile::{ProfileId, ProfileSummary},
        review::ReviewId,
        subject::{SubjectId, name_key},
        support::SupportId,
        timetable::SlotId,
    },
    usecases::{
        backup::{Backups, Restore},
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
use rusqlite::{Connection, OptionalExtension, params_from_iter, types::Value};
use std::collections::{HashMap, HashSet};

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
        18 => Some(SCHEMA_18),
        _ => None,
    }
}

/// Dans l'ordre où les clés étrangères permettent de les recréer. `active_profile`
/// décrit l'appareil, pas l'élève.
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
];

/// Colonnes qui désignent un objet.
fn is_identifier(column: &str) -> bool {
    column == "id" || column.ends_with("_id")
}

/// Forme des identifiants que la base génère.
fn is_generated(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn read_table(db: &Connection, spec: &Spec, owner: &str) -> Result<Table> {
    let columns: Vec<String> = spec.columns.split_whitespace().map(str::to_owned).collect();
    let key = if spec.name == "profiles" {
        "id"
    } else {
        "profile_id"
    };
    let order = if spec.ordered { " ORDER BY rowid" } else { "" };
    let mut statement = db.prepare(&format!(
        "SELECT {} FROM {} WHERE {key} = ?{order}",
        columns.join(", "),
        spec.name
    ))?;
    let mut rows = statement.query([owner])?;
    let mut read = Vec::new();
    while let Some(row) = rows.next()? {
        let cells = (0..columns.len())
            .map(|index| match row.get::<_, Value>(index)? {
                Value::Null => Ok(Cell::Null),
                Value::Integer(n) => Ok(Cell::Integer(n)),
                Value::Text(text) => Ok(Cell::Text(text)),
                _ => Err(StoreError::Unreadable("valeur à exporter")),
            })
            .collect::<Result<Vec<_>>>()?;
        read.push(cells);
    }
    if spec.name == "profile_preferences" {
        read.retain(|row| matches!(&row[0], Cell::Text(key) if PREFERENCE_KEYS.contains(&&**key)));
    }
    Ok(Table {
        name: spec.name.to_owned(),
        columns,
        rows: read,
    })
}

/// Insère les lignes au nom de `owner`. Les noms viennent de `TABLES`, jamais de
/// l'archive sans y avoir été retrouvés.
fn insert_table(db: &Connection, table: &Table, owner: &str) -> rusqlite::Result<()> {
    let key = if table.name == "profiles" {
        "id"
    } else {
        "profile_id"
    };
    let mut statement = db.prepare(&format!(
        "INSERT INTO {}({key}, {}) VALUES (?{})",
        table.name,
        table.columns.join(", "),
        ", ?".repeat(table.columns.len())
    ))?;
    for row in &table.rows {
        let owner = Value::Text(owner.to_owned());
        let values = row.iter().map(|cell| match cell {
            Cell::Null => Value::Null,
            Cell::Integer(n) => Value::Integer(*n),
            Cell::Text(text) => Value::Text(text.clone()),
        });
        statement.execute(params_from_iter(std::iter::once(owner).chain(values)))?;
    }
    Ok(())
}

/// Forme que cette version écrit.
fn current() -> Result<&'static [Spec]> {
    shape(migrations::LATEST).ok_or(StoreError::UnsupportedSchema(migrations::LATEST))
}

/// Une panne de l'appareil reste une erreur : seul le reste accuse l'archive.
fn refused<T>(error: StoreError) -> Result<std::result::Result<T, Refusal>> {
    use rusqlite::ErrorCode::{DiskFull, OutOfMemory, SystemIoFailure};
    match &error {
        StoreError::Sqlite(rusqlite::Error::SqliteFailure(cause, _))
            if matches!(cause.code, DiskFull | OutOfMemory | SystemIoFailure) =>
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
}

impl Staged {
    fn load(bytes: &[u8]) -> Result<std::result::Result<Self, Refusal>> {
        let archive = match Archive::decode(bytes) {
            Ok(archive) => archive,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let Some(specs) = shape(archive.schema) else {
            return Ok(Err(Refusal::UnknownVersion));
        };
        if !expected_shape(&archive, specs) {
            return Ok(Err(Refusal::Inconsistent));
        }
        let mut db = Connection::open_in_memory()?;
        db.pragma_update(None, "foreign_keys", true)?;
        migrations::run_first(&mut db, archive.schema as usize)?;
        // Le profil ne vient jamais de l'archive.
        let owner = new_id(&db)?;
        let filled = (|| -> Result<()> {
            let tx = db.unchecked_transaction()?;
            for table in &archive.tables {
                insert_table(&tx, table, &owner)?;
            }
            Ok(tx.commit()?)
        })();
        if let Err(error) = filled.and_then(|()| migrations::run(&mut db)) {
            return refused(error);
        }
        let store = Store(db);
        let owner = ProfileId::new(owner);
        match check(&store, &owner) {
            Ok(Some(name)) => Ok(Ok(Self {
                store,
                owner,
                name,
                created_utc: archive.created_utc,
            })),
            Ok(None) => Ok(Err(Refusal::Inconsistent)),
            Err(error) => refused(error),
        }
    }

    fn tables(&self) -> Result<Vec<Table>> {
        current()?
            .iter()
            .map(|spec| read_table(&self.store.0, spec, self.owner.as_str()))
            .collect()
    }
}

/// Exactement les tables et colonnes de son schéma, un seul profil, identifiants
/// bien formés.
fn expected_shape(archive: &Archive, specs: &[Spec]) -> bool {
    let mut seen = HashSet::new();
    let known = archive.tables.iter().all(|table| {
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
            && (spec.name != "profiles" || table.rows.len() == 1)
            && table.rows.iter().all(|row| {
                table.columns.iter().zip(row).all(|(column, cell)| {
                    !is_identifier(column)
                        || match cell {
                            Cell::Null => true,
                            Cell::Text(id) => is_generated(id),
                            Cell::Integer(_) => false,
                        }
                })
            })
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
                "version" | "cycle_version" | "revision" | "position" | "number"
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
    for id in ids("supports")? {
        let id = SupportId::new(id);
        store.load_support(owner, &id)?;
        store.list_revisions(owner, &id)?;
        store.check_sheet(owner, &id)?;
    }
    Ok(Some(profile.details.name))
}

fn new_id(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?)
}

fn summary(name: &str, created_utc: i64, bytes: usize, tables: &[Table]) -> Summary {
    let count = |name: &str| {
        tables
            .iter()
            .find(|table| table.name == name)
            .map_or(0, |table| table.rows.len())
    };
    Summary {
        profile_name: name.to_owned(),
        created_utc,
        bytes,
        subjects: count("subjects"),
        chapters: count("chapters"),
        courses: count("courses"),
        cycles: count("cycles"),
        results: count("cycle_results"),
        exams: count("exams"),
        supports: count("supports"),
    }
}

/// Valeurs de la colonne `id`, avec leur table.
fn identifiers(tables: &[Table]) -> impl Iterator<Item = (&str, &str)> {
    tables.iter().flat_map(|table| {
        let column = table.columns.iter().position(|c| c == "id");
        table
            .rows
            .iter()
            .filter_map(move |row| match &row[column?] {
                Cell::Text(id) => Some((table.name.as_str(), id.as_str())),
                _ => None,
            })
    })
}

/// Profils de même nom ou possédant déjà des objets de l'archive.
fn duplicates(db: &Connection, name: &str, tables: &[Table]) -> Result<Vec<Duplicate>> {
    let mut shared: HashMap<String, usize> = HashMap::new();
    for (table, id) in identifiers(tables) {
        let owner: Option<String> = db
            .prepare_cached(&format!("SELECT profile_id FROM {table} WHERE id = ?"))?
            .query_row([id], |r| r.get(0))
            .optional()?;
        if let Some(owner) = owner {
            *shared.entry(owner).or_default() += 1;
        }
    }
    let mut statement = db.prepare("SELECT id, name FROM profiles ORDER BY created_utc, rowid")?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let existing: String = row.get(1)?;
        let same_name = name_key(&existing) == name_key(name);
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

/// Donne un nouvel identifiant à chaque objet, et le reporte sur ses liens.
fn renumber(db: &Connection, tables: &mut [Table]) -> Result<()> {
    let mut renamed = HashMap::new();
    for (_, id) in identifiers(tables) {
        renamed.insert(id.to_owned(), new_id(db)?);
    }
    for table in tables {
        for row in &mut table.rows {
            for (column, cell) in table.columns.iter().zip(row) {
                if let Cell::Text(id) = cell
                    && is_identifier(column)
                    && let Some(new) = renamed.get(id)
                {
                    id.clone_from(new);
                }
            }
        }
    }
    Ok(())
}

impl Backups for Store {
    type Error = StoreError;

    fn export_profile(
        &self,
        owner: &ProfileId,
        now_utc: i64,
    ) -> Result<Option<std::result::Result<Export, Refusal>>> {
        let tx = self.reading()?;
        let schema = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let tables = current()?
            .iter()
            .map(|spec| read_table(&tx, spec, owner.as_str()))
            .collect::<Result<Vec<_>>>()?;
        drop(tx);
        if tables[0].rows.is_empty() {
            return Ok(None);
        }
        let archive = Archive {
            schema,
            created_utc: now_utc,
            tables,
        };
        let bytes = match archive.encode() {
            Ok(bytes) => bytes,
            Err(refusal) => return Ok(Some(Err(refusal))),
        };
        // Ne jamais remettre à l'élève une archive qui ne se restaurerait pas.
        Ok(Some(Staged::load(&bytes)?.map(|staged| Export {
            summary: summary(&staged.name, now_utc, bytes.len(), &archive.tables),
            bytes,
        })))
    }

    fn inspect_archive(&self, bytes: &[u8]) -> Result<std::result::Result<Preview, Refusal>> {
        let staged = match Staged::load(bytes)? {
            Ok(staged) => staged,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let tables = staged.tables()?;
        let tx = self.reading()?;
        Ok(Ok(Preview {
            duplicates: duplicates(&tx, &staged.name, &tables)?,
            summary: summary(&staged.name, staged.created_utc, bytes.len(), &tables),
        }))
    }

    fn restore_archive(&self, bytes: &[u8], choice: OnDuplicate) -> Result<Restore> {
        let staged = match Staged::load(bytes)? {
            Ok(staged) => staged,
            Err(refusal) => return Ok(Restore::Refused(refusal)),
        };
        let mut tables = staged.tables()?;
        // Recherche des doublons et écriture sous le même verrou.
        let tx = self.writing()?;
        let found = duplicates(&tx, &staged.name, &tables)?;
        if !found.is_empty() {
            if choice == OnDuplicate::Refuse {
                return Ok(Restore::Duplicates(Preview {
                    summary: summary(&staged.name, staged.created_utc, bytes.len(), &tables),
                    duplicates: found,
                }));
            }
            if found.iter().any(|duplicate| duplicate.shared > 0) {
                renumber(&tx, &mut tables)?;
            }
        }
        let owner = new_id(&tx)?;
        for table in &tables {
            insert_table(&tx, table, &owner)?;
        }
        tx.commit()?;
        Ok(Restore::Done(ProfileSummary {
            id: ProfileId::new(owner),
            name: staged.name,
        }))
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
                columns.sort();
                listed.sort();
                assert_eq!(listed, columns, "{}", spec.name);
            }
        }
    }
}
