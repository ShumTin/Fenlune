use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cpui::Ui;

use crate::document::Document;
use crate::tabs::{Tab, Tabs};
use crate::workflow::Flow;

use self::store::{Draft, Pending};
use self::writer::{Event, Job, Writer};
use super::Fenlune;

mod store;
#[cfg(test)]
mod tests;
mod writer;

const INTERVAL: Duration = Duration::from_secs(3);

enum State {
    Pending,
    Writing,
    Ready,
    Failed,
}

struct CopyState {
    revision: u64,
    name: String,
    caret: usize,
    state: State,
}

impl CopyState {
    fn new(tab: &Tab, state: State) -> Self {
        Self {
            revision: tab.revision,
            name: tab.name().to_owned(),
            caret: 0,
            state,
        }
    }
}

pub(super) struct Recovery {
    dir: Option<PathBuf>,
    pending: Vec<Pending>,
    copies: HashMap<u64, CopyState>,
    scheduled: bool,
    cleanup_failed: bool,
    writer: Option<Writer>,
}

fn draft_label(tab: &Tab) -> String {
    if let Some(path) = &tab.document.path {
        return path.display().to_string();
    }
    let Some(origin) = tab.document.recovery_origin() else {
        return tab.name().to_owned();
    };
    // 已恢复的草稿改名后只更新副本标签，保留相对图片的基准目录和原后缀。
    let mut label = origin.with_file_name(tab.name());
    label.add_extension(origin.extension().unwrap_or_else(|| "md".as_ref()));
    label.display().to_string()
}

impl Recovery {
    fn new(dir: Option<PathBuf>) -> Self {
        Self {
            pending: dir.as_deref().map(store::scan).unwrap_or_default(),
            dir,
            copies: HashMap::new(),
            scheduled: false,
            cleanup_failed: false,
            writer: None,
        }
    }

    fn start_writer(&mut self, ui: &Ui<'_>) -> Option<&Writer> {
        if self.writer.is_none() {
            self.writer = Writer::start(self.dir.clone()?, ui.waker()).ok();
        }
        self.writer.as_ref()
    }

    // 窗口最小化后不会再绘制。计时交给后台线程，到期在应用事件中读取最新的正文。
    pub(super) fn checkpoint(&mut self, tabs: &Tabs) {
        self.scheduled = false;
        let Some(writer) = &self.writer else { return };
        for tab in &tabs.pages {
            let Some(copy) = self.copies.get_mut(&tab.id) else {
                continue;
            };
            if !matches!(copy.state, State::Pending | State::Failed) {
                continue;
            }
            let source = &tab.document.source;
            let draft = Draft {
                label: draft_label(tab),
                source: source.clone(),
                caret: source.floor_char_boundary(copy.caret.min(source.len())),
                format: tab.document.format(),
            };
            copy.state = if writer.send(Job::Write(tab.id, draft)) {
                State::Writing
            } else {
                State::Failed
            };
        }
    }

    pub(super) fn poll(&mut self, tabs: &Tabs) {
        while let Some(event) = self.writer.as_ref().and_then(|w| w.events.try_recv().ok()) {
            match event {
                Event::Due => self.checkpoint(tabs),
                Event::Written(id, success) => {
                    if let Some(copy) = self.copies.get_mut(&id)
                        && matches!(copy.state, State::Writing)
                    {
                        copy.state = if success { State::Ready } else { State::Failed };
                    }
                }
                Event::ClearFailed => self.cleanup_failed = true,
            }
        }
    }

