use super::{
    Result, Store, StoreError,
    courses::{Record, courses_of, exists, lineage, notions_of, read},
};
use crate::{
    domain::{
        course::{Chapter, ChapterId, Course, CourseId, Notion, NotionId},
        cycle::{Cycle, Target},
        profile::{Invalid, ProfileId},
        review::ReviewId,
        subject::{SubjectId, name_key},
        support::{
            Answer, Content, Deck, DeckId, Draft, Face, Filter, Kind, Piece, Revision, Segment,
            Support, SupportId, cut, cut_with, layout,
        },
    },
    usecases::{courses::Write, supports::Supports},
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::{borrow::Cow, ops::Range};

impl Record for Deck {
    const TABLE: &'static str = "decks";
    const COLUMNS: &'static str = "id, subject_id, version, created_utc, name";
    fn decode(row: &Row<'_>) -> Result<Self> {
        Ok(Self {
            id: DeckId::new(row.get::<_, String>(0)?),
            subject_id: SubjectId::new(row.get::<_, String>(1)?),
            version: row.get(2)?,
            created_utc: row.get(3)?,
            name: row.get(4)?,
        })
    }
}

impl Supports for Store {
    type Error = StoreError;

    fn insert_deck(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        name: &str,
    ) -> Result<Write<Deck>> {
        self.committed(|db| {
            if !exists(db, "subjects", owner, subject.as_str())? {
                return Ok(Write::Missing);
            }
            if deck_taken(db, owner, subject, name, None)? {
                return Ok(Write::Refused(Invalid::DuplicateDeck));
            }
            let id: String = db.query_row(
                "INSERT INTO decks(profile_id, subject_id, name) VALUES (?, ?, ?) RETURNING id",
                [owner.as_str(), subject.as_str(), name],
                |r| r.get(0),
            )?;
            require_deck(db, owner, &id).map(Write::Done)
        })
    }

    fn list_decks(
        &self,
        owner: &ProfileId,
        subject: Option<&SubjectId>,
    ) -> Result<Option<Vec<Deck>>> {
        let tx = self.reading()?;
        let known = match subject {
            Some(subject) => exists(&tx, "subjects", owner, subject.as_str())?,
            None => profile_exists(&tx, owner)?,
        };
        if !known {
            return Ok(None);
        }
        decks_of(&tx, owner, subject).map(Some)
    }

    fn rename_deck(
        &self,
        owner: &ProfileId,
        id: &DeckId,
        version: i64,
        name: &str,
    ) -> Result<Write<Deck>> {
        self.committed(|db| {
            let Some(current) = read::<Deck>(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            if current.name == name {
                return Ok(Write::Done(current));
            }
            if deck_taken(db, owner, &current.subject_id, name, Some(id))? {
                return Ok(Write::Refused(Invalid::DuplicateDeck));
            }
            db.execute(
                "UPDATE decks SET name = ?, version = version + 1
                 WHERE profile_id = ? AND id = ?",
                [name, owner.as_str(), id.as_str()],
            )?;
            require_deck(db, owner, id.as_str()).map(Write::Done)
        })
    }

    fn delete_deck(&self, owner: &ProfileId, id: &DeckId, version: i64) -> Result<Write<()>> {
        self.committed(|db| {
            let Some(current) = read::<Deck>(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            db.execute(
                "UPDATE supports SET deck_id = NULL WHERE profile_id = ? AND deck_id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            db.execute(
                "DELETE FROM decks WHERE profile_id = ? AND id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            Ok(Write::Done(()))
        })
    }

    fn insert_support(&self, owner: &ProfileId, draft: &Draft) -> Result<Write<Support>> {
        self.committed(|db| {
            let subject = &draft.subject_id;
            if !exists(db, "subjects", owner, subject.as_str())? {
                return Ok(Write::Missing);
            }
            if let Some(deck) = &draft.deck_id {
                done!(deck_in(db, owner, deck, subject));
            }
            for target in &draft.links {
                done!(target_in(db, owner, target, subject));
            }
            let id: String = db.query_row(
                "INSERT INTO supports(profile_id, subject_id, deck_id, kind)
                 VALUES (?, ?, ?, ?) RETURNING id",
                params![
                    owner.as_str(),
                    subject.as_str(),
                    draft.deck_id.as_ref().map(DeckId::as_str),
                    kind_name(draft.content.kind()),
                ],
                |r| r.get(0),
            )?;
            write_version(db, owner, &id, 1, &draft.content)?;
            for target in &draft.links {
                link(db, owner, &id, target)?;
            }
            require_support(db, owner, &id).map(Write::Done)
        })
    }

    fn load_support(&self, owner: &ProfileId, id: &SupportId) -> Result<Option<Support>> {
        read_support(&*self.reading()?, owner, id.as_str())
    }

    fn update_support(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: i64,
        content: &Content,
    ) -> Result<Write<Support>> {
        self.committed(|db| {
            let Some(current) = read_support(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            // Une carte ne devient pas une fiche, ni l'inverse.
            if kind_of(&current.face) != content.kind() {
                return Ok(Write::Refused(Invalid::SupportKind));
            }
            let (front, back, gaps) = columns(content);
            let unchanged: bool = db.query_row(
                "SELECT front = ? AND back = ? AND gaps IS ? FROM support_versions
                 WHERE profile_id = ? AND support_id = ? AND version = ?",
                params![front, back, gaps, owner.as_str(), id.as_str(), version],
                |r| r.get(0),
            )?;
            if unchanged {
                return Ok(Write::Done(current));
            }
            // Un texte simple à la place des blocs perdrait la structure (#48).
            let structured: bool = db.query_row(
                "SELECT blocks IS NOT NULL FROM support_versions
                 WHERE profile_id = ? AND support_id = ? AND version = ?",
                params![owner.as_str(), id.as_str(), version],
                |r| r.get(0),
            )?;
            if structured {
                return Ok(Write::Refused(Invalid::StructuredSheet));
            }
            write_version(db, owner, id.as_str(), version + 1, content)?;
            db.execute(
                "UPDATE supports SET version = version + 1 WHERE profile_id = ? AND id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            require_support(db, owner, id.as_str()).map(Write::Done)
        })
    }

    fn place_card(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        deck: Option<&DeckId>,
    ) -> Result<Write<Support>> {
        self.committed(|db| {
            let Some(current) = read_support(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if let Some(deck) = deck {
                if kind_of(&current.face) != Kind::Card {
                    return Ok(Write::Refused(Invalid::NotACard));
                }
                done!(deck_in(db, owner, deck, &current.subject_id));
            }
            db.execute(
                "UPDATE supports SET deck_id = ? WHERE profile_id = ? AND id = ?",
                params![deck.map(DeckId::as_str), owner.as_str(), id.as_str()],
            )?;
            require_support(db, owner, id.as_str()).map(Write::Done)
        })
    }

    fn set_link(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        target: &Target,
        linked: bool,
    ) -> Result<Write<Support>> {
        self.committed(|db| {
            let Some(current) = read_support(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            done!(target_in(db, owner, target, &current.subject_id));
            if linked {
                link(db, owner, id.as_str(), target)?;
            } else {
                let (column, target) = link_parts(target);
                db.execute(
                    &format!(
                        "DELETE FROM support_links
                         WHERE profile_id = ? AND support_id = ? AND {column} = ?"
                    ),
                    [owner.as_str(), id.as_str(), target],
                )?;
            }
            require_support(db, owner, id.as_str()).map(Write::Done)
        })
    }

    fn delete_support(&self, owner: &ProfileId, id: &SupportId, version: i64) -> Result<Write<()>> {
        self.committed(|db| {
            let Some(current) = read_support(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            // Rédactions et liaisons partent avec lui, par les clés étrangères.
            db.execute(
                "DELETE FROM supports WHERE profile_id = ? AND id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            Ok(Write::Done(()))
        })
    }

    fn list_supports(
        &self,
        owner: &ProfileId,
        kind: Kind,
        filter: &Filter,
    ) -> Result<Option<Vec<Support>>> {
        let tx = self.reading()?;
        let mut known = profile_exists(&tx, owner)?;
        if let Some(subject) = &filter.subject {
            known &= exists(&tx, "subjects", owner, subject.as_str())?;
        }
        if let Some(deck) = &filter.deck {
            known &= exists(&tx, Deck::TABLE, owner, deck.as_str())?;
        }
        if let Some(target) = &filter.within {
            known &= target_exists(&tx, owner, target)?;
        }
        if !known {
            return Ok(None);
        }
        let within = filter
            .within
            .as_ref()
            .map(|target| content_of(&tx, owner, target))
            .transpose()?;
        let mut supports = all_of(&tx, owner, kind)?;
        supports.retain(|s| {
            filter.subject.as_ref().is_none_or(|id| s.subject_id == *id)
                && filter
                    .deck
                    .as_ref()
                    .is_none_or(|id| s.deck_id.as_ref() == Some(id))
                && within.as_ref().is_none_or(|within| linked_to(s, within))
        });
        Ok(Some(supports))
    }

    fn review_supports(&self, owner: &ProfileId, review: &ReviewId) -> Result<Write<Vec<Support>>> {
        let tx = self.reading()?;
        let session: Option<(String, bool)> = tx
            .query_row(
                "SELECT cycle_id, score IS NOT NULL FROM reviews
                 WHERE profile_id = ? AND id = ?",
                [owner.as_str(), review.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((cycle, scored)) = session else {
            return Ok(Write::Missing);
        };
        if !scored {
            return Ok(Write::Refused(Invalid::MissingRecallScore));
        }
        let cycle: Cycle = super::courses::require(&tx, owner, &cycle)?;
        Ok(Write::Done(reachable(&tx, owner, &cycle)?))
    }

    fn list_revisions(&self, owner: &ProfileId, id: &SupportId) -> Result<Option<Vec<Revision>>> {
        let tx = self.reading()?;
        let Some(current) = read_support(&tx, owner, id.as_str())? else {
            return Ok(None);
        };
        let kind = kind_of(&current.face);
        let mut statement = tx.prepare(
            "SELECT version, created_utc, front, CASE WHEN ?3 THEN back ELSE '' END, gaps
             FROM support_versions WHERE profile_id = ?1 AND support_id = ?2 ORDER BY version",
        )?;
        let mut rows =
            statement.query(params![owner.as_str(), id.as_str(), kind == Kind::Sheet])?;
        let mut revisions = Vec::new();
        while let Some(row) = rows.next()? {
            revisions.push(Revision {
                version: row.get(0)?,
                created_utc: row.get(1)?,
                face: face(kind, row.get(2)?, row.get(3)?, row.get(4)?)?,
            });
        }
        Ok(Some(revisions))
    }

    fn load_answer(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: Option<i64>,
    ) -> Result<Option<Answer>> {
        let row: Option<(String, String, Option<String>)> = self
            .0
            .query_row(
                "SELECT v.front, v.back, v.gaps FROM supports s
                 JOIN support_versions v ON v.profile_id = s.profile_id AND v.support_id = s.id
                     AND v.version = coalesce(?3, s.version)
                 WHERE s.profile_id = ?1 AND s.id = ?2 AND s.kind = 'card'",
                params![owner.as_str(), id.as_str(), version],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        row.map(|(front, back, gaps)| match gaps {
            None => Ok(Answer::Back(back)),
            Some(gaps) => segments(&front, &gaps).map(Answer::Cloze),
        })
        .transpose()
    }
}

impl Store {
    /// Valide les liaisons et chaque rédaction sans rien en construire, pour la
    /// sauvegarde (#42) : un texte à trous fabriqué peut en avoir des millions.
    pub(super) fn check_support(&self, owner: &ProfileId, id: &SupportId) -> Result<()> {
        check(&*self.reading()?, owner, id)
    }
}

fn kind_from(code: &str) -> Result<Kind> {
    match code {
        "card" => Ok(Kind::Card),
        "sheet" => Ok(Kind::Sheet),
        _ => Err(StoreError::Unreadable("genre de support")),
    }
}

fn profile_exists(db: &Connection, owner: &ProfileId) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
        [owner.as_str()],
        |r| r.get(0),
    )?)
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Card => "card",
        Kind::Sheet => "sheet",
    }
}

pub(super) fn kind_of(face: &Face) -> Kind {
    match face {
        Face::Card { .. } | Face::Cloze { .. } => Kind::Card,
        Face::Sheet { .. } => Kind::Sheet,
    }
}

/// `back` d'un texte à trous : jamais lu, mais 0012 le veut non vide.
const UNUSED_BACK: &str = "-";

/// Colonnes `front`, `back` et `gaps`.
fn columns(content: &Content) -> (Cow<'_, str>, Cow<'_, str>, Option<String>) {
    match content {
        Content::Card { front, back } => (front.into(), back.into(), None),
        Content::Sheet { title, body } => (title.into(), body.into(), None),
        Content::Cloze { segments } => {
            let (text, gaps) = layout(segments);
            let gaps: Vec<String> = gaps
                .iter()
                .map(|gap| format!("{}-{}", gap.start, gap.end))
                .collect();
            (text.into(), UNUSED_BACK.into(), Some(gaps.join(",")))
        }
    }
}

/// Texte à trous relu de ses colonnes `front` et `gaps`.
fn segments(text: &str, gaps: &str) -> Result<Vec<Segment>> {
    cut(text, ranges(gaps)).ok_or(StoreError::Unreadable("texte à trous"))
}

/// Positions des trous telles qu'enregistrées.
fn ranges(gaps: &str) -> impl Iterator<Item = Option<Range<usize>>> {
    gaps.split(',').map(|gap| {
        let (start, end) = gap.split_once('-')?;
        Some(start.parse().ok()?..end.parse().ok()?)
    })
}

/// `back` n'est repris que pour une fiche, et les solutions d'un texte à trous ne
/// sortent pas d'ici.
fn face(kind: Kind, front: String, back: String, gaps: Option<String>) -> Result<Face> {
    Ok(match (kind, gaps) {
        (Kind::Card, None) => Face::Card { front },
        (Kind::Card, Some(gaps)) => Face::Cloze {
            pieces: segments(&front, &gaps)?
                .into_iter()
                .map(|segment| match segment {
                    Segment::Text(text) => Piece::Text(text),
                    Segment::Hidden(_) => Piece::Gap,
                })
                .collect(),
        },
        (Kind::Sheet, None) => Face::Sheet {
            title: front,
            body: back,
        },
        (Kind::Sheet, Some(_)) => return Err(StoreError::Unreadable("fiche à trous")),
    })
}

fn write_version(
    db: &Connection,
    owner: &ProfileId,
    support: &str,
    version: i64,
    content: &Content,
) -> Result<()> {
    let (front, back, gaps) = columns(content);
    db.execute(
        "INSERT INTO support_versions(profile_id, support_id, version, front, back, gaps)
         VALUES (?, ?, ?, ?, ?, ?)",
        params![owner.as_str(), support, version, front, back, gaps],
    )?;
    Ok(())
}

fn require_deck(db: &Connection, owner: &ProfileId, id: &str) -> Result<Deck> {
    super::courses::require(db, owner, id)
}

fn decks_of(db: &Connection, owner: &ProfileId, subject: Option<&SubjectId>) -> Result<Vec<Deck>> {
    let mut statement = db.prepare(&format!(
        "SELECT {} FROM decks WHERE profile_id = ?1 AND (?2 IS NULL OR subject_id = ?2)
         ORDER BY created_utc, rowid",
        Deck::COLUMNS
    ))?;
    let mut rows = statement.query(params![owner.as_str(), subject.map(SubjectId::as_str)])?;
    let mut decks = Vec::new();
    while let Some(row) = rows.next()? {
        decks.push(Deck::decode(row)?);
    }
    Ok(decks)
}

/// Comparés ici, comme les titres de chapitre : SQLite ne met pas les lettres
/// accentuées en minuscules.
fn deck_taken(
    db: &Connection,
    owner: &ProfileId,
    subject: &SubjectId,
    name: &str,
    except: Option<&DeckId>,
) -> Result<bool> {
    let key = name_key(name);
    Ok(decks_of(db, owner, Some(subject))?
        .iter()
        .any(|d| Some(&d.id) != except && name_key(&d.name) == key))
}

/// Le paquet existe dans ce profil et dans la matière du support.
fn deck_in(
    db: &Connection,
    owner: &ProfileId,
    deck: &DeckId,
    subject: &SubjectId,
) -> Result<Write<()>> {
    Ok(match read::<Deck>(db, owner, deck.as_str())? {
        None => Write::Missing,
        Some(deck) if deck.subject_id != *subject => Write::Refused(Invalid::SupportSubject),
        Some(_) => Write::Done(()),
    })
}

/// Colonne de `support_links` et identifiant.
fn link_parts(target: &Target) -> (&'static str, &str) {
    match target {
        Target::Chapter(id) => ("chapter_id", id.as_str()),
        Target::Course(id) => ("course_id", id.as_str()),
        Target::Notion(id) => ("notion_id", id.as_str()),
    }
}

fn target_exists(db: &Connection, owner: &ProfileId, target: &Target) -> Result<bool> {
    let table = match target {
        Target::Chapter(_) => Chapter::TABLE,
        Target::Course(_) => Course::TABLE,
        Target::Notion(_) => Notion::TABLE,
    };
    exists(db, table, owner, link_parts(target).1)
}

/// La cible existe dans ce profil et dans la matière du support.
pub(super) fn target_in(
    db: &Connection,
    owner: &ProfileId,
    target: &Target,
    subject: &SubjectId,
) -> Result<Write<()>> {
    if !target_exists(db, owner, target)? {
        return Ok(Write::Missing);
    }
    let (chapter, _) = lineage(db, owner, target)?;
    Ok(if chapter.subject_id == *subject {
        Write::Done(())
    } else {
        Write::Refused(Invalid::SupportSubject)
    })
}

/// Une liaison déjà posée ne change rien.
pub(super) fn link(
    db: &Connection,
    owner: &ProfileId,
    support: &str,
    target: &Target,
) -> Result<()> {
    let (column, target) = link_parts(target);
    db.execute(
        &format!(
            "INSERT OR IGNORE INTO support_links(profile_id, support_id, {column})
             VALUES (?, ?, ?)"
        ),
        [owner.as_str(), support, target],
    )?;
    Ok(())
}

/// Supports proposés pour un cycle : ce qu'il fait réviser et ce qui le
/// contient, cartes d'abord.
pub(super) fn reachable(db: &Connection, owner: &ProfileId, cycle: &Cycle) -> Result<Vec<Support>> {
    let mut reached = content_of(db, owner, &cycle.target)?;
    let (chapter, course) = lineage(db, owner, &cycle.target)?;
    reached.push(Target::Chapter(chapter.id));
    reached.extend(course.map(|c| Target::Course(c.id)));
    let mut supports = all_of(db, owner, Kind::Card)?;
    supports.extend(all_of(db, owner, Kind::Sheet)?);
    supports.retain(|s| linked_to(s, &reached));
    Ok(supports)
}

/// La cible et ce qu'elle contient.
fn content_of(db: &Connection, owner: &ProfileId, target: &Target) -> Result<Vec<Target>> {
    let mut content = vec![target.clone()];
    let courses: Vec<CourseId> = match target {
        Target::Chapter(chapter) => {
            let courses = courses_of(db, owner, chapter.as_str())?;
            let courses: Vec<CourseId> = courses.into_iter().map(|c| c.id).collect();
            content.extend(courses.iter().cloned().map(Target::Course));
            courses
        }
        Target::Course(course) => vec![course.clone()],
        Target::Notion(_) => Vec::new(),
    };
    for course in courses {
        let notions = notions_of(db, owner, course.as_str())?;
        content.extend(notions.into_iter().map(|n| Target::Notion(n.id)));
    }
    Ok(content)
}

fn linked_to(support: &Support, targets: &[Target]) -> bool {
    support.links.iter().any(|link| targets.contains(link))
}

fn links_of(db: &Connection, owner: &ProfileId, support: &str) -> Result<Vec<Target>> {
    let mut statement = db.prepare(
        "SELECT chapter_id, course_id, notion_id FROM support_links
         WHERE profile_id = ? AND support_id = ? ORDER BY rowid",
    )?;
    let mut rows = statement.query([owner.as_str(), support])?;
    let mut links = Vec::new();
    while let Some(row) = rows.next()? {
        let ids: [Option<String>; 3] = [row.get(0)?, row.get(1)?, row.get(2)?];
        links.push(match ids {
            [Some(id), None, None] => Target::Chapter(ChapterId::new(id)),
            [None, Some(id), None] => Target::Course(CourseId::new(id)),
            [None, None, Some(id)] => Target::Notion(NotionId::new(id)),
            _ => return Err(StoreError::Unreadable("liaison d'un support")),
        });
    }
    Ok(links)
}

/// Le verso d'une carte n'est pas lu, les solutions d'un texte à trous ne sont pas
/// rendues.
pub(super) fn read_support(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
) -> Result<Option<Support>> {
    let row = db
        .query_row(
            "SELECT s.subject_id, s.deck_id, s.kind, s.version, s.created_utc, v.front,
                 CASE s.kind WHEN 'sheet' THEN v.back ELSE '' END, v.gaps
             FROM supports s
             JOIN support_versions v ON v.profile_id = s.profile_id AND v.support_id = s.id
                 AND v.version = s.version
             WHERE s.profile_id = ? AND s.id = ?",
            [owner.as_str(), id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, Option<String>>(7)?,
                ))
            },
        )
        .optional()?;
    let Some((subject, deck, kind, version, created_utc, front, back, gaps)) = row else {
        return Ok(None);
    };
    let kind = kind_from(&kind)?;
    Ok(Some(Support {
        id: SupportId::new(id),
        subject_id: SubjectId::new(subject),
        deck_id: deck.map(DeckId::new),
        version,
        created_utc,
        face: face(kind, front, back, gaps)?,
        links: links_of(db, owner, id)?,
    }))
}

pub(super) fn require_support(db: &Connection, owner: &ProfileId, id: &str) -> Result<Support> {
    read_support(db, owner, id)?.ok_or(StoreError::Unreadable("support"))
}

fn all_of(db: &Connection, owner: &ProfileId, kind: Kind) -> Result<Vec<Support>> {
    let mut statement = db.prepare(
        "SELECT id FROM supports WHERE profile_id = ? AND kind = ? ORDER BY created_utc, rowid",
    )?;
    let mut rows = statement.query([owner.as_str(), kind_name(kind)])?;
    let mut supports = Vec::new();
    while let Some(row) = rows.next()? {
        supports.push(require_support(db, owner, &row.get::<_, String>(0)?)?);
    }
    Ok(supports)
}

/// Relit tout ce que la base garde de ce support, comme le ferait l'application.
pub(super) fn check(tx: &Connection, owner: &ProfileId, id: &SupportId) -> Result<()> {
    let kind: String = tx.query_row(
        "SELECT kind FROM supports WHERE profile_id = ? AND id = ?",
        [owner.as_str(), id.as_str()],
        |r| r.get(0),
    )?;
    let kind = kind_from(&kind)?;
    links_of(tx, owner, id.as_str())?;
    let mut statement = tx.prepare_cached(
        "SELECT front, gaps FROM support_versions WHERE profile_id = ? AND support_id = ?",
    )?;
    let mut rows = statement.query([owner.as_str(), id.as_str()])?;
    while let Some(row) = rows.next()? {
        let Some(gaps) = row.get::<_, Option<String>>(1)? else {
            continue;
        };
        if kind == Kind::Sheet {
            return Err(StoreError::Unreadable("fiche à trous"));
        }
        let front: String = row.get(0)?;
        cut_with(&front, ranges(&gaps), |_, _| {})
            .ok_or(StoreError::Unreadable("texte à trous"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::{Error, supports};

    /// Base du schéma précédent, avec une matière et un cours déjà saisis.
    fn upgraded() -> (Store, ProfileId, SupportId) {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 11).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A'), ('b', 'B');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100),
                 ('h', 'a', 'Histoire', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions');
             INSERT INTO courses(id, profile_id, chapter_id, day)
             VALUES ('s', 'a', 'c', '2026-12-21')",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let a = ProfileId::new("a");
        let draft = Draft {
            subject_id: SubjectId::new("m"),
            deck_id: None,
            content: Content::Card {
                front: "Recto".into(),
                back: "Verso".into(),
            },
            links: vec![Target::Course(CourseId::new("s"))],
        };
        let id = supports::create(&store, &a, draft).unwrap().id;
        (store, a, id)
    }

    #[test]
    fn a_failed_edit_keeps_the_text_and_the_version() {
        let (store, a, id) = upgraded();
        let before = supports::history(&store, &a, &id).unwrap();
        // La panne survient après l'ajout de la rédaction.
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE UPDATE ON supports
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let content = Content::Card {
            front: "Autre".into(),
            back: "Autre".into(),
        };
        let failed = supports::edit(&store, &a, &id, 1, content);
        assert!(matches!(failed, Err(Error::Storage(_))));
        assert_eq!(supports::history(&store, &a, &id).unwrap(), before);
        let answer = supports::reveal(&store, &a, &id).unwrap();
        assert_eq!(answer, Answer::Back("Verso".into()));
    }

    #[test]
    fn a_failed_link_creates_no_support() {
        let (store, a, id) = upgraded();
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE INSERT ON support_links
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let draft = Draft {
            subject_id: SubjectId::new("m"),
            deck_id: None,
            content: Content::Sheet {
                title: "T".into(),
                body: "C".into(),
            },
            links: vec![Target::Chapter(ChapterId::new("c"))],
        };
        let failed = supports::create(&store, &a, draft);
        assert!(matches!(failed, Err(Error::Storage(_))));
        let sheets = supports::library(&store, &a, Kind::Sheet, &Filter::default());
        assert_eq!(sheets, Ok(vec![]));
        assert!(supports::support(&store, &a, &id).is_ok());
    }

    /// Une carte enregistrée avant le texte à trous se lit, se révèle et se corrige.
    #[test]
    fn cards_written_before_cloze_texts_are_unchanged() {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 13).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO supports(id, profile_id, subject_id, kind) VALUES ('k', 'a', 'm', 'card');
             INSERT INTO support_versions(profile_id, support_id, version, front, back)
             VALUES ('a', 'k', 1, 'Recto', 'Verso')",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let (a, id) = (ProfileId::new("a"), SupportId::new("k"));
        let card = supports::support(&store, &a, &id).unwrap();
        let front = Face::Card {
            front: "Recto".into(),
        };
        assert_eq!(card.face, front);
        let back = Answer::Back("Verso".into());
        assert_eq!(supports::reveal(&store, &a, &id), Ok(back.clone()));
        // La rédaction déjà enregistrée n'est pas réécrite en la renvoyant.
        let same = Content::Card {
            front: "Recto".into(),
            back: "Verso".into(),
        };
        assert_eq!(supports::edit(&store, &a, &id, 1, same), Ok(card));
        let segments = vec![Segment::Hidden("Verso".into())];
        let content = Content::Cloze { segments };
        assert_eq!(
            supports::edit(&store, &a, &id, 1, content).unwrap().version,
            2
        );
        assert_eq!(supports::reveal_revision(&store, &a, &id, 1), Ok(back));
    }

    /// Des bornes abîmées se signalent, sans rien montrer du texte.
    #[test]
    fn damaged_gaps_are_refused() {
        let (store, a, id) = upgraded();
        for gaps in [
            "", "x", "0-", "3-1", "0-99", "0-0", "2-3,0-2", "0-3,2-3", "1-2",
        ] {
            // « é » occupe deux octets : « 1-2 » le couperait.
            let damaged = store.0.execute(
                "UPDATE support_versions SET front = 'été', gaps = ?",
                [gaps],
            );
            if gaps.is_empty() {
                assert!(damaged.is_err());
                continue;
            }
            damaged.unwrap();
            let unreadable = Err(Error::Storage(StoreError::Unreadable("texte à trous")));
            assert_eq!(supports::support(&store, &a, &id), unreadable, "{gaps}");
            assert!(supports::reveal(&store, &a, &id).is_err(), "{gaps}");
        }
    }

    /// Les contraintes tiennent sans passer par les cas d'usage.
    #[test]
    fn the_database_refuses_impossible_supports() {
        let (store, a, id) = upgraded();
        let deck = supports::create_deck(&store, &a, &SubjectId::new("h"), "Dates").unwrap();
        let run = |sql: String| store.0.execute(&sql, []).map_err(|e| e.to_string());
        let id = id.as_str();
        let deck = deck.id.as_str();
        for (sql, constraint) in [
            (
                format!("UPDATE supports SET deck_id = '{deck}' WHERE id = '{id}'"),
                "FOREIGN KEY",
            ),
            (
                "UPDATE supports SET kind = 'sheet', deck_id = 'x'".into(),
                "CHECK",
            ),
            (
                format!(
                    "INSERT INTO support_links(profile_id, support_id, course_id)
                     VALUES ('b', '{id}', 's')"
                ),
                "FOREIGN KEY",
            ),
            (
                format!(
                    "INSERT INTO support_links(profile_id, support_id, course_id)
                     VALUES ('a', '{id}', 's')"
                ),
                "UNIQUE",
            ),
            (
                format!(
                    "INSERT INTO support_links(profile_id, support_id, chapter_id, course_id)
                     VALUES ('a', '{id}', 'c', 's')"
                ),
                "CHECK",
            ),
        ] {
            let error = run(sql.clone()).expect_err(&sql);
            assert!(error.contains(constraint), "{sql} : {error}");
        }
    }
}
