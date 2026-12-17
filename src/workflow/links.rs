use std::path::{Path, PathBuf};

use cpui::Ui;

use crate::app::Fenlune;
use crate::document::images;
use crate::file::is_markdown;
use crate::reader::links;

use super::{Flow, Reveal};

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq)]
enum Destination {
    External(String),
    Document(PathBuf, Option<String>),
    Heading(String),
}

fn destination(address: &str, note: Option<&Path>) -> Result<Destination, &'static str> {
    let address = address.trim();
    if links::external(address) {
        return Ok(Destination::External(address.to_owned()));
    }
    if let Some(text) = address.strip_prefix('#') {
        return Ok(Destination::Heading(text.to_owned()));
    }
    let (target, section) = match address.split_once('#') {
        Some((target, section)) => (target, Some(section.to_owned())),
        None => (address, None),
    };
    #[cfg(windows)]
    let target = target.strip_prefix("file:///").unwrap_or(target);
    let path = images::resolve(note, target).ok_or("无法识别链接。相对路径需要先保存文稿。")?;
    if !is_markdown(&path)
        && !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
    {
        return Err("仅支持网页、邮件、电话、文稿和标题链接。");
    }
    Ok(Destination::Document(path, section))
}

impl Fenlune {
    pub(crate) fn open_link(&mut self, ui: &mut Ui<'_>, address: String) {
        let note = self.tabs.current().document.image_base();
        match destination(&address, note) {
            Ok(Destination::External(url)) => {
                if self.reveal.is_some() {
                    self.flow = Flow::Notice("系统正在打开另一个目标，请稍后重试。".into());
                } else {
                    match Reveal::url(ui.waker(), url) {
                        Ok(task) => self.reveal = Some(task),
                        Err(message) => self.flow = Flow::Notice(message),
                    }
                }
            }
            Ok(Destination::Document(path, section)) => {
                self.open(path);
                if matches!(self.flow, Flow::Idle)
                    && let Some(section) = section
                {
                    self.jump_to_heading(&section);
                }
            }
            Ok(Destination::Heading(section)) => self.jump_to_heading(&section),
            Err(message) => self.flow = Flow::Notice(message.into()),
        }
    }

    fn jump_to_heading(&mut self, section: &str) {
        let tab = self.tabs.current_mut();
        if section.is_empty() {
            tab.editor.jump(0);
            return;
        }
        let headings = tab.editor.outline(&tab.document.source);
        if let Some(fragment) = links::fragment(section)
            && let Some((offset, _)) = links::anchors(&headings).find(|(_, id)| *id == fragment)
        {
            tab.editor.jump(offset);
        } else {
            self.flow = Flow::Notice("未找到链接指向的标题。".into());
        }
    }
}
