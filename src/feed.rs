//! A new subscription owns a fresh slot on every explicit connection.
//! No renderer or toolkit lock is acquired on the PipeWire dispatch thread.
use crate::{
    graph::Graph,
    model::{Inventory, Record},
    observe::{self, Observer},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, Weak, mpsc},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    Connecting,
    Synchronizing,
    Live,
    Incomplete(String),
    Disconnected(String),
}

#[derive(Clone)]
pub struct View {
    pub generation: u64,
    pub revision: u64,
    pub phase: Phase,
    pub graph: Option<Arc<Graph>>,
}

impl View {
    pub fn initial(generation: u64) -> Self {
        Self {
            generation,
            revision: 0,
            phase: Phase::Connecting,
            graph: None,
        }
    }
}

// GUI consumers keep one view. The coordinator may also inspect up to
// four displaced publications. A revision hole still forces review.
#[derive(Default)]
struct Publication {
    latest: Option<View>,
    #[cfg(feature = "service")]
    displaced: Vec<View>,
}
type Slot = Mutex<Publication>;

pub struct Feed(Arc<Slot>, pub crate::patch::Client);

impl Feed {
    pub fn connect(path: PathBuf, initial: View, repaint: impl Fn() + Send + 'static) -> Self {
        Self::subscribe(path, initial, repaint, None)
    }
    pub fn subscribe(
        path: PathBuf,
        initial: View,
        repaint: impl Fn() + Send + 'static,
        pid: Option<Arc<std::sync::atomic::AtomicI32>>,
    ) -> Self {
        let slot = Arc::new(Slot::default());
        let (wake, receiver) = mpsc::sync_channel(1);
        // Even a toolkit wakeup may wait for the current paint pass.
        thread::spawn(move || {
            while receiver.recv().is_ok() {
                repaint()
            }
        });
        let (client, server) = crate::patch::channel(wake.clone());
        #[cfg(not(feature = "service"))]
        let _ = pid;
        let mut sink = Publisher {
            #[cfg(feature = "service")]
            pid,
            server,
            slot: Arc::downgrade(&slot),
            wake,
            current: initial,
            last: None,
        };
        thread::spawn(move || {
            if let Err(error) = observe::observe(&path, &mut sink) {
                sink.server.disconnected();
                sink.send(Phase::Disconnected(error.to_string()));
            }
        });
        Self(slot, client)
    }

    pub fn take(&self) -> Option<View> {
        self.drain().latest
    }

    fn drain(&self) -> Publication {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    #[cfg(feature = "service")]
    pub fn observations(&self) -> Option<(View, Vec<View>)> {
        let batch = self.drain();
        Some((batch.latest?, batch.displaced))
    }
}

struct Publisher {
    #[cfg(feature = "service")]
    pid: Option<Arc<std::sync::atomic::AtomicI32>>,
    server: crate::patch::Server,
    slot: Weak<Slot>,
    wake: mpsc::SyncSender<()>,
    current: View,
    last: Option<Instant>,
}

impl Publisher {
    fn send(&mut self, phase: Phase) {
        let Some(slot) = self.slot.upgrade() else {
            return;
        };
        self.current.phase = phase;
        self.current.revision += 1;
        let previous = {
            let mut batch = slot.lock().unwrap();
            let old = batch.latest.replace(self.current.clone());
            let revision = old.as_ref().map(|v| v.revision);
            #[cfg(feature = "service")]
            if self.pid.is_some()
                && batch.displaced.len() < 4
                && let Some(v) = old
            {
                batch.displaced.push(v);
            }
            revision
        };
        #[cfg(feature = "service-qa")]
        if self.pid.is_some() && std::env::var_os("SHOAL_TRACE_FEED").is_some() {
            let v = &self.current;
            eprintln!(
                "feed {}.{} {:?} replaced={:?} links={:?}",
                v.generation,
                v.revision,
                v.phase,
                previous,
                v.graph.as_ref().map(|g| g
                    .wires
                    .iter()
                    .map(|w| (w.link.key.id, w.from.1.id, w.to.1.id))
                    .collect::<Vec<_>>())
            );
        }
        if previous.is_none() {
            let _ = self.wake.try_send(());
        }
    }
}

impl Observer for Publisher {
    #[cfg(feature = "service")]
    fn manager_pid(&self) -> Option<&std::sync::atomic::AtomicI32> {
        self.pid.as_deref()
    }
    fn patch(&self) -> Option<(&View, &crate::patch::Server)> {
        Some((&self.current, &self.server))
    }
    fn generation(&self) -> u64 {
        self.current.generation
    }
    fn finished(&self) -> bool {
        self.slot.strong_count() == 0
    }
    fn syncing(&mut self) {
        self.send(Phase::Synchronizing);
    }
    fn incomplete(&mut self, reason: &str) {
        let phase = Phase::Incomplete(reason.into());
        if self.current.phase != phase {
            self.send(phase);
        }
    }
    fn ready(&self) -> bool {
        self.last
            .is_none_or(|t| t.elapsed() >= Duration::from_nanos(16_666_667))
    }
    fn snapshot(
        &mut self,
        inventory: &Inventory,
        records: Vec<&Record>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let graph = Graph::project(inventory, records);
        // Only standalone GUI feeds use the canvas projection here. The
        // service keeps the complete inventory until GUI attachment.
        #[cfg(feature = "gui")]
        let graph = if self.pid.is_none() {
            graph.for_canvas()
        } else {
            graph
        };
        self.current.graph = Some(Arc::new(graph));
        self.send(Phase::Live);
        self.last = Some(Instant::now());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_consumer_gets_one_wake_and_only_the_latest_status() {
        let (wake, rx) = mpsc::sync_channel(1);
        let (client, server) = crate::patch::channel(wake.clone());
        let feed = Feed(Arc::new(Slot::default()), client);
        let mut producer = Publisher {
            #[cfg(feature = "service")]
            pid: None,
            server,
            slot: Arc::downgrade(&feed.0),
            wake,
            current: View::initial(4),
            last: None,
        };
        let inventory = Inventory::new(4);
        assert!(matches!(producer.current.phase, Phase::Connecting));
        producer.syncing();
        producer.incomplete("missing bind info");
        assert!(producer.current.graph.is_none());
        producer.snapshot(&inventory, vec![]).unwrap();
        assert!(!producer.ready());
        for _ in 0..100 {
            producer.send(Phase::Live);
        }
        producer.send(Phase::Disconnected("lost socket".into()));
        assert_eq!(rx.try_iter().count(), 1);
        let last = feed.take().unwrap();
        assert_eq!((last.generation, last.revision), (4, 104));
        assert!(matches!(last.phase, Phase::Disconnected(_)));
        assert!(last.graph.is_some());
        assert!(feed.take().is_none());
        drop(feed);
        assert!(producer.finished());
        producer.send(Phase::Live);
        assert!(rx.try_recv().is_err());
    }
}
