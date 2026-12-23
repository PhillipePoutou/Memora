use super::{
    Result, Store, StoreError, course_drafts, courses::exists, extractions, marked_copies,
    mock_exams, support_drafts,
};
use crate::{
    domain::{
        document::{
            self, Certainty, Change, Document, DocumentId, MAX_PAGES, NewPage, Page, PageEdit,
            PageId, Passage, Texts, Transcript, Untrusted, within_bounds,
        },
        picture::Picture,
        profile::{Invalid, ProfileId},
        redaction,
    },
    usecases::{courses::Write, documents::Documents},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::HashSet;

const COLUMNS: &str = "id, version, content_version, created_utc, title";

/// Texte tiré d'une analyse, ou saisi par l'élève.
pub(super) const ANALYSIS: &str = "analysis";
pub(super) const STUDENT: &str = "student";

fn head(row: &Row<'_>) -> rusqlite::Result<Document> {
    Ok(Document {
        id: DocumentId::new(row.get::<_, String>(0)?),
        version: row.get(1)?,
        content_version: row.get(2)?,
        created_utc: row.get(3)?,
        title: row.get(4)?,
        pages: Vec::new(),
    })
}

fn pages_of(db: &Connection, owner: &ProfileId, document: &DocumentId) -> Result<Vec<Page>> {
    let mut statement = db.prepare_cached(
        "SELECT id, width, height, edit FROM document_pages
         WHERE profile_id = ? AND document_id = ? ORDER BY position, rowid",
    )?;
    let mut rows = statement.query([owner.as_str(), document.as_str()])?;
    let mut pages = Vec::new();
    while let Some(row) = rows.next()? {
        let (width, height) = (row.get(1)?, row.get(2)?);
        pages.push(Page {
            id: PageId::new(row.get::<_, String>(0)?),
            width,
            height,
            edit: edit(&row.get::<_, String>(3)?, width, height),
        });
    }
    Ok(pages)
}

/// Des zones qui ne se relisent pas exactement empêchent l'envoi de la page : la
/// laisser partir sans un de ses masques serait pire.
fn edit(raw: &str, width: u32, height: u32) -> Option<PageEdit> {
    PageEdit::decode(raw).filter(|edit| edit.fits(width, height))
}

pub(super) fn picture(data: &str) -> Result<Picture> {
    (STANDARD.decode(data).ok())
        .and_then(|bytes| Picture::new(&bytes))
        .ok_or(StoreError::Unreadable("page d'un document"))
}

pub(super) fn read_document(
    db: &Connection,
    owner: &ProfileId,
    id: &DocumentId,
) -> Result<Option<Document>> {
    let found = db
        .query_row(
            &format!("SELECT {COLUMNS} FROM documents WHERE profile_id = ? AND id = ?"),
            [owner.as_str(), id.as_str()],
            head,
        )
        .optional()?;
    found
        .map(|document| {
            Ok(Document {
                pages: pages_of(db, owner, &document.id)?,
                ..document
            })
        })
        .transpose()
}

fn add_pages(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
    pages: &[NewPage],
) -> Result<()> {
    for page in pages {
        db.execute(
            "INSERT INTO document_pages(profile_id, document_id, position, width, height, edit,
                 data)
             SELECT ?1, ?2, coalesce(max(position) + 1, 0), ?3, ?4, ?5, ?6 FROM document_pages
             WHERE profile_id = ?1 AND document_id = ?2",
            params![
                owner.as_str(),
                document.as_str(),
                page.width,
                page.height,
                PageEdit::default().encode(),
                STANDARD.encode(page.picture.bytes())
            ],
        )?;
    }
    Ok(())
}

