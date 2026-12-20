use cpui::{Action, Element, Key, KeyCode, Keymap, MenuItem, Shortcut, Ui};

use crate::style::Icon;

use self::Group::{All, Cells, File, Format, Text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Group {
    #[default]
    All,
    File,
    Text,
    Format,
    Cells,
}

impl Group {
    pub const FILTERS: [Self; 5] = [All, File, Text, Format, Cells];

    pub fn label(self) -> &'static str {
        match self {
            All => "全部",
            Cells => "表格",
            File => "文件与视图",
            Text => "编辑与查找",
            Format => "格式与插入",
        }
    }

    pub fn bindings(self) -> impl Iterator<Item = Binding> {
        Binding::all()
            .iter()
            .copied()
            .filter(move |item| self == All || item.group() == self)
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
        History = "history",
        CheckDocument = "check_document",
        ExportPdf = "export_pdf",
        ExportHtml = "export_html",
        ExportOffline = "export_offline",
        CopyPath = "copy_path",
        Reveal = "reveal",
        CloseAll = "close_all",
        Sidebar = "toggle_sidebar",
        Files = "show_files",
        Outline = "show_outline",
        LiveView = "live_view",
        ReadView = "read_view",
        SourceView = "source_view",
        SplitView = "split_view",
        ZoomIn = "zoom_in",
        ZoomOut = "zoom_out",
        ZoomReset = "zoom_reset",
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
        MoveUp = "move_line_up",
        MoveDown = "move_line_down",
        DuplicateLine = "duplicate_line",
        ToggleTask = "toggle_task",
        Bold = "bold",
        Italic = "italic",
        Strike = "strike",
        InlineCode = "inline_code",
        Highlight = "highlight",
        Link = "link",
        Table = "table",
        Code = "code_block",
        InlineFormula = "inline_formula",
        Formula = "formula",
        Rule = "rule",
        Heading1 = "heading_1",
        Heading2 = "heading_2",
        Heading3 = "heading_3",
        Heading4 = "heading_4",
        Heading5 = "heading_5",
        Heading6 = "heading_6",
        Paragraph = "paragraph",
        Quote = "quote",
        Bullet = "bullet_list",
        Ordered = "ordered_list",
        Task = "task_list",
        Image = "insert_image",
        InsertRow = "insert_row",
        NextCell = "next_cell",
        PreviousCell = "previous_cell",
        NextRow = "next_row",
        CellBreak = "cell_break",
        LeaveTable = "leave_table",
        InsertAbove = "insert_row_above",
        InsertLeft = "insert_column_left",
        InsertRight = "insert_column_right",
        RemoveRow = "remove_row",
        RemoveColumn = "remove_column",
        AlignLeft = "align_left",
        AlignCenter = "align_center",
        AlignRight = "align_right",
        AlignDefault = "align_default",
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
    fn definition(self) -> (Group, &'static str, Option<Shortcut>) {
        let ctrl = Shortcut::command;
        let tab = Shortcut::new(Key::Tab);
        match self {
            Self::New => (File, "新建文稿", Some(ctrl('n'))),
            Self::Open => (File, "打开文件", Some(ctrl('o'))),
            Self::Folder => (File, "打开文件夹", Some(ctrl('o').shift())),
            Self::Save => (File, "保存", Some(ctrl('s'))),
            Self::SaveAs => (File, "另存为", Some(ctrl('s').shift())),
            Self::Close => (File, "关闭标签页", Some(ctrl('w'))),
            Self::Settings => (File, "设置", Some(ctrl(','))),
            Self::NewTab => (File, "新建标签页", Some(ctrl('t').shift())),
            Self::StartTab => (File, "新建标签页（起始页）", Some(ctrl('t'))),
            Self::PreviousTab => (File, "上一个标签页", Some(tab.ctrl().shift())),
            Self::NextTab => (File, "下一个标签页", Some(tab.ctrl())),
            Self::View => (File, "切换视图", Some(ctrl('e'))),
            Self::Back => (File, "后退", Some(Shortcut::new(Key::Left).alt())),
            Self::Forward => (File, "前进", Some(Shortcut::new(Key::Right).alt())),
            Self::History => (File, "历史版本", None),
            Self::CheckDocument => (File, "检查当前文稿", None),
            Self::ExportPdf => (File, "导出为 PDF", None),
            Self::ExportHtml => (File, "导出为 HTML", None),
            Self::ExportOffline => (File, "导出为离线 HTML", None),
            Self::CopyPath => (File, "复制文稿路径", None),
            Self::Reveal => (File, "在系统资源管理器中显示", None),
            Self::CloseAll => (File, "关闭所有标签页", None),
            Self::Sidebar => (File, "切换侧栏", None),
            Self::Files => (File, "显示文件列表", None),
            Self::Outline => (File, "显示大纲", None),
            Self::LiveView => (File, "即时模式", None),
            Self::ReadView => (File, "阅读视图", None),
            Self::SourceView => (File, "源码视图", None),
            Self::SplitView => (File, "分栏模式", None),
            Self::ZoomIn => (File, "增大正文字号", None),
            Self::ZoomOut => (File, "减小正文字号", None),
            Self::ZoomReset => (File, "重置正文字号", None),
            Self::Undo => (Text, "撤销", Some(ctrl('z'))),
            Self::Redo => (Text, "重做", Some(ctrl('y'))),
            Self::Cut => (Text, "剪切", Some(ctrl('x'))),
            Self::Copy => (Text, "复制", Some(ctrl('c'))),
            Self::Paste => (Text, "粘贴", Some(ctrl('v'))),
            Self::PastePlain => (Text, "粘贴为纯文本", Some(ctrl('v').shift())),
            Self::SelectAll => (Text, "全选", Some(ctrl('a'))),
            Self::Find => (Text, "查找", Some(ctrl('f'))),
            Self::Replace => (Text, "替换", Some(ctrl('h'))),
            Self::Indent => (Text, "增加缩进", Some(tab)),
            Self::Outdent => (Text, "减少缩进", Some(tab.shift())),
            Self::MoveUp => (Text, "向上移动行", None),
            Self::MoveDown => (Text, "向下移动行", None),
            Self::DuplicateLine => (Text, "复制当前行到下方", None),
            Self::ToggleTask => (Text, "切换任务完成状态", None),
            Self::Bold => (Format, "粗体", Some(ctrl('b'))),
            Self::Italic => (Format, "斜体", Some(ctrl('i'))),
            Self::Strike => (Format, "删除线", Some(ctrl('k').shift())),
            Self::InlineCode => (Format, "行内代码", Some(ctrl('`'))),
            Self::Highlight => (Format, "高亮", Some(ctrl('h').shift())),
            Self::Link => (Format, "插入链接", Some(ctrl('k'))),
            Self::Table => (Format, "插入表格（正文）", Some(ctrl('t'))),
            Self::Code => (Format, "插入代码块", Some(ctrl('c').shift())),
            Self::InlineFormula => (Format, "插入行内公式", Some(ctrl('m'))),
            Self::Formula => (Format, "插入公式块", Some(ctrl('m').shift())),
            Self::Rule => (Format, "分隔线", Some(ctrl('-').shift())),
            Self::Heading1 => (Format, "一级标题", None),
            Self::Heading2 => (Format, "二级标题", None),
            Self::Heading3 => (Format, "三级标题", None),
            Self::Heading4 => (Format, "四级标题", None),
            Self::Heading5 => (Format, "五级标题", None),
            Self::Heading6 => (Format, "六级标题", None),
            Self::Paragraph => (Format, "设为正文", None),
            Self::Quote => (Format, "引用", None),
            Self::Bullet => (Format, "无序列表", None),
            Self::Ordered => (Format, "有序列表", None),
            Self::Task => (Format, "任务列表", None),
            Self::Image => (Format, "插入图片", None),
            Self::InsertRow => (
                Cells,
                "下方插入行（表格）",
                Some(Shortcut::command(Key::Enter)),
            ),
            Self::NextCell => (Cells, "下一单元格（即时模式）", Some(tab)),
            Self::PreviousCell => (Cells, "上一单元格（即时模式）", Some(tab.shift())),
            Self::NextRow => (Cells, "移到下一行（表格）", Some(Shortcut::new(Key::Enter))),
            Self::CellBreak => (
                Cells,
                "单元格内换行",
                Some(Shortcut::new(Key::Enter).shift()),
            ),
            Self::LeaveTable => (
                Cells,
                "移到表格下方（即时模式）",
                Some(Shortcut::command(Key::Enter).shift()),
            ),
            Self::InsertAbove => (Cells, "上方插入行", None),
            Self::InsertLeft => (Cells, "左侧插入列", None),
            Self::InsertRight => (Cells, "右侧插入列", None),
            Self::RemoveRow => (Cells, "删除行", None),
            Self::RemoveColumn => (Cells, "删除列", None),
            Self::AlignLeft => (Cells, "列左对齐", None),
            Self::AlignCenter => (Cells, "列居中", None),
            Self::AlignRight => (Cells, "列右对齐", None),
            Self::AlignDefault => (Cells, "恢复默认列对齐", None),
        }
    }

    pub fn group(self) -> Group {
        self.definition().0
    }

    pub fn label(self) -> &'static str {
        self.definition().1
    }

    pub(super) fn aliases(self) -> &'static str {
        match self {
            Self::Bold => "加粗",
            Self::Heading1 => "h1 1级标题",
            Self::Heading2 => "h2 2级标题",
            Self::Heading3 => "h3 3级标题",
            Self::Heading4 => "h4 4级标题",
            Self::Heading5 => "h5 5级标题",
            Self::Heading6 => "h6 6级标题",
            Self::Paragraph => "取消标题 普通段落",
            Self::Task | Self::ToggleTask => "待办 复选框",
            Self::DuplicateLine => "复制行 重复行",
            Self::Sidebar => "侧边栏",
            Self::Outline => "目录",
            Self::SourceView => "源代码",
            Self::ZoomIn => "放大",
            Self::ZoomOut => "缩小",
            _ => "",
        }
    }

    pub fn default_key(self) -> Option<Shortcut> {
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

    pub fn menu<'u, 'a>(self, ui: &'u mut Ui<'a>, icon: Icon) -> Element<'u, 'a, MenuItem> {
        self.labeled_menu(ui, icon, self.label())
    }

    pub fn labeled_menu<'u, 'a>(
        self,
        ui: &'u mut Ui<'a>,
        icon: Icon,
        label: &str,
    ) -> Element<'u, 'a, MenuItem> {
        let shortcut = self.key(ui);
        icon.menu(ui, label).when_some(shortcut, Element::shortcut)
    }

    pub fn hint(self, ui: &Ui<'_>, label: &str) -> String {
        match self.key(ui) {
            Some(key) => format!("{label}  {key}"),
            None => label.to_owned(),
        }
    }

    pub fn pressed(self, ui: &Ui<'_>) -> bool {
        if ui.input().shortcuts.is_empty() {
            return false;
        }
        let Some(key) = self.key(ui) else {
            return false;
        };
        // CPUI 会把复制等字符组合和方向键交给输入框，改键后由正文先接管。
        ui.shortcut_pressed(key)
            || (Some(key) != self.default_key()
                && matches!(
                    key.key,
                    KeyCode::Char(_) | KeyCode::Named(Key::Up | Key::Down)
                )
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
        if Some(key) == self.default_key() {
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
            KeyCode::Named(Key::Up | Key::Down) => {
                mods.alt
                    && !mods.ctrl
                    && matches!(self, Self::MoveUp | Self::MoveDown | Self::DuplicateLine)
            }
            KeyCode::Char(c) => {
                (mods.ctrl || mods.alt || mods.cmd)
                    && (c.is_ascii_alphanumeric() || "`-=[]\\;',./".contains(c))
            }
            _ => false,
        }
    }

    // 起始页与正文、正文与单元格共享少量默认键，实际操作由当前焦点决定。
    fn shares_default(self, other: Self, key: Shortcut) -> bool {
        self.default_key() == Some(key) && other.default_key() == Some(key)
    }
}

// 文件行的临时快捷键让位于用户自行指定的命令。
pub(crate) fn sidebar_pressed(ui: &Ui<'_>, key: Shortcut) -> bool {
    ui.shortcut_pressed(key)
        && !Binding::all()
            .iter()
            .any(|action| action.key(ui) == Some(key))
}

fn keymap(entries: &[(Binding, Option<Shortcut>)]) -> Keymap {
    let mut map = Keymap::new();
    for &(binding, key) in entries {
        let Some(text) = key.and_then(|key| key.to_text()) else {
            continue;
        };
        if let Some(shared) = binding.shared()
            && key == binding.default_key()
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

pub(crate) fn parse<'a>(bindings: impl IntoIterator<Item = (&'a str, &'a str)>) -> Keymap {
    let mut entries: Vec<_> = Binding::all()
        .iter()
        .map(|&action| (action, action.default_key()))
        .collect();
    for (name, value) in bindings {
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
        key.is_some()
            && key != action.default_key()
            && entries
                .iter()
                .any(|&(other, value)| other != action && value == key)
    }) {
        let (action, key) = &mut entries[index];
        *key = action.default_key();
    }
    keymap(&entries)
}
