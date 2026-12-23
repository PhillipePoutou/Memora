use super::{
    Result, Store, StoreError,
    courses::exists,
    documents::{ANALYSIS, picture, read_document, replace_text},
    marked_copies::{assessable, replace_questions, stamp_of},
    support_drafts,
};
use crate::{
    domain::{
        course::NotionId,
        document::DocumentId,
        extraction::{
            About, Cause, Consent, ERASURE_SECONDS, LEASE_SECONDS, LIFETIME_SECONDS, LONGEST_WAIT,
            NOTICE, Purpose, State, Task,
        },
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

const COLUMNS: &str =
    "request_key, document_id, draft_id, purpose, analyst, consented_utc, state, cause,
    next_utc, digest, reference, attempts";
const RUNNING: &str = "state IN ('queued', 'sending', 'waiting')";

/// Demandes que cette version sait mener. Une autre reste en base, sans retenir les
/// tâches suivantes.
fn known_purposes() -> String {
    let codes = Purpose::ALL.map(|purpose| format!("'{}'", purpose.code()));
    format!("purpose IN ({})", codes.join(", "))
}

fn task(row: &Row<'_>) -> rusqlite::Result<Result<Task>> {
    let (purpose, state): (String, String) = (row.get(3)?, row.get(6)?);
    let cause: Option<String> = row.get(7)?;
    let (document, draft): (Option<String>, Option<String>) = (row.get(1)?, row.get(2)?);
    let about = document
        .map(|id| About::Document(DocumentId::new(id)))
        .or(draft.map(|id| About::Supports(SupportDraftId::new(id))));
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
    let (Some(state), Some(purpose), Some(about)) = (state, purpose, about) else {
        return Ok(Err(StoreError::Unreadable("tâche d'analyse")));
    };
    Ok(Ok(Task {
        key: RequestKey::new(row.get::<_, String>(0)?),
        about,
        purpose,
        analyst: row.get(4)?,
        consented_utc: row.get(5)?,
        state,
        next_utc: row.get(8)?,
        digest: row.get(9)?,
        reference: row.get(10)?,
        attempts: row.get(11)?,
    }))
}

/// Colonne d'`extractions`, table visée et identifiant.
fn about_parts(about: &About) -> (&'static str, &'static str, &str) {
    match about {
        About::Document(id) => ("document_id", "documents", id.as_str()),
        About::Supports(id) => ("draft_id", "support_drafts", id.as_str()),
    }
}

/// Document et brouillon visés, dont un seul est présent. Aucun : tout le profil.
fn about_ids(about: Option<&About>) -> (Option<&str>, Option<&str>) {
    match about {
        Some(About::Document(id)) => (Some(id.as_str()), None),
        Some(About::Supports(id)) => (None, Some(id.as_str())),
        None => (None, None),
    }
}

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
    key: Option<&RequestKey>,
    now_utc: i64,
) -> Result<()> {
    let (document, draft) = about_ids(about);
    db.execute(
        "INSERT INTO extraction_erasures(profile_id, request_key, analyst, reference, since_utc,
             next_utc)
         SELECT profile_id, request_key, analyst, reference, ?3,
             iif(?4 IS NULL AND state = 'sending', min(max(?3, next_utc), ?3 + ?5), ?3)
         FROM extractions
         WHERE profile_id = ?1 AND (?2 IS NULL OR document_id = ?2)
             AND (?6 IS NULL OR draft_id = ?6)
             AND request_key = coalesce(?4, request_key) AND state IN ('sending', 'waiting')
         ON CONFLICT DO NOTHING",
        params![
            owner.as_str(),
            document,
            now_utc,
            key.map(RequestKey::as_str),
            LEASE_SECONDS,
            draft
        ],
    )?;
    Ok(())
}

