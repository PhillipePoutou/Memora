//! Contenu synchronisé d'un objet : lu dans les tables, puis rangé dans celles d'un
//! autre appareil. Les colonnes sont une liste fermée : ce qui n'y figure pas ne part
//! jamais.
use super::super::{Result, StoreError, preparations, profiles::PREFERENCE_KEYS};
use crate::domain::{
    exam::ExamId,
    profile::ProfileId,
    sync::{FORMAT, Kind},
    sync_merge::List,
};
use rusqlite::{Connection, OptionalExtension, params_from_iter, types::Value as Cell};
use serde_json::{Map, Value, json};

/// Lignes rattachées à un objet.
pub(super) struct Child {
    pub(super) table: &'static str,
    /// Colonne qui désigne l'objet. Vide : les lignes sont à tout le profil.
    pub(super) parent: &'static str,
    pub(super) columns: &'static str,
    list: List,
}

/// Où se trouve un objet simple. Les cycles et les images ont leur propre lecture.
pub(super) struct Shape {
    /// Table de l'objet, vide s'il n'est fait que de lignes.
    pub(super) table: &'static str,
    pub(super) columns: &'static str,
    /// Colonnes et tables sans lesquelles l'objet ne peut pas être rangé.
    needs: &'static [(&'static str, &'static str)],
    /// Colonnes qui ne se fusionnent qu'ensemble.
    groups: &'static [&'static [&'static str]],
    pub(super) children: &'static [Child],
}

const fn row(
    table: &'static str,
    columns: &'static str,
    needs: &'static [(&'static str, &'static str)],
) -> Shape {
    Shape {
        table,
        columns,
        needs,
        groups: &[],
        children: &[],
    }
}

pub(super) fn shape(kind: Kind) -> Option<&'static Shape> {
    const PROFILE: Shape = Shape {
        children: &[
            Child {
                table: "profile_programs",
                parent: "",
                columns: "revision kind level track course since_utc",
                list: List::Whole,
            },
            Child {
                table: "profile_program_items",
                parent: "",
                columns: "revision position label",
                list: List::Whole,
            },
            Child {
                table: "profile_preferences",
                parent: "",
                columns: "key value",
                list: List::Keyed(&["key"]),
            },
        ],
        ..row("profiles", "name time_zone", &[])
    };
    const CAPACITY: Shape = Shape {
        children: &[
            Child {
                table: "weekly_limits",
                parent: "",
                columns: "weekday revisions",
                list: List::Keyed(&["weekday"]),
            },
            Child {
                table: "leave_days",
                parent: "",
                columns: "day",
                list: List::Keyed(&["day"]),
            },
        ],
        ..row("", "", &[])
    };
    const SUBJECT: Shape = row(
        "subjects",
        "created_utc name color icon coefficient difficulty",
        &[],
    );
    const CHAPTER: Shape = row(
        "chapters",
        "subject_id created_utc title description",
        &[("subject_id", "subjects")],
    );
    const COURSE: Shape = Shape {
        // Une échéance n'est jamais avant le jour du cours.
        groups: &[&["day", "deadline"]],
        ..row(
            "courses",
            "chapter_id created_utc title description day deadline",
            &[("chapter_id", "chapters")],
        )
    };
    const NOTION: Shape = row(
        "notions",
        "course_id created_utc position title difficult",
        &[("course_id", "courses")],
    );
    const DECK: Shape = row(
        "decks",
        "subject_id created_utc name",
        &[("subject_id", "subjects")],
    );
    const EXAM: Shape = Shape {
        groups: &[&["state", "outcome", "score", "out_of"]],
        children: &[
            Child {
                table: "exam_chapters",
                parent: "exam_id",
                columns: "chapter_id",
                list: List::Keyed(&["chapter_id"]),
            },
            Child {
                table: "preparations",
                parent: "exam_id",
                columns: "id chapter_id created_utc day done_day",
                list: List::Keyed(&["id"]),
            },
        ],
        ..row(
            "exams",
            "subject_id created_utc source kind day state out_of coefficient outcome score",
            &[("subject_id", "subjects")],
        )
    };
    const SUPPORT: Shape = Shape {
        children: &[
            Child {
                table: "support_versions",
                parent: "support_id",
                columns: "version created_utc front back gaps blocks",
                list: List::Whole,
            },
            Child {
                table: "support_links",
                parent: "support_id",
                columns: "chapter_id course_id notion_id",
                list: List::Keyed(&["chapter_id", "course_id", "notion_id"]),
            },
        ],
        ..row(
            "supports",
            "subject_id deck_id kind version created_utc",
            &[("subject_id", "subjects")],
        )
    };
    match kind {
        Kind::Profile => Some(&PROFILE),
        Kind::Capacity => Some(&CAPACITY),
        Kind::Subject => Some(&SUBJECT),
        Kind::Chapter => Some(&CHAPTER),
        Kind::Course => Some(&COURSE),
        Kind::Notion => Some(&NOTION),
        Kind::Deck => Some(&DECK),
        Kind::Exam => Some(&EXAM),
        Kind::Support => Some(&SUPPORT),
        Kind::Cycle | Kind::Picture => None,
    }
}

