//! Journal de synchronisation (#44) : réglages, opérations à envoyer, objets reçus.
//!
//! Les déclencheurs de la migration 24 notent chaque objet changé dans la transaction
//! qui le change. Son contenu n'est lu qu'au moment de préparer l'envoi.
use super::{Result, Store, StoreError};
use crate::{
    domain::{
        account::{AccountId, RemoteProfileId},
        profile::ProfileId,
        sync::{
            Kind, Missing, Notice, Operation, Page, Position, Receipt, RemoteState, Settings,
            Situation, Usage, Verdict,
        },
        time_zone::TimeZone,
    },
    usecases::{
        accounts::Outcome,
        sync::{RemoteCopy, Settled, Syncs},
    },
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};

mod apply;
mod content;
mod cycles;
mod pictures;

pub(super) use cycles::relabel;

/// Bornes d'un envoi, sous celles du service.
const MOST_OPERATIONS: usize = 200;
/// Petite, pour qu'une connexion lente passe dans le délai d'une requête.
const BATCH_BYTES: usize = 2 * 1024 * 1024;
const OBJECT_BYTES: usize = 2 * 1024 * 1024 - 1024;

/// Table et identifiant de tous les objets d'un genre, dans leur ordre de création.
fn roots(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Cycle => Some("cycles"),
        Kind::Profile | Kind::Capacity | Kind::Picture => None,
        _ => content::shape(kind).map(|shape| shape.table),
    }
}

fn stored_kind(name: &str) -> Result<Kind> {
    Kind::from_name(name).ok_or(StoreError::Unreadable("genre synchronisé"))
}

