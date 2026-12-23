//! Fiches et leurs images. Une image est désignée par l'empreinte de son contenu : deux
//! appareils qui ajoutent des images différentes ne se gênent jamais.
use super::{
    super::Result,
    OBJECT_BYTES,
    content::{self, unreadable},
};
use crate::domain::{profile::ProfileId, sync::Kind};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub(super) use super::picture as content;

/// Empreinte d'une image ou d'un bloc.
fn fingerprint(data: &str) -> String {
    let digest = Sha256::digest(data.as_bytes());
    digest[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Images enregistrées d'une fiche : numéro, empreinte et contenu.
fn parts(
    db: &Connection,
    owner: &ProfileId,
    support: &str,
    mut each: impl FnMut(i64, String, String),
) -> Result<()> {
    let mut statement = db.prepare_cached(
        "SELECT number, data FROM support_parts WHERE profile_id = ? AND support_id = ?
         ORDER BY number",
    )?;
    let mut rows = statement.query([owner.as_str(), support])?;
    while let Some(row) = rows.next()? {
        let data: String = row.get(1)?;
        each(row.get(0)?, fingerprint(&data), data);
    }
    Ok(())
}

/// Carte ou fiche avec ses rédactions, et l'empreinte de ses images. Les plus anciennes
/// rédactions ne partent pas si le tout est trop gros pour le service.
pub(super) fn collect_support(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
) -> Result<Option<Value>> {
    let shape = content::shape(Kind::Support).ok_or_else(unreadable)?;
    let Some(mut support) = content::collect(db, owner, shape, id)? else {
        return Ok(None);
    };
    let mut listed = Vec::new();
    parts(db, owner, id, |number, hash, _| {
        listed.push(json!({ "number": number, "hash": hash }));
    })?;
    support["parts"] = listed.into();
    let mut size = support.to_string().len();
    if let Some(versions) = support["support_versions"].as_array_mut() {
        while size > OBJECT_BYTES && versions.len() > 1 {
            size -= versions.remove(0).to_string().len() + 1;
        }
    }
    Ok(Some(support))
}

/// Numéros et empreintes que cite un contenu.
fn cited(support: &Value) -> Result<Vec<(i64, String)>> {
    let list = support["parts"].as_array().ok_or_else(unreadable)?;
    list.iter()
        .map(|part| {
            let number = part["number"].as_i64();
            let hash = part["hash"].as_str().map(str::to_owned);
            number.zip(hash).ok_or_else(unreadable)
        })
        .collect()
}

/// Images d'une fiche que le service n'a pas encore, avec leur contenu.
pub(super) fn unsent(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
    support: &Value,
) -> Result<Vec<(String, String)>> {
    let mut wanted: Vec<String> = Vec::new();
    for (_, hash) in cited(support)? {
        let sent: bool = db
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM sync_objects WHERE profile_id = ?1
                     AND kind = 'picture' AND object_id = ?2 AND deleted = 0)
                 OR EXISTS(SELECT 1 FROM sync_operations WHERE profile_id = ?1
                     AND kind = 'picture' AND object_id = ?2)",
            )?
            .query_row([owner.as_str(), &hash], |r| r.get(0))?;
        if !sent && !wanted.contains(&hash) {
            wanted.push(hash);
        }
    }
    let mut unsent = Vec::new();
    if !wanted.is_empty() {
        parts(db, owner, id, |_, hash, data| {
            if let Some(at) = wanted.iter().position(|w| *w == hash) {
                wanted.remove(at);
                unsent.push((hash, data));
            }
        })?;
    }
    Ok(unsent)
}