impl Shape {
    fn owner_column(&self) -> &'static str {
        if self.table == "profiles" {
            "id"
        } else {
            "profile_id"
        }
    }

    /// Condition qui désigne l'objet, avec ses valeurs.
    fn filter(&self, owner: &ProfileId, id: &str) -> (String, Vec<Cell>) {
        let owner = Cell::Text(owner.as_str().into());
        if self.table == "profiles" {
            return ("id = ?".into(), vec![owner]);
        }
        (
            "profile_id = ? AND id = ?".into(),
            vec![owner, Cell::Text(id.into())],
        )
    }

    pub(super) fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Value {
        let lists: Vec<_> = self.children.iter().map(|c| (c.table, c.list)).collect();
        crate::domain::sync_merge::merge(base, local, remote, self.groups, &lists)
    }
}

impl Child {
    fn filter(&self, owner: &ProfileId, id: &str) -> (String, Vec<Cell>) {
        let owner = Cell::Text(owner.as_str().into());
        if self.table == "profile_preferences" {
            // Une clé inconnue ne part pas et n'est pas retirée.
            let mut values = vec![owner];
            values.extend(PREFERENCE_KEYS.map(|key| Cell::Text(key.into())));
            let keys = vec!["?"; PREFERENCE_KEYS.len()].join(", ");
            return (format!("profile_id = ? AND key IN ({keys})"), values);
        }
        if self.parent.is_empty() {
            return ("profile_id = ?".into(), vec![owner]);
        }
        (
            format!("profile_id = ? AND {} = ?", self.parent),
            vec![owner, Cell::Text(id.into())],
        )
    }
}

fn names(columns: &'static str) -> Vec<&'static str> {
    columns.split_whitespace().collect()
}

pub(super) fn unreadable() -> StoreError {
    StoreError::Unreadable("objet synchronisé")
}

fn exported(cell: Cell) -> Result<Value> {
    match cell {
        Cell::Null => Ok(Value::Null),
        Cell::Integer(n) => Ok(n.into()),
        Cell::Text(text) => Ok(text.into()),
        _ => Err(unreadable()),
    }
}

fn imported(value: &Value) -> Result<Cell> {
    match value {
        Value::Null => Ok(Cell::Null),
        Value::Number(n) => n.as_i64().map(Cell::Integer).ok_or_else(unreadable),
        Value::String(text) => Ok(Cell::Text(text.clone())),
        _ => Err(unreadable()),
    }
}

/// Lignes d'une table, chacune en objet.
fn rows(
    db: &Connection,
    table: &str,
    columns: &'static str,
    filter: &str,
    values: Vec<Cell>,
) -> Result<Vec<Value>> {
    let columns = names(columns);
    let list = columns.join(", ");
    let mut statement = db.prepare_cached(&format!(
        "SELECT {list} FROM {table} WHERE {filter} ORDER BY {list}"
    ))?;
    let mut found = statement.query(params_from_iter(values))?;
    let mut rows = Vec::new();
    while let Some(row) = found.next()? {
        let mut object = Map::new();
        for (at, column) in columns.iter().enumerate() {
            object.insert((*column).into(), exported(row.get(at)?)?);
        }
        rows.push(object.into());
    }
    Ok(rows)
}

fn insert(
    db: &Connection,
    table: &str,
    fixed: &[(&str, Cell)],
    columns: &'static str,
    row: &Value,
) -> Result<()> {
    let columns = names(columns);
    let row = exact(row, &columns)?;
    let mut all: Vec<&str> = fixed.iter().map(|(name, _)| *name).collect();
    let mut values: Vec<Cell> = fixed.iter().map(|(_, value)| value.clone()).collect();
    for column in columns {
        all.push(column);
        values.push(imported(&row[column])?);
    }
    db.prepare_cached(&format!(
        "INSERT INTO {table}({}) VALUES ({})",
        all.join(", "),
        vec!["?"; all.len()].join(", ")
    ))?
    .execute(params_from_iter(values))?;
    Ok(())
}

/// Un objet ayant exactement ces champs. Autre chose vient d'une version inconnue.
fn exact<'a>(value: &'a Value, fields: &[&str]) -> Result<&'a Map<String, Value>> {
    let object = value.as_object().ok_or_else(unreadable)?;
    let same = object.len() == fields.len() && fields.iter().all(|f| object.contains_key(*f));
    same.then_some(object).ok_or_else(unreadable)
}