/// Écrit la modification. `Done(false)` si elle ne change rien.
fn apply(
    db: &Connection,
    owner: &ProfileId,
    document: &Document,
    change: &Change,
) -> Result<Write<bool>> {
    let page = |id: &PageId| document.pages.iter().find(|page| page.id == *id);
    let on_page = |sql: &str, value: &dyn rusqlite::ToSql, id: &PageId| {
        db.execute(
            sql,
            params![value, owner.as_str(), document.id.as_str(), id.as_str()],
        )
    };
    match change {
        Change::Title(title) => {
            if *title == document.title {
                return Ok(Write::Done(false));
            }
            db.execute(
                "UPDATE documents SET title = ? WHERE profile_id = ? AND id = ?",
                params![title, owner.as_str(), document.id.as_str()],
            )?;
        }
        Change::Add(pages) => {
            if pages.is_empty() {
                return Ok(Write::Done(false));
            }
            if document.pages.len() + pages.len() > MAX_PAGES {
                return Ok(Write::Refused(Invalid::TooManyPages));
            }
            add_pages(db, owner, &document.id, pages)?;
        }
        Change::Remove(id) => {
            if page(id).is_none() {
                return Ok(Write::Missing);
            }
            if document.pages.len() == 1 {
                return Ok(Write::Refused(Invalid::NoPage));
            }
            db.execute(
                "DELETE FROM document_pages WHERE profile_id = ? AND document_id = ? AND id = ?",
                [owner.as_str(), document.id.as_str(), id.as_str()],
            )?;
            // Un texte dont c'était la seule page n'existe plus.
            db.execute(
                "DELETE FROM document_texts AS t WHERE profile_id = ? AND document_id = ?
                     AND NOT EXISTS(SELECT 1 FROM document_passages p
                         WHERE p.profile_id = t.profile_id AND p.document_id = t.document_id
                             AND p.origin = t.origin)",
                [owner.as_str(), document.id.as_str()],
            )?;
            course_drafts::forget_text(db, owner, &document.id)?;
            marked_copies::forget_text(db, owner, &document.id)?;
            mock_exams::forget_text(db, owner, &document.id)?;
            support_drafts::forget_text(db, owner, &document.id)?;
        }
        Change::Order(order) => {
            let known: HashSet<&PageId> = document.pages.iter().map(|page| &page.id).collect();
            let asked: HashSet<&PageId> = order.iter().collect();
            if asked.len() != order.len() || asked != known {
                return Ok(Write::Refused(Invalid::PageOrder));
            }
            if document.pages.iter().map(|page| &page.id).eq(order) {
                return Ok(Write::Done(false));
            }
            for (position, id) in (0_i64..).zip(order) {
                on_page(
                    "UPDATE document_pages SET position = ?
                     WHERE profile_id = ? AND document_id = ? AND id = ?",
                    &position,
                    id,
                )?;
            }
        }
        Change::Edit(id, edit) => {
            let Some(page) = page(id) else {
                return Ok(Write::Missing);
            };
            if !edit.fits(page.width, page.height) {
                return Ok(Write::Refused(Invalid::PageZone));
            }
            if page.edit.as_ref() == Some(edit) {
                return Ok(Write::Done(false));
            }
            on_page(
                "UPDATE document_pages SET edit = ?
                 WHERE profile_id = ? AND document_id = ? AND id = ?",
                &edit.encode(),
                id,
            )?;
        }
    }
    Ok(Write::Done(true))
}

/// Remplace le texte d'une origine. Ses passages citent des pages du document.
pub(super) fn replace_text(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
    origin: &str,
    passages: &[Passage],
) -> Result<()> {
    let key = [owner.as_str(), document.as_str(), origin];
    let version: Option<i64> = db
        .query_row(
            "SELECT version FROM document_texts
             WHERE profile_id = ? AND document_id = ? AND origin = ?",
            key,
            |r| r.get(0),
        )
        .optional()?;
    db.execute(
        "DELETE FROM document_texts WHERE profile_id = ? AND document_id = ? AND origin = ?",
        key,
    )?;
    db.execute(
        "INSERT INTO document_texts(profile_id, document_id, origin, version, document_version)
         SELECT profile_id, id, ?3, ?4, content_version FROM documents
         WHERE profile_id = ?1 AND id = ?2",
        params![
            owner.as_str(),
            document.as_str(),
            origin,
            version.unwrap_or(0) + 1
        ],
    )?;
    let mut insert = db.prepare_cached(
        "INSERT INTO document_passages(profile_id, document_id, origin, position, page_id,
             certainty, text)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )?;
    for (position, passage) in (0_i64..).zip(passages) {
        insert.execute(params![
            owner.as_str(),
            document.as_str(),
            origin,
            position,
            passage.page.as_str(),
            passage.certainty.code(),
            passage.text.as_untrusted()
        ])?;
    }
    Ok(())
}

