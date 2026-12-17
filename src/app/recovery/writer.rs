use std::collections::{HashMap, hash_map::Entry};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use cpui::Waker;

use super::store::{Draft, Slot};

pub(super) enum Job {
    Schedule,
    Adopt(u64, Slot),
    Write(u64, Draft),
    Clear(u64),
    Stop,
}

pub(super) enum Event {
    Due,
    Written(u64, bool),
    ClearFailed,
}

pub(super) struct Writer {
    jobs: Sender<Job>,
    pub events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn start(dir: PathBuf, waker: Waker) -> io::Result<Self> {
        let (jobs, queue) = mpsc::channel();
        let (reply, events) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("recovery".into())
            .spawn(move || run(dir, queue, reply, waker))?;
        Ok(Self {
            jobs,
            events,
            thread: Some(thread),
        })
    }

    pub fn send(&self, job: Job) -> bool {
        self.jobs.send(job).is_ok()
    }
}

fn run(dir: PathBuf, queue: Receiver<Job>, reply: Sender<Event>, waker: Waker) {
    let notify = |event| {
        let _ = reply.send(event);
        waker.wake();
    };
    // 同一队列串行写入和清理，保存或放弃后不会被迟到的写入重新创建。
    let mut slots = HashMap::new();
    let mut deadline: Option<Instant> = None;
    loop {
        let job = if let Some(at) = deadline {
            match queue.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    deadline = None;
                    notify(Event::Due);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(job) = queue.recv() else { break };
            job
        };
        match job {
            Job::Schedule => deadline = Some(Instant::now() + super::INTERVAL),
            Job::Adopt(id, slot) => {
                slots.insert(id, slot);
            }
            Job::Write(id, draft) => {
                let result = match slots.entry(id) {
                    Entry::Occupied(entry) => entry.get().write(draft),
                    Entry::Vacant(entry) => {
                        Slot::create(&dir).is_ok_and(|slot| entry.insert(slot).write(draft))
                    }
                };
                notify(Event::Written(id, result));
            }
            Job::Clear(id) => {
                if let Some(slot) = slots.remove(&id)
                    && slot.clear().is_err()
                {
                    notify(Event::ClearFailed);
                }
            }
            Job::Stop => break,
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.send(Job::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