/// Annule les tâches en cours d'un document ou d'un brouillon, ou de tout le profil.
pub(super) fn cancel(
    db: &Connection,
    owner: &ProfileId,
    about: Option<&About>,
    now_utc: i64,
) -> Result<bool> {
    owe_erasure(db, owner, about, None, now_utc)?;
    let (document, draft) = about_ids(about);
    let cancelled = db.execute(
        &format!(
            "UPDATE extractions SET state = 'cancelled'
             WHERE profile_id = ?1 AND (?2 IS NULL OR document_id = ?2)
                 AND (?3 IS NULL OR draft_id = ?3) AND {RUNNING}"
        ),
        params![owner.as_str(), document, draft],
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
        owe_erasure(db, owner, None, Some(&RequestKey::new(key)), now_utc)?;
    }
    db.execute(
        &format!("UPDATE extractions SET state = 'failed', cause = 'expired' WHERE {due}"),
        params![owner.as_str(), limit],
    )?;
    Ok(())
}

/// Ce dont la demande est tirée est resté tel quel.
fn unchanged(db: &Connection, owner: &ProfileId, about: &About, stamp: &Stamp) -> Result<bool> {
    let now = match (about, stamp) {
        (About::Document(document), Stamp::Pages(_)) => {
            read_document(db, owner, document)?.map(|found| Stamp::Pages(found.content_version))
        }
        (About::Document(document), Stamp::Copy { .. }) => stamp_of(db, owner, document)?,
        (About::Supports(draft), Stamp::Excerpts) => {
            return support_drafts::intact(db, owner, draft);
        }
        _ => None,
    };
    Ok(now.as_ref() == Some(stamp))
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
        let id = match (about, purpose) {
            (About::Supports(id), Purpose::Propose) => {
                return support_drafts::proposable(&tx, owner, id);
            }
            (About::Document(id), Purpose::Transcribe | Purpose::Assess) => id,
            _ => return Ok(Write::Missing),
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
            let (column, table, id) = about_parts(&consent.about);
            if !exists(db, table, owner, id)? {
                return Ok(Write::Missing);
            }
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
                         WHERE profile_id = ? AND {column} = ? AND purpose = ? AND {RUNNING}"
                    ),
                    [owner.as_str(), id, consent.purpose.code()],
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
                &format!(
                    "INSERT INTO extractions(profile_id, request_key, {column}, purpose,
                         analyst, notice, digest, consented_utc, next_utc)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)"
                ),
                params![
                    owner.as_str(),
                    consent.key.as_str(),
                    id,
                    consent.purpose.code(),
                    consent.analyst,
                    NOTICE,
                    consent.digest,
                    now_utc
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
        let (column, table, id) = about_parts(about);
        if !exists(&tx, table, owner, id)? {
            return Ok(None);
        }
        tx.query_row(
            &format!(
                "SELECT {COLUMNS} FROM extractions WHERE profile_id = ? AND {column} = ?
                     AND {}
                 ORDER BY rowid DESC LIMIT 1",
                known_purposes()
            ),
            [owner.as_str(), id],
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
                let About::Document(document) = &task.about else {
                    return Ok(None);
                };
                replace_text(&tx, owner, document, ANALYSIS, &passages)?;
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
                let About::Document(document) = &task.about else {
                    return Ok(None);
                };
                if unchanged(&tx, owner, &task.about, &stamp)? {
                    replace_questions(&tx, owner, document, ANALYSIS, &questions)?;
                    (State::Done, 0)
                } else {
                    (State::Failed(Cause::Changed), 0)
                }
            }
            Step::Fail(cause) => (State::Failed(cause), 0),
        };
        tx.execute(
            "UPDATE extractions SET reference = ? WHERE profile_id = ? AND request_key = ?",
            params![reference, owner.as_str(), task.key.as_str()],
        )?;
        if !state.is_running() {
            owe_erasure(&tx, owner, None, Some(&task.key), now_utc)?;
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
        let cancelled = cancel(&tx, owner, Some(about), now_utc)?;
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
