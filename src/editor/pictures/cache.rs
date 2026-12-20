use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use cpui::{Bitmap, Ui, Waker};

use crate::document::images::{self, RemoteImages};

const BUDGET: usize = 72 * 1024 * 1024;
const MAX_ENTRIES: usize = 64;
const RECHECK: Duration = Duration::from_secs(2);
type Stamp = (SystemTime, u64);

#[derive(Clone, Default)]
pub(super) enum Preview {
    #[default]
    Loading,
    Deferred,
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
    cancelled: Arc<AtomicBool>,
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
                let picture =
                    images::download(url, &self.cancelled).map_or(Preview::Missing, Preview::Ready);
                (None, Some(picture))
            }
        };
        Loaded {
            cancelled: self.cancelled,
            source: self.source,
            stamp,
            changed,
        }
    }
}

struct Loaded {
    cancelled: Arc<AtomicBool>,
    source: Source,
    stamp: Option<Stamp>,
    changed: Option<Preview>,
}

struct Worker {
    cancelled: Arc<AtomicBool>,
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
                        if job.cancelled.load(Ordering::Acquire) {
                            continue;
                        }
                        if done.send(job.load()).is_err() {
                            break;
                        }
                        waker.wake();
                    }
                })
                .ok()?;
        }
        Some(Self {
            jobs,
            results,
            cancelled: Arc::default(),
        })
    }

    fn cancel_pending(&mut self) {
        // 后续的手动请求继续复用原工作线程，旧任务和已排队的结果共享同一枚取消标记。
        self.cancelled.store(true, Ordering::Release);
        self.cancelled = Arc::default();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

struct Entry {
    picture: Preview,
    stamp: Option<Stamp>,
    checked: Instant,
    last_frame: u64,
    busy: bool,
}

impl Entry {
    fn loading() -> Self {
        Self {
            picture: Preview::Loading,
            stamp: None,
            checked: Instant::now(),
            last_frame: 0,
            busy: false,
        }
    }
}

#[derive(Default)]
pub(crate) struct Cache {
    mode: RemoteImages,
    local: Option<Worker>,
    remote: Option<Worker>,
    entries: HashMap<Source, Entry>,
    bytes: usize,
    frame: u64,
}

impl Cache {
    pub(crate) fn set_remote(&mut self, mode: RemoteImages) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        if mode == RemoteImages::Click {
            if let Some(worker) = &mut self.remote {
                worker.cancel_pending();
            }
            self.entries.retain(|source, entry| {
                matches!(source, Source::Local(_)) || matches!(entry.picture, Preview::Ready(_))
            });
        }
    }

    // 仅在可见行首次遇到图片时启动解码线程，离开视口后按最近使用顺序淘汰。
    pub(super) fn get(&mut self, ui: &mut Ui<'_>, source: Source) -> Preview {
        if self.mode == RemoteImages::Click
            && matches!(source, Source::Remote(_))
            && !self.entries.contains_key(&source)
        {
            return Preview::Deferred;
        }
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
        let entry = self
            .entries
            .entry(source.clone())
            .or_insert_with(Entry::loading);
        entry.last_frame = self.frame;
        let recheck = matches!(source, Source::Local(_)) && entry.checked.elapsed() >= RECHECK;
        if !entry.busy && (matches!(entry.picture, Preview::Loading) || recheck) {
            entry.busy = worker
                .jobs
                .try_send(Job {
                    cancelled: Arc::clone(&worker.cancelled),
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

    pub(super) fn request(&mut self, url: &str) {
        let key = Source::Remote(url.to_owned());
        let entry = self.entries.entry(key).or_insert_with(Entry::loading);
        entry.last_frame = self.frame;
        if matches!(entry.picture, Preview::Missing) {
            entry.picture = Preview::Loading;
        }
    }

    pub(crate) fn poll(&mut self) {
        let workers = self.local.iter().chain(&self.remote);
        for loaded in workers.flat_map(|worker| worker.results.try_iter()) {
            if loaded.cancelled.load(Ordering::Acquire) {
                continue;
            }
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
    }

    // 绘制结束才知道哪些图片仍可见。超额时立即淘汰离屏旧图，避免停下滚动后还要等下一次输入。
    pub(crate) fn finish_frame(&mut self) {
        let visible = self.frame;
        self.frame += 1;
        // 同屏图片合计超出预算时先保留可见项，防止在两张大图之间循环解码。
        while self.bytes > BUDGET || self.entries.len() > MAX_ENTRIES {
            let Some(path) = self
                .entries
                .iter()
                .filter(|(_, e)| !e.busy && e.last_frame != visible)
                .min_by_key(|(_, e)| e.last_frame)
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

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use cpui::{App, Bitmap, Ui};
    use cpui_test::Harness;

    use super::{BUDGET, Cache, Entry, MAX_ENTRIES, Preview, Source, Worker};

    struct TwoPictures(Cache);

    impl App for TwoPictures {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            for name in ["甲.png", "乙.png"] {
                self.0.get(ui, Source::Local(name.into()));
            }
        }
    }

    #[test]
    fn a_full_image_queue_schedules_a_retry_without_repeating_pending_jobs() {
        // 由测试控制何时取走第一项，避免依赖解码线程与界面线程的先后顺序。
        let (jobs, queue) = mpsc::sync_channel(1);
        let (_done, results) = mpsc::channel();
        let mut h = Harness::new(TwoPictures(Cache {
            local: Some(Worker {
                jobs,
                results,
                cancelled: Default::default(),
            }),
            ..Cache::default()
        }));
        h.settle();
        assert!(h.output().wake.is_some());
        for name in ["甲.png", "乙.png"] {
            assert!(queue.try_recv().unwrap().source == Source::Local(name.into()));
            h.frame();
        }
        assert!(h.output().wake.is_none());
        assert!(queue.try_recv().is_err());
    }

    #[test]
    fn eviction_protects_visible_and_pending_images_without_waiting_for_a_timer() {
        let mut cache = Cache::default();
        let image = Bitmap::from_rgba(2048, 1024, vec![255; 2048 * 1024 * 4]).unwrap();
        let count = BUDGET / image.rgba().len() + 1;
        let key = |i: usize| Source::Remote(format!("https://example.test/{i}"));
        for i in 0..count {
            let mut entry = Entry::loading();
            entry.picture = Preview::Ready(image.clone());
            cache.bytes += entry.picture.bytes();
            cache.entries.insert(key(i), entry);
        }
        cache.finish_frame();
        assert!(cache.bytes > BUDGET);
        assert_eq!(cache.entries.len(), count);
        cache.entries.get_mut(&key(0)).unwrap().busy = true;
        for i in 2..count {
            cache.request(&format!("https://example.test/{i}"));
        }
        cache.finish_frame();
        assert_eq!(cache.bytes, BUDGET);
        assert!(cache.entries.contains_key(&key(0)));
        assert!(!cache.entries.contains_key(&key(1)));
        for i in 2..count {
            assert!(cache.entries.contains_key(&key(i)));
        }
    }

    #[test]
    fn many_small_entries_drop_in_order_of_last_use() {
        let mut cache = Cache::default();
        for i in 0..MAX_ENTRIES {
            cache.request(&i.to_string());
            cache.finish_frame();
        }
        cache.request("0");
        cache.request("新图");
        cache.finish_frame();
        assert_eq!(cache.entries.len(), MAX_ENTRIES);
        assert!(cache.entries.contains_key(&Source::Remote("0".into())));
        assert!(!cache.entries.contains_key(&Source::Remote("1".into())));
    }
}
