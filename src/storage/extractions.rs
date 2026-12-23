use super::{
    Result, Store, StoreError,
    courses::exists,
    documents::{ANALYSIS, picture, read_document, replace_text},
    marked_copies::{assessable, replace_questions, stamp_of},
    mock_exams, support_drafts,
};
use crate::{
    domain::{
        course::NotionId,
        document::DocumentId,
        extraction::{
            About, Cause, Consent, ERASURE_SECONDS, LEASE_SECONDS, LIFETIME_SECONDS, LONGEST_WAIT,
            NOTICE, Purpose, State, Task,
        },
        mock_exam::MockExamId,
        new_course::RequestKey,
        profile::{Invalid, ProfileId},
        support_draft::SupportDraftId,
    },
    usecases::{
        courses::Write,
        extractions::{Erasure, Extractions, Outgoing, Stamp, Step},
    },
};
use rusqlite::{Connection, OptionalExtension, Row, params};

const COLUMNS: &str = "request_key, document_id, purpose, analyst, consented_utc, state, cause,
    next_utc, digest, reference, attempts, mock_id, draft_id";
const RUNNING: &str = "state IN ('queued', 'sending', 'waiting')";

/// Demandes que cette version sait mener. Une autre reste en base, sans retenir les
/// tâches suivantes.
fn known_purposes() -> String {
    let codes = Purpose::ALL.map(|purpose| format!("'{}'", purpose.code()));
    format!("purpose IN ({})", codes.join(", "))
}

fn task(row: &Row<'_>) -> rusqlite::Result<Result<Task>> {
    let (purpose, state): (String, String) = (row.get(2)?, row.get(5)?);
    let cause: Option<String> = row.get(6)?;
    let state = match state.as_str() {
        "queued" => Some(State::Queued),
        "sending" => Some(State::Sending),
        "waiting" => Some(State::Waiting),
        "done" => Some(State::Done),
        "cancelled" => Some(State::Cancelled),
        _ => (Cause::ALL.into_iter())
            .find(|known| cause.as_deref() == Some(known.code()))
            .map(State::Failed),
    };
    let purpose = (Purpose::ALL.into_iter()).find(|known| known.code() == purpose);
    let (Some(state), Some(purpose)) = (state, purpose) else {
        return Ok(Err(StoreError::Unreadable("tâche d'analyse")));
    };
    let document: Option<String> = row.get(1)?;
    let mock: Option<String> = row.get(11)?;
    let draft: Option<String> = row.get(12)?;
    let about = match (document, mock, draft) {
        (Some(id), None, None) => About::Document(DocumentId::new(id)),
        (None, Some(id), None) => About::Mock(MockExamId::new(id)),
        (None, None, Some(id)) => About::Supports(SupportDraftId::new(id)),
        _ => return Ok(Err(StoreError::Unreadable("tâche d'analyse"))),
    };
    Ok(Ok(Task {
        key: RequestKey::new(row.get::<_, String>(0)?),
        about,
        purpose,
        analyst: row.get(3)?,
        consented_utc: row.get(4)?,
        state,
        next_utc: row.get(7)?,
        digest: row.get(8)?,
        reference: row.get(9)?,
        attempts: row.get(10)?,
    }))
}

/// Colonnes d'une cible : le document, le sujet blanc ou le brouillon de supports.
fn ids(about: &About) -> [Option<&str>; 3] {
    match about {
        About::Document(id) => [Some(id.as_str()), None, None],
        About::Mock(id) => [None, Some(id.as_str()), None],
        About::Supports(id) => [None, None, Some(id.as_str())],
    }
}

/// Tâches d'une cible, ?2, ?6 ou ?9, ou de tout le profil ?1. Avec ?7, celles d'un document
/// comprennent les sujets blancs à composer d'après lui. ?8 ne garde qu'une demande.
const CONCERNED: &str = "purpose = coalesce(?8, purpose) AND (coalesce(?2, ?6, ?9) IS NULL
    OR document_id = ?2 OR mock_id = ?6 OR draft_id = ?9
    OR ?7 AND mock_id IN (SELECT s.mock_id FROM mock_sources s
        WHERE s.profile_id = ?1 AND s.document_id = ?2))";