/// Contenu d'un objet tel qu'il partirait, `None` s'il n'existe plus.
fn current(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<Option<Value>> {
    match kind {
        Kind::Cycle => {
            let found = cycles::collect(db, owner, id)?;
            let value = found.map(serde_json::to_value).transpose();
            value.map_err(|_| content::unreadable())
        }
        Kind::Picture => Ok(None),
        Kind::Support => pictures::collect_support(db, owner, id),
        _ => match content::shape(kind) {
            Some(shape) => content::collect(db, owner, shape, id),
            None => Ok(None),
        },
    }
}

fn parse(text: &str) -> Result<Value> {
    serde_json::from_str(text).map_err(|_| content::unreadable())
}

/// Dernier état commun d'un objet.
struct Known {
    revision: i64,
    prior: i64,
    base: Option<Value>,
}

fn known(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<Option<Known>> {
    let found: Option<(i64, i64, Option<String>)> = db
        .prepare_cached(
            "SELECT revision, prior, base FROM sync_objects
             WHERE profile_id = ? AND kind = ? AND object_id = ?",
        )?
        .query_row([owner.as_str(), kind.name(), id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    found
        .map(|(revision, prior, base)| {
            Ok(Known {
                revision,
                prior,
                base: base.as_deref().map(parse).transpose()?,
            })
        })
        .transpose()
}

/// Note l'état commun après une réponse ou une lecture. `None` : objet supprimé.
fn remember(
    db: &Connection,
    owner: &ProfileId,
    kind: Kind,
    id: &str,
    revision: i64,
    content: Option<&Value>,
) -> Result<()> {
    let base = content
        .filter(|_| kind != Kind::Picture)
        .map(Value::to_string);
    db.prepare_cached(
        "INSERT INTO sync_objects(profile_id, kind, object_id, revision, base, deleted)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT(profile_id, kind, object_id) DO UPDATE SET revision = excluded.revision,
             base = excluded.base, deleted = excluded.deleted, seen = 1, prior = 0",
    )?
    .execute(params![
        owner.as_str(),
        kind.name(),
        id,
        revision,
        base,
        content.is_none()
    ])?;
    Ok(())
}

fn mark(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO sync_changes(profile_id, kind, object_id) VALUES (?, ?, ?)
         ON CONFLICT(profile_id, kind, object_id) DO NOTHING",
    )?
    .execute([owner.as_str(), kind.name(), id])?;
    Ok(())
}

fn unmark(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<()> {
    db.prepare_cached(
        "DELETE FROM sync_changes WHERE profile_id = ? AND kind = ? AND object_id = ?",
    )?
    .execute([owner.as_str(), kind.name(), id])?;
    Ok(())
}

fn mark_all(db: &Connection, owner: &ProfileId) -> Result<()> {
    let untouched: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM account_links l JOIN profiles p ON p.id = l.profile_id
             WHERE l.profile_id = ? AND l.received = 1 AND p.version = 1
                 AND NOT EXISTS(SELECT 1 FROM profile_preferences r WHERE r.profile_id = p.id))",
        [owner.as_str()],
        |r| r.get(0),
    )?;
    if !untouched {
        mark(db, owner, Kind::Profile, Kind::Profile.name())?;
    }
    mark(db, owner, Kind::Capacity, Kind::Capacity.name())?;
    for kind in Kind::ALL {
        if let Some(table) = roots(kind) {
            db.execute(
                &format!(
                    "INSERT INTO sync_changes(profile_id, kind, object_id)
                     SELECT profile_id, ?2, id FROM {table} WHERE profile_id = ?1 ORDER BY rowid
                     ON CONFLICT(profile_id, kind, object_id) DO NOTHING"
                ),
                [owner.as_str(), kind.name()],
            )?;
        }
    }
    // Supprimés ici sans que le service l'ait appris.
    db.execute(
        "INSERT INTO sync_changes(profile_id, kind, object_id)
         SELECT profile_id, kind, object_id FROM sync_objects
         WHERE profile_id = ? AND base IS NOT NULL
         ON CONFLICT(profile_id, kind, object_id) DO NOTHING",
        [owner.as_str()],
    )?;
    Ok(())
}

/// Un envoi sans réponse, ou refusé en entier, redevient un simple changement. Ses images
/// sont retrouvées par leur fiche.
fn retract(db: &Connection, owner: &ProfileId) -> Result<()> {
    for sql in [
        "INSERT INTO sync_changes(profile_id, kind, object_id)
         SELECT profile_id, kind, object_id FROM sync_operations
         WHERE profile_id = ? AND kind <> 'picture'
         ON CONFLICT(profile_id, kind, object_id) DO NOTHING",
        "DELETE FROM sync_operations WHERE profile_id = ?",
    ] {
        db.execute(sql, [owner.as_str()])?;
    }
    Ok(())
}

/// Repart de zéro : tout sera relu, puis ce qui manque renvoyé. L'état commun reste, pour
/// fusionner sans rien écraser.
fn restart(db: &Connection, owner: &ProfileId) -> Result<()> {
    let owner_only = [owner.as_str()];
    retract(db, owner)?;
    for sql in [
        "DELETE FROM sync_inbox WHERE profile_id = ?",
        "DELETE FROM sync_objects WHERE profile_id = ? AND (deleted = 1 OR kind = 'picture')",
        "UPDATE sync_objects SET prior = max(prior, revision), revision = 0, seen = 0
         WHERE profile_id = ?",
        "UPDATE sync_profiles SET cursor = 0, relisting = 1 WHERE profile_id = ?",
    ] {
        db.execute(sql, owner_only)?;
    }
    mark_all(db, owner)
}

/// Faux si le profil est supprimé (#130) ou son rattachement oublié pendant un échange : il
/// n'y a plus rien à ranger ni à relire.
fn followed(db: &Connection, owner: &ProfileId) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = ?)",
        [owner.as_str()],
        |r| r.get(0),
    )?)
}

fn exists(db: &Connection, owner: &ProfileId) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
        [owner.as_str()],
        |r| r.get(0),
    )?)
}

fn count(db: &Connection, sql: &str, owner: &ProfileId) -> Result<usize> {
    let count: i64 = db.query_row(sql, [owner.as_str()], |r| r.get(0))?;
    Ok(usize::try_from(count).unwrap_or(0))
}

fn operation(row: &Row<'_>) -> rusqlite::Result<(String, String, String, i64, Option<String>)> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
    ))
}

fn unanswered(db: &Connection, owner: &ProfileId) -> Result<Vec<Operation>> {
    let mut statement = db.prepare(
        "SELECT op_key, kind, object_id, base_revision, content FROM sync_operations
         WHERE profile_id = ? ORDER BY number",
    )?;
    let rows = statement.query_map([owner.as_str()], operation)?;
    let mut operations = Vec::new();
    for row in rows {
        let (key, kind, id, base, content) = row?;
        operations.push(Operation {
            key,
            kind: stored_kind(&kind)?,
            id,
            base,
            content: content.as_deref().map(parse).transpose()?,
        });
    }
    Ok(operations)
}

