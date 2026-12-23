//! Demandes simultanées. Chaque compte a peu de places, et la synchronisation ne prend
//! jamais toutes les connexions à la base. Attendre sa place n'en occupe aucune.
use crate::{App, config::Rules, error::Failure, limits, sessions::Session};
use sqlx::{Postgres, Transaction};
use std::{
    collections::HashMap,
    ops::{Deref, DerefMut},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    time::timeout,
};
use uuid::Uuid;

/// Attente d'une place, puis délai conseillé avant un nouvel essai.
const LONGEST_WAIT: Duration = Duration::from_secs(5);
pub const RETRY: i64 = 5;
/// Demandes en attente pour chaque place d'un compte.
const WAITING: usize = 4;
/// Écritures du journal en attente pour un compte. Leur durée est bornée par le journal.
const LINES: usize = 1000;

struct Seats {
    free: Arc<Semaphore>,
    /// Demandes en cours ou en attente. À zéro, le compte est oublié.
    users: usize,
}

/// Une file par compte. Sans compte reconnu, une file commune.
pub struct Queue {
    seats: usize,
    /// Demandes admises, en cours et en attente.
    most: usize,
    accounts: Mutex<HashMap<Option<Uuid>, Seats>>,
}

/// Place d'un compte, rendue à la fin de la demande, même interrompue.
pub struct Turn {
    queue: Arc<Queue>,
    account: Option<Uuid>,
    permit: Option<OwnedSemaphorePermit>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        drop(self.permit.take());
        let mut accounts = self.queue.accounts();
        if let Some(seats) = accounts.get_mut(&self.account) {
            seats.users -= 1;
            if seats.users == 0 {
                accounts.remove(&self.account);
            }
        }
    }
}

impl Queue {
    fn new(seats: usize, waiting: usize) -> Arc<Self> {
        Arc::new(Self {
            seats,
            most: seats + waiting,
            accounts: Mutex::default(),
        })
    }

    fn accounts(&self) -> MutexGuard<'_, HashMap<Option<Uuid>, Seats>> {
        // Aucun code ne peut s'interrompre en tenant ce verrou.
        self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Place de ce compte, après une attente bornée en durée et en nombre.
    pub async fn enter(self: &Arc<Self>, account: Option<Uuid>) -> Result<Turn, Failure> {
        let (free, mut turn) = {
            let mut accounts = self.accounts();
            let seats = accounts.entry(account).or_insert_with(|| Seats {
                free: Arc::new(Semaphore::new(self.seats)),
                users: 0,
            });
            if seats.users >= self.most {
                return Err(Failure::TooMany(RETRY));
            }
            seats.users += 1;
            let turn = Turn {
                queue: self.clone(),
                account,
                permit: None,
            };
            (seats.free.clone(), turn)
        };
        let permit = timeout(LONGEST_WAIT, free.acquire_owned()).await;
        let permit = permit.ok().and_then(Result::ok);
        turn.permit = Some(permit.ok_or(Failure::TooMany(RETRY))?);
        Ok(turn)
    }
}

pub struct Turns {
    /// Demandes courantes d'un compte.
    pub accounts: Arc<Queue>,
    /// Connexion, retrait d'un accord et effacement : un appareil trop actif ne les bloque
    /// pas.
    pub control: Arc<Queue>,
    /// Le journal n'occupe qu'une connexion par compte.
    pub journal: Arc<Queue>,
    sync: Arc<Semaphore>,
}

impl Turns {
    pub fn new(rules: &Rules) -> Arc<Self> {
        let seats = rules.account_requests;
        Arc::new(Self {
            accounts: Queue::new(seats, seats * WAITING),
            control: Queue::new(seats, seats * WAITING),
            journal: Queue::new(1, LINES),
            // La moitié reste aux connexions, aux comptes et au contrôle de santé.
            sync: Arc::new(Semaphore::new(rules.connections as usize / 2)),
        })
    }
}