fn by_key(db: &Connection, owner: &ProfileId, key: &RequestKey) -> Result<Option<Task>> {
    db.query_row(
        &format!("SELECT {COLUMNS} FROM extractions WHERE profile_id = ? AND request_key = ?"),
        [owner.as_str(), key.as_str()],
        task,
    )
    .optional()?
    .transpose()
}

/// Note l'effacement à demander pour les tâches que le fournisseur a peut-être reçues.
/// À appeler avant qu'elles quittent leur état. Avec `key`, celle-là
/// seule, dont l'échange est fini. Sinon un envoi commencé peut encore arriver : la
/// demande d'effacement attend la fin du délai qu'il avait.
fn owe_erasure(
    db: &Connection,
    owner: &ProfileId,
    about: Option<&About>,
    dependents: bool,
    purpose: Option<Purpose>,
    key: Option<&RequestKey>,
    now_utc: i64,
) -> Result<()> {
    let [document, mock, draft] = about.map_or([None; 3], ids);
    db.execute(
        &format!(
            "INSERT INTO extraction_erasures(profile_id, request_key, analyst, reference,
             since_utc, next_utc)
         SELECT profile_id, request_key, analyst, reference, ?3,
             iif(?4 IS NULL AND state = 'sending', min(max(?3, next_utc), ?3 + ?5), ?3)
         FROM extractions
         WHERE profile_id = ?1 AND {CONCERNED}
             AND request_key = coalesce(?4, request_key) AND state IN ('sending', 'waiting')
         ON CONFLICT DO NOTHING"
        ),
        params![
            owner.as_str(),
            document,
            now_utc,
            key.map(RequestKey::as_str),
            LEASE_SECONDS,
            mock,
            dependents,
            purpose.map(Purpose::code),
            draft
        ],
    )?;
    Ok(())
}

/// Annule les tâches en cours d'une cible qui change ou disparaît, ou de tout le profil.
pub(super) fn cancel(
    db: &Connection,
    owner: &ProfileId,
    about: Option<&About>,
    now_utc: i64,
) -> Result<bool> {
    cancel_with(db, owner, about, true, None, now_utc)
}

