//! Range les objets reçus, en fusionnant avec les changements de cet appareil. Tout se
//! passe dans une seule transaction : un arrêt brutal laisse les objets en attente.
use super::{
    super::{Result, courses, exams, sheets, supports},
    Known,
    content::{self, unreadable},
    current, cycles, known, mark, parse, pictures, remember, unmark,
};
use crate::{
    domain::{
        cycle::Cycle,
        cycle_line::{self, Shared},
        profile::ProfileId,
        support::SupportId,
        sync::{FORMAT, Kind},
    },
    usecases::sync::Settled,
};
use rusqlite::{Connection, params};
use serde_json::Value;

/// Garde un objet reçu jusqu'à ce qu'il puisse être rangé.
pub(super) fn keep(
    db: &Connection,
    owner: &ProfileId,
    kind: &str,
    id: &str,
    revision: i64,
    content: Option<&Value>,
) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO sync_inbox(profile_id, kind, object_id, revision, content)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(profile_id, kind, object_id) DO UPDATE SET
             revision = excluded.revision, content = excluded.content",
    )?
    .execute(params![
        owner.as_str(),
        kind,
        id,
        revision,
        content.map(Value::to_string)
    ])?;
    Ok(())
}

fn forget(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<()> {
    db.prepare_cached(
        "DELETE FROM sync_inbox WHERE profile_id = ? AND kind = ? AND object_id = ?",
    )?
    .execute([owner.as_str(), kind.name(), id])?;
    Ok(())
}

struct Arrived {
    kind: Kind,
    id: String,
    revision: i64,
    content: Option<Value>,
}

/// Objets en attente, sans les images, dans l'ordre où ils peuvent être rangés. `None` si
/// l'un d'eux vient d'une version plus récente.
fn arrived(db: &Connection, owner: &ProfileId) -> Result<Option<Vec<Arrived>>> {
    let mut statement = db.prepare(
        "SELECT kind, object_id, revision, CASE kind WHEN 'picture' THEN
                 CASE WHEN content IS NOT NULL THEN json_object('v', content ->> 'v') END
             ELSE content END
         FROM sync_inbox WHERE profile_id = ? ORDER BY revision",
    )?;
    let mut rows = statement.query([owner.as_str()])?;
    let mut arrived = Vec::new();
    while let Some(row) = rows.next()? {
        let Some(kind) = Kind::from_name(&row.get::<_, String>(0)?) else {
            return Ok(None);
        };
        let content: Option<String> = row.get(3)?;
        let content = content.as_deref().map(parse).transpose()?;
        if let Some(content) = &content {
            match content["v"].as_i64() {
                Some(v) if v > FORMAT => return Ok(None),
                Some(FORMAT) => {}
                _ => return Err(unreadable()),
            }
        }
        arrived.push(Arrived {
            kind,
            id: row.get(1)?,
            revision: row.get(2)?,
            content,
        });
    }
    arrived.sort_by_key(|object| object.kind);
    Ok(Some(arrived))
}

fn marked(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<bool> {
    Ok(db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM sync_changes
                 WHERE profile_id = ? AND kind = ? AND object_id = ?)",
        )?
        .query_row([owner.as_str(), kind.name(), id], |r| r.get(0))?)
}

/// Pendant qu'il vaut 1, les déclencheurs ne notent rien.
fn pause(db: &Connection, owner: &ProfileId, applying: bool) -> Result<()> {
    db.execute(
        "UPDATE sync_profiles SET applying = ? WHERE profile_id = ?",
        params![applying, owner.as_str()],
    )?;
    Ok(())
}

