//! Fil qui possède la base. Les appels lui envoient un travail et attendent la réponse
//! sans occuper leur propre fil : SQLite ne s'exécute jamais sur le fil graphique.
use crate::error::MemoraError;
use futures_channel::oneshot;
use memora::storage::Store;
use std::{
    cell::{Cell, RefCell},
    panic::{self, AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Once,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

type Result<T> = std::result::Result<T, MemoraError>;

enum Message {
    Run(Box<dyn FnOnce(&Store) + Send>),
    Close(oneshot::Sender<()>),
}

/// Le fil s'arrête, et ferme la base, quand ce dernier est libéré.
pub(crate) struct Worker {
    messages: mpsc::Sender<Message>,
    /// Aucun travail ne commence plus.
    closed: Arc<AtomicBool>,
}

impl Worker {
    pub(crate) async fn open(path: String) -> Result<Self> {
        let (messages, inbox) = mpsc::channel();
        let (ready, opened) = oneshot::channel();
        let serve = move || {
            guard_this_thread();
            let store = match guarded(|| Ok(Store::open(path)?)) {
                Ok(store) => store,
                Err(cause) => {
                    let _ = ready.send(Err(cause));
                    return;
                }
            };
            // Ouverture abandonnée par le client : la base se referme.
            if ready.send(Ok(())).is_ok() {
                serve(store, &inbox);
            }
        };
        let thread = thread::Builder::new().name("memora".to_owned());
        thread.spawn(serve).map_err(|_| unexpected())?;
        opened.await.map_err(|_| unexpected())??;
        Ok(Self {
            messages,
            closed: Arc::default(),
        })
    }

    /// Exécute `work` après les travaux déjà demandés. Abandonner l'attente annule un
    /// travail qui n'a pas commencé ; un travail commencé va toujours à son terme.
    pub(crate) async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(MemoraError::Closed);
        }
        let (reply, answer) = oneshot::channel();
        let closed = Arc::clone(&self.closed);
        let job = move |store: &Store| {
            if !closed.load(Ordering::SeqCst) && !reply.is_canceled() {
                let _ = reply.send(guarded(|| work(store)));
            }
        };
        let sent = self.messages.send(Message::Run(Box::new(job)));
        sent.map_err(|_| MemoraError::Closed)?;
        // Sans réponse, le travail a été écarté par la fermeture.
        answer.await.unwrap_or(Err(MemoraError::Closed))
    }

    /// Rend la main une fois le travail en cours terminé et la base fermée.
    pub(crate) async fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let (reply, done) = oneshot::channel();
        // Un fil déjà arrêté a déjà fermé la base.
        if self.messages.send(Message::Close(reply)).is_ok() {
            let _ = done.await;
        }
    }
}

fn serve(store: Store, inbox: &mpsc::Receiver<Message>) {
    let mut store = Some(store);
    for message in inbox {
        match message {
            Message::Run(job) => {
                if let Some(store) = &store {
                    job(store);
                }
            }
            Message::Close(done) => {
                store = None;
                let _ = done.send(());
            }
        }
    }
}

thread_local! {
    static GUARDED: Cell<bool> = const { Cell::new(false) };
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Le message d'une panique peut citer un texte de l'élève : sur ce fil, seul
/// l'emplacement est retenu et rien n'est écrit. Les autres fils ne changent pas.
fn guard_this_thread() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !GUARDED.get() {
                return previous(info);
            }
            if let Some(at) = info.location() {
                // Sans le dossier, qui peut nommer le compte ayant compilé.
                let file = at.file().rsplit(['/', '\\']).next().unwrap_or_default();
                PLACE.set(format!("{file}:{}", at.line()));
            }
        }));
    });
    GUARDED.set(true);
}

/// Une panique devient une erreur. La transaction en cours est annulée en se libérant.
fn guarded<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        Err(MemoraError::Internal {
            place: PLACE.take(),
        })
    })
}

