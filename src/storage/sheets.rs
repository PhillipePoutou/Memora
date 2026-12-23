use super::{
    Result, Store, StoreError,
    courses::exists,
    supports::{link, read_support, require_support, target_in},
};
use crate::{
    domain::{
        cycle::Target,
        profile::{Invalid, ProfileId},
        sheet::{Picture, Sheet, inline_picture},
        subject::SubjectId,
        support::{Face, Support, SupportId},
    },
    usecases::{courses::Write, sheets::Sheets},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use std::{cell::RefCell, collections::HashSet};

impl Store {
    /// Relit les blocs de toutes les rédactions d'une fiche, pour la sauvegarde
    /// (#42). Chaque image et chaque bloc gardé à part n'est vérifié qu'une fois :
    /// une archive peut les citer des milliers de fois.
    pub(super) fn check_sheet(&self, owner: &ProfileId, id: &SupportId) -> Result<()> {
        let tx = self.reading()?;
        let mut revisions = tx.prepare(
            "SELECT blocks FROM support_versions
             WHERE profile_id = ? AND support_id = ? AND blocks IS NOT NULL",
        )?;
        let mut part = tx.prepare(
            "SELECT data FROM support_parts
             WHERE profile_id = ? AND support_id = ? AND number = ?",
        )?;
        let mut read = |number: i64| -> Option<String> {
            part.query_row(params![owner.as_str(), id.as_str(), number], |r| r.get(0))
                .ok()
        };
        // Tient la place d'une image ou d'un bloc déjà vérifié.
        let mut picture: Option<Picture> = None;
        let mut pictures = HashSet::new();
        let mut blocks = HashSet::new();
        let read = RefCell::new(&mut read);
        let mut rows = revisions.query([owner.as_str(), id.as_str()])?;
        while let Some(row) = rows.next()? {
            let document: String = row.get(0)?;
            Sheet::decode_with(
                &document,
                &mut |value| {
                    let number = value.as_i64()?;
                    if !pictures.contains(&number) {
                        let data = (read.borrow_mut())(number)?;
                        picture = Some(Picture::new(&STANDARD.decode(data).ok()?)?);
                        pictures.insert(number);
                    }
                    // La dernière image vérifiée suffit : son contenu n'est pas lu.
                    picture.as_ref().map(Picture::stand_in)
                },
                &mut |number| {
                    if blocks.insert(number) {
                        (read.borrow_mut())(number)
                    } else {
                        Some(r#"{"type":"checked","v":1}"#.into())
                    }
                },
            )
            .map_err(|_| StoreError::Unreadable("fiche"))?;
        }
        Ok(())
    }
}

impl Sheets for Store {
    type Error = StoreError;

    fn insert_sheet(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        sheet: &Sheet,
        links: &[Target],
    ) -> Result<Write<Support>> {
        self.committed(|db| {
            if !exists(db, "subjects", owner, subject.as_str())? {
                return Ok(Write::Missing);
            }
            for target in links {
                done!(target_in(db, owner, target, subject));
            }
            let id: String = db.query_row(
                "INSERT INTO supports(profile_id, subject_id, kind) VALUES (?, ?, 'sheet')
                 RETURNING id",
                [owner.as_str(), subject.as_str()],
                |r| r.get(0),
            )?;
            let blocks = stored(db, owner, &id, sheet)?;
            write_version(db, owner, &id, 1, sheet, &blocks)?;
            for target in links {
                link(db, owner, &id, target)?;
            }
            require_support(db, owner, &id).map(Write::Done)
        })
    }

    fn load_sheet(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: Option<i64>,
    ) -> Result<Option<(i64, Sheet)>> {
        let tx = self.reading()?;
        let row: Option<(i64, String, String, Option<String>)> = tx
            .query_row(
                "SELECT v.version, v.front, v.back, v.blocks FROM supports s
                 JOIN support_versions v ON v.profile_id = s.profile_id AND v.support_id = s.id
                     AND v.version = coalesce(?3, s.version)
                 WHERE s.profile_id = ?1 AND s.id = ?2 AND s.kind = 'sheet'",
                params![owner.as_str(), id.as_str(), version],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((version, title, body, blocks)) = row else {
            return Ok(None);
        };
        let sheet = match blocks {
            None => Sheet::from_plain(title, body),
            Some(blocks) => restored(&tx, owner, id.as_str(), &blocks)?,
        };
        Ok(Some((version, sheet)))
    }

    fn update_sheet(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: i64,
        sheet: &Sheet,
    ) -> Result<Write<Support>> {
        self.committed(|db| {
            let Some(current) = read_support(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            let Face::Sheet { title, body } = &current.face else {
                return Ok(Write::Refused(Invalid::SupportKind));
            };
            let before: Option<String> = db.query_row(
                "SELECT blocks FROM support_versions
                 WHERE profile_id = ? AND support_id = ? AND version = ?",
                params![owner.as_str(), id.as_str(), version],
                |r| r.get(0),
            )?;
            // Rouvrir puis enregistrer sans rien changer n'ajoute pas de rédaction.
            if before.is_none() && Sheet::from_plain(title, body).normalized().as_ref() == Ok(sheet)
            {
                return Ok(Write::Done(current));
            }
            let blocks = stored(db, owner, id.as_str(), sheet)?;
            if before.as_ref() == Some(&blocks) {
                return Ok(Write::Done(current));
            }
            write_version(db, owner, id.as_str(), version + 1, sheet, &blocks)?;
            db.execute(
                "UPDATE supports SET version = version + 1 WHERE profile_id = ? AND id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            require_support(db, owner, id.as_str()).map(Write::Done)
        })
    }
}

fn write_version(
    db: &Connection,
    owner: &ProfileId,
    support: &str,
    version: i64,
    sheet: &Sheet,
    blocks: &str,
) -> Result<()> {
    db.execute(
        "INSERT INTO support_versions(profile_id, support_id, version, front, back, blocks)
         VALUES (?, ?, ?, ?, ?, ?)",
        params![
            owner.as_str(),
            support,
            version,
            sheet.title,
            sheet.plain(),
            blocks
        ],
    )?;
    Ok(())
}

/// Forme enregistrée. Images et blocs inconnus sont gardés à part, un par
/// enregistrement, et ne sont pas recopiés d'une rédaction à l'autre.
fn stored(db: &Connection, owner: &ProfileId, support: &str, sheet: &Sheet) -> Result<String> {
    let failure = RefCell::new(None);
    let number = |data: &str| {
        keep(db, owner, support, data).unwrap_or_else(|error| {
            failure.replace(Some(error));
            0
        })
    };
    let blocks = sheet.encode_with(
        &mut |picture| json!(number(&STANDARD.encode(picture.bytes()))),
        &mut |raw| json!({ "part": number(raw) }).to_string(),
    );
    match failure.into_inner() {
        Some(error) => Err(error),
        None => Ok(blocks),
    }
}

fn keep(db: &Connection, owner: &ProfileId, support: &str, data: &str) -> Result<i64> {
    let known = db
        .query_row(
            "SELECT number FROM support_parts
             WHERE profile_id = ? AND support_id = ? AND data = ?",
            params![owner.as_str(), support, data],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(number) = known {
        return Ok(number);
    }
    Ok(db.query_row(
        "INSERT INTO support_parts(profile_id, support_id, number, data)
         SELECT ?1, ?2, coalesce(max(number), 0) + 1, ?3 FROM support_parts
         WHERE profile_id = ?1 AND support_id = ?2
         RETURNING number",
        params![owner.as_str(), support, data],
        |r| r.get(0),
    )?)
}

fn restored(db: &Connection, owner: &ProfileId, support: &str, blocks: &str) -> Result<Sheet> {
    let mut statement = db.prepare(
        "SELECT data FROM support_parts WHERE profile_id = ? AND support_id = ? AND number = ?",
    )?;
    let failure = RefCell::new(None);
    let statement = RefCell::new(&mut statement);
    let part = |number: i64| -> Option<String> {
        statement
            .borrow_mut()
            .query_row(params![owner.as_str(), support, number], |r| r.get(0))
            .optional()
            .unwrap_or_else(|error| {
                failure.replace(Some(error));
                None
            })
    };
    let sheet = Sheet::decode_with(
        blocks,
        // Un bloc gardé à part porte son image en entier.
        &mut |value| match value.as_i64() {
            Some(number) => Picture::new(&STANDARD.decode(part(number)?).ok()?),
            None => inline_picture(value),
        },
        &mut |number| part(number),
    );
    if let Some(error) = failure.into_inner() {
        return Err(error.into());
    }
    sheet.map_err(|_| StoreError::Unreadable("fiche"))
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::{Error, sheets, supports};

    /// Une fiche enregistrée avant les blocs se lit après la migration.
    #[test]
    fn a_sheet_written_before_blocks_is_unchanged() {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 13).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO supports(id, profile_id, subject_id, kind) VALUES ('f', 'a', 'm', 'sheet');
             INSERT INTO support_versions(profile_id, support_id, version, front, back)
             VALUES ('a', 'f', 1, 'Titre', 'Texte')",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let (a, id) = (ProfileId::new("a"), SupportId::new("f"));
        let opened = sheets::open(&store, &a, &id).unwrap();
        assert_eq!(opened.sheet, Sheet::from_plain("Titre", "Texte"));
    }

    /// Une panne ne laisse ni rédaction ni image ; une valeur abîmée se signale.
    #[test]
    fn a_failed_or_damaged_sheet_is_never_half_read() {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 13).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let a = ProfileId::new("a");
        let subject = SubjectId::new("m");
        let sheet = Sheet::from_plain("T", "C");
        let id = sheets::create(&store, &a, &subject, sheet.clone(), &[])
            .unwrap()
            .id;
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE UPDATE ON supports
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let other = Sheet::from_plain("T", "Autre");
        let failed = sheets::save(&store, &a, &id, 1, other);
        assert!(matches!(failed, Err(Error::Storage(_))));
        assert_eq!(sheets::open(&store, &a, &id).unwrap().sheet, sheet);
        assert_eq!(supports::history(&store, &a, &id).unwrap().len(), 1);

        store
            .0
            .execute("UPDATE support_versions SET blocks = 'abime'", [])
            .unwrap();
        let unreadable = Err(Error::Storage(StoreError::Unreadable("fiche")));
        assert_eq!(sheets::open(&store, &a, &id), unreadable);
    }
}