/// Envoi en préparation.
struct Batch<'a> {
    db: &'a Connection,
    owner: &'a ProfileId,
    count: usize,
    bytes: usize,
}

impl Batch<'_> {
    /// Un objet de plus. Seul, il part quelle que soit sa taille, déjà bornée.
    fn fits(&self, bytes: usize) -> bool {
        self.count == 0 || (self.count < MOST_OPERATIONS && self.bytes + bytes <= BATCH_BYTES)
    }

    /// Fige l'opération : elle sera répétée telle quelle, même si l'objet change encore.
    fn add(&mut self, kind: Kind, id: &str, content: Option<&Value>) -> Result<()> {
        let base = known(self.db, self.owner, kind, id)?.map_or(0, |k| k.revision);
        let content = content.map(Value::to_string);
        self.count += 1;
        self.bytes += content.as_ref().map_or(0, String::len);
        self.db
            .prepare_cached(
                "INSERT INTO sync_operations(profile_id, op_key, kind, object_id,
                     base_revision, content)
                 VALUES (?, lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4'
                     || substr(hex(randomblob(2)), 2) || '-8' || substr(hex(randomblob(2)), 2)
                     || '-' || hex(randomblob(6))), ?, ?, ?, ?)",
            )?
            .execute(params![self.owner.as_str(), kind.name(), id, base, content])?;
        Ok(())
    }
}