    pub(super) fn update(&mut self, ui: &mut Ui<'_>, tabs: &Tabs) {
        if self.dir.is_none() {
            return;
        }
        let mut changed = false;
        let mut dirty = 0;
        for tab in tabs
            .pages
            .iter()
            .filter(|t| t.revision != 0 && t.document.dirty())
        {
            dirty += 1;
            let copy = self
                .copies
                .entry(tab.id)
                .or_insert_with(|| CopyState::new(tab, State::Pending));
            if copy.revision != tab.revision || copy.name != tab.name() {
                copy.revision = tab.revision;
                tab.name().clone_into(&mut copy.name);
                if !matches!(copy.state, State::Failed) {
                    copy.state = State::Pending;
                }
            }
            if matches!(copy.state, State::Pending | State::Failed) {
                copy.caret = tab.editor.caret();
                changed = true;
            }
        }
        // 每个待保存的标签都已有对应记录，仅在有标签保存或关闭时查找待清理的副本。
        if dirty < self.copies.len() {
            self.copies.retain(|&id, _| {
                if tabs.get(id).is_some_and(|tab| tab.document.dirty()) {
                    return true;
                }
                if let Some(writer) = &self.writer {
                    writer.send(Job::Clear(id));
                }
                false
            });
        }
        // 只在第一次改动时启动计时。后续输入只更新修订号和光标，不重复复制长文。
        if changed && !self.scheduled {
            self.scheduled = self.start_writer(ui).is_some_and(|w| w.send(Job::Schedule));
            if !self.scheduled {
                for copy in self.copies.values_mut() {
                    if matches!(copy.state, State::Pending) {
                        copy.state = State::Failed;
                    }
                }
                ui.request_repaint_after(INTERVAL);
            }
        }
    }

    fn restore(&mut self, ui: &Ui<'_>, tabs: &mut Tabs) {
        let first = tabs.current().id;
        for Pending { slot, draft, .. } in std::mem::take(&mut self.pending) {
            let path = Path::new(&draft.label);
            let title = if path.is_absolute() {
                path.file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or("未命名")
            } else {
                &draft.label
            };
            let origin = path.is_absolute().then(|| path.to_owned());
            let document = Document::recovered(draft.source, draft.format, origin);
            let id = tabs.recover(title, document, draft.caret);
            // 恢复后沿用这份副本，保存前再次中断仍能找回，且不会生成两份。
            if self
                .start_writer(ui)
                .is_some_and(|w| w.send(Job::Adopt(id, slot)))
            {
                self.copies
                    .insert(id, CopyState::new(tabs.current(), State::Ready));
            }
        }
        tabs.activate(first);
    }

    pub(super) fn directory(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub(super) fn failed(&self, id: u64) -> bool {
        self.dir.is_none()
            || self
                .copies
                .get(&id)
                .is_some_and(|c| matches!(c.state, State::Failed))
    }
}

impl Fenlune {
    pub(crate) fn enable_recovery(&mut self, dir: Option<PathBuf>) {
        self.recovery = Some(Recovery::new(dir));
    }

    pub(super) fn check_recovery(&mut self) {
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        if !matches!(self.flow, Flow::Idle) {
            return;
        }
        if std::mem::take(&mut recovery.cleanup_failed) {
            let mut message = "部分恢复副本无法清理，下次启动时可能再次出现。".to_owned();
            if let Some(dir) = recovery.directory() {
                message.push_str(&format!("\n{}", dir.display()));
            }
            self.flow = Flow::Notice(message);
            return;
        }
        if recovery.pending.is_empty() {
            return;
        }
        let names: Vec<_> = recovery
            .pending
            .iter()
            .map(|item| {
                let minutes = item.modified.elapsed().unwrap_or_default().as_secs() / 60;
                let age = match minutes {
                    0 => "刚刚".to_owned(),
                    1..60 => format!("{minutes} 分钟前"),
                    60..1440 => format!("{} 小时前", minutes / 60),
                    _ => format!("{} 天前", minutes / 1440),
                };
                format!("{} · {age}", item.draft.label)
            })
            .collect();
        self.flow = Flow::Recover(names);
    }

    pub(crate) fn restore_drafts(&mut self, ui: &Ui<'_>) {
        if let Some(recovery) = &mut self.recovery {
            recovery.restore(ui, &mut self.tabs);
        }
    }

    pub(crate) fn postpone_recovery(&mut self) {
        if let Some(recovery) = &mut self.recovery {
            recovery.pending.clear();
        }
        self.tabs.current_mut().editor.activate();
    }

    pub(crate) fn discard_drafts(&mut self) {
        if let Some(recovery) = &mut self.recovery {
            for item in recovery.pending.drain(..) {
                if item.slot.clear().is_err() {
                    recovery.cleanup_failed = true;
                }
            }
        }
        self.tabs.current_mut().editor.activate();
    }

    pub(crate) fn finish_recovery(&mut self) {
        if let Some(recovery) = self.recovery.take()
            && let Some(writer) = &recovery.writer
        {
            for id in recovery.copies.keys() {
                writer.send(Job::Clear(*id));
            }
        }
    }
}
