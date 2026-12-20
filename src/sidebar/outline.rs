use std::collections::{BTreeMap, HashMap};

use cpui::{Key, Ui};

use crate::chrome::TabInfo;
use crate::reader::Heading;
use crate::style::{Icon, Palette};

use super::{Item, OUTLINE_ROW, SideAction};

#[derive(Default)]
pub(super) struct Outline {
    version: Option<(u64, u64)>,
    headings: Vec<Heading>,
    visible: Vec<usize>,
    pages: HashMap<u64, Options>,
}

#[derive(Default)]
struct Options {
    query: String,
    folded: BTreeMap<usize, (usize, String)>,
}

impl Options {
    fn filter(&mut self, ui: &mut Ui<'_>) -> cpui::Response {
        let search = Icon::SEARCH.bitmap(ui, Palette::get(ui).muted);
        let composing = !ui.input().preedit.is_empty();
        ui.row()
            .w_fill()
            .px(10)
            .pt(9)
            .pb(6)
            .gap(4)
            .items_center()
            .children(|ui| {
                let field = ui
                    .text_input(&mut self.query)
                    .aria_label("筛选标题")
                    .placeholder("筛选标题")
                    .icon(&search)
                    .small()
                    .w_fill()
                    .response();
                if !self.query.is_empty() {
                    let clear = Icon::X
                        .small_button(ui, "清除筛选")
                        .disabled(composing)
                        .clicked();
                    if clear || !composing && ui.key_pressed_on(&field, Key::Escape) {
                        ui.take_key(Key::Escape);
                        ui.replace_text(&field, 0..self.query.len(), "");
                        ui.focus(&field);
                    }
                }
                field
            })
    }

    fn update(&self, headings: &[Heading], visible: &mut Vec<usize>) {
        visible.clear();
        let query = self.query.trim().to_lowercase();
        if !query.is_empty() {
            // 过滤时也列出已收起的子标题，清除筛选后恢复原来的层级。
            visible.extend(
                headings
                    .iter()
                    .enumerate()
                    .filter_map(|(i, h)| h.title.to_lowercase().contains(&query).then_some(i)),
            );
            return;
        }
        if self.folded.is_empty() {
            visible.extend(0..headings.len());
            return;
        }
        let mut hidden = None;
        for (i, heading) in headings.iter().enumerate() {
            if hidden.is_some_and(|level| heading.level > level) {
                continue;
            }
            visible.push(i);
            hidden = self.folded.contains_key(&i).then_some(heading.level);
        }
    }

    fn toggle(&mut self, index: usize, heading: &Heading) {
        if self.folded.remove(&index).is_none() {
            self.folded
                .insert(index, (heading.level, heading.title.clone()));
        }
    }
}

impl Outline {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui<'_>,
        tabs: &[TabInfo<'_>],
        version: (u64, u64),
        caret: usize,
        parse: impl FnOnce() -> Vec<Heading>,
    ) -> Option<SideAction> {
        let changed = self.version != Some(version);
        if changed {
            self.headings = parse();
            self.version = Some(version);
            self.pages
                .retain(|id, _| tabs.iter().any(|tab| tab.id == *id));
        }
        let options = self.pages.entry(version.0).or_default();
        if changed {
            // 正文变化只移动字节偏移。标题本身改变时不把旧折叠状态误用到其他章节。
            options.folded.retain(|&i, (level, title)| {
                self.headings
                    .get(i)
                    .is_some_and(|h| h.level == *level && h.title == *title)
            });
        }
        let field = options.filter(ui);
        if changed || field.changed() {
            options.update(&self.headings, &mut self.visible);
        }
        if self.visible.is_empty() {
            ui.column().px(16).py(6).children(|ui| {
                ui.text(if self.headings.is_empty() {
                    "暂无标题"
                } else {
                    "没有匹配的标题"
                })
                .muted();
            });
            return None;
        }
        let filtering = !options.query.trim().is_empty();
        let current = self
            .headings
            .partition_point(|h| h.offset <= caret)
            .checked_sub(1);
        let mut jump =
            (field.submitted() && ui.input().preedit.is_empty()).then_some(self.visible[0]);
        let mut toggle = None;
        let list = ui
            .list(self.visible.len())
            .row_height(OUTLINE_ROW)
            .h_fill()
            .show(|ui, row| {
                let i = self.visible[row];
                let heading = &self.headings[i];
                let label = if heading.title.trim().is_empty() {
                    "无标题"
                } else {
                    &heading.title
                };
                let children = self
                    .headings
                    .get(i + 1)
                    .is_some_and(|h| h.level > heading.level);
                let indent = if filtering {
                    0
                } else {
                    12 * (heading.level - 1)
                };
                ui.row()
                    .w_fill()
                    .pl(indent + 6)
                    .items_center()
                    .children(|ui| {
                        if !filtering {
                            if children {
                                let (arrow, hint) = if options.folded.contains_key(&i) {
                                    (Icon::CHEVRON_RIGHT, "展开")
                                } else {
                                    (Icon::CHEVRON_DOWN, "收起")
                                };
                                let disabled = !ui.input().preedit.is_empty();
                                if arrow
                                    .small_button(ui, format_args!("{hint}子标题"))
                                    .aria_label(format_args!("{hint} {label} 的子标题"))
                                    .disabled(disabled)
                                    .clicked()
                                {
                                    toggle = Some(i);
                                }
                            } else {
                                let width = ui.theme().control_height_sm;
                                ui.column().w(width);
                            }
                        }
                        let item = Item {
                            label,
                            path: None,
                            indent: 0,
                            kind: None,
                            selected: Some(i) == current,
                            dirty: false,
                        };
                        if item.show(ui, None).is_some() {
                            jump = Some(i);
                        }
                    });
            });
        if field.changed() {
            ui.set_top_row(&list, 0, 0.);
        }
        if let Some(i) = toggle {
            options.toggle(i, &self.headings[i]);
            options.update(&self.headings, &mut self.visible);
            ui.request_repaint();
        }
        jump.map(|i| SideAction::Jump(self.headings[i].offset))
    }
}