fn unexpected() -> MemoraError {
    MemoraError::Internal {
        place: "worker".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_executor::block_on;
    use memora::usecases::profiles::Profiles;
    use std::{
        pin::pin,
        sync::mpsc::{Receiver, Sender, channel},
        task::{Context, Poll, Waker},
        time::Duration,
    };

    fn opened() -> Worker {
        block_on(Worker::open(":memory:".into())).unwrap()
    }

    /// Un travail qui prévient de son début, puis attend le signal pour finir.
    fn held() -> (
        impl FnOnce(&Store) -> Result<u8> + Send + 'static,
        Receiver<()>,
        Sender<()>,
    ) {
        let (started, has_started) = channel();
        let (release, released) = channel();
        let work = move |_: &Store| {
            started.send(()).unwrap();
            released.recv().unwrap();
            Ok(7)
        };
        (work, has_started, release)
    }

    /// Un premier passage, comme le ferait un fil graphique qui n'attend pas.
    macro_rules! begin {
        ($future:expr) => {
            assert!(
                $future
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            )
        };
    }

    #[test]
    fn the_caller_is_free_while_the_base_works() {
        let worker = opened();
        let (work, started, release) = held();
        let mut running = pin!(worker.run(work));
        // `begin` rend la main alors que le travail est encore retenu.
        begin!(running);
        started.recv().unwrap();
        release.send(()).unwrap();
        assert_eq!(block_on(running), Ok(7));
        let base_thread = block_on(worker.run(|_| Ok(thread::current().id()))).unwrap();
        assert_ne!(base_thread, thread::current().id());
    }

    #[test]
    fn closing_waits_for_the_running_operation_and_refuses_the_others() {
        let worker = opened();
        let (work, started, release) = held();
        let mut running = pin!(worker.run(work));
        begin!(running);
        started.recv().unwrap();
        let mut waiting = pin!(worker.run(|_| Ok(())));
        begin!(waiting);
        let mut closing = pin!(worker.close());
        begin!(closing);
        let mut closing_too = pin!(worker.close());
        begin!(closing_too);
        // Refusé aussitôt, sans attendre la fin de la fermeture.
        assert_eq!(block_on(worker.run(|_| Ok(()))), Err(MemoraError::Closed));

        release.send(()).unwrap();
        block_on(closing);
        block_on(closing_too);
        assert_eq!(block_on(running), Ok(7));
        assert_eq!(block_on(waiting), Err(MemoraError::Closed));
        block_on(worker.close());
        assert_eq!(block_on(worker.run(|_| Ok(()))), Err(MemoraError::Closed));
    }

    #[test]
    fn giving_up_cancels_only_what_has_not_started() {
        let worker = opened();
        let (done, results) = channel();
        let (work, started, release) = held();
        let noted = done.clone();
        {
            let mut running = pin!(worker.run(move |store: &Store| {
                work(store)?;
                noted.send("commencé").unwrap();
                Ok(())
            }));
            begin!(running);
            started.recv().unwrap();
            let mut waiting = pin!(worker.run(move |_| {
                done.send("en attente").unwrap();
                Ok(())
            }));
            begin!(waiting);
        }
        release.send(()).unwrap();
        block_on(worker.run(|_| Ok(()))).unwrap();
        assert_eq!(results.iter().collect::<Vec<_>>(), ["commencé"]);
    }

    #[test]
    fn a_panic_becomes_an_error_that_keeps_the_text_secret() {
        let worker = opened();
        let failed = block_on(worker.run::<()>(|_| panic!("ZZFICTIF")));
        let Err(MemoraError::Internal { place }) = &failed else {
            panic!("{failed:?}")
        };
        assert!(place.starts_with("worker.rs:"), "{place}");
        assert_eq!(block_on(worker.run(|store| Ok(store.list()?))), Ok(vec![]));
    }

    #[test]
    fn freeing_the_object_ends_the_thread() {
        let worker = opened();
        let (alive, ended) = channel::<()>();
        // `alive` appartient au fil : le canal se ferme avec lui.
        thread_local!(static HELD: RefCell<Option<Sender<()>>> = const { RefCell::new(None) });
        block_on(worker.run(move |_| {
            HELD.set(Some(alive));
            Ok(())
        }))
        .unwrap();
        drop(worker);
        let end = ended.recv_timeout(Duration::from_secs(30));
        assert_eq!(end, Err(mpsc::RecvTimeoutError::Disconnected));
    }

    #[test]
    fn an_abandoned_opening_reports_nothing_and_blocks_nobody() {
        let mut opening = Box::pin(Worker::open(":memory:".into()));
        let state = opening
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()));
        assert!(!matches!(state, Poll::Ready(Err(_))));
        drop(opening);
        opened();
    }
}
