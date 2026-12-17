use cpui::{Key, Shortcut, Ui};

use crate::editor;
use crate::style::Palette;
use crate::workflow::{self, Command};

use super::{Panel, Target, divider, group, heading};

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum Group {
    #[default]
    File,
    Text,
    Format,
}

impl Group {
    pub(super) const ALL: [Self; 3] = [Self::File, Self::Text, Self::Format];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::File => "文件与视图",
            Self::Text => "编辑与查找",
            Self::Format => "格式与插入",
        }
    }

    pub(super) fn bindings(self) -> Vec<(&'static str, Shortcut)> {
        match self {
            Self::File => workflow::commands()
                .into_iter()
                .map(|(command, label, _, key)| {
                    let name = match command {
                        Command::New => "新建文稿",
                        Command::Open => "打开文件",
                        Command::Close => "关闭标签页",
                        _ => label.trim_end_matches('…'),
                    };
                    (name, key)
                })
                .chain([
                    ("新建标签页", Shortcut::command('t').shift()),
                    ("新建标签页（起始页）", Shortcut::command('t')),
                    ("上一个标签页", Shortcut::command(Key::Tab).shift()),
                    ("下一个标签页", Shortcut::command(Key::Tab)),
                    ("切换视图", Shortcut::command('e')),
                ])
                .collect(),
            Self::Text => vec![
                ("撤销", Shortcut::command('z')),
                ("重做", Shortcut::command('y')),
                ("剪切", Shortcut::command('x')),
                ("复制", Shortcut::command('c')),
                ("粘贴", Shortcut::command('v')),
                ("粘贴为纯文本", Shortcut::command('v').shift()),
                ("全选", Shortcut::command('a')),
                ("查找", Shortcut::command('f')),
                ("替换", Shortcut::command('h')),
                ("增加缩进", Shortcut::new(Key::Tab)),
                ("减少缩进", Shortcut::new(Key::Tab).shift()),
            ],
            Self::Format => editor::format_shortcuts()
                .map(|(name, key)| {
                    if key == Shortcut::command('t') {
                        ("插入表格（正文）", key)
                    } else {
                        (name, key)
                    }
                })
                // 搜索按分组与组合键定位，换格和缩进需要分开。
                .chain([
                    ("下一单元格（即时模式）", Shortcut::new(Key::Tab)),
                    ("上一单元格（即时模式）", Shortcut::new(Key::Tab).shift()),
                    ("移到表格下方（即时模式）", Shortcut::new(Key::Enter)),
                    ("插入链接", Shortcut::command('k')),
                ])
                .collect(),
        }
    }
}

impl Panel {
    pub(super) fn shortcuts(&mut self, ui: &mut Ui<'_>) {
        heading(ui, "快捷键");
        let compact = ui.available_width() < 272. * ui.theme().text_scale;
        ui.row().pb(15).children(|ui| {
            if compact {
                let choices = Group::ALL.map(|group| (group, group.label()));
                ui.select(&mut self.group, &choices)
                    .aria_label("快捷键分组");
                return;
            }
            ui.segmented(&mut self.group)
                .aria_label("快捷键分组")
                .children(|tabs| {
                    for group in Group::ALL {
                        tabs.item(group, group.label());
                    }
                });
        });
        let colors = Palette::get(ui);
        group(ui, |ui| {
            let stacked = ui.available_width() < 272. * ui.theme().text_scale;
            for (index, (name, key)) in self.group.bindings().into_iter().enumerate() {
                if index != 0 {
                    divider(ui);
                }
                let target = Target::Binding(self.group, key);
                let (_, row) = ui
                    .row()
                    .w_fill()
                    .min_h(42)
                    .py(6)
                    .gap(5)
                    .when(stacked, |row| row.flex_col().items_start())
                    .when(!stacked, |row| row.items_center())
                    .when(self.highlighted(target), |row| {
                        row.bg(colors.select).rounded(5)
                    })
                    .children_with_response(|ui| {
                        ui.text(name);
                        if !stacked {
                            ui.spacer();
                        }
                        ui.row().gap(5).children(|ui| {
                            for part in key.to_string().split('+') {
                                ui.kbd(part);
                            }
                        });
                    });
                self.reveal(ui, target, &row);
            }
        });
    }
}