/// Contenu d'un objet simple tel qu'il partirait. Absent s'il n'existe plus.
pub(super) fn collect(
    db: &Connection,
    owner: &ProfileId,
    shape: &Shape,
    id: &str,
) -> Result<Option<Value>> {
    let mut content = json!({ "v": FORMAT });
    if !shape.table.is_empty() {
        let (filter, values) = shape.filter(owner, id);
        let Some(row) = rows(db, shape.table, shape.columns, &filter, values)?.pop() else {
            return Ok(None);
        };
        content["row"] = row;
    }
    for child in shape.children {
        let (filter, values) = child.filter(owner, id);
        content[child.table] = rows(db, child.table, child.columns, &filter, values)?.into();
    }
    Ok(Some(content))
}

/// Vérifie la forme et la présence de ce dont l'objet dépend. Faux : à ranger plus tard.
pub(super) fn ready(
    db: &Connection,
    owner: &ProfileId,
    shape: &Shape,
    content: &Value,
) -> Result<bool> {
    let mut fields = vec!["v"];
    if !shape.table.is_empty() {
        fields.push("row");
        exact(&content["row"], &names(shape.columns))?;
    }
    fields.extend(shape.children.iter().map(|child| child.table));
    if shape.table == "supports" {
        fields.push("parts");
    }
    exact(content, &fields)?;
    let mut needs: Vec<(&str, &Value)> = Vec::new();
    for (column, table) in shape.needs {
        needs.push((table, &content["row"][*column]));
    }
    for child in shape.children {
        for row in content[child.table].as_array().ok_or_else(unreadable)? {
            for (column, table) in [
                ("chapter_id", "chapters"),
                ("course_id", "courses"),
                ("notion_id", "notions"),
            ] {
                if let Some(id) = row.get(column) {
                    needs.push((table, id));
                }
            }
        }
    }
    for (table, id) in needs {
        if let Some(id) = id.as_str()
            && !super::super::courses::exists(db, table, owner, id)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Refuse un identifiant déjà pris par un autre profil de l'appareil, par exemple une
/// copie restaurée d'une archive.
pub(super) fn claim(db: &Connection, owner: &ProfileId, table: &str, id: &str) -> Result<()> {
    let holder: Option<String> = db
        .prepare_cached(&format!("SELECT profile_id FROM {table} WHERE id = ?"))?
        .query_row([id], |r| r.get(0))
        .optional()?;
    match holder {
        Some(holder) if holder != owner.as_str() => Err(StoreError::Unreadable(
            "objet déjà présent dans un autre profil",
        )),
        _ => Ok(()),
    }
}

/// Range un contenu vérifié par `ready`. Les colonnes qui ne voyagent pas sont gardées.
pub(super) fn write(
    db: &Connection,
    owner: &ProfileId,
    shape: &Shape,
    id: &str,
    content: &Value,
) -> Result<()> {
    let profile = Cell::Text(owner.as_str().into());
    if !shape.table.is_empty() {
        let mut row = content["row"].clone();
        // Paquet supprimé entre-temps : la carte reste, sans paquet.
        if let Some(deck) = row.get("deck_id").and_then(Value::as_str) {
            let present: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM decks
                     WHERE profile_id = ? AND id = ? AND subject_id = ?)",
                [
                    owner.as_str(),
                    deck,
                    row["subject_id"].as_str().unwrap_or_default(),
                ],
                |r| r.get(0),
            )?;
            if !present {
                row["deck_id"] = Value::Null;
            }
        }
        let (filter, mut key) = shape.filter(owner, id);
        let known: bool = db
            .prepare_cached(&format!(
                "SELECT EXISTS(SELECT 1 FROM {} WHERE {filter})",
                shape.table
            ))?
            .query_row(params_from_iter(&key), |r| r.get(0))?;
        if known {
            let columns = names(shape.columns);
            // La version locale avance : un écran resté ouvert est périmé.
            let bump = if columns.contains(&"version") {
                ""
            } else {
                ", version = version + 1"
            };
            let mut values = Vec::new();
            for column in &columns {
                values.push(imported(&row[*column])?);
            }
            values.append(&mut key);
            db.prepare_cached(&format!(
                "UPDATE {} SET {} = ?{bump} WHERE {filter}",
                shape.table,
                columns.join(" = ?, ")
            ))?
            .execute(params_from_iter(values))?;
        } else {
            claim(db, owner, shape.table, id)?;
            let fixed = [
                (shape.owner_column(), profile.clone()),
                ("id", Cell::Text(id.into())),
            ];
            insert(db, shape.table, &fixed, shape.columns, &row)?;
        }
    } else {
        db.execute(
            "INSERT INTO capacity_versions(profile_id, version) VALUES (?, 1)
             ON CONFLICT(profile_id) DO UPDATE SET version = version + 1",
            [owner.as_str()],
        )?;
    }
    for child in shape.children.iter().rev() {
        let (filter, values) = child.filter(owner, id);
        db.prepare_cached(&format!("DELETE FROM {} WHERE {filter}", child.table))?
            .execute(params_from_iter(values))?;
    }
    for child in shape.children {
        let mut fixed = vec![("profile_id", profile.clone())];
        if !child.parent.is_empty() {
            fixed.push((child.parent, Cell::Text(id.into())));
        }
        for row in content[child.table].as_array().ok_or_else(unreadable)? {
            if child.table == "preparations"
                && let Some(id) = row["id"].as_str()
            {
                claim(db, owner, child.table, id)?;
            }
            insert(db, child.table, &fixed, child.columns, row)?;
        }
    }
    Ok(())
}

