use cpui::{Action, Key, KeyCode, Keymap, Shortcut, Ui};

use self::Group::{File, Format, Text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Group {
    #[default]
    File,
    Text,
    Format,
}

impl Group {
    pub const ALL: [Self; 3] = [File, Text, Format];

    pub fn label(self) -> &'static str {
        match self {
            File => "文件与视图",
            Text => "编辑与查找",
            Format => "格式与插入",
        }
    }

    pub fn bindings(self) -> impl Iterator<Item = Binding> {
        Binding::all()
            .iter()
            .copied()
            .filter(move |item| item.group() == self)
    }
}

cpui::actions! {
    pub(crate) enum Binding {
        New = "new",
        Open = "open",
        Folder = "open_folder",
        Save = "save",
        SaveAs = "save_as",
        Close = "close",
        Settings = "settings",
        NewTab = "new_tab",
        StartTab = "start_tab",
        PreviousTab = "previous_tab",
        NextTab = "next_tab",
        View = "switch_view",
        Back = "go_back",
        Forward = "go_forward",
        Undo = "undo",
        Redo = "redo",
        Cut = "cut",
        Copy = "copy",
        Paste = "paste",
        PastePlain = "paste_plain",
        SelectAll = "select_all",
        Find = "find",
        Replace = "replace",
        Indent = "indent",
        Outdent = "outdent",
        Bold = "bold",
        Italic = "italic",
        Strike = "strike",
        InlineCode = "inline_code",
        Highlight = "highlight",
        Table = "table",
        Code = "code_block",
        InlineFormula = "inline_formula",
        Formula = "formula",
        Rule = "rule",
        InsertRow = "insert_row",
        NextCell = "next_cell",
        PreviousCell = "previous_cell",
        NextRow = "next_row",
        CellBreak = "cell_break",
        LeaveTable = "leave_table",
        Link = "link",
    }
}

// 一个组合键只能注册一次。两个场景都保留默认键时，共用一个注册项。
cpui::actions! {
    enum Shared {
        TabOrTable = "tab_or_table",
        IndentOrNext = "indent_or_next",
        OutdentOrPrevious = "outdent_or_previous",
    }
}

impl Binding {
    fn definition(self) -> (Group, &'static str, Shortcut) {
        let ctrl = Shortcut::command;
        let tab = Shortcut::new(Key::Tab);
        match self {
            Self::New => (File, "新建文稿", ctrl('n')),
            Self::Open => (File, "打开文件", ctrl('o')),
            Self::Folder => (File, "打开文件夹", ctrl('o').shift()),
            Self::Save => (File, "保存", ctrl('s')),
            Self::SaveAs => (File, "另存为", ctrl('s').shift()),
            Self::Close => (File, "关闭标签页", ctrl('w')),
            Self::Settings => (File, "设置", ctrl(',')),
            Self::NewTab => (File, "新建标签页", ctrl('t').shift()),
            Self::StartTab => (File, "新建标签页（起始页）", ctrl('t')),
            Self::PreviousTab => (File, "上一个标签页", tab.ctrl().shift()),
            Self::NextTab => (File, "下一个标签页", tab.ctrl()),
            Self::View => (File, "切换视图", ctrl('e')),
            Self::Back => (File, "后退", Shortcut::new(Key::Left).alt()),
            Self::Forward => (File, "前进", Shortcut::new(Key::Right).alt()),
            Self::Undo => (Text, "撤销", ctrl('z')),
            Self::Redo => (Text, "重做", ctrl('y')),
            Self::Cut => (Text, "剪切", ctrl('x')),
            Self::Copy => (Text, "复制", ctrl('c')),
            Self::Paste => (Text, "粘贴", ctrl('v')),
            Self::PastePlain => (Text, "粘贴为纯文本", ctrl('v').shift()),
            Self::SelectAll => (Text, "全选", ctrl('a')),
            Self::Find => (Text, "查找", ctrl('f')),
            Self::Replace => (Text, "替换", ctrl('h')),
            Self::Indent => (Text, "增加缩进", tab),
            Self::Outdent => (Text, "减少缩进", tab.shift()),
            Self::Bold => (Format, "粗体", ctrl('b')),
            Self::Italic => (Format, "斜体", ctrl('i')),
            Self::Strike => (Format, "删除线", ctrl('k').shift()),
            Self::InlineCode => (Format, "行内代码", ctrl('`')),
            Self::Highlight => (Format, "高亮", ctrl('h').shift()),
            Self::Table => (Format, "插入表格（正文）", ctrl('t')),
            Self::Code => (Format, "插入代码块", ctrl('c').shift()),
            Self::InlineFormula => (Format, "插入行内公式", ctrl('m')),
            Self::Formula => (Format, "插入公式块", ctrl('m').shift()),
            Self::Rule => (Format, "分隔线", ctrl('-').shift()),
            Self::InsertRow => (Format, "下方插入行（表格）", Shortcut::command(Key::Enter)),
            Self::NextCell => (Format, "下一单元格（即时模式）", tab),
            Self::PreviousCell => (Format, "上一单元格（即时模式）", tab.shift()),
            Self::NextRow => (Format, "移到下一行（表格）", Shortcut::new(Key::Enter)),
            Self::CellBreak => (Format, "单元格内换行", Shortcut::new(Key::Enter).shift()),
            Self::LeaveTable => (
                Format,
                "移到表格下方（即时模式）",
                Shortcut::command(Key::Enter).shift(),
            ),
            Self::Link => (Format, "插入链接", ctrl('k')),
        }
    }

