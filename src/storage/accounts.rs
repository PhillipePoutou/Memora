use super::{Result, Store, StoreError};
use crate::{
    domain::{
        account::{AccountId, AttachRequest, Link, RemoteProfileId},
        profile::ProfileId,
    },
    usecases::accounts::{Accounts, Outcome},
};
use rusqlite::{Connection, OptionalExtension, params};

impl Accounts for Store {
    type Error = StoreError;

    fn load_link(&self, owner: &ProfileId) -> Result<Option<Link>> {
        let tx = self.reading()?;
        if profile(&tx, owner)?.is_none() {
            return Ok(None);
        }
        Ok(Some(match read(&tx, owner)? {
            Some((_, link)) => link,
            None => Link::LocalOnly,
        }))
    }

    fn begin_link(
        &self,
        owner: &ProfileId,
        version: i64,
        account: &AccountId,
    ) -> Result<Outcome<AttachRequest>> {
        let tx = self.writing()?;
        let Some((current, name)) = profile(&tx, owner)? else {
            return Ok(Outcome::Missing);
        };
        if current != version {
            return Ok(Outcome::Stale);
        }
        let request_key = match read(&tx, owner)? {
            Some((key, Link::Pending { account: known, .. })) if known == *account => key,
            Some(_) => return Ok(Outcome::Stale),
            None => tx.query_row(
                "INSERT INTO account_links(profile_id, account_id) VALUES (?, ?)
                 RETURNING request_key",
                params![owner.as_str(), account.as_str()],
                |r| r.get(0),
            )?,
        };
        tx.commit()?;
        Ok(Outcome::Done(AttachRequest { request_key, name }))
    }

    fn finish_link(
        &self,
        owner: &ProfileId,
        request_key: &str,
        remote: &RemoteProfileId,
    ) -> Result<Outcome<Link>> {
        let tx = self.writing()?;
        if profile(&tx, owner)?.is_none() {
            return Ok(Outcome::Missing);
        }
        let account = match read(&tx, owner)? {
            Some((key, Link::Pending { account, .. })) if key == request_key => account,
            Some((key, link @ Link::Attached { .. })) if key == request_key => {
                let same = matches!(&link, Link::Attached { remote: known, .. } if known == remote);
                return Ok(if same {
                    Outcome::Done(link)
                } else {
                    Outcome::Stale
                });
            }
            _ => return Ok(Outcome::Stale),
        };
        // Deux profils de l'appareil ne partagent pas une même copie distante.
        let taken: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM account_links WHERE account_id = ? AND remote_id = ?)",
            params![account.as_str(), remote.as_str()],
            |r| r.get(0),
        )?;
        if taken {
            return Ok(Outcome::Stale);
        }
        tx.execute(
            "UPDATE account_links SET remote_id = ? WHERE profile_id = ?",
            params![remote.as_str(), owner.as_str()],
        )?;
        tx.commit()?;
        let remote = remote.clone();
        Ok(Outcome::Done(Link::Attached { account, remote }))
    }

    fn remove_link(&self, owner: &ProfileId) -> Result<bool> {
        let tx = self.writing()?;
        let known = profile(&tx, owner)?.is_some();
        tx.execute(
            "DELETE FROM account_links WHERE profile_id = ?",
            [owner.as_str()],
        )?;
        tx.commit()?;
        Ok(known)
    }

    fn remove_account(&self, account: &AccountId) -> Result<()> {
        self.0.execute(
            "DELETE FROM account_links WHERE account_id = ?",
            [account.as_str()],
        )?;
        Ok(())
    }
}

/// Version et nom du profil.
fn profile(db: &Connection, owner: &ProfileId) -> Result<Option<(i64, String)>> {
    let found = db.query_row(
        "SELECT version, name FROM profiles WHERE id = ?",
        [owner.as_str()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    );
    Ok(found.optional()?)
}

/// Clé de la demande et rattachement.
pub(super) fn read(db: &Connection, owner: &ProfileId) -> Result<Option<(String, Link)>> {
    let found: Option<(String, String, Option<String>)> = db
        .query_row(
            "SELECT request_key, account_id, remote_id FROM account_links WHERE profile_id = ?",
            [owner.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((key, account, remote)) = found else {
        return Ok(None);
    };
    let account = AccountId::new(&account).ok_or(StoreError::Unreadable("compte rattaché"))?;
    let link = match remote {
        None => Link::Pending {
            account,
            request_key: key.clone(),
        },
        Some(remote) => Link::Attached {
            account,
            remote: RemoteProfileId::new(&remote)
                .ok_or(StoreError::Unreadable("profil distant"))?,
        },
    };
    Ok(Some((key, link)))
}
