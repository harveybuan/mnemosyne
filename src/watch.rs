//! The live threads: one follows the memory, one follows the code maps.
use crate::codemaps::{Finder, Map};
use crate::memory::{Reader, Snapshot};
use crate::sky;
use crate::world::{lock, Shared};
use serde::Serialize;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const TICK: Duration = Duration::from_secs(1);
const AT_LEAST_BETWEEN_READS: Duration = Duration::from_millis(1500);
/// Expiry passes without any write, so the memory is read again now and then.
const READ_ANYWAY: Duration = Duration::from_secs(60);
const HEARTBEAT_STALE: Duration = Duration::from_secs(180);

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// "starting", "ok", "missing" or "unreadable".
    pub state: &'static str,
    pub path: String,
    /// Is the memory service running, so that new things are remembered?
    pub service: bool,
    pub last: String,
}

pub type Folders = Arc<Mutex<Vec<(String, PathBuf)>>>;

fn folders(snap: &Snapshot) -> Vec<(String, PathBuf)> {
    snap.projects.iter().flat_map(|(name, p)| p.folders.iter().map(move |f| (name.clone(), f.clone()))).collect()
}

fn alive(db: &Path) -> bool {
    let beat = db.with_file_name("daemon.heartbeat");
    let age = std::fs::metadata(beat).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    age.is_some_and(|a| a < HEARTBEAT_STALE)
}

pub struct Live {
    pub db: PathBuf,
    pub home: PathBuf,
    /// Other places of code maps: project name to path.
    pub named: PathBuf,
    pub world: Shared,
    pub on_change: Box<dyn Fn(u32) + Send>,
    /// The memory was read again. What a star says may differ though the sky looks the same.
    pub on_read: Box<dyn Fn() + Send>,
    pub status: Arc<Mutex<Status>>,
    pub on_status: Box<dyn Fn(Status) + Send>,
}

impl Live {
    pub fn start(self) {
        let wanted: Folders = Arc::default();
        let (send, receive) = channel();
        let home = self.home.clone();
        let named = self.named.clone();
        let shared = wanted.clone();
        // On its own thread: macOS may hold a read until the user allows it.
        std::thread::spawn(move || follow_maps(Finder::new(home, named), &shared, &send));
        std::thread::spawn(move || self.follow_memory(&wanted, &receive));
    }

    fn report(&self, state: &'static str, last: Option<&str>) {
        let mut now = lock(&self.status);
        let next = Status {
            state,
            path: self.db.display().to_string(),
            service: alive(&self.db),
            last: last.map_or_else(|| now.last.clone(), str::to_string),
        };
        if *now != next {
            *now = next.clone();
            drop(now);
            (self.on_status)(next);
        }
    }

    fn follow_memory(self, wanted: &Folders, receive: &Receiver<Vec<Arc<Map>>>) {
        let home = self.home.to_string_lossy().into_owned();
        let mut reader: Option<(u64, Reader)> = None;
        let mut snap = Snapshot::default();
        let mut maps: Arc<Vec<Arc<Map>>> = Arc::default();
        let mut signature = None;
        let mut read_at: Option<Instant> = None;
        let mut state = "starting";
        let mut first = true;
        loop {
            let mut rebuild = false;
            match std::fs::metadata(&self.db) {
                Err(_) => (reader, state) = (None, "missing"),
                Ok(meta) => {
                    // A replaced file is another file, though the name is the same.
                    if reader.as_ref().is_none_or(|r| r.0 != meta.ino()) {
                        reader = Reader::open(&self.db, &home).ok().map(|r| (meta.ino(), r));
                        read_at = None;
                        if reader.is_none() {
                            state = "unreadable";
                        }
                    }
                }
            }
            if let Some((_, r)) = &mut reader {
                let due = read_at.is_none_or(|t| {
                    t.elapsed() >= READ_ANYWAY || (t.elapsed() >= AT_LEAST_BETWEEN_READS && r.changed().unwrap_or(true))
                });
                if due {
                    read_at = Some(Instant::now());
                    match r.read() {
                        Ok(next) => {
                            snap = next;
                            (state, rebuild) = ("ok", true);
                        }
                        Err(e) => {
                            // Locked or half written: keep what there was and try again.
                            eprintln!("could not read the memory: {e}");
                            state = "unreadable";
                            reader = None;
                        }
                    }
                }
            }
            if rebuild {
                *lock(wanted) = folders(&snap);
            }
            if rebuild || first {
                let graph = sky::build(&snap, &maps);
                if state != "starting" && signature != Some(graph.signature()) {
                    signature = Some(graph.signature());
                    first = false;
                    self.show(graph, &maps);
                }
            }
            if rebuild {
                (self.on_read)();
            }
            let last = snap.memories.iter().map(|m| m.at.as_str()).max();
            self.report(state, last);
            lock(&self.world).save_if_due();
            match receive.recv_timeout(TICK) {
                Ok(next) => {
                    maps = Arc::new(next);
                    if state != "starting" {
                        let graph = sky::build(&snap, &maps);
                        signature = Some(graph.signature());
                        self.show(graph, &maps);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(TICK),
            }
        }
    }

    fn show(&self, graph: sky::Graph, maps: &Arc<Vec<Arc<Map>>>) {
        let version = lock(&self.world).take_sky(graph, maps.clone());
        (self.on_change)(version);
    }
}

fn follow_maps(mut finder: Finder, wanted: &Folders, send: &Sender<Vec<Arc<Map>>>) {
    let mut looked: Vec<(String, PathBuf)> = Vec::new();
    let (mut looked_at, mut checked_at) = (Instant::now(), Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let now = lock(wanted).clone();
        let changed = if now != looked || (!now.is_empty() && looked_at.elapsed() >= Duration::from_secs(15)) {
            (looked, looked_at, checked_at) = (now, Instant::now(), Instant::now());
            finder.look(&looked)
        } else if checked_at.elapsed() >= Duration::from_secs(3) {
            checked_at = Instant::now();
            finder.check()
        } else {
            false
        };
        if changed && send.send(finder.maps()).is_err() {
            return;
        }
    }
}