/// Annule les compositions en cours qui enverraient ce document, retiré des exemples.
pub(super) fn cancel_composing(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<()> {
    let about = About::Document(document.clone());
    cancel_with(
        db,
        owner,
        Some(&about),
        true,
        Some(Purpose::Compose),
        now_utc,
    )?;
    Ok(())
}

/// Annule les corrections en cours d'une copie. Une lecture de la photo continue.
pub(super) fn cancel_grading(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<()> {
    let about = About::Document(document.clone());
    cancel_with(
        db,
        owner,
        Some(&about),
        false,
        Some(Purpose::Grade),
        now_utc,
    )?;
    Ok(())
}

fn cancel_with(
    db: &Connection,
    owner: &ProfileId,
    about: Option<&About>,
    dependents: bool,
    purpose: Option<Purpose>,
    now_utc: i64,
) -> Result<bool> {
    owe_erasure(db, owner, about, dependents, purpose, None, now_utc)?;
    let [document, mock, draft] = about.map_or([None; 3], ids);
    let cancelled = db.execute(
        &format!(
            "UPDATE extractions SET state = 'cancelled'
             WHERE profile_id = ?1 AND {CONCERNED} AND {RUNNING}"
        ),
        // ?3 à ?5 ne servent qu'à noter les effacements.
        params![
            owner.as_str(),
            document,
            None::<i64>,
            None::<i64>,
            None::<i64>,
            mock,
            dependents,
            purpose.map(Purpose::code),
            draft
        ],
    )?;
    Ok(cancelled > 0)
}

/// Abandonne les demandes d'un type inconnu restées sans réponse : personne d'autre ne
/// les fermerait.
fn expire_unknown(db: &Connection, owner: &ProfileId, now_utc: i64) -> Result<()> {
    let due = format!(
        "profile_id = ? AND {RUNNING} AND NOT {} AND consented_utc <= ?",
        known_purposes()
    );
    let limit = now_utc - LIFETIME_SECONDS;
    let mut statement = db.prepare(&format!("SELECT request_key FROM extractions WHERE {due}"))?;
    let keys = statement
        .query_map(params![owner.as_str(), limit], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for key in keys {
        owe_erasure(
            db,
            owner,
            None,
            false,
            None,
            Some(&RequestKey::new(key)),
            now_utc,
        )?;
    }
    db.execute(
        &format!("UPDATE extractions SET state = 'failed', cause = 'expired' WHERE {due}"),
        params![owner.as_str(), limit],
    )?;
    Ok(())
}

/// Ce dont la demande est tirée est resté tel quel.
fn unchanged(db: &Connection, owner: &ProfileId, about: &About, stamp: &Stamp) -> Result<bool> {
    let now = match (stamp, about) {
        (Stamp::Pages(_), About::Document(id)) => {
            read_document(db, owner, id)?.map(|found| Stamp::Pages(found.content_version))
        }
        // Un document est la copie d'une évaluation ou d'un sujet blanc, jamais des deux.
        (Stamp::Copy { .. }, About::Document(id)) => match stamp_of(db, owner, id)? {
            None => mock_exams::stamp_of(db, owner, id)?,
            found => found,
        },
        (Stamp::Plan, About::Mock(id)) => {
            mock_exams::is_open(db, owner, id)?.then_some(Stamp::Plan)
        }
        (Stamp::Excerpts, About::Supports(id)) => {
            support_drafts::intact(db, owner, id)?.then_some(Stamp::Excerpts)
        }
        _ => None,
    };
    Ok(now.as_ref() == Some(stamp))
}

fn is_known(db: &Connection, owner: &ProfileId, about: &About) -> Result<bool> {
    match about {
        About::Document(id) => exists(db, "documents", owner, id.as_str()),
        About::Mock(id) => exists(db, "mock_exams", owner, id.as_str()),
        About::Supports(id) => exists(db, "support_drafts", owner, id.as_str()),
    }
}

fn document(task: &Task) -> Result<&DocumentId> {
    match &task.about {
        About::Document(id) => Ok(id),
        About::Mock(_) | About::Supports(_) => Err(StoreError::Unreadable("tâche d'analyse")),
    }
}

/// Un accord donné sur un ancien texte d'information ne vaut plus.
fn grant(db: &Connection, owner: &ProfileId) -> Result<Option<Option<String>>> {
    Ok(db
        .query_row(
            "SELECT a.grant_key FROM profiles p LEFT JOIN extraction_access a
                 ON a.profile_id = p.id AND a.notice >= ?2
             WHERE p.id = ?1",
            params![owner.as_str(), NOTICE],
            |r| r.get(0),
        )
        .optional()?)
}

impl Extractions for Store {
    type Error = StoreError;

    fn extraction_grant(&self, owner: &ProfileId) -> Result<Option<Option<String>>> {
        grant(&self.0, owner)
    }

    fn allow_extraction(&self, owner: &ProfileId, on: bool, now_utc: i64) -> Result<bool> {
        let tx = self.writing()?;
        if grant(&tx, owner)?.is_none() {
            return Ok(false);
        }
        if on {
            tx.execute(
                "INSERT INTO extraction_access(profile_id, since_utc, notice) VALUES (?, ?, ?)
                 ON CONFLICT DO UPDATE SET since_utc = excluded.since_utc,
                     notice = excluded.notice, grant_key = excluded.grant_key
                     WHERE notice < excluded.notice",
                params![owner.as_str(), now_utc, NOTICE],
            )?;
        } else {
            cancel(&tx, owner, None, now_utc)?;
            tx.execute(
                "DELETE FROM extraction_access WHERE profile_id = ?",
                [owner.as_str()],
            )?;
        }
        tx.commit()?;
        Ok(true)
    }

    fn new_extraction_key(&self) -> Result<RequestKey> {
        let key: String =
            (self.0).query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
        Ok(RequestKey::new(key))
    }

    fn load_outgoing(
        &self,
        owner: &ProfileId,
        about: &About,
        purpose: Purpose,
    ) -> Result<Write<Outgoing>> {
        let tx = self.reading()?;
        if let (About::Supports(id), Purpose::Propose) = (about, purpose) {
            return support_drafts::proposable(&tx, owner, id);
        }
        let (About::Document(id), Purpose::Transcribe | Purpose::Assess) = (about, purpose) else {
            return mock_exams::outgoing(&tx, owner, about, purpose);
        };
        let Some(document) = read_document(&tx, owner, id)? else {
            return Ok(Write::Missing);
        };
        if purpose == Purpose::Assess {
            return assessable(&tx, owner, id);
        }
        let stamp = Stamp::Pages(document.content_version);
        let mut data = tx.prepare(
            "SELECT data FROM document_pages
             WHERE profile_id = ? AND document_id = ? AND id = ?",
        )?;
        let pages = (document.pages.into_iter())
            .map(|page| {
                let raw: String = data
                    .query_row([owner.as_str(), id.as_str(), page.id.as_str()], |r| {
                        r.get(0)
                    })?;
                // Une page abîmée est une réponse, pas une panne de la base.
                Ok(page
                    .edit
                    .zip(picture(&raw).ok())
                    .map(|(edit, image)| (page.id, image, edit)))
            })
            .collect::<Result<Option<_>>>()?;
        Ok(Write::Done(Outgoing {
            stamp,
            pages,
            texts: Vec::new(),
            notions: Vec::new(),
            brief: None,
            paper: Vec::new(),
            formats: Vec::new(),
        }))
    }

    fn load_origin(
        &self,
        owner: &ProfileId,
        key: &RequestKey,
    ) -> Result<Option<(Stamp, Vec<NotionId>)>> {
        let row: Option<(Stamp, String)> = (self.0)
            .query_row(
                "SELECT copy_key, document_version, text_version, notions FROM extraction_copies
                 WHERE profile_id = ? AND request_key = ?",
                [owner.as_str(), key.as_str()],
                |r| {
                    let stamp = Stamp::Copy {
                        key: r.get(0)?,
                        pages: r.get(1)?,
                        text: r.get(2)?,
                    };
                    Ok((stamp, r.get(3)?))
                },
            )
            .optional()?;
        row.map(|(stamp, notions)| {
            let ids: Vec<String> = serde_json::from_str(&notions)
                .map_err(|_| StoreError::Unreadable("notions d'une analyse"))?;
            Ok((stamp, ids.into_iter().map(NotionId::new).collect()))
        })
        .transpose()
    }

    fn insert_extraction(
        &self,
        owner: &ProfileId,
        consent: &Consent,
        outgoing: &Outgoing,
        now_utc: i64,
    ) -> Result<Write<Task>> {
        self.committed(|db| {
            if !is_known(db, owner, &consent.about)? {
                return Ok(Write::Missing);
            }
            let [document, mock, draft] = ids(&consent.about);
            if let Some(same) = by_key(db, owner, &consent.key)? {
                return Ok(Write::Done(same));
            }
            if grant(db, owner)?.flatten().as_ref() != Some(&consent.grant) {
                return Ok(Write::Refused(Invalid::ExtractionOff));
            }
            if !unchanged(db, owner, &consent.about, &outgoing.stamp)? {
                return Ok(Write::Refused(Invalid::PreviewChanged));
            }
            // Deux aperçus acceptés coup sur coup ne font qu'un envoi.
            let running = db
                .query_row(
                    &format!(
                        "SELECT {COLUMNS} FROM extractions
                         WHERE profile_id = ? AND document_id IS ? AND mock_id IS ?
                             AND draft_id IS ? AND purpose = ? AND {RUNNING}"
                    ),
                    params![
                        owner.as_str(),
                        document,
                        mock,
                        draft,
                        consent.purpose.code()
                    ],
                    task,
                )
                .optional()?
                .transpose()?;
            if let Some(running) = running {
                return Ok(if running.digest == consent.digest {
                    Write::Done(running)
                } else {
                    Write::Stale
                });
            }
            db.execute(
                "INSERT INTO extractions(profile_id, request_key, document_id, purpose, analyst,
                     notice, digest, consented_utc, next_utc, mock_id, draft_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10)",
                params![
                    owner.as_str(),
                    consent.key.as_str(),
                    document,
                    consent.purpose.code(),
                    consent.analyst,
                    NOTICE,
                    consent.digest,
                    now_utc,
                    mock,
                    draft
                ],
            )?;
            if let Stamp::Copy { key, pages, text } = &outgoing.stamp {
                let notions: Vec<&str> = outgoing.notions.iter().map(|(n, _)| n.as_str()).collect();
                db.execute(
                    "INSERT INTO extraction_copies(profile_id, request_key, copy_key,
                         document_version, text_version, notions)
                     VALUES (?, ?, ?, ?, ?, ?)",
                    params![
                        owner.as_str(),
                        consent.key.as_str(),
                        key,
                        pages,
                        text,
                        serde_json::json!(notions).to_string()
                    ],
                )?;
            }
            Ok(by_key(db, owner, &consent.key)?.map_or(Write::Missing, Write::Done))
        })
    }

    fn last_extraction(&self, owner: &ProfileId, about: &About) -> Result<Option<Option<Task>>> {
        let tx = self.reading()?;
        if !is_known(&tx, owner, about)? {
            return Ok(None);
        }
        let [document, mock, draft] = ids(about);
        tx.query_row(
            &format!(
                "SELECT {COLUMNS} FROM extractions WHERE profile_id = ? AND document_id IS ?
                     AND mock_id IS ? AND draft_id IS ? AND {}
                 ORDER BY rowid DESC LIMIT 1",
                known_purposes()
            ),
            params![owner.as_str(), document, mock, draft],
            task,
        )
        .optional()?
        .transpose()
        .map(Some)
    }

    fn due_extraction(
        &self,
        owner: &ProfileId,
        analyst: Option<&str>,
        now_utc: i64,
    ) -> Result<Option<Task>> {
        expire_unknown(&self.0, owner, now_utc)?;
        // Une heure plus lointaine que la plus longue attente vient d'une horloge
        // reculée depuis : elle ne bloque pas la tâche. Un envoi commencé, lui, garde
        // son délai dans tous les cas : il est peut-être encore en route.
        self.0
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM extractions WHERE profile_id = ?1 AND {RUNNING}
                         AND {known}
                         AND (state <> 'sending' OR next_utc <= ?3)
                         AND (consented_utc <= ?3 - {LIFETIME_SECONDS} OR (analyst = ?2
                             AND (next_utc <= ?3 OR next_utc > ?3 + {LONGEST_WAIT})))
                     ORDER BY rowid LIMIT 1",
                    known = known_purposes()
                ),
                params![owner.as_str(), analyst, now_utc],
                task,
            )
            .optional()?
            .transpose()
    }

    fn step_extraction(
        &self,
        owner: &ProfileId,
        task: &Task,
        step: Step,
        now_utc: i64,
        next_utc: i64,
    ) -> Result<Option<Task>> {
        let tx = self.writing()?;
        let current = by_key(&tx, owner, &task.key)?;
        // Annulée, supprimée ou menée par un autre fil : la réponse est jetée.
        if !current.is_some_and(|now| now.state == task.state && now.attempts == task.attempts) {
            return Ok(None);
        }
        let mut reference = task.reference.clone();
        let (state, sent) = match step {
            Step::Send(stamp) => {
                if !unchanged(&tx, owner, &task.about, &stamp)? {
                    return Ok(None);
                }
                (State::Sending, 1)
            }
            Step::Requeue => (State::Queued, 0),
            Step::Later => (task.state, 0),
            Step::Wait { reference: given } => {
                reference = given.or(reference);
                (State::Waiting, 0)
            }
            Step::Finish(passages) => {
                replace_text(&tx, owner, document(task)?, ANALYSIS, &passages)?;
                (State::Done, 0)
            }
            Step::Propose(proposed) => match &task.about {
                About::Supports(draft) if support_drafts::intact(&tx, owner, draft)? => {
                    support_drafts::receive(&tx, owner, draft, proposed, now_utc)?;
                    (State::Done, 0)
                }
                _ => (State::Failed(Cause::Changed), 0),
            },
            Step::Assess(stamp, questions) => {
                if unchanged(&tx, owner, &task.about, &stamp)? {
                    replace_questions(&tx, owner, document(task)?, ANALYSIS, &questions)?;
                    (State::Done, 0)
                } else {
                    (State::Failed(Cause::Changed), 0)
                }
            }
            Step::Grade(stamp, marks) => {
                if unchanged(&tx, owner, &task.about, &stamp)? {
                    mock_exams::replace_marks(&tx, owner, document(task)?, ANALYSIS, &marks)?;
                    (State::Done, 0)
                } else {
                    (State::Failed(Cause::Changed), 0)
                }
            }
            Step::Compose(questions) => match &task.about {
                About::Mock(id) if mock_exams::is_open(&tx, owner, id)? => {
                    mock_exams::fill(&tx, owner, id, &questions)?;
                    (State::Done, 0)
                }
                _ => (State::Failed(Cause::Changed), 0),
            },
            Step::Fail(cause) => (State::Failed(cause), 0),
        };
        tx.execute(
            "UPDATE extractions SET reference = ? WHERE profile_id = ? AND request_key = ?",
            params![reference, owner.as_str(), task.key.as_str()],
        )?;
        if !state.is_running() {
            owe_erasure(&tx, owner, None, false, None, Some(&task.key), now_utc)?;
        }
        let cause = match state {
            State::Failed(cause) => Some(cause.code()),
            _ => None,
        };
        tx.execute(
            "UPDATE extractions SET state = ?, cause = ?, attempts = attempts + ?, next_utc = ?
             WHERE profile_id = ? AND request_key = ?",
            params![
                state.code(),
                cause,
                sent,
                next_utc,
                owner.as_str(),
                task.key.as_str()
            ],
        )?;
        let stepped = by_key(&tx, owner, &task.key)?;
        tx.commit()?;
        Ok(stepped)
    }

    fn cancel_extraction(&self, owner: &ProfileId, about: &About, now_utc: i64) -> Result<bool> {
        let tx = self.writing()?;
        let cancelled = cancel_with(&tx, owner, Some(about), false, None, now_utc)?;
        tx.commit()?;
        Ok(cancelled)
    }

    fn next_extraction(
        &self,
        owner: &ProfileId,
        analyst: Option<&str>,
        now_utc: i64,
    ) -> Result<Option<i64>> {
        // Mêmes règles que `due_extraction` et `due_erasures`. Ce qui revient à un autre
        // fournisseur n'attend plus que son abandon.
        Ok(self.0.query_row(
            &format!(
                "SELECT min(next_utc) FROM (
                     SELECT CASE
                         WHEN state = 'sending' AND analyst = ?2 THEN next_utc
                         WHEN state = 'sending'
                             THEN max(next_utc, consented_utc + {LIFETIME_SECONDS})
                         WHEN analyst = ?2
                             THEN min(iif(next_utc > ?3 + {LONGEST_WAIT}, ?3, next_utc),
                                 consented_utc + {LIFETIME_SECONDS})
                         ELSE consented_utc + {LIFETIME_SECONDS} END AS next_utc
                     FROM extractions WHERE profile_id = ?1 AND {RUNNING} AND {known}
                     UNION ALL
                     SELECT consented_utc + {LIFETIME_SECONDS}
                     FROM extractions WHERE profile_id = ?1 AND {RUNNING} AND NOT {known}
                     UNION ALL
                     SELECT iif(analyst = ?2,
                         min(iif(next_utc > ?3 + {LONGEST_WAIT}, ?3, next_utc),
                             since_utc + {ERASURE_SECONDS}),
                         since_utc + {ERASURE_SECONDS})
                     FROM extraction_erasures WHERE profile_id = ?1)",
                known = known_purposes()
            ),
            params![owner.as_str(), analyst, now_utc],
            |r| r.get(0),
        )?)
    }

    fn due_erasures(
        &self,
        owner: &ProfileId,
        analyst: Option<&str>,
        now_utc: i64,
    ) -> Result<Vec<Erasure>> {
        self.0.execute(
            "DELETE FROM extraction_erasures WHERE profile_id = ? AND since_utc <= ?",
            params![owner.as_str(), now_utc - ERASURE_SECONDS],
        )?;
        let mut statement = self.0.prepare(&format!(
            "SELECT request_key, reference FROM extraction_erasures
             WHERE profile_id = ?1 AND analyst = ?2
                 AND (next_utc <= ?3 OR next_utc > ?3 + {LONGEST_WAIT})
             ORDER BY since_utc, request_key"
        ))?;
        let due = statement.query_map(params![owner.as_str(), analyst, now_utc], |r| {
            Ok(Erasure {
                key: r.get(0)?,
                reference: r.get(1)?,
            })
        })?;
        Ok(due.collect::<rusqlite::Result<_>>()?)
    }

    fn settle_erasure(&self, owner: &ProfileId, key: &str, retry_utc: Option<i64>) -> Result<()> {
        match retry_utc {
            None => self.0.execute(
                "DELETE FROM extraction_erasures WHERE profile_id = ? AND request_key = ?",
                [owner.as_str(), key],
            ),
            Some(at) => self.0.execute(
                "UPDATE extraction_erasures SET next_utc = ?
                 WHERE profile_id = ? AND request_key = ?",
                params![at, owner.as_str(), key],
            ),
        }?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une demande d'un type inconnu, plus ancienne, ne retient pas la suivante.
    #[test]
    fn an_unknown_purpose_does_not_block_the_others() {
        let store = Store::open(":memory:").unwrap();
        let owner = ProfileId::new("p");
        (store.0)
            .execute_batch(
                "INSERT INTO profiles(id, name) VALUES ('p', 'P');
                 INSERT INTO documents(id, profile_id) VALUES ('d', 'p');
                 INSERT INTO extractions(profile_id, request_key, document_id, purpose, analyst,
                     notice, digest, consented_utc, next_utc)
                 VALUES ('p', 'x', 'd', 'inconnu', 'a', 1, '', 0, 0),
                     ('p', 'k', 'd', 'transcribe', 'a', 1, '', 0, 5)",
            )
            .unwrap();
        let due = store.due_extraction(&owner, Some("a"), 10).unwrap();
        assert_eq!(due.map(|task| task.key), Some(RequestKey::new("k")));
        assert_eq!(store.next_extraction(&owner, Some("a"), 0), Ok(Some(5)));
        let last = store
            .last_extraction(&owner, &About::Document(DocumentId::new("d")))
            .unwrap();
        let last = last.flatten().map(|task| task.key);
        assert_eq!(last, Some(RequestKey::new("k")));
        // Elle expire seule, comme les autres.
        (store.0)
            .execute("DELETE FROM extractions WHERE request_key = 'k'", [])
            .unwrap();
        let next = store.next_extraction(&owner, Some("a"), 0);
        assert_eq!(next, Ok(Some(LIFETIME_SECONDS)));
        let expired = |now| {
            assert_eq!(store.due_extraction(&owner, Some("a"), now), Ok(None));
            let query = "SELECT cause = 'expired' FROM extractions WHERE state = 'failed'";
            (store.0).query_row(query, [], |r| r.get(0)).optional()
        };
        assert_eq!(expired(LIFETIME_SECONDS - 1), Ok(None));
        assert_eq!(expired(LIFETIME_SECONDS), Ok(Some(true)));
        assert_eq!(store.next_extraction(&owner, Some("a"), 0), Ok(None));
    }

    #[test]
    fn every_state_and_cause_is_read_back() {
        let store = Store::open(":memory:").unwrap();
        let owner = ProfileId::new("p");
        (store.0)
            .execute_batch(
                "INSERT INTO profiles(id, name) VALUES ('p', 'P');
                 INSERT INTO documents(id, profile_id) VALUES ('d', 'p');
                 INSERT INTO extractions(profile_id, request_key, document_id, purpose, analyst,
                     notice, digest, consented_utc, next_utc)
                 VALUES ('p', 'k', 'd', 'transcribe', 'a', 1, '', 0, 0)",
            )
            .unwrap();
        let states = [
            State::Queued,
            State::Sending,
            State::Waiting,
            State::Done,
            State::Cancelled,
        ];
        for state in (states.into_iter()).chain(Cause::ALL.map(State::Failed)) {
            let cause = match state {
                State::Failed(cause) => Some(cause.code()),
                _ => None,
            };
            (store.0)
                .execute(
                    "UPDATE extractions SET state = ?, cause = ?",
                    params![state.code(), cause],
                )
                .unwrap();
            let read = by_key(&store.0, &owner, &RequestKey::new("k")).unwrap();
            assert_eq!(read.map(|task| task.state), Some(state));
        }
    }
}