/// Transaction de synchronisation : connexions comptées et attentes bornées par la base.
pub struct Exchange {
    tx: Transaction<'static, Postgres>,
    _permit: OwnedSemaphorePermit,
    _turn: Turn,
}

impl Exchange {
    /// `sent` : contenu reçu, compté avec la demande. `None` pour un retrait d'accord, que
    /// la limite de débit ne retarde pas.
    pub async fn begin(app: &App, session: &Session, sent: Option<usize>) -> Result<Self, Failure> {
        let queue = match sent {
            Some(_) => &app.turns.accounts,
            None => &app.turns.control,
        };
        let turn = queue.enter(Some(session.account)).await?;
        if let Some(bytes) = sent {
            limits::sync(app, session.account, bytes).await?;
        }
        let free = app.turns.sync.clone().acquire_owned();
        let Ok(Ok(permit)) = timeout(LONGEST_WAIT, free).await else {
            return Err(Failure::Unavailable);
        };
        let mut tx = app.db.begin().await?;
        // Une demande abandonnée ne laisse pas sa requête attendre dans la base.
        sqlx::query(
            "SELECT set_config('lock_timeout', '5s', true),
                    set_config('statement_timeout', '20s', true)",
        )
        .execute(&mut *tx)
        .await?;
        // Révoquée pendant la réception ou l'attente, la session ne vaut plus.
        let open: bool = sqlx::query_scalar("SELECT EXISTS (SELECT FROM sessions WHERE id = $1)")
            .bind(session.id)
            .fetch_one(&mut *tx)
            .await?;
        if !open {
            return Err(Failure::Refused("session_required"));
        }
        Ok(Self {
            tx,
            _permit: permit,
            _turn: turn,
        })
    }

    pub async fn commit(self) -> Result<(), sqlx::Error> {
        self.tx.commit().await
    }
}

impl Deref for Exchange {
    type Target = sqlx::PgConnection;
    fn deref(&self) -> &Self::Target {
        &self.tx
    }
}

impl DerefMut for Exchange {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.tx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn an_account_waits_then_is_refused_and_leaves_no_trace() {
        let turns = Queue::new(2, 2 * WAITING);
        let (a, b) = (Some(Uuid::from_u128(1)), Some(Uuid::from_u128(2)));
        let first = turns.enter(a).await.ok().unwrap();
        let second = turns.enter(a).await.ok().unwrap();
        // Plus de place : refus après l'attente, sans gêner un autre compte.
        assert_eq!(turns.enter(a).await.err(), Some(Failure::TooMany(RETRY)));
        drop(turns.enter(b).await.ok().unwrap());
        // Une place rendue sert à celui qui attend.
        let (waited, ()) = tokio::join!(turns.enter(a), async { drop(first) });
        drop(waited.ok().unwrap());
        drop(second);
        assert!(turns.accounts().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn the_queue_of_an_account_is_bounded() {
        let turns = Queue::new(2, 2 * WAITING);
        let a = Some(Uuid::from_u128(1));
        let most = turns.most;
        let mut asked = tokio::task::JoinSet::new();
        for _ in 0..most + 3 {
            let turns = turns.clone();
            asked.spawn(async move {
                let begun = tokio::time::Instant::now();
                let turn = turns.enter(a).await;
                let waited = begun.elapsed();
                // Tient sa place plus longtemps que l'attente permise.
                if turn.is_ok() {
                    tokio::time::sleep(LONGEST_WAIT * 2).await;
                }
                (turn.is_ok(), waited)
            });
        }
        let answers = asked.join_all().await;
        let count = |ok, at| answers.iter().filter(|a| **a == (ok, at)).count();
        assert_eq!(count(true, Duration::ZERO), turns.seats);
        assert_eq!(count(false, Duration::ZERO), 3);
        assert_eq!(answers.len(), most + 3);
        assert!(turns.accounts().is_empty());
    }
}
