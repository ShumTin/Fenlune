use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use cpui::{Bitmap, Ui, Waker};

use crate::document::images;

const BUDGET: usize = 72 * 1024 * 1024;
const MAX_ENTRIES: usize = 64;
const RECHECK: Duration = Duration::from_secs(2);
type Stamp = (SystemTime, u64);

#[derive(Clone, Default)]
pub(super) enum Preview {
    #[default]
    Loading,
    Missing,
    Ready(Bitmap),
}

impl Preview {
    fn bytes(&self) -> usize {
        match self {
            Self::Ready(bitmap) => bitmap.rgba().len(),
            _ => 0,
        }
    }
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) enum Source {
    Local(PathBuf),
    Remote(String),
}

struct Job {
    source: Source,
    stamp: Option<Stamp>,
}

impl Job {
    fn load(self) -> Loaded {
        let (stamp, changed) = match &self.source {
            Source::Local(path) => {
                let stamp = fs::metadata(path)
                    .ok()
                    .and_then(|m| Some((m.modified().ok()?, m.len())));
                let changed = (stamp.is_none() || self.stamp != stamp)
                    .then(|| images::load(path).map_or(Preview::Missing, Preview::Ready));
                (stamp, changed)
            }
            Source::Remote(url) => {
                let picture = images::download(url).map_or(Preview::Missing, Preview::Ready);
                (None, Some(picture))
            }
        };
        Loaded {
            source: self.source,
            stamp,
            changed,
        }
    }
}

struct Loaded {
    source: Source,
    stamp: Option<Stamp>,
    changed: Option<Preview>,
}

struct Worker {
    jobs: SyncSender<Job>,
    results: Receiver<Loaded>,
}

impl Worker {
    fn start(waker: Waker, threads: usize) -> Option<Self> {
        let (jobs, queue) = mpsc::sync_channel::<Job>(6);
        let queue = Arc::new(Mutex::new(queue));
        let (done, results) = mpsc::sync_channel(1);
        for _ in 0..threads {
            let queue = Arc::clone(&queue);
            let done = done.clone();
            let waker = waker.clone();
            thread::Builder::new()
                .name("fenlune-images".into())
                .spawn(move || {
                    loop {
                        // 只在取任务时加锁，下载、解码和等待界面接收结果互不阻塞。
                        let next = queue.lock().unwrap().recv();
                        let Ok(job) = next else { break };
                        if done.send(job.load()).is_err() {
                            break;
                        }
                        waker.wake();
                    }
                })
                .ok()?;
        }
        Some(Self { jobs, results })
    }
}

struct Entry {
    picture: Preview,
    stamp: Option<Stamp>,
    checked: Instant,
    used: Instant,
    busy: bool,
}

#[derive(Default)]
pub(crate) struct Cache {
    local: Option<Worker>,
    remote: Option<Worker>,
    entries: HashMap<Source, Entry>,
    bytes: usize,
}

impl Cache {
    // 仅在可见行首次遇到图片时启动解码线程，离开视口后按最近使用顺序淘汰。
    pub(super) fn get(&mut self, ui: &mut Ui<'_>, source: Source) -> Preview {
        let (pool, threads) = match &source {
            Source::Local(_) => (&mut self.local, 1),
            Source::Remote(_) => (&mut self.remote, 2),
        };
        if pool.is_none() {
            *pool = Worker::start(ui.waker(), threads);
        }
        let Some(worker) = pool else {
            return Preview::Missing;
        };
        let now = Instant::now();
        let entry = self.entries.entry(source.clone()).or_insert_with(|| Entry {
            picture: Preview::Loading,
            stamp: None,
            checked: now,
            used: now,
            busy: false,
        });
        entry.used = now;
        let recheck = matches!(source, Source::Local(_)) && entry.checked.elapsed() >= RECHECK;
        if !entry.busy && (matches!(entry.picture, Preview::Loading) || recheck) {
            entry.busy = worker
                .jobs
                .try_send(Job {
                    source,
                    stamp: entry.stamp,
                })
                .is_ok();
        }
        if !entry.busy && matches!(entry.picture, Preview::Loading) {
            ui.request_repaint_after(Duration::from_millis(32));
        }
        entry.picture.clone()
    }

    pub(super) fn retry(&mut self, url: &str) {
        let key = Source::Remote(url.to_owned());
        if let Some(entry) = self.entries.get_mut(&key)
            && matches!(entry.picture, Preview::Missing)
        {
            entry.picture = Preview::Loading;
        }
    }

    pub(crate) fn poll(&mut self) {
        let workers = self.local.iter().chain(&self.remote);
        for loaded in workers.flat_map(|worker| worker.results.try_iter()) {
            let Some(entry) = self.entries.get_mut(&loaded.source) else {
                continue;
            };
            entry.busy = false;
            entry.stamp = loaded.stamp;
            entry.checked = Instant::now();
            if let Some(picture) = loaded.changed {
                self.bytes -= entry.picture.bytes();
                self.bytes += picture.bytes();
                entry.picture = picture;
            }
        }
        // 同屏图片合计超出预算时先保留可见项，防止在两张大图之间循环解码。
        while self.bytes > BUDGET || self.entries.len() > MAX_ENTRIES {
            let Some(path) = self
                .entries
                .iter()
                .filter(|(_, e)| !e.busy && e.used.elapsed() > Duration::from_secs(1))
                .min_by_key(|(_, e)| e.used)
                .map(|(p, _)| p.clone())
            else {
                break;
            };
            if let Some(old) = self.entries.remove(&path) {
                self.bytes -= old.picture.bytes();
            }
        }
    }
}
