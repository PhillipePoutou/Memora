use super::{
    Result, Store, StoreError,
    courses::{lineage, notions_of, read as read_row},
    documents::{STUDENT, read_text},
    extractions, sheets,
    supports::{self, segments},
};
use crate::{
    domain::{
        course::{Course, CourseId, NotionId},
        cycle::Target,
        document::{DocumentId, Untrusted},
        profile::{Invalid, ProfileId},
        subject::SubjectId,
        support::{Content, Draft, SupportId},
        support_draft::{
            Dropped, Excerpt, Format, Key, Proposal, Proposed, Reason, Seen, Selection, Source,
            Suggestion, SuggestionId, SupportDraft, SupportDraftId, mark_twins, sort,
        },
    },
    usecases::{
        courses::Write,
        extractions::{Outgoing, Stamp},
        support_drafts::{Edit, SupportDrafts},
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const UNREADABLE: StoreError = StoreError::Unreadable("brouillon de supports");

fn encode_dropped(dropped: &[Dropped]) -> String {
    let dropped: Vec<Value> = (dropped.iter())
        .map(|one| {
            let (code, support) = match &one.reason {
                Reason::Limit => ("limit", None),
                Reason::Duplicate => ("duplicate", None),
                Reason::Existing(id) => ("existing", Some(id.as_str())),
                Reason::Unsourced => ("unsourced", None),
                Reason::Format => ("format", None),
                Reason::Incomplete => ("incomplete", None),
            };
            json!([code, support, one.label.as_untrusted()])
        })
        .collect();
    Value::Array(dropped).to_string()
}

fn decode_dropped(raw: &str) -> Option<Vec<Dropped>> {
    let value: Value = serde_json::from_str(raw).ok()?;
    (value.as_array()?.iter())
        .map(|one| {
            Some(Dropped {
                reason: match one.get(0)?.as_str()? {
                    "limit" => Reason::Limit,
                    "duplicate" => Reason::Duplicate,
                    "existing" => Reason::Existing(SupportId::new(one.get(1)?.as_str()?)),
                    "unsourced" => Reason::Unsourced,
                    "format" => Reason::Format,
                    "incomplete" => Reason::Incomplete,
                    _ => return None,
                },
                label: Untrusted::new(one.get(2)?.as_str()?),
            })
        })
        .collect()
}

/// Liste de textes en JSON.
fn strings(raw: &str) -> Result<Vec<String>> {
    serde_json::from_str(raw).map_err(|_| UNREADABLE)
}

/// Textes actuels d'une source : ceux où chercher un passage. `Refused` si le document
/// n'est pas relu.
fn source_texts(
    db: &Connection,
    owner: &ProfileId,
    course: &Course,
    source: &Source,
) -> Result<Write<Vec<Untrusted>>> {
    Ok(match source {
        Source::Course => {
            let summary = course.details.description.as_deref();
            Write::Done(summary.map(Untrusted::new).into_iter().collect())
        }
        Source::Document(id) => {
            if !super::courses::exists(db, "documents", owner, id.as_str())? {
                return Ok(Write::Missing);
            }
            match read_text(db, owner, id, STUDENT)? {
                Some(text) if !text.outdated => {
                    Write::Done(text.passages.into_iter().map(|p| p.text).collect())
                }
                _ => Write::Refused(Invalid::UnverifiedTranscript),
            }
        }
    })
}

/// Chaque passage est encore dans sa source, et chaque notion dans le cours.
fn check(
    db: &Connection,
    owner: &ProfileId,
    course: &Course,
    selection: &Selection,
) -> Result<Write<()>> {
    let mut read: HashMap<&Source, Vec<Untrusted>> = HashMap::new();
    for excerpt in &selection.excerpts {
        if !read.contains_key(&excerpt.source) {
            let texts = done!(source_texts(db, owner, course, &excerpt.source));
            read.insert(&excerpt.source, texts);
        }
        let wanted = excerpt.text.as_untrusted();
        let inside = |text: &Untrusted| text.as_untrusted().contains(wanted);
        if !read[&excerpt.source].iter().any(inside) {
            return Ok(Write::Stale);
        }
    }
    let known = notions_of(db, owner, course.id.as_str())?;
    if !(selection.notions.iter()).all(|id| known.iter().any(|notion| notion.id == *id)) {
        return Ok(Write::Refused(Invalid::SuggestionNotion));
    }
    Ok(Write::Done(()))
}

/// Cartes et fiches de la matière, comme on les compare.
fn known(db: &Connection, owner: &ProfileId, subject: &SubjectId) -> Result<Vec<(Key, SupportId)>> {
    let mut statement = db.prepare_cached(
        "SELECT s.id, s.kind = 'card', v.front, v.gaps FROM supports s
         JOIN support_versions v ON v.profile_id = s.profile_id AND v.support_id = s.id
             AND v.version = s.version
         WHERE s.profile_id = ? AND s.subject_id = ? ORDER BY s.created_utc, s.rowid",
    )?;
    let mut rows = statement.query([owner.as_str(), subject.as_str()])?;
    let mut known = Vec::new();
    while let Some(row) = rows.next()? {
        let front: String = row.get(2)?;
        let key = match (row.get(1)?, row.get::<_, Option<String>>(3)?) {
            (true, Some(gaps)) => Key::cloze(&segments(&front, &gaps)?),
            (true, None) => Key::titled(Format::Card, &front),
            (false, _) => Key::titled(Format::Sheet, &front),
        };
        known.push((key, SupportId::new(row.get::<_, String>(0)?)));
    }
    Ok(known)
}

fn subject_of(db: &Connection, owner: &ProfileId, course: &CourseId) -> Result<SubjectId> {
    let (chapter, _) = lineage(db, owner, &Target::Course(course.clone()))?;
    Ok(chapter.subject_id)
}

fn excerpts_of(db: &Connection, owner: &ProfileId, id: &SupportDraftId) -> Result<Vec<Excerpt>> {
    let mut statement = db.prepare_cached(
        "SELECT document_id, text FROM support_draft_excerpts
         WHERE profile_id = ? AND draft_id = ? ORDER BY position",
    )?;
    let rows = statement.query_map([owner.as_str(), id.as_str()], |r| {
        let document: Option<String> = r.get(0)?;
        Ok(Excerpt {
            source: document.map_or(Source::Course, |id| Source::Document(DocumentId::new(id))),
            text: Untrusted::new(&r.get::<_, String>(1)?),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// `notions` sont celles du cours : une autre, disparue depuis, laisse la suggestion au
/// cours. Vrai si une suggestion en attente a perdu la sienne.
fn suggestions_of(
    db: &Connection,
    owner: &ProfileId,
    id: &SupportDraftId,
    notions: &HashSet<NotionId>,
) -> Result<(Vec<Suggestion>, bool)> {
    let mut statement = db.prepare_cached(
        "SELECT id, excerpt, quote, notion_id, content, edited, support_id
         FROM support_draft_items WHERE profile_id = ? AND draft_id = ? ORDER BY position",
    )?;
    let mut rows = statement.query([owner.as_str(), id.as_str()])?;
    let (mut suggestions, mut lost) = (Vec::new(), false);
    while let Some(row) = rows.next()? {
        let notion = row.get::<_, Option<String>>(3)?.map(NotionId::new);
        let support = row.get::<_, Option<String>>(6)?.map(SupportId::new);
        let known = notion.as_ref().is_none_or(|id| notions.contains(id));
        lost |= !known && support.is_none();
        suggestions.push(Suggestion {
            id: SuggestionId::new(row.get::<_, String>(0)?),
            excerpt: row.get::<_, u32>(1)? as usize,
            quote: Untrusted::new(&row.get::<_, String>(2)?),
            notion: notion.filter(|_| known),
            proposal: Proposal::decode(&row.get::<_, String>(4)?).ok_or(UNREADABLE)?,
            edited: row.get(5)?,
            support,
            twin: None,
        });
    }
    Ok((suggestions, lost))
}

fn read(
    db: &Connection,
    owner: &ProfileId,
    id: &SupportDraftId,
) -> Result<Option<(SupportDraft, Course)>> {
    let row: Option<(String, i64, i64, i64, String, String, String)> = db
        .query_row(
            "SELECT course_id, version, created_utc, updated_utc, formats, notions, dropped
             FROM support_drafts WHERE profile_id = ? AND id = ?",
            [owner.as_str(), id.as_str()],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()?;
    let Some((course, version, created_utc, updated_utc, formats, notions, dropped)) = row else {
        return Ok(None);
    };
    let course: Course = read_row(db, owner, &course)?.ok_or(UNREADABLE)?;
    let selection = Selection {
        course: course.id.clone(),
        excerpts: excerpts_of(db, owner, id)?,
        notions: strings(&notions)?.into_iter().map(NotionId::new).collect(),
        formats: (strings(&formats)?.iter())
            .map(|code| Format::from_code(code))
            .collect::<Option<_>>()
            .ok_or(UNREADABLE)?,
    };
    let moved = !matches!(check(db, owner, &course, &selection)?, Write::Done(()));
    let inside = notions_of(db, owner, course.id.as_str())?;
    let inside = inside.into_iter().map(|notion| notion.id).collect();
    let (mut suggestions, lost) = suggestions_of(db, owner, id, &inside)?;
    let outdated = moved || lost;
    let subject = subject_of(db, owner, &course.id)?;
    mark_twins(&mut suggestions, &known(db, owner, &subject)?);
    let draft = SupportDraft {
        id: id.clone(),
        seen: Seen { version, outdated },
        created_utc,
        updated_utc,
        selection,
        outdated,
        suggestions,
        dropped: decode_dropped(&dropped).ok_or(UNREADABLE)?,
    };
    Ok(Some((draft, course)))
}

/// Le brouillon existe, et sa sélection est encore entière.
pub(super) fn intact(db: &Connection, owner: &ProfileId, id: &SupportDraftId) -> Result<bool> {
    Ok(read(db, owner, id)?.is_some_and(|(draft, _)| !draft.outdated))
}

/// Ce qui partirait : les passages choisis, les titres des notions choisies, les formats.
pub(super) fn proposable(
    db: &Connection,
    owner: &ProfileId,
    id: &SupportDraftId,
) -> Result<Write<Outgoing>> {
    let Some((draft, course)) = read(db, owner, id)? else {
        return Ok(Write::Missing);
    };
    if draft.outdated {
        return Ok(Write::Refused(Invalid::OutdatedDraft));
    }
    let titles: HashMap<NotionId, String> = (notions_of(db, owner, course.id.as_str())?)
        .into_iter()
        .map(|notion| (notion.id, notion.details.title))
        .collect();
    let selection = draft.selection;
    Ok(Write::Done(Outgoing {
        stamp: Stamp::Excerpts,
        pages: Some(Vec::new()),
        texts: selection.excerpts.into_iter().map(|e| e.text).collect(),
        // Toutes présentes : le brouillon est à jour.
        notions: (selection.notions.into_iter())
            .filter_map(|id| titles.get(&id).cloned().map(|title| (id, title)))
            .collect(),
        brief: None,
        paper: Vec::new(),
        formats: selection.formats,
    }))
}

fn touch(db: &Connection, owner: &ProfileId, id: &SupportDraftId, now_utc: i64) -> Result<()> {
    db.execute(
        "UPDATE support_drafts SET version = version + 1, updated_utc = ?
         WHERE profile_id = ? AND id = ?",
        params![now_utc, owner.as_str(), id.as_str()],
    )?;
    Ok(())
}

/// Ajoute au brouillon les suggestions gardées, à la suite des autres, et note ce qui est
/// écarté. Les corrections de l'élève ne changent pas.
pub(super) fn receive(
    db: &Connection,
    owner: &ProfileId,
    id: &SupportDraftId,
    proposed: Vec<Proposed>,
    now_utc: i64,
) -> Result<()> {
    let Some((draft, course)) = read(db, owner, id)? else {
        return Ok(());
    };
    let subject = subject_of(db, owner, &course.id)?;
    let known = known(db, owner, &subject)?;
    let (kept, dropped) = sort(proposed, &draft.selection, &known, &draft.suggestions);
    for one in kept {
        let notion = one.notion.and_then(|at| draft.selection.notions.get(at));
        db.execute(
            "INSERT INTO support_draft_items(profile_id, draft_id, position, excerpt, quote,
                 notion_id, content)
             SELECT ?1, ?2, coalesce(max(position) + 1, 0), ?3, ?4, ?5, ?6
             FROM support_draft_items WHERE profile_id = ?1 AND draft_id = ?2",
            params![
                owner.as_str(),
                id.as_str(),
                one.excerpt as i64,
                one.quote.as_untrusted(),
                notion.map(NotionId::as_str),
                one.proposal.encode()
            ],
        )?;
    }
    db.execute(
        "UPDATE support_drafts SET dropped = ? WHERE profile_id = ? AND id = ?",
        params![encode_dropped(&dropped), owner.as_str(), id.as_str()],
    )?;
    touch(db, owner, id, now_utc)
}

/// Une page retirée emporte les brouillons qui citent son document : leurs passages et
/// leurs suggestions en viennent peut-être. Leurs tâches partent avec eux.
pub(super) fn forget_text(db: &Connection, owner: &ProfileId, document: &DocumentId) -> Result<()> {
    db.execute(
        "DELETE FROM support_drafts WHERE profile_id = ?1 AND id IN (
             SELECT draft_id FROM support_draft_excerpts
             WHERE profile_id = ?1 AND document_id = ?2)",
        [owner.as_str(), document.as_str()],
    )?;
    Ok(())
}

impl SupportDrafts for Store {
    type Error = StoreError;

    fn purge_support_drafts(&self, owner: &ProfileId, before_utc: i64) -> Result<()> {
        self.0.execute(
            "DELETE FROM support_drafts WHERE profile_id = ? AND updated_utc <= ?",
            params![owner.as_str(), before_utc],
        )?;
        Ok(())
    }

    fn insert_support_draft(
        &self,
        owner: &ProfileId,
        selection: &Selection,
        now_utc: i64,
    ) -> Result<Write<SupportDraft>> {
        self.committed(|db| {
            let Some(course) = read_row::<Course>(db, owner, selection.course.as_str())? else {
                return Ok(Write::Missing);
            };
            done!(check(db, owner, &course, selection));
            let formats: Vec<&str> = selection.formats.iter().map(|f| f.code()).collect();
            let notions: Vec<&str> = selection.notions.iter().map(NotionId::as_str).collect();
            let id: String = db.query_row(
                "INSERT INTO support_drafts(profile_id, course_id, created_utc, updated_utc,
                     formats, notions)
                 VALUES (?1, ?2, ?3, ?3, ?4, ?5) RETURNING id",
                params![
                    owner.as_str(),
                    course.id.as_str(),
                    now_utc,
                    json!(formats).to_string(),
                    json!(notions).to_string()
                ],
                |r| r.get(0),
            )?;
            for (position, excerpt) in (0_i64..).zip(&selection.excerpts) {
                let document = match &excerpt.source {
                    Source::Course => None,
                    Source::Document(id) => Some(id.as_str()),
                };
                db.execute(
                    "INSERT INTO support_draft_excerpts(profile_id, draft_id, position,
                         document_id, text)
                     VALUES (?, ?, ?, ?, ?)",
                    params![
                        owner.as_str(),
                        id,
                        position,
                        document,
                        excerpt.text.as_untrusted()
                    ],
                )?;
            }
            let draft = read(db, owner, &SupportDraftId::new(id))?;
            Ok(draft.map_or(Write::Missing, |(draft, _)| Write::Done(draft)))
        })
    }

    fn load_support_draft(
        &self,
        owner: &ProfileId,
        id: &SupportDraftId,
    ) -> Result<Option<SupportDraft>> {
        Ok(read(&*self.reading()?, owner, id)?.map(|(draft, _)| draft))
    }

    fn list_support_drafts(&self, owner: &ProfileId) -> Result<Vec<SupportDraft>> {
        let tx = self.reading()?;
        let mut statement = tx.prepare(
            "SELECT id FROM support_drafts WHERE profile_id = ?
             ORDER BY updated_utc DESC, rowid DESC",
        )?;
        let ids = statement
            .query_map([owner.as_str()], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut drafts = Vec::new();
        for id in ids {
            drafts.extend(read(&tx, owner, &SupportDraftId::new(id))?.map(|(draft, _)| draft));
        }
        Ok(drafts)
    }

    fn change_suggestion(
        &self,
        owner: &ProfileId,
        id: &SupportDraftId,
        seen: &Seen,
        suggestion: &SuggestionId,
        edit: Option<&Edit>,
        now_utc: i64,
    ) -> Result<Write<SupportDraft>> {
        self.committed(|db| {
            let Some((draft, course)) = read(db, owner, id)? else {
                return Ok(Write::Missing);
            };
            let Some(current) = draft.suggestions.iter().find(|one| one.id == *suggestion) else {
                return Ok(Write::Missing);
            };
            if current.support.is_some() {
                return Ok(Write::Refused(Invalid::SuggestionAccepted));
            }
            if draft.seen != *seen {
                return Ok(Write::Stale);
            }
            let key = [owner.as_str(), id.as_str(), suggestion.as_str()];
            match edit {
                None => {
                    db.execute(
                        "DELETE FROM support_draft_items
                         WHERE profile_id = ? AND draft_id = ? AND id = ?",
                        key,
                    )?;
                }
                Some(Edit { proposal, notion }) => {
                    if let Some(notion) = notion {
                        let inside = notions_of(db, owner, course.id.as_str())?;
                        if !inside.iter().any(|known| known.id == *notion) {
                            return Ok(Write::Refused(Invalid::SuggestionNotion));
                        }
                    }
                    let content = match proposal.kept() {
                        Ok(content) => content,
                        Err(cause) => return Ok(Write::Refused(cause)),
                    };
                    db.execute(
                        "UPDATE support_draft_items SET content = ?4, notion_id = ?5, edited = 1
                         WHERE profile_id = ?1 AND draft_id = ?2 AND id = ?3",
                        params![
                            key[0],
                            key[1],
                            key[2],
                            content,
                            notion.as_ref().map(NotionId::as_str)
                        ],
                    )?;
                }
            }
            touch(db, owner, id, now_utc)?;
            let draft = read(db, owner, id)?;
            Ok(draft.map_or(Write::Missing, |(draft, _)| Write::Done(draft)))
        })
    }

    fn accept_suggestions(
        &self,
        owner: &ProfileId,
        id: &SupportDraftId,
        seen: &Seen,
        chosen: &[SuggestionId],
        despite_duplicates: bool,
        now_utc: i64,
    ) -> Result<Write<Vec<(SuggestionId, SupportId)>>> {
        self.committed(|db| {
            let Some((draft, course)) = read(db, owner, id)? else {
                return Ok(Write::Missing);
            };
            let mut wanted: Vec<&Suggestion> = Vec::new();
            for one in chosen {
                let Some(found) = draft.suggestions.iter().find(|s| s.id == *one) else {
                    return Ok(Write::Missing);
                };
                if !wanted.iter().any(|other| other.id == found.id) {
                    wanted.push(found);
                }
            }
            // Une validation répétée part de l'état d'avant : elle n'est pas périmée.
            if wanted.iter().any(|one| one.support.is_none()) && draft.seen != *seen {
                return Ok(Write::Stale);
            }
            let subject = subject_of(db, owner, &course.id)?;
            let known = known(db, owner, &subject)?;
            let mut taken: HashSet<Key> = known.into_iter().map(|(key, _)| key).collect();
            let mut created = Vec::new();
            let mut wrote = false;
            for one in wanted {
                if let Some(support) = &one.support {
                    created.push((one.id.clone(), support.clone()));
                    continue;
                }
                let proposal = match one.proposal.clone().normalized() {
                    Ok(proposal) => proposal,
                    Err(cause) => return Ok(Write::Refused(cause)),
                };
                if !taken.insert(proposal.key()) && !despite_duplicates {
                    return Ok(Write::Refused(Invalid::DuplicateSupport));
                }
                let target = match &one.notion {
                    Some(notion) => Target::Notion(notion.clone()),
                    None => Target::Course(course.id.clone()),
                };
                let card = |content| Draft {
                    subject_id: subject.clone(),
                    deck_id: None,
                    content,
                    links: vec![target.clone()],
                };
                let support = done!(match proposal {
                    Proposal::Card { front, back } => {
                        supports::create(db, owner, &card(Content::Card { front, back }))
                    }
                    Proposal::Cloze { segments } => {
                        supports::create(db, owner, &card(Content::Cloze { segments }))
                    }
                    Proposal::Sheet(sheet) => {
                        sheets::create(db, owner, &subject, &sheet, std::slice::from_ref(&target))
                    }
                });
                db.execute(
                    "UPDATE support_draft_items SET support_id = ?
                     WHERE profile_id = ? AND draft_id = ? AND id = ?",
                    [
                        support.id.as_str(),
                        owner.as_str(),
                        id.as_str(),
                        one.id.as_str(),
                    ],
                )?;
                created.push((one.id.clone(), support.id));
                wrote = true;
            }
            if wrote {
                touch(db, owner, id, now_utc)?;
            }
            Ok(Write::Done(created))
        })
    }

    fn delete_support_draft(
        &self,
        owner: &ProfileId,
        id: &SupportDraftId,
        now_utc: i64,
    ) -> Result<bool> {
        let tx = self.writing()?;
        // Note d'abord ce qui reste à effacer chez le fournisseur.
        extractions::cancel(&tx, owner, Some(&id.into()), now_utc)?;
        let deleted = tx.execute(
            "DELETE FROM support_drafts WHERE profile_id = ? AND id = ?",
            [owner.as_str(), id.as_str()],
        )?;
        tx.commit()?;
        Ok(deleted > 0)
    }
}
