//! Le service tel que le cœur le demande.
use crate::{Client, Transport, Vault, client::Profile};
use memora::{
    domain::{
        account::{AccountId, RemoteProfileId},
        sync::{
            Notice, Operation, Page, Position, Receipt, Received, RemoteState, Settings, Usage,
            Verdict,
        },
    },
    usecases::sync::{Remote, RemoteError},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct State {
    reviews: bool,
    documents: bool,
    epoch: Option<String>,
}

#[derive(Deserialize)]
struct Object {
    kind: String,
    id: String,
    revision: i64,
    content: Option<Value>,
}

#[derive(Deserialize)]
struct Objects {
    objects: Vec<Object>,
    next: i64,
    more: bool,
}

#[derive(Deserialize)]
struct Answer {
    key: String,
    status: String,
    revision: i64,
}

#[derive(Deserialize)]
struct Answers {
    results: Vec<Answer>,
}

fn usage(usage: Usage) -> &'static str {
    match usage {
        Usage::Reviews => "reviews",
        Usage::Documents => "documents",
    }
}

fn path(profile: &RemoteProfileId, end: &str) -> String {
    format!("profiles/{}{end}", profile.as_str())
}

/// Un client sans session a déjà été écarté : voir [`Client::remote`].
pub struct Open<'c, V, T> {
    client: &'c mut Client<V, T>,
    account: AccountId,
}

impl<V: Vault, T: Transport> Client<V, T> {
    /// À passer à `memora::usecases::sync::run`. `None` sans session ouverte.
    pub fn remote(&mut self) -> Option<Open<'_, V, T>> {
        let account = self.tokens.as_ref()?.account.clone();
        Some(Open {
            client: self,
            account,
        })
    }
}

impl<V: Vault, T: Transport> Remote for Open<'_, V, T> {
    fn account(&self) -> &AccountId {
        &self.account
    }

    fn state(&mut self, profile: &RemoteProfileId) -> Result<RemoteState, RemoteError> {
        self.client.ready()?;
        let shown: Profile = self.client.ask("GET", &path(profile, ""), None)?;
        let state: State = self.client.ask("GET", &path(profile, "/sync"), None)?;
        self.client.version = Some(shown.version);
        // Il entre dans une adresse.
        let plain = |epoch: &String| epoch.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
        if !state.epoch.iter().all(plain) {
            return Err(RemoteError::Refused);
        }
        Ok(RemoteState {
            name: shown.name,
            settings: Settings {
                reviews: state.reviews,
                documents: state.documents,
            },
            epoch: state.epoch,
        })
    }

    fn notify(&mut self, profile: &RemoteProfileId, notice: &Notice) -> Result<(), RemoteError> {
        let (end, body) = match notice {
            Notice::Agree { usage: of, text } => {
                self.client.ready()?;
                let body = json!({ "usage": usage(*of), "consent_version": text });
                ("/sync", body)
            }
            Notice::Withdraw { usage: of, erase } => {
                let body = json!({ "usage": usage(*of), "erase": erase });
                ("/sync/withdrawal", body)
            }
        };
        let sent = self.client.call("POST", &path(profile, end), Some(&body));
        sent.map(drop)
    }

    fn rename(&mut self, profile: &RemoteProfileId, name: &str) -> Result<(), RemoteError> {
        self.client.ready()?;
        let body = json!({ "version": self.client.version, "name": name });
        let sent = self.client.call("PUT", &path(profile, ""), Some(&body));
        sent.map(drop)
    }

    fn pull(&mut self, profile: &RemoteProfileId, from: &Position) -> Result<Page, RemoteError> {
        self.client.ready()?;
        let end = format!(
            "/objects?epoch={}&after={}&whole={}",
            from.epoch, from.cursor, from.whole
        );
        let page: Objects = self.client.ask("GET", &path(profile, &end), None)?;
        // Un curseur qui n'avance pas tournerait sans fin.
        if page.next < from.cursor || (page.more && page.next == from.cursor) {
            return Err(RemoteError::Refused);
        }
        let objects = page.objects.into_iter().map(|object| Received {
            kind: object.kind,
            id: object.id,
            revision: object.revision,
            content: object.content,
        });
        Ok(Page {
            objects: objects.collect(),
            next: page.next,
            more: page.more,
        })
    }

    fn push(
        &mut self,
        profile: &RemoteProfileId,
        epoch: &str,
        operations: &[Operation],
    ) -> Result<Vec<Receipt>, RemoteError> {
        self.client.ready()?;
        let sent = operations.iter().map(|operation| {
            json!({
                "key": operation.key,
                "kind": operation.kind.name(),
                "id": operation.id,
                "base": operation.base,
                "content": operation.content,
            })
        });
        let body = json!({ "epoch": epoch, "operations": sent.collect::<Vec<_>>() });
        let answers: Answers =
            self.client
                .ask("POST", &path(profile, "/operations"), Some(&body))?;
        let receipts = answers.results.into_iter().map(|answer| {
            let verdict = match answer.status.as_str() {
                "accepted" => Verdict::Accepted,
                "conflict" => Verdict::Conflict,
                "deleted" => Verdict::Deleted,
                _ => return Err(RemoteError::Refused),
            };
            Ok(Receipt {
                key: answer.key,
                verdict,
                revision: answer.revision,
            })
        });
        receipts.collect()
    }
}