pub(super) fn settle(db: &Connection, owner: &ProfileId) -> Result<Settled> {
    let Some(arrived) = arrived(db, owner)? else {
        return Ok(Settled::Newer);
    };
    pause(db, owner, true)?;
    let mut lost = Vec::new();
    for object in &arrived {
        // Les cycles retirés d'abord : leur place est peut-être prise par un autre.
        if object.kind == Kind::Cycle && object.content.is_none() {
            lost.extend(drop_cycle(db, owner, object)?);
        }
    }
    for object in &arrived {
        match (&object.content, object.kind) {
            (None, Kind::Cycle) => {}
            (_, Kind::Picture) => settle_picture(db, owner, object)?,
            (None, _) => settle_deletion(db, owner, object)?,
            (Some(content), _) => settle_content(db, owner, object, content)?,
        }
    }
    for lost in &lost {
        rescue(db, owner, lost)?;
    }
    // Images désormais dans leur fiche.
    let mut waiting =
        db.prepare("SELECT object_id FROM sync_inbox WHERE profile_id = ? AND kind = 'picture'")?;
    let waiting = waiting
        .query_map([owner.as_str()], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for hash in waiting {
        if !pictures::citing(db, owner, &hash)?.is_empty() {
            forget(db, owner, Kind::Picture, &hash)?;
        }
    }
    pause(db, owner, false)?;
    // Ce que ces règles corrigent est un changement à renvoyer.
    content::tidy(db, owner)?;
    for object in &arrived {
        check(db, owner, object.kind, &object.id)?;
    }
    hold_missing(db, owner)?;
    Ok(Settled::Done)
}

/// Relit ce qui vient d'être rangé : une valeur que l'application ne saurait pas ouvrir
/// annule tout, et le profil reste tel qu'il était.
fn check(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<()> {
    match kind {
        Kind::Cycle => {
            courses::read::<Cycle>(db, owner, id)?;
            cycles::check_sittings(db, owner, id)?;
        }
        Kind::Course => {
            courses::read::<crate::domain::course::Course>(db, owner, id)?;
        }
        Kind::Subject => {
            super::super::subjects::all(db, owner)?;
        }
        Kind::Exam => {
            exams::read_exam(db, owner, id)?;
        }
        Kind::Support => {
            // Absent : il vient d'être supprimé.
            if supports::read_support(db, owner, id)?.is_none() {
                return Ok(());
            }
            let id = SupportId::new(id);
            supports::check(db, owner, &id)?;
            sheets::check(db, owner, &id)?;
        }
        Kind::Capacity => {
            super::super::capacity::read(db, owner)?;
        }
        Kind::Profile => {
            super::super::profiles::read(db, owner)?;
        }
        Kind::Chapter | Kind::Notion | Kind::Deck | Kind::Picture => {}
    }
    Ok(())
}

/// Après une relecture entière, ce que le service ne connaît plus attend un choix.
fn hold_missing(db: &Connection, owner: &ProfileId) -> Result<()> {
    let absent = db.query_row(
        "SELECT relisting = 2 FROM sync_profiles WHERE profile_id = ?",
        [owner.as_str()],
        |r| r.get(0),
    )?;
    db.execute(
        "UPDATE sync_profiles SET relisting = 0 WHERE profile_id = ?",
        [owner.as_str()],
    )?;
    if absent {
        db.execute(
            "UPDATE sync_changes AS c SET held = 1 WHERE c.profile_id = ? AND EXISTS(
                 SELECT 1 FROM sync_objects o WHERE o.profile_id = c.profile_id
                     AND o.kind = c.kind AND o.object_id = c.object_id
                     AND o.base IS NOT NULL AND o.seen = 0)",
            [owner.as_str()],
        )?;
        // Supprimé ici et là-bas : plus rien à demander.
        for (kind, id) in super::held(db, owner)? {
            if current(db, owner, kind, &id)?.is_none() {
                unmark(db, owner, kind, &id)?;
            }
        }
    }
    Ok(())
}

fn settle_picture(db: &Connection, owner: &ProfileId, object: &Arrived) -> Result<()> {
    let id = &object.id;
    remember(
        db,
        owner,
        Kind::Picture,
        id,
        object.revision,
        object.content.as_ref(),
    )?;
    if object.content.is_none() {
        forget(db, owner, Kind::Picture, id)?;
        // Retirée ailleurs avec une fiche, mais encore montrée ici : à renvoyer.
        for support in pictures::citing(db, owner, id)? {
            mark(db, owner, Kind::Support, &support)?;
        }
    }
    Ok(())
}

/// Une suppression l'emporte sur un changement fait hors ligne.
fn settle_deletion(db: &Connection, owner: &ProfileId, object: &Arrived) -> Result<()> {
    let Arrived { kind, id, .. } = object;
    match erase(db, owner, *kind, id)? {
        true => unmark(db, owner, *kind, id)?,
        // Une matière ou un cours ne se supprime pas : il est renvoyé.
        false => mark(db, owner, *kind, id)?,
    }
    remember(db, owner, *kind, id, object.revision, None)?;
    forget(db, owner, *kind, id)
}

/// Faux pour un genre que l'application ne supprime jamais, encore présent ici.
fn erase(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<bool> {
    let key = [owner.as_str(), id];
    let table = match kind {
        Kind::Deck => {
            let mut cards =
                db.prepare("SELECT id FROM supports WHERE profile_id = ? AND deck_id = ?")?;
            let cards = cards
                .query_map(key, |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for card in cards {
                mark(db, owner, Kind::Support, &card)?;
            }
            db.execute(
                "UPDATE supports SET deck_id = NULL WHERE profile_id = ? AND deck_id = ?",
                key,
            )?;
            "decks"
        }
        Kind::Exam => "exams",
        Kind::Support => "supports",
        Kind::Cycle => {
            cycles::remove(db, owner, id)?;
            return Ok(true);
        }
        _ => return Ok(current(db, owner, kind, id)?.is_none()),
    };
    db.execute(
        &format!("DELETE FROM {table} WHERE profile_id = ? AND id = ?"),
        key,
    )?;
    Ok(true)
}

/// Retire de l'appareil un objet que le service ne connaît plus, au choix de l'élève.
pub(super) fn discard(db: &Connection, owner: &ProfileId, kind: Kind, id: &str) -> Result<()> {
    pause(db, owner, true)?;
    let erased = erase(db, owner, kind, id)?;
    pause(db, owner, false)?;
    if erased {
        unmark(db, owner, kind, id)?;
    }
    db.execute(
        "DELETE FROM sync_objects WHERE profile_id = ? AND kind = ? AND object_id = ?",
        [owner.as_str(), kind.name(), id],
    )?;
    Ok(())
}

/// Ce que vaut l'état commun face à un objet relu après une rupture de la suite.
#[derive(Clone, Copy, PartialEq)]
enum Trust {
    /// L'objet reçu prolonge l'état commun, ou est le même.
    Follows,
    /// Le service est revenu en arrière : ce qu'il rend est plus ancien.
    Older,
    /// Écrit depuis la rupture, peut-être par un appareil en retard sur celui-ci.
    Doubtful,
}

fn trust(shared: Option<&Known>, revision: i64) -> Trust {
    match shared.map_or(0, |k| k.prior) {
        0 => Trust::Follows,
        prior if revision < prior => Trust::Older,
        prior if revision > prior => Trust::Doubtful,
        _ => Trust::Follows,
    }
}

fn settle_content(
    db: &Connection,
    owner: &ProfileId,
    object: &Arrived,
    remote: &Value,
) -> Result<()> {
    let Arrived { kind, id, .. } = object;
    let (kind, id) = (*kind, id.as_str());
    if kind == Kind::Cycle {
        let remote: Shared = serde_json::from_value(remote.clone()).map_err(|_| unreadable())?;
        if !cycles::ready(db, owner, &remote)? {
            return Ok(());
        }
        return settle_cycle(db, owner, id, object.revision, remote);
    }
    let shape = content::shape(kind).ok_or_else(unreadable)?;
    if !content::ready(db, owner, shape, remote)?
        || (kind == Kind::Support && !pictures::ready(db, owner, id, remote)?)
    {
        return Ok(());
    }
    let shared = known(db, owner, kind, id)?;
    let trust = trust(shared.as_ref(), object.revision);
    let base = match trust {
        Trust::Older => Some(remote.clone()),
        _ => shared.and_then(|k| k.base),
    };
    let local = current(db, owner, kind, id)?;
    let changed = match trust {
        Trust::Older => true,
        Trust::Doubtful if kind == Kind::Support && local.is_some() => true,
        _ => marked(db, owner, kind, id)? && base != local,
    };
    remember(db, owner, kind, id, object.revision, Some(remote))?;
    forget(db, owner, kind, id)?;
    let merged = match &local {
        // Supprimé ici depuis : la suppression partira.
        None if changed && base.is_some() => return mark(db, owner, kind, id),
        Some(local) if changed && kind == Kind::Support => {
            let (merged, copy) = {
                let doubt = trust == Trust::Doubtful;
                pictures::merge(db, owner, id, base.as_ref(), local, remote, doubt)?
            };
            if let Some(copy) = copy {
                mark(db, owner, kind, &copy)?;
            }
            merged
        }
        Some(local) if changed => shape.merge(base.as_ref(), local, remote),
        _ => remote.clone(),
    };
    if local.as_ref() != Some(&merged) {
        if kind == Kind::Support {
            pictures::write_support(db, owner, id, &merged)?;
        } else {
            content::write(db, owner, shape, id, &merged)?;
        }
        if kind == Kind::Exam && merged != *remote {
            content::tidy_exam(db, owner, id)?;
        }
    }
    agree(db, owner, kind, id, remote)
}

/// Il ne reste à envoyer que ce qui diffère du service.
fn agree(db: &Connection, owner: &ProfileId, kind: Kind, id: &str, remote: &Value) -> Result<()> {
    if current(db, owner, kind, id)?.as_ref() == Some(remote) {
        unmark(db, owner, kind, id)
    } else {
        mark(db, owner, kind, id)
    }
}

fn settle_cycle(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
    revision: i64,
    remote: Shared,
) -> Result<()> {
    let value = |shared: &Shared| serde_json::to_value(shared).map_err(|_| unreadable());
    let sent = value(&remote)?;
    let shared = known(db, owner, Kind::Cycle, id)?;
    let trust = trust(shared.as_ref(), revision);
    let base: Option<Shared> = match trust {
        Trust::Follows => shared
            .and_then(|k| k.base)
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| unreadable())?,
        Trust::Older => Some(remote.clone()),
        // Sans état commun, les deux histoires sont réunies : aucun résultat ne se perd.
        Trust::Doubtful => None,
    };
    let local = cycles::collect(db, owner, id)?;
    remember(db, owner, Kind::Cycle, id, revision, Some(&sent))?;
    forget(db, owner, Kind::Cycle, id)?;
    let mut merged = match &local {
        // Supprimé ici depuis : la suppression partira.
        None if trust == Trust::Older => return mark(db, owner, Kind::Cycle, id),
        Some(local) if trust != Trust::Follows || marked(db, owner, Kind::Cycle, id)? => {
            cycle_line::merge(base.as_ref(), local, &remote)
        }
        _ => remote,
    };
    // Un cycle repris dans un autre reste fini, même prolongé ailleurs et dans quelque ordre
    // qu'ils arrivent.
    if cycles::resumed(db, owner, id, &merged.joined)? {
        cycles::close(&mut merged);
    }
    for previous in &merged.resumes {
        for previous in cycles::bearers(db, owner, previous)? {
            if previous != id
                && let Some(mut ended) = cycles::collect(db, owner, &previous)?
                && ended.line.state == "active"
            {
                cycles::close(&mut ended);
                cycles::write(db, owner, &previous, &ended)?;
                mark(db, owner, Kind::Cycle, &previous)?;
            }
        }
    }
    // Deux cycles ouverts hors ligne pour la même cible n'en font qu'un : le plus petit
    // identifiant reste, sur tous les appareils.
    let rival = match merged.line.state.as_str() {
        "active" => cycles::rival(db, owner, &merged, id)?,
        _ => None,
    };
    let Some(rival) = rival else {
        if local.as_ref() != Some(&merged) {
            cycles::write(db, owner, id, &merged)?;
        }
        return agree(db, owner, Kind::Cycle, id, &sent);
    };
    let other = cycles::collect(db, owner, &rival)?.ok_or_else(unreadable)?;
    let (kept, gone, mut joined) = if rival.as_str() < id {
        (rival.as_str(), id, unite(&other, &merged))
    } else {
        (id, rival.as_str(), unite(&merged, &other))
    };
    absorb(&mut joined, kept, gone);
    let requests = cycles::remove(db, owner, gone)?;
    if cycles::resumed(db, owner, kept, &joined.joined)? {
        cycles::close(&mut joined);
    }
    cycles::write(db, owner, kept, &joined)?;
    cycles::follow(db, owner, &requests, kept)?;
    mark(db, owner, Kind::Cycle, kept)?;
    mark(db, owner, Kind::Cycle, gone)
}

/// Retient que `gone` a été réuni à `kept` : un appareil qui a repris `gone` hors ligne
/// saura que `kept` en est la suite.
fn absorb(shared: &mut Shared, kept: &str, gone: &str) {
    shared.joined.insert(gone.to_owned());
    shared.joined.remove(kept);
    let Shared {
        resumes, joined, ..
    } = shared;
    resumes.retain(|previous| previous != kept && !joined.contains(previous));
}

/// Réunit l'histoire d'un cycle à celle d'un autre de même cible, qui la garde.
fn unite(kept: &Shared, other: &Shared) -> Shared {
    cycle_line::merge(None, other, kept)
}

/// Cycle retiré par le service, le plus souvent parce qu'il a été réuni à un autre.
struct Lost {
    id: String,
    cycle: Shared,
    /// Changé ici depuis : son histoire rejoint celle du cycle qui reste.
    changed: bool,
    requests: Vec<(String, String)>,
}

fn drop_cycle(db: &Connection, owner: &ProfileId, object: &Arrived) -> Result<Option<Lost>> {
    let id = object.id.as_str();
    let local = cycles::collect(db, owner, id)?;
    let base = known(db, owner, Kind::Cycle, id)?.and_then(|k| k.base);
    let changed =
        marked(db, owner, Kind::Cycle, id)? && base != current(db, owner, Kind::Cycle, id)?;
    let requests = cycles::remove(db, owner, id)?;
    unmark(db, owner, Kind::Cycle, id)?;
    remember(db, owner, Kind::Cycle, id, object.revision, None)?;
    forget(db, owner, Kind::Cycle, id)?;
    Ok(local.map(|cycle| Lost {
        id: id.to_owned(),
        cycle,
        changed,
        requests,
    }))
}

/// Une fois les autres cycles rangés, aucune séance faite ici n'est perdue.
fn rescue(db: &Connection, owner: &ProfileId, lost: &Lost) -> Result<()> {
    let mut heir = cycles::heir(db, owner, &lost.id, &lost.cycle)?;
    if lost.changed {
        let (id, mut joined) = match &heir {
            Some((id, kept)) => (id.clone(), unite(kept, &lost.cycle)),
            // Le service n'accepte plus l'ancien identifiant.
            None => (cycles::fresh(db)?, lost.cycle.clone()),
        };
        absorb(&mut joined, &id, &lost.id);
        if cycles::resumed(db, owner, &id, &joined.joined)? {
            cycles::close(&mut joined);
        }
        cycles::write(db, owner, &id, &joined)?;
        mark(db, owner, Kind::Cycle, &id)?;
        heir = Some((id, joined));
    }
    if let Some((id, _)) = heir {
        cycles::follow(db, owner, &lost.requests, &id)?;
    }
    Ok(())
}
