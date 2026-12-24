use super::*;
use crate::storage::migrations;

/// Colonnes d'une table qui partent, et celles qui restent sur l'appareil.
type Sorted = (&'static str, &'static str, &'static str);

/// Tables rangées par `cycles` et `pictures`, puis tables et colonnes gardées ici.
const APART: &[Sorted] = &[
    (
        "cycles",
        "id chapter_id course_id notion_id start_day state version created_utc rule_version step \
         lost_step due_day",
        "",
    ),
    (
        "cycle_results",
        "id cycle_id cycle_version created_utc day rule_version step threshold score due_day",
        "",
    ),
    (
        "interval_adjustments",
        "cycle_id cycle_version observed percent window_days days",
        "",
    ),
    (
        "review_moves",
        "cycle_id cycle_version created_utc origin from_day to_day",
        "",
    ),
    (
        "reviews",
        "id cycle_id cycle_version version created_utc score reason next_step next_lost next_due",
        "request_key",
    ),
    (
        "review_items",
        "review_id notion_id position title checked",
        "",
    ),
    ("cycle_disputes", "id cycle_id content", ""),
    ("settled_lines", "cycle_id line", ""),
    ("cycle_links", "cycle_id previous_id joined", ""),
    ("support_parts", "support_id number data", ""),
    ("capacity_versions", "", "version"),
    ("course_requests", "", "request_key course_id cycle_id"),
    ("week_references", "", "monday letter"),
    (
        "timetable_slots",
        "",
        "id subject_id version created_utc source weekday start_minute end_minute week first_day \
         last_day place",
    ),
    (
        "timetable_exceptions",
        "",
        "slot_id day kind moved_day start_minute end_minute place",
    ),
    ("reminder_settings", "", "kind enabled minute"),
    // Documents (#28) : aucun transfert n'existe, même avec l'accord sur les copies.
    (
        "documents",
        "",
        "id version content_version created_utc title",
    ),
    (
        "document_pages",
        "",
        "id document_id position width height edit data",
    ),
    (
        "document_texts",
        "",
        "document_id origin version document_version created_utc",
    ),
    (
        "document_passages",
        "",
        "document_id origin position page_id certainty text",
    ),
    ("extraction_access", "", "grant_key since_utc notice"),
    (
        "extractions",
        "",
        "request_key document_id mock_id draft_id purpose analyst notice digest consented_utc state cause \
         reference attempts next_utc",
    ),
    (
        "extraction_erasures",
        "",
        "request_key analyst reference since_utc next_utc",
    ),
    // Brouillons de cours (#29) : seul le cours accepté part, comme un cours saisi.
    (
        "course_drafts",
        "",
        "document_id request_key version updated_utc document_version content text_stamp",
    ),
    // Copies corrigées (#30) : seul un J avancé part, comme tout déplacement.
    ("copies", "", "document_id exam_id copy_key"),
    (
        "copy_questions",
        "",
        "document_id origin version document_version text_version analysis_version content",
    ),
    (
        "copy_decisions",
        "",
        "document_id cycle_id exam_id from_day to_day",
    ),
    (
        "extraction_copies",
        "",
        "request_key copy_key document_version text_version notions",
    ),
    // Sujets blancs (#31) : exemples, sujets, copies et corrections restent ici.
    (
        "format_examples",
        "",
        "document_id subject_id teacher school_year",
    ),
    ("format_hints", "", "subject_id teacher school_year content"),
    ("mock_exams", "", "id subject_id created_utc plan questions"),
    ("mock_sources", "", "mock_id document_id"),
    ("mock_copies", "", "document_id mock_id copy_key"),
    ("mock_papers", "", "document_id"),
    (
        "mock_gradings",
        "",
        "document_id origin version document_version text_version content",
    ),
    // Brouillons de supports (#32) : seuls les supports validés partent, comme saisis.
    (
        "support_drafts",
        "",
        "id course_id version created_utc updated_utc formats notions dropped",
    ),
    (
        "support_draft_excerpts",
        "",
        "draft_id position document_id text",
    ),
    (
        "support_draft_items",
        "",
        "id draft_id position excerpt quote notion_id content edited support_id",
    ),
    // Import de Pronote (#27) : accord, connexion et correspondances restent ici.
    (
        "schools",
        "",
        "id created_utc source last_success_utc consent_utc connected retry_utc",
    ),
    ("school_subjects", "", "school_id remote subject_id"),
    (
        "school_lessons",
        "",
        "school_id remote subject_id slot_id day start_minute end_minute place cancelled imposed",
    ),
    ("school_slots", "", "school_id slot_id followed"),
    (
        "school_grades",
        "",
        "school_id remote subject_id exam_id day out_of coefficient outcome score",
    ),
];

/// Colonnes gardées ici des tables décrites par `content`.
const WITHHELD: &[(&str, &str)] = &[
    ("profiles", "version created_utc establishment"),
    ("subjects", "version teacher"),
    ("chapters", "version"),
    ("courses", "version"),
    ("notions", "version"),
    ("decks", "version"),
    ("exams", "version teacher"),
];

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// Une table ou une colonne ajoutée est classée ici : elle part, ou elle reste. Rien ne
/// part par défaut, et rien ne s'oublie sans bruit.
#[test]
fn every_column_is_either_sent_or_withheld_by_name() {
    let mut db = Connection::open_in_memory().unwrap();
    migrations::run(&mut db).unwrap();
    let names = |sql: &str, value: &str| -> Vec<String> {
        let mut statement = db.prepare(sql).unwrap();
        let rows = statement.query_map([value], |r| r.get(0)).unwrap();
        rows.map(|name| name.unwrap()).collect()
    };
    let mut listed: Vec<(String, Vec<String>)> = Vec::new();
    let mut noted = Vec::new();
    for (table, sent, kept) in APART {
        listed.push(((*table).into(), [words(sent), words(kept)].concat()));
        if !sent.is_empty() {
            noted.push((*table).to_owned());
        }
    }
    for shape in Kind::ALL.into_iter().filter_map(content::shape) {
        let kept = |table: &str| {
            let found = WITHHELD.iter().find(|(name, _)| *name == table);
            words(found.map_or("", |(_, columns)| columns))
        };
        if !shape.table.is_empty() {
            let mut columns = [words(shape.columns), kept(shape.table)].concat();
            columns.push("id".into());
            listed.push((shape.table.into(), columns));
            noted.push(shape.table.into());
        }
        for child in shape.children {
            let mut columns = words(child.columns);
            columns.extend((!child.parent.is_empty()).then(|| child.parent.to_owned()));
            listed.push((child.table.into(), columns));
            noted.push(child.table.into());
        }
    }
    let device = [
        "active_profile",
        "account_links",
        "profile_removals",
        "orphan_erasures",
    ];
    let mut tables = names(
        "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE ?",
        "sqlite_%",
    );
    tables.retain(|t| !device.contains(&t.as_str()) && !t.starts_with("sync_"));
    tables.sort();
    listed.sort();
    let known: Vec<_> = listed.iter().map(|(table, _)| table.clone()).collect();
    assert_eq!(known, tables);
    for (table, columns) in &mut listed {
        let mut found = names("SELECT name FROM pragma_table_info(?)", table);
        found.retain(|column| column != "profile_id");
        found.sort();
        columns.sort();
        assert_eq!(*columns, found, "{table}");
    }
    // Tout ce qui part est noté dans le journal à chaque écriture, et rien d'autre.
    noted.sort();
    for event in ["insert", "update", "delete"] {
        let mut watched = names(
            "SELECT tbl_name FROM sqlite_schema WHERE type = 'trigger' AND name LIKE ?",
            &format!("sync_%_{event}"),
        );
        watched.sort();
        assert_eq!(watched, noted, "{event}");
    }
}