/// Règles entre objets qu'une fusion peut rompre, chacune changée d'un côté : les
/// liaisons devenues impossibles sont retirées, comme le ferait l'application.
pub(super) fn tidy(db: &Connection, owner: &ProfileId) -> Result<()> {
    for sql in [
        "DELETE FROM exam_chapters AS l WHERE l.profile_id = ?1 AND EXISTS(
             SELECT 1 FROM exams e, chapters h
             WHERE e.profile_id = ?1 AND e.id = l.exam_id
                 AND h.profile_id = ?1 AND h.id = l.chapter_id AND h.subject_id <> e.subject_id)",
        "DELETE FROM support_links AS l WHERE l.profile_id = ?1 AND EXISTS(
             SELECT 1 FROM supports s
             LEFT JOIN notions n ON n.profile_id = ?1 AND n.id = l.notion_id
             LEFT JOIN courses c ON c.profile_id = ?1 AND c.id = coalesce(l.course_id, n.course_id)
             JOIN chapters h ON h.profile_id = ?1 AND h.id = coalesce(l.chapter_id, c.chapter_id)
             WHERE s.profile_id = ?1 AND s.id = l.support_id AND h.subject_id <> s.subject_id)",
        "UPDATE supports SET deck_id = NULL WHERE profile_id = ?1 AND deck_id IS NOT NULL
             AND kind <> 'card'",
    ] {
        db.execute(sql, [owner.as_str()])?;
    }
    Ok(())
}

/// Retire d'un contrôle fusionné les préparations devenues impossibles.
pub(super) fn tidy_exam(db: &Connection, owner: &ProfileId, id: &str) -> Result<()> {
    preparations::settle(db, owner, &ExamId::new(id))
}
