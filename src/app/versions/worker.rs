use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::Utc;
use cpui::Waker;

use super::compare::Request;
use super::{Settings, store};
use crate::file::Text;

const CLEAN_INTERVAL: Duration = Duration::from_secs(3600);

pub(super) enum Job {
    Save {
        path: PathBuf,
        source: Text,
        time: i64,
    },
    Configure(Settings),
    Compare(Request),
}

pub(super) struct Worker {
    jobs: SyncSender<Job>,
    errors: Receiver<String>,
    thread: JoinHandle<()>,
}

impl Worker {
    pub fn start(root: PathBuf, mut settings: Option<Settings>, waker: Waker) -> io::Result<Self> {
        // 保留保存顺序，同时限制批量关闭时排队的整篇正文数量。
        let (jobs, queue) = mpsc::sync_channel(4);
        let (reply, errors) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("history".into())
            .spawn(move || {
                let warn = |message| {
                    let _ = reply.send(message);
                    waker.wake();
                };
                let mut next = Instant::now();
                loop {
                    if Instant::now() >= next {
                        if let Some(settings) = settings
                            && let Err(err) =
                                store::clean(&root, settings, Utc::now().timestamp_millis())
                        {
                            warn(format!("未能清理部分历史版本。{err}"));
                        }
                        next = Instant::now() + CLEAN_INTERVAL;
                    }
                    match queue.recv_timeout(next.saturating_duration_since(Instant::now())) {
                        Ok(Job::Save { path, source, time }) => {
                            if let Some(settings) = settings
                                && let Err(err) = store::save(&root, &path, &source, settings, time)
                            {
                                let name = path.file_name().unwrap_or_default().to_string_lossy();
                                warn(format!("「{name}」已保存，历史版本写入或整理失败。{err}"));
                            }
                        }
                        Ok(Job::Configure(updated)) => settings = Some(updated),
                        Ok(Job::Compare(request)) => {
                            request.run(&root);
                            waker.wake();
                        }
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;
        Ok(Self {
            jobs,
            errors,
            thread,
        })
    }

    pub fn send(&self, job: Job) -> Result<(), String> {
        self.jobs
            .send(job)
            .map_err(|_| "历史版本后台任务已停止。".to_owned())
    }

    pub fn warning(&self) -> Option<String> {
        self.errors.try_recv().ok()
    }

    pub fn finish(self) -> Option<String> {
        drop(self.jobs);
        if self.thread.join().is_err() {
            return Some("历史版本后台任务意外中断。".to_owned());
        }
        self.errors.try_recv().ok()
    }
}