/// Images d'une fiche supprimée qu'aucune autre ne montre : elles partent avec elle.
pub(super) fn orphans(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
    base: &Value,
) -> Result<Vec<String>> {
    let mut hashes: Vec<String> = cited(base)?.into_iter().map(|(_, hash)| hash).collect();
    hashes.sort();
    hashes.dedup();
    // Une fiche changée depuis n'est pas encore dans l'état commun.
    let mut changed = db.prepare(
        "SELECT object_id FROM sync_changes WHERE profile_id = ? AND kind = 'support'
             AND object_id <> ?",
    )?;
    let changed = changed
        .query_map([owner.as_str(), id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for other in changed {
        parts(db, owner, &other, |_, hash, _| {
            hashes.retain(|h| *h != hash)
        })?;
    }
    let mut kept = Vec::new();
    for hash in hashes {
        if citing(db, owner, &hash)?.iter().all(|other| other == id) {
            kept.push(hash);
        }
    }
    Ok(kept)
}

/// Images envoyées d'ici pour une fiche supprimée avant de partir, ou restées après la
/// sienne. Une image reçue attend sa fiche et n'en est pas.
pub(super) fn abandoned(db: &Connection, owner: &ProfileId) -> Result<Vec<String>> {
    let mut statement = db.prepare_cached(
        "SELECT object_id FROM sync_objects p
         WHERE profile_id = ?1 AND kind = 'picture' AND deleted = 0
             AND NOT EXISTS(SELECT 1 FROM sync_inbox i WHERE i.profile_id = ?1
                 AND i.kind = 'picture' AND i.object_id = p.object_id)
             AND NOT EXISTS(SELECT 1 FROM sync_objects s WHERE s.profile_id = ?1
                 AND s.kind = 'support' AND instr(s.base, char(34) || p.object_id || char(34)) > 0)",
    )?;
    let mut left = statement
        .query_map([owner.as_str()], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if !left.is_empty() {
        let mut shown = db.prepare("SELECT data FROM support_parts WHERE profile_id = ?")?;
        let mut rows = shown.query([owner.as_str()])?;
        while let Some(row) = rows.next()? {
            let hash = fingerprint(&row.get::<_, String>(0)?);
            left.retain(|h| *h != hash);
        }
    }
    Ok(left)
}

/// Fiches dont l'état commun cite cette image.
pub(super) fn citing(db: &Connection, owner: &ProfileId, hash: &str) -> Result<Vec<String>> {
    let mut statement = db.prepare_cached(
        "SELECT object_id FROM sync_objects
         WHERE profile_id = ? AND kind = 'support' AND instr(base, ?) > 0",
    )?;
    let rows = statement.query_map([owner.as_str(), &format!("\"{hash}\"")], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Contenu d'une image : dans la fiche elle-même, parmi les objets reçus, ou dans une
/// autre fiche qui la montre.
fn find(db: &Connection, owner: &ProfileId, support: &str, hash: &str) -> Result<Option<String>> {
    let received: Option<Option<String>> = db
        .prepare_cached(
            "SELECT content FROM sync_inbox
             WHERE profile_id = ? AND kind = 'picture' AND object_id = ?",
        )?
        .query_row([owner.as_str(), hash], |r| r.get(0))
        .optional()?;
    if let Some(text) = received.flatten() {
        let value = super::parse(&text)?;
        let data = value["data"].as_str().ok_or_else(unreadable)?;
        // L'empreinte fait foi : un contenu différent n'est pas l'image citée.
        return if fingerprint(data) == hash {
            Ok(Some(data.to_owned()))
        } else {
            Err(unreadable())
        };
    }
    let mut holders = vec![support.to_owned()];
    holders.extend(citing(db, owner, hash)?);
    for holder in holders {
        let mut found = None;
        parts(db, owner, &holder, |_, known, data| {
            if known == hash {
                found = Some(data);
            }
        })?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// Toutes les images citées sont sur l'appareil.
pub(super) fn ready(db: &Connection, owner: &ProfileId, id: &str, support: &Value) -> Result<bool> {
    for (_, hash) in cited(support)? {
        if find(db, owner, id, &hash)?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Rédactions d'ici que l'envoi a laissées de côté parce que la fiche est trop longue :
/// elles restent sur cet appareil.
fn with_older(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
    shape: &content::Shape,
    support: &Value,
) -> Result<Value> {
    let mut support = support.clone();
    let Some(here) = content::collect(db, owner, shape, id)? else {
        return Ok(support);
    };
    let (Some(here), Some(kept)) = (
        here["support_versions"].as_array(),
        support["support_versions"].as_array_mut(),
    ) else {
        return Err(unreadable());
    };
    // Rien n'a été laissé de côté si la première rédaction est là.
    let first = kept.first().and_then(|v| v["version"].as_i64());
    let first = first.ok_or_else(unreadable)?;
    let older = here
        .iter()
        .filter(|v| v["version"].as_i64().is_some_and(|v| v < first));
    kept.splice(0..0, older.cloned());
    Ok(support)
}

/// Range une carte ou une fiche avec ses images.
pub(super) fn write_support(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
    support: &Value,
) -> Result<()> {
    let mut found = Vec::new();
    for (number, hash) in cited(support)? {
        let data = find(db, owner, id, &hash)?.ok_or_else(unreadable)?;
        found.push((number, data));
    }
    let shape = content::shape(Kind::Support).ok_or_else(unreadable)?;
    let support = with_older(db, owner, id, shape, support)?;
    content::write(db, owner, shape, id, &support)?;
    db.execute(
        "DELETE FROM support_parts WHERE profile_id = ? AND support_id = ?",
        [owner.as_str(), id],
    )?;
    for (number, data) in found {
        db.execute(
            "INSERT INTO support_parts(profile_id, support_id, number, data) VALUES (?, ?, ?, ?)",
            params![owner.as_str(), id, number, data],
        )?;
    }
    Ok(())
}

/// Copie une carte ou une fiche sous un nouvel identifiant : le texte d'ici est gardé à
/// côté de celui d'un autre appareil.
fn duplicate(db: &Connection, owner: &ProfileId, id: &str) -> Result<String> {
    let new: String = db.query_row(
        "INSERT INTO supports(profile_id, subject_id, deck_id, kind, version, created_utc)
         SELECT profile_id, subject_id, deck_id, kind, version, created_utc FROM supports
         WHERE profile_id = ? AND id = ? RETURNING id",
        [owner.as_str(), id],
        |r| r.get(0),
    )?;
    for (table, columns) in [
        (
            "support_versions",
            "version, created_utc, front, back, gaps, blocks",
        ),
        ("support_links", "chapter_id, course_id, notion_id"),
        ("support_parts", "number, data"),
    ] {
        db.execute(
            &format!(
                "INSERT INTO {table}(profile_id, support_id, {columns})
                 SELECT profile_id, ?3, {columns} FROM {table}
                 WHERE profile_id = ?1 AND support_id = ?2"
            ),
            [owner.as_str(), id, &new],
        )?;
    }
    Ok(new)
}

/// Réunit deux états d'un support. Un texte changé des deux côtés donne deux supports :
/// le second est rendu avec l'identifiant de la copie faite ici. Dans le `doubt`, l'état
/// commun ne dit pas qui a changé : les rédactions passées le disent.
pub(super) fn merge(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
    base: Option<&Value>,
    local: &Value,
    remote: &Value,
    doubt: bool,
) -> Result<(Value, Option<String>)> {
    let shape = content::shape(Kind::Support).ok_or_else(unreadable)?;
    let texts = |support: &Value| support["support_versions"].clone();
    // La dernière rédaction dit tout : les plus anciennes peuvent manquer à un envoi.
    let last = |side: &Value| side["support_versions"].as_array()?.last().cloned();
    let changed = |side: &Value| base.is_none_or(|base| last(base) != last(side));
    let holds = |side: &Value, last: Option<&Value>| {
        let versions = side["support_versions"].as_array();
        last.is_some_and(|last| versions.is_some_and(|v| v.contains(last)))
    };
    let (here, there) = if doubt {
        // Sans les rédactions laissées de côté, une plus ancienne semblerait inconnue.
        let whole = content::collect(db, owner, shape, id)?;
        let local = whole.as_ref().unwrap_or(local);
        let here = !holds(remote, last(local).as_ref());
        (here, !holds(local, last(remote).as_ref()))
    } else {
        (changed(local), changed(remote))
    };
    let differ = last(local) != last(remote);
    let copy = if differ && here && there {
        Some(duplicate(db, owner, id)?)
    } else {
        None
    };
    // Rédactions, numéro courant et images viennent ensemble d'un seul côté.
    let source = if differ && here && !there {
        local
    } else {
        remote
    };
    let with = |support: &Value| {
        let mut support = support.clone();
        support["support_versions"] = texts(source);
        support["parts"] = source["parts"].clone();
        support["row"]["version"] = source["row"]["version"].clone();
        support
    };
    let merged = shape.merge(base.map(with).as_ref(), &with(local), &with(remote));
    Ok((merged, copy))
}