/// Texte à jour du document, celui de l'élève d'abord : son origine et sa version. Vide
/// s'il n'y en a pas.
pub(super) fn text_stamp(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<String> {
    let found: Option<String> = db
        .query_row(
            "SELECT t.origin || ':' || t.version FROM document_texts t
             JOIN documents d ON d.profile_id = t.profile_id AND d.id = t.document_id
             WHERE t.profile_id = ? AND t.document_id = ?
                 AND t.document_version = d.content_version
             ORDER BY t.origin = 'student' DESC LIMIT 1",
            [owner.as_str(), document.as_str()],
            |r| r.get(0),
        )
        .optional()?;
    Ok(found.unwrap_or_default())
}

pub(super) fn read_text(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
    origin: &str,
) -> Result<Option<Transcript>> {
    let key = [owner.as_str(), document.as_str(), origin];
    let head: Option<(i64, bool)> = db
        .query_row(
            "SELECT t.version, t.document_version <> d.content_version FROM document_texts t
             JOIN documents d ON d.profile_id = t.profile_id AND d.id = t.document_id
             WHERE t.profile_id = ? AND t.document_id = ? AND t.origin = ?",
            key,
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((version, outdated)) = head else {
        return Ok(None);
    };
    let mut statement = db.prepare_cached(
        "SELECT page_id, certainty, text FROM document_passages
         WHERE profile_id = ? AND document_id = ? AND origin = ? ORDER BY position",
    )?;
    let mut rows = statement.query(key)?;
    let mut passages = Vec::new();
    while let Some(row) = rows.next()? {
        let code: String = row.get(1)?;
        passages.push(Passage {
            page: PageId::new(row.get::<_, String>(0)?),
            certainty: (Certainty::ALL.into_iter())
                .find(|certainty| certainty.code() == code)
                .ok_or(StoreError::Unreadable("certitude d'un passage"))?,
            text: Untrusted::new(&row.get::<_, String>(2)?),
        });
    }
    Ok(Some(Transcript {
        version,
        outdated,
        passages,
    }))
}

fn read_texts(db: &Connection, owner: &ProfileId, document: &DocumentId) -> Result<Texts> {
    Ok(Texts {
        extracted: read_text(db, owner, document, ANALYSIS)?,
        written: read_text(db, owner, document, STUDENT)?,
    })
}

impl Store {
    /// Relit un document entier, pour la sauvegarde (#42) : ses images se décodent à la
    /// taille annoncée, ses zones et ses textes tiennent dans les bornes.
    pub(super) fn check_document(&self, owner: &ProfileId, id: &DocumentId) -> Result<()> {
        let tx = self.reading()?;
        let unreadable = Err(StoreError::Unreadable("document"));
        let Some(document) = read_document(&tx, owner, id)? else {
            return unreadable;
        };
        if !(1..=MAX_PAGES).contains(&document.pages.len()) {
            return unreadable;
        }
        if document::title(document.title.as_deref()).is_err() {
            return unreadable;
        }
        for page in &document.pages {
            if page.edit.is_none() {
                return unreadable;
            }
            let data: String = tx.query_row(
                "SELECT data FROM document_pages WHERE profile_id = ? AND id = ?",
                [owner.as_str(), page.id.as_str()],
                |r| r.get(0),
            )?;
            if redaction::size(&picture(&data)?) != Some((page.width, page.height)) {
                return unreadable;
            }
        }
        let texts = read_texts(&tx, owner, id)?;
        for text in [&texts.extracted, &texts.written].into_iter().flatten() {
            if text.passages.is_empty() || !within_bounds(&text.passages) {
                return unreadable;
            }
        }
        Ok(())
    }
}

impl Documents for Store {
    type Error = StoreError;

    fn insert_document(
        &self,
        owner: &ProfileId,
        title: Option<&str>,
        pages: &[NewPage],
    ) -> Result<Option<Document>> {
        let tx = self.writing()?;
        let id: Option<String> = tx
            .query_row(
                "INSERT INTO documents(profile_id, title) SELECT id, ?2 FROM profiles
                 WHERE id = ?1 RETURNING id",
                params![owner.as_str(), title],
                |r| r.get(0),
            )
            .optional()?;
        let Some(id) = id.map(DocumentId::new) else {
            return Ok(None);
        };
        add_pages(&tx, owner, &id, pages)?;
        let document = read_document(&tx, owner, &id)?;
        tx.commit()?;
        Ok(document)
    }

    fn list_documents(&self, owner: &ProfileId) -> Result<Vec<Document>> {
        let tx = self.reading()?;
        let mut statement = tx.prepare(&format!(
            "SELECT {COLUMNS} FROM documents WHERE profile_id = ?
             ORDER BY created_utc DESC, rowid DESC"
        ))?;
        let mut documents: Vec<Document> = statement
            .query_map([owner.as_str()], head)?
            .collect::<rusqlite::Result<_>>()?;
        for document in &mut documents {
            document.pages = pages_of(&tx, owner, &document.id)?;
        }
        Ok(documents)
    }

    fn load_document(&self, owner: &ProfileId, id: &DocumentId) -> Result<Option<Document>> {
        let tx = self.reading()?;
        read_document(&tx, owner, id)
    }

    fn load_page(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        page: &PageId,
    ) -> Result<Option<(Picture, Option<PageEdit>)>> {
        let row: Option<(String, String, u32, u32)> = self
            .0
            .query_row(
                "SELECT data, edit, width, height FROM document_pages
                 WHERE profile_id = ? AND document_id = ? AND id = ?",
                [owner.as_str(), document.as_str(), page.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        row.map(|(data, raw, width, height)| Ok((picture(&data)?, edit(&raw, width, height))))
            .transpose()
    }

    fn change_document(
        &self,
        owner: &ProfileId,
        id: &DocumentId,
        version: i64,
        change: &Change,
        now_utc: i64,
    ) -> Result<Write<Document>> {
        self.committed(|db| {
            let Some(current) = read_document(db, owner, id)? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            if !done!(apply(db, owner, &current, change)) {
                return Ok(Write::Done(current));
            }
            let content = !matches!(change, Change::Title(_));
            db.execute(
                "UPDATE documents SET version = version + 1,
                     content_version = iif(?3, version + 1, content_version)
                 WHERE profile_id = ?1 AND id = ?2",
                params![owner.as_str(), id.as_str(), content],
            )?;
            if content {
                extractions::cancel(db, owner, Some(&id.into()), now_utc)?;
            }
            Ok(read_document(db, owner, id)?.map_or(Write::Missing, Write::Done))
        })
    }

    fn delete_document(&self, owner: &ProfileId, id: &DocumentId, now_utc: i64) -> Result<bool> {
        let tx = self.writing()?;
        if !exists(&tx, "documents", owner, id.as_str())? {
            return Ok(false);
        }
        // Note d'abord ce qui reste à effacer chez le fournisseur.
        extractions::cancel(&tx, owner, Some(&id.into()), now_utc)?;
        tx.execute(
            "DELETE FROM documents WHERE profile_id = ? AND id = ?",
            [owner.as_str(), id.as_str()],
        )?;
        tx.commit()?;
        Ok(true)
    }

    fn load_texts(&self, owner: &ProfileId, id: &DocumentId) -> Result<Option<Texts>> {
        let tx = self.reading()?;
        if !exists(&tx, "documents", owner, id.as_str())? {
            return Ok(None);
        }
        read_texts(&tx, owner, id).map(Some)
    }

    fn save_text(
        &self,
        owner: &ProfileId,
        id: &DocumentId,
        version: i64,
        passages: &[Passage],
    ) -> Result<Write<Texts>> {
        self.committed(|db| {
            let Some(document) = read_document(db, owner, id)? else {
                return Ok(Write::Missing);
            };
            let current = read_text(db, owner, id, STUDENT)?;
            if current.map_or(0, |text| text.version) != version {
                return Ok(Write::Stale);
            }
            let known = |page: &PageId| document.pages.iter().any(|p| p.id == *page);
            if !passages.iter().all(|passage| known(&passage.page)) {
                return Ok(Write::Missing);
            }
            replace_text(db, owner, id, STUDENT, passages)?;
            read_texts(db, owner, id).map(Write::Done)
        })
    }
}
