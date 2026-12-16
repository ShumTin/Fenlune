// 源自 https://lucide.dev/icons/ 的 lucide-static 1.93.0，许可见同目录 LICENSE。
// 保留原始 24 × 24 坐标和每条独立路径，将直线、圆和圆角矩形等价转为 SVG 路径。
use super::Icon;

impl Icon {
    pub(crate) const BOLD: Self =
        Self(&["M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8"]);
    pub(crate) const BOOK_OPEN: Self = Self(&[
        "M12 5v16",
        "M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2a5 5 0 0 1 4 -2z",
    ]);
    pub(crate) const CHECK: Self = Self(&["M20 6 9 17l-5-5"]);
    pub(crate) const CHEVRON_DOWN: Self = Self(&["m6 9 6 6 6-6"]);
    pub(crate) const CHEVRON_RIGHT: Self = Self(&["m9 18 6-6-6-6"]);
    pub(crate) const CHEVRON_UP: Self = Self(&["m18 15-6-6-6 6"]);
    pub(crate) const CODE_XML: Self = Self(&["m18 16 4-4-4-4", "m6 8-4 4 4 4", "m14.5 4-5 16"]);
    pub(crate) const COLUMNS_2: Self = Self(&[
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2Z",
        "M12 3v18",
    ]);
    pub(crate) const COPY: Self = Self(&[
        "M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-10a2 2 0 0 1 2 -2Z",
        "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2",
    ]);
    pub(crate) const ELLIPSIS: Self = Self(&[
        "M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0Z",
        "M18 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0Z",
        "M4 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0Z",
    ]);
    pub(crate) const ELLIPSIS_VERTICAL: Self = Self(&[
        "M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0Z",
        "M11 5a1 1 0 1 0 2 0a1 1 0 1 0 -2 0Z",
        "M11 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0Z",
    ]);
    pub(crate) const FILE: Self = Self(&[
        "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z",
        "M14 2v5a1 1 0 0 0 1 1h5",
    ]);
    pub(crate) const FILE_DOWN: Self = Self(&[
        "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z",
        "M14 2v5a1 1 0 0 0 1 1h5",
        "M12 18v-6",
        "m9 15 3 3 3-3",
    ]);
    pub(crate) const FILE_PLUS: Self = Self(&[
        "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z",
        "M14 2v5a1 1 0 0 0 1 1h5",
        "M9 15h6",
        "M12 18v-6",
    ]);
    pub(crate) const FILES: Self = Self(&[
        "M15 2h-4a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V8",
        "M16.706 2.706A2.4 2.4 0 0 0 15 2v5a1 1 0 0 0 1 1h5a2.4 2.4 0 0 0-.706-1.706z",
        "M5 7a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 1.732-1",
    ]);
    pub(crate) const FOLDER: Self = Self(&[
        "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
    ]);
    pub(crate) const FOLDER_OPEN: Self = Self(&[
        "m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2",
    ]);
    pub(crate) const FOLDERS: Self = Self(&[
        "M20 5a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h2.5a1.5 1.5 0 0 1 1.2.6l.6.8a1.5 1.5 0 0 0 1.2.6z",
        "M3 8.268a2 2 0 0 0-1 1.738V19a2 2 0 0 0 2 2h11a2 2 0 0 0 1.732-1",
    ]);
    pub(crate) const HEADING_1: Self = Self(&["M4 12h8", "M4 18V6", "M12 18V6", "m17 12 3-2v8"]);
    pub(crate) const ITALIC: Self = Self(&["M19 4L10 4", "M14 20L5 20", "M15 4L9 20"]);
    // 原图用 0.01 长的圆头短线表示小圆点，略加长以免被栅格器合并。
    pub(crate) const LIST: Self = Self(&[
        "M3 5h.02",
        "M3 12h.02",
        "M3 19h.02",
        "M8 5h13",
        "M8 12h13",
        "M8 19h13",
    ]);
    pub(crate) const MENU: Self = Self(&["M4 5h16", "M4 12h16", "M4 19h16"]);
    pub(crate) const MINUS: Self = Self(&["M5 12h14"]);
    pub(crate) const MOON: Self = Self(&[
        "M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401",
    ]);
    pub(crate) const PANEL_LEFT: Self = Self(&[
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2Z",
        "M9 3v18",
    ]);
    pub(crate) const PENCIL: Self = Self(&[
        "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z",
        "m15 5 4 4",
    ]);
    pub(crate) const PLUS: Self = Self(&["M5 12h14", "M12 5v14"]);
    pub(crate) const REDO_2: Self = Self(&[
        "m15 14 5-5-5-5",
        "M20 9H9.5A5.5 5.5 0 0 0 4 14.5A5.5 5.5 0 0 0 9.5 20H13",
    ]);
    pub(crate) const REPLACE: Self = Self(&[
        "M14 4a1 1 0 0 1 1-1",
        "M15 10a1 1 0 0 1-1-1",
        "M21 4a1 1 0 0 0-1-1",
        "M21 9a1 1 0 0 1-1 1",
        "m3 7 3 3 3-3",
        "M6 10V5a2 2 0 0 1 2-2h2",
        "M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1Z",
    ]);
    pub(crate) const SAVE: Self = Self(&[
        "M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
        "M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7",
        "M7 3v4a1 1 0 0 0 1 1h7",
    ]);
    pub(crate) const SEARCH: Self =
        Self(&["m21 21-4.34-4.34", "M3 11a8 8 0 1 0 16 0a8 8 0 1 0 -16 0Z"]);
    pub(crate) const SETTINGS_2: Self = Self(&[
        "M14 17H5",
        "M19 7h-9",
        "M14 17a3 3 0 1 0 6 0a3 3 0 1 0 -6 0Z",
        "M4 7a3 3 0 1 0 6 0a3 3 0 1 0 -6 0Z",
    ]);
    pub(crate) const SQUARE: Self =
        Self(&["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2Z"]);
    pub(crate) const SUN: Self = Self(&[
        "M8 12a4 4 0 1 0 8 0a4 4 0 1 0 -8 0Z",
        "M12 2v2",
        "M12 20v2",
        "m4.93 4.93 1.41 1.41",
        "m17.66 17.66 1.41 1.41",
        "M2 12h2",
        "M20 12h2",
        "m6.34 17.66-1.41 1.41",
        "m19.07 4.93-1.41 1.41",
    ]);
    pub(crate) const TEXT_QUOTE: Self = Self(&["M17 5H3", "M21 12H8", "M21 19H8", "M3 12v7"]);
    pub(crate) const UNDO_2: Self = Self(&[
        "M9 14 4 9l5-5",
        "M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1 -5.5 5.5H11",
    ]);
    pub(crate) const X: Self = Self(&["M18 6 6 18", "m6 6 12 12"]);

    #[cfg(test)]
    pub(super) const ALL: &[Self] = &[
        Self::BOLD,
        Self::BOOK_OPEN,
        Self::CHECK,
        Self::CHEVRON_DOWN,
        Self::CHEVRON_RIGHT,
        Self::CHEVRON_UP,
        Self::CODE_XML,
        Self::COLUMNS_2,
        Self::COPY,
        Self::ELLIPSIS,
        Self::ELLIPSIS_VERTICAL,
        Self::FILE,
        Self::FILE_DOWN,
        Self::FILE_PLUS,
        Self::FILES,
        Self::FOLDER,
        Self::FOLDER_OPEN,
        Self::FOLDERS,
        Self::HEADING_1,
        Self::ITALIC,
        Self::LIST,
        Self::MENU,
        Self::MINUS,
        Self::MOON,
        Self::PANEL_LEFT,
        Self::PENCIL,
        Self::PLUS,
        Self::REDO_2,
        Self::REPLACE,
        Self::SAVE,
        Self::SEARCH,
        Self::SETTINGS_2,
        Self::SQUARE,
        Self::SUN,
        Self::TEXT_QUOTE,
        Self::UNDO_2,
        Self::X,
    ];
}