    pub fn group(self) -> Group {
        self.definition().0
    }

    pub fn label(self) -> &'static str {
        self.definition().1
    }

    pub fn default_key(self) -> Shortcut {
        self.definition().2
    }

    fn shared(self) -> Option<Shared> {
        match self {
            Self::StartTab | Self::Table => Some(Shared::TabOrTable),
            Self::Indent | Self::NextCell => Some(Shared::IndentOrNext),
            Self::Outdent | Self::PreviousCell => Some(Shared::OutdentOrPrevious),
            _ => None,
        }
    }

    pub fn key(self, ui: &Ui<'_>) -> Option<Shortcut> {
        self.resolve(ui.keymap())
    }

    pub fn resolve(self, map: &Keymap) -> Option<Shortcut> {
        map.keys(self)
            .next()
            .or_else(|| map.keys(self.shared()?).next())
    }

    pub fn hint(self, ui: &Ui<'_>, label: &str) -> String {
        match self.key(ui) {
            Some(key) => format!("{label}  {key}"),
            None => label.to_owned(),
        }
    }

    pub fn pressed(self, ui: &Ui<'_>) -> bool {
        let Some(key) = self.key(ui) else {
            return false;
        };
        // CPUI 把 Ctrl 加 A、C 等字符视为输入框命令，改键后由正文先接管这些按键。
        ui.shortcut_pressed(key)
            || (key != self.default_key()
                && matches!(key.key, KeyCode::Char(_))
                && ui.input().shortcuts.contains(&key))
    }

    pub fn validate(self, key: Shortcut, map: &Keymap) -> Result<(), String> {
        if let Some(other) = Self::all().iter().copied().find(|&other| {
            other != self && other.resolve(map) == Some(key) && !self.shares_default(other, key)
        }) {
            return Err(format!("{key} 已用于「{}」", other.label()));
        }
        if !self.accepts(key) {
            return Err("请使用 Ctrl、Alt 组合键或 F1 至 F12".to_owned());
        }
        Ok(())
    }

    fn accepts(self, key: Shortcut) -> bool {
        if key == self.default_key() {
            return true;
        }
        let mods = key.mods;
        if mods.cmd && cfg!(windows) || key == Shortcut::new(Key::F4).alt() {
            return false;
        }
        match key.key {
            KeyCode::Named(
                Key::F1
                | Key::F2
                | Key::F3
                | Key::F4
                | Key::F5
                | Key::F6
                | Key::F7
                | Key::F8
                | Key::F9
                | Key::F10
                | Key::F11
                | Key::F12,
            ) => true,
            KeyCode::Char(c) => {
                (mods.ctrl || mods.alt || mods.cmd)
                    && (c.is_ascii_alphanumeric() || "`-=[]\\;',./".contains(c))
            }
            _ => false,
        }
    }

    // 起始页与正文、正文与单元格共享少量默认键，实际操作由当前焦点决定。
    fn shares_default(self, other: Self, key: Shortcut) -> bool {
        self.default_key() == key && other.default_key() == key
    }
}

// 只有焦点在文件行、用户没有把这组按键指定给其他命令时，才打开侧栏菜单。
pub(crate) fn sidebar_menu_pressed(ui: &Ui<'_>) -> bool {
    let menu = Shortcut::new(Key::F10).shift();
    ui.shortcut_pressed(menu)
        && !Binding::all()
            .iter()
            .any(|action| action.key(ui) == Some(menu))
}

fn keymap(entries: &[(Binding, Option<Shortcut>)]) -> Keymap {
    let mut map = Keymap::new();
    for &(binding, key) in entries {
        let Some(text) = key.and_then(|key| key.to_text()) else {
            continue;
        };
        if let Some(shared) = binding.shared()
            && key == Some(binding.default_key())
            && entries.iter().any(|&(other, value)| {
                other != binding && other.shared() == Some(shared) && value == key
            })
        {
            if map.keys(shared).next().is_none() {
                map = map.bind(&text, shared);
            }
        } else {
            map = map.bind(&text, binding);
        }
    }
    map
}

pub(super) fn changed(map: &Keymap, action: Binding, key: Option<Shortcut>) -> Keymap {
    let entries: Vec<_> = Binding::all()
        .iter()
        .map(|&binding| {
            (
                binding,
                if binding == action {
                    key
                } else {
                    binding.resolve(map)
                },
            )
        })
        .collect();
    keymap(&entries)
}

pub(crate) fn parse(text: &str) -> Keymap {
    let mut entries: Vec<_> = Binding::all()
        .iter()
        .map(|&action| (action, Some(action.default_key())))
        .collect();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let Some((action, key)) = entries.iter_mut().find(|(a, _)| a.name() == name.trim()) else {
            continue;
        };
        let value = value.trim();
        if value == "none" {
            *key = None;
        } else if let Some(shortcut) = Shortcut::parse(value)
            && action.accepts(shortcut)
        {
            *key = Some(shortcut);
        }
    }
    // 手改配置可能产生连锁冲突，每次恢复一个不合法的改键，直到剩下的绑定都可使用。
    while let Some(index) = entries.iter().position(|&(action, key)| {
        key.is_some_and(|k| k != action.default_key())
            && entries
                .iter()
                .any(|&(other, value)| other != action && value == key)
    }) {
        let (action, key) = &mut entries[index];
        *key = Some(action.default_key());
    }
    keymap(&entries)
}