/// `freeing` ne prépare que des suppressions : elles passent même si le service est plein.
fn prepare(db: &Connection, owner: &ProfileId, freeing: bool) -> Result<()> {
    let mut statement = db.prepare(
        "SELECT c.kind, c.object_id FROM sync_changes c
         WHERE c.profile_id = ?1 AND c.held = 0 AND NOT EXISTS(
             SELECT 1 FROM sync_inbox i WHERE i.profile_id = c.profile_id
                 AND i.kind = c.kind AND i.object_id = c.object_id)
         ORDER BY c.rowid",
    )?;
    let rows = statement.query_map([owner.as_str()], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut changes = Vec::new();
    for row in rows {
        let (kind, id) = row?;
        changes.push((stored_kind(&kind)?, id));
    }
    // Un objet part après ceux dont il dépend, et disparaît avant eux.
    changes.sort_by_key(|(kind, _)| *kind);
    let mut batch = Batch {
        db,
        owner,
        count: 0,
        bytes: 0,
    };
    let mut gone = Vec::new();
    for (kind, id) in changes {
        let Some(content) = current(db, owner, kind, &id)? else {
            gone.push((kind, id));
            continue;
        };
        if freeing {
            continue;
        }
        let missing = match kind {
            Kind::Support => pictures::unsent(db, owner, &id, &content)?,
            _ => Vec::new(),
        };
        let shared = known(db, owner, kind, &id)?;
        let unchanged = shared.is_some_and(|k| k.revision > 0 && k.base.as_ref() == Some(&content));
        if unchanged && missing.is_empty() {
            unmark(db, owner, kind, &id)?;
            continue;
        }
        let size = content.to_string().len();
        // Trop gros pour le service : il reste ici, compté dans l'attente.
        if size > OBJECT_BYTES {
            continue;
        }
        // Les images d'abord, en plusieurs envois s'il le faut : la fiche reste à envoyer.
        for (hash, data) in &missing {
            if !batch.fits(data.len()) {
                return Ok(());
            }
            batch.add(Kind::Picture, hash, Some(&pictures::content(data)))?;
        }
        if !batch.fits(size) {
            return Ok(());
        }
        if !unchanged {
            batch.add(kind, &id, Some(&content))?;
        }
        unmark(db, owner, kind, &id)?;
    }
    for (kind, id) in gone.into_iter().rev() {
        let shared = known(db, owner, kind, &id)?;
        // Même si le service ne le connaît plus : un autre appareil peut encore l'avoir.
        if let Some(base) = shared.and_then(|k| k.base) {
            let orphans = match kind {
                Kind::Support => pictures::orphans(db, owner, &id, &base)?,
                _ => Vec::new(),
            };
            if !batch.fits(0) {
                return Ok(());
            }
            batch.add(kind, &id, None)?;
            // Celles qui ne tiennent pas partent avec les images abandonnées.
            for hash in orphans {
                if batch.fits(0) {
                    batch.add(Kind::Picture, &hash, None)?;
                }
            }
        }
        unmark(db, owner, kind, &id)?;
    }
    if batch.count == 0 {
        for hash in pictures::abandoned(db, owner)? {
            if batch.fits(0) {
                batch.add(Kind::Picture, &hash, None)?;
            }
        }
    }
    Ok(())
}

impl Syncs for Store {
    type Error = StoreError;

    fn situation(&self, owner: &ProfileId) -> Result<Option<Situation>> {
        let tx = self.reading()?;
        if !exists(&tx, owner)? {
            return Ok(None);
        }
        let remote: Option<String> = tx
            .query_row(
                "SELECT remote_id FROM account_links WHERE profile_id = ?",
                [owner.as_str()],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        Ok(Some(Situation {
            remote: remote.as_deref().and_then(RemoteProfileId::new),
            settings: settings(&tx, owner)?,
            waiting: count(
                &tx,
                "SELECT count(*) FROM (
                     SELECT kind, object_id FROM sync_changes WHERE profile_id = ?1 AND held = 0
                     UNION SELECT kind, object_id FROM sync_operations WHERE profile_id = ?1)",
                owner,
            )?,
            disputes: count(
                &tx,
                "SELECT count(DISTINCT cycle_id) FROM cycle_disputes WHERE profile_id = ?",
                owner,
            )?,
            missing: count(
                &tx,
                "SELECT count(*) FROM sync_changes WHERE profile_id = ? AND held = 1",
                owner,
            )?,
        }))
    }

    fn start_usage(&self, owner: &ProfileId, usage: Usage, text: &str) -> Result<Outcome<()>> {
        let tx = self.writing()?;
        if !exists(&tx, owner)? {
            return Ok(Outcome::Missing);
        }
        let attached: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM account_links
                 WHERE profile_id = ? AND remote_id IS NOT NULL)",
            [owner.as_str()],
            |r| r.get(0),
        )?;
        if !attached {
            return Ok(Outcome::Stale);
        }
        let first = tx.execute(
            "INSERT INTO sync_profiles(profile_id) VALUES (?)
             ON CONFLICT(profile_id) DO NOTHING",
            [owner.as_str()],
        )? == 1;
        if first {
            mark_all(&tx, owner)?;
        }
        let sql = match usage {
            Usage::Reviews => {
                "UPDATE sync_profiles SET reviews = 1, reviews_text = ?2, reviews_told = 0
                 WHERE profile_id = ?1 AND (reviews = 0 OR reviews_text IS NOT ?2)"
            }
            Usage::Documents => {
                "UPDATE sync_profiles SET documents = 1, documents_text = ?2, documents_told = 0
                 WHERE profile_id = ?1 AND (documents = 0 OR documents_text IS NOT ?2)"
            }
        };
        tx.execute(sql, [owner.as_str(), text])?;
        tx.commit()?;
        Ok(Outcome::Done(()))
    }

    fn stop_usage(&self, owner: &ProfileId, usage: Usage, erase: bool) -> Result<Outcome<()>> {
        let tx = self.writing()?;
        if !exists(&tx, owner)? {
            return Ok(Outcome::Missing);
        }
        // Un effacement déjà demandé le reste.
        let sql = match usage {
            Usage::Reviews => {
                "UPDATE sync_profiles SET reviews = 0, reviews_told = 0, reviews_stop =
                     CASE WHEN ?2 OR reviews_stop IS 'erase' THEN 'erase' ELSE 'keep' END
                 WHERE profile_id = ?1"
            }
            Usage::Documents => {
                "UPDATE sync_profiles SET documents = 0, documents_told = 0,
                     documents_stop = max(1, ?2)
                 WHERE profile_id = ?1"
            }
        };
        tx.execute(sql, params![owner.as_str(), erase])?;
        tx.commit()?;
        Ok(Outcome::Done(()))
    }

    fn insert_received(
        &self,
        account: &AccountId,
        copy: &RemoteCopy,
        zone: TimeZone,
    ) -> Result<Outcome<ProfileId>> {
        let tx = self.writing()?;
        let taken: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM account_links
                 WHERE request_key = ?1 OR (account_id = ?2 AND remote_id = ?3))",
            [&copy.request_key, account.as_str(), copy.remote.as_str()],
            |r| r.get(0),
        )?;
        if taken {
            return Ok(Outcome::Stale);
        }
        let id: String = tx.query_row(
            "INSERT INTO profiles(name, time_zone) VALUES (?, ?) RETURNING id",
            [&copy.name, zone.name()],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO account_links(profile_id, account_id, request_key, remote_id, received)
             VALUES (?, ?, ?, ?, 1)",
            [
                &id,
                account.as_str(),
                &copy.request_key,
                copy.remote.as_str(),
            ],
        )?;
        tx.commit()?;
        Ok(Outcome::Done(ProfileId::new(id)))
    }

    fn notices(&self, owner: &ProfileId) -> Result<Vec<Notice>> {
        type Pending = (Option<String>, bool, Option<String>, Option<String>);
        let found: Option<Pending> = self
            .0
            .query_row(
                "SELECT reviews_stop, documents_stop,
                     CASE WHEN reviews = 1 AND reviews_told = 0 THEN reviews_text END,
                     CASE WHEN documents = 1 AND documents_told = 0 THEN documents_text END
                 FROM sync_profiles WHERE profile_id = ?",
                [owner.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((stop, stop_documents, reviews, documents)) = found else {
            return Ok(Vec::new());
        };
        let agree = |usage, text| Notice::Agree { usage, text };
        // Un retrait passe avant l'accord redonné ensuite.
        let notices = [
            stop.map(|stop| Notice::Withdraw {
                usage: Usage::Reviews,
                erase: stop == "erase",
            }),
            stop_documents.then_some(Notice::Withdraw {
                usage: Usage::Documents,
                erase: true,
            }),
            reviews.map(|text| agree(Usage::Reviews, text)),
            documents.map(|text| agree(Usage::Documents, text)),
        ];
        Ok(notices.into_iter().flatten().collect())
    }

    fn announced(&self, owner: &ProfileId, notice: &Notice) -> Result<()> {
        // L'élève a pu changer d'avis pendant l'envoi : ce qui a changé reste à annoncer.
        let (sql, value) = match notice {
            Notice::Withdraw {
                usage: Usage::Reviews,
                erase,
            } => (
                "UPDATE sync_profiles SET reviews_stop = NULL
                 WHERE profile_id = ?1 AND reviews_stop = ?2",
                if *erase { "erase" } else { "keep" },
            ),
            Notice::Withdraw {
                usage: Usage::Documents,
                ..
            } => (
                "UPDATE sync_profiles SET documents_stop = 0
                 WHERE profile_id = ?1 AND ?2 <> ''",
                "erase",
            ),
            Notice::Agree {
                usage: Usage::Reviews,
                text,
            } => (
                "UPDATE sync_profiles SET reviews_told = 1
                 WHERE profile_id = ?1 AND reviews = 1 AND reviews_text = ?2",
                text.as_str(),
            ),
            Notice::Agree {
                usage: Usage::Documents,
                text,
            } => (
                "UPDATE sync_profiles SET documents_told = 1
                 WHERE profile_id = ?1 AND documents = 1 AND documents_text = ?2",
                text.as_str(),
            ),
        };
        self.0.execute(sql, [owner.as_str(), value])?;
        Ok(())
    }

    fn follow_remote(&self, owner: &ProfileId, state: &RemoteState) -> Result<bool> {
        let tx = self.writing()?;
        if !state.settings.documents {
            tx.execute(
                "UPDATE sync_profiles SET documents = 0, documents_told = 0
                 WHERE profile_id = ? AND documents_told = 1",
                [owner.as_str()],
            )?;
        }
        let mut stopped = false;
        if !state.settings.reviews {
            stopped = tx.execute(
                "UPDATE sync_profiles SET reviews = 0, reviews_told = 0
                 WHERE profile_id = ? AND reviews_told = 1",
                [owner.as_str()],
            )? == 1;
        }
        tx.commit()?;
        Ok(stopped)
    }

    fn revoke_agreements(&self, owner: &ProfileId) -> Result<()> {
        self.0.execute(
            "UPDATE sync_profiles SET reviews = reviews * reviews_told,
                 documents = documents * documents_told WHERE profile_id = ?",
            [owner.as_str()],
        )?;
        Ok(())
    }

    fn enter_epoch(&self, owner: &ProfileId, epoch: &str) -> Result<()> {
        let tx = self.writing()?;
        let known: Option<Option<String>> = tx
            .query_row(
                "SELECT epoch FROM sync_profiles WHERE profile_id = ?",
                [owner.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(known) = known else {
            return Ok(());
        };
        if known.as_deref() == Some(epoch) {
            return Ok(());
        }
        if known.is_some() {
            restart(&tx, owner)?;
        }
        tx.execute(
            "UPDATE sync_profiles SET epoch = ? WHERE profile_id = ?",
            [epoch, owner.as_str()],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn relist(&self, owner: &ProfileId) -> Result<()> {
        let tx = self.writing()?;
        if !followed(&tx, owner)? {
            return Ok(());
        }
        restart(&tx, owner)?;
        tx.execute(
            "UPDATE sync_profiles SET relisting = 2 WHERE profile_id = ?",
            [owner.as_str()],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn position(&self, owner: &ProfileId) -> Result<Option<Position>> {
        let found = self.0.query_row(
            "SELECT coalesce(epoch, ''), cursor, relisting > 0 FROM sync_profiles
             WHERE profile_id = ? AND reviews = 1",
            [owner.as_str()],
            |r| {
                Ok(Position {
                    epoch: r.get(0)?,
                    cursor: r.get(1)?,
                    whole: r.get(2)?,
                })
            },
        );
        Ok(found.optional()?)
    }

    fn unanswered(&self, owner: &ProfileId) -> Result<Vec<Operation>> {
        let tx = self.reading()?;
        if !settings(&tx, owner)?.sends(Usage::Reviews) {
            return Ok(Vec::new());
        }
        unanswered(&tx, owner)
    }

    fn retract(&self, owner: &ProfileId) -> Result<()> {
        let tx = self.writing()?;
        retract(&tx, owner)?;
        tx.commit()?;
        Ok(())
    }

    fn next_batch(&self, owner: &ProfileId, freeing: bool) -> Result<Vec<Operation>> {
        let tx = self.writing()?;
        let settings = settings(&tx, owner)?;
        if !settings.sends(Usage::Reviews) {
            return Ok(Vec::new());
        }
        let mut operations = unanswered(&tx, owner)?;
        if operations.is_empty() {
            prepare(&tx, owner, freeing)?;
            operations = unanswered(&tx, owner)?;
        }
        debug_assert!(operations.iter().all(|o| settings.sends(o.kind.usage())));
        tx.commit()?;
        Ok(operations)
    }

    fn acknowledge(&self, owner: &ProfileId, receipts: &[Receipt]) -> Result<()> {
        let tx = self.writing()?;
        for receipt in receipts {
            let found = tx
                .query_row(
                    "SELECT op_key, kind, object_id, base_revision, content FROM sync_operations
                     WHERE profile_id = ? AND op_key = ?",
                    [owner.as_str(), &receipt.key],
                    operation,
                )
                .optional()?;
            let Some((key, kind, id, _, content)) = found else {
                continue;
            };
            let kind = stored_kind(&kind)?;
            tx.execute("DELETE FROM sync_operations WHERE op_key = ?", [key])?;
            // Le service ne le connaît plus, pas même comme supprimé : il redevient neuf.
            if receipt.verdict == Verdict::Conflict && receipt.revision == 0 {
                tx.execute(
                    "UPDATE sync_objects SET revision = 0
                     WHERE profile_id = ? AND kind = ? AND object_id = ?",
                    [owner.as_str(), kind.name(), &id],
                )?;
            }
            match receipt.verdict {
                Verdict::Accepted => {
                    let content = content.as_deref().map(parse).transpose()?;
                    let revision = receipt.revision;
                    remember(&tx, owner, kind, &id, revision, content.as_ref())?;
                    // Sans écriture d'un autre appareil entre-temps, inutile de se relire.
                    tx.execute(
                        "UPDATE sync_profiles SET cursor = ?2
                         WHERE profile_id = ?1 AND cursor = ?2 - 1",
                        params![owner.as_str(), revision],
                    )?;
                }
                // Une image de même empreinte est la même image : la lecture la rendra.
                Verdict::Conflict if kind == Kind::Picture => {}
                Verdict::Conflict => mark(&tx, owner, kind, &id)?,
                Verdict::Deleted => {
                    mark(&tx, owner, kind, &id)?;
                    apply::keep(&tx, owner, kind.name(), &id, 0, None)?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn receive(&self, owner: &ProfileId, epoch: &str, page: &Page) -> Result<()> {
        let tx = self.writing()?;
        let followed: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = ? AND epoch = ?)",
            [owner.as_str(), epoch],
            |r| r.get(0),
        )?;
        if !followed {
            return Ok(());
        }
        for object in &page.objects {
            // Ce que cet appareil a lui-même envoyé, ou déjà rangé.
            let already: bool = tx
                .prepare_cached(
                    "SELECT EXISTS(SELECT 1 FROM sync_objects WHERE profile_id = ?
                         AND kind = ? AND object_id = ? AND revision >= ?)",
                )?
                .query_row(
                    params![owner.as_str(), object.kind, object.id, object.revision],
                    |r| r.get(0),
                )?;
            if !already {
                let content = object.content.as_ref();
                apply::keep(
                    &tx,
                    owner,
                    &object.kind,
                    &object.id,
                    object.revision,
                    content,
                )?;
            }
        }
        tx.execute(
            "UPDATE sync_profiles SET cursor = max(cursor, ?) WHERE profile_id = ?",
            params![page.next, owner.as_str()],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn settle(&self, owner: &ProfileId) -> Result<Settled> {
        let tx = self.writing()?;
        if !followed(&tx, owner)? {
            return Ok(Settled::Done);
        }
        let settled = apply::settle(&tx, owner)?;
        if settled == Settled::Done {
            tx.commit()?;
        }
        Ok(settled)
    }

    fn list_missing(&self, owner: &ProfileId) -> Result<Vec<Missing>> {
        let tx = self.reading()?;
        let mut missing = Vec::new();
        for (kind, id) in held(&tx, owner)? {
            let content = current(&tx, owner, kind, &id)?;
            missing.push(Missing {
                kind,
                label: content.map(|c| label(&c)).unwrap_or_default(),
            });
        }
        Ok(missing)
    }

    fn resolve_missing(&self, owner: &ProfileId, keep: bool) -> Result<()> {
        let tx = self.writing()?;
        for (kind, id) in held(&tx, owner)? {
            if keep {
                // Un objet neuf pour le service.
                tx.execute(
                    "DELETE FROM sync_objects
                     WHERE profile_id = ? AND kind = ? AND object_id = ?",
                    [owner.as_str(), kind.name(), &id],
                )?;
            } else {
                apply::discard(&tx, owner, kind, &id)?;
            }
        }
        tx.execute(
            "UPDATE sync_changes SET held = 0 WHERE profile_id = ?",
            [owner.as_str()],
        )?;
        tx.commit()?;
        Ok(())
    }
}

fn settings(db: &Connection, owner: &ProfileId) -> Result<Settings> {
    let found = db.query_row(
        "SELECT reviews, documents FROM sync_profiles WHERE profile_id = ?",
        [owner.as_str()],
        |r| {
            Ok(Settings {
                reviews: r.get(0)?,
                documents: r.get(1)?,
            })
        },
    );
    Ok(found.optional()?.unwrap_or_default())
}

fn held(db: &Connection, owner: &ProfileId) -> Result<Vec<(Kind, String)>> {
    let mut statement = db.prepare(
        "SELECT kind, object_id FROM sync_changes WHERE profile_id = ? AND held = 1
         ORDER BY rowid",
    )?;
    let rows = statement.query_map([owner.as_str()], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut held = Vec::new();
    for row in rows {
        let (kind, id) = row?;
        held.push((stored_kind(&kind)?, id));
    }
    Ok(held)
}

/// De quoi reconnaître un objet.
fn label(content: &Value) -> String {
    let last = content["support_versions"]
        .as_array()
        .and_then(|v| v.last());
    let texts = [
        last.map(|version| &version["front"]),
        Some(&content["row"]["title"]),
        Some(&content["row"]["name"]),
        Some(&content["row"]["day"]),
        Some(&content["line"]["start_day"]),
    ];
    let text = texts.into_iter().flatten().find_map(Value::as_str);
    text.unwrap_or_default().chars().take(80).collect()
}

/// Forme d'une image ou d'un bloc gardé à part.
fn picture(data: &str) -> Value {
    json!({ "v": crate::domain::sync::FORMAT, "data": data })
}

#[cfg(test)]
mod tests;
