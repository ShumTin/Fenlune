// 源自 https://lucide.dev/icons/ 的 lucide-static 1.93.0，许可见同目录 LICENSE。
// 保留原始 24 × 24 坐标和每条独立路径，将直线、圆和圆角矩形等价转为 SVG 路径。
use super::Icon;

impl Icon {
    pub(crate) const ALIGN_LEFT: Self = Self(&["M21 5H3", "M15 12H3", "M17 19H3"]);
    pub(crate) const BRACES: Self = Self(&[
        "M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2a2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1",
        "M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1",
    ]);
    pub(crate) const CLIPBOARD_PASTE: Self = Self(&[
        "M12 14h8",
        "M16 4h2a2 2 0 0 1 2 2v2.37",
        "m17 17 3-3-3-3",
        "M8 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-.37",
        "M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1Z",
    ]);
    pub(crate) const CLIPBOARD_TYPE: Self = Self(&[
        "M9 2h6a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1Z",
        "M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2",
        "M9 12v-1h6v1",
        "M11 17h2",
        "M12 11v6",
    ]);
    pub(crate) const HEADING_2: Self = Self(&[
        "M4 12h8",
        "M4 18V6",
        "M12 18V6",
        "M21 18h-4c0-4 4-3 4-6 0-1.5-2-2.5-4-1",
    ]);
    pub(crate) const HEADING_3: Self = Self(&[
        "M4 12h8",
        "M4 18V6",
        "M12 18V6",
        "M17.5 10.5c1.7-1 3.5 0 3.5 1.5a2 2 0 0 1-2 2",
        "M17 17.5c2 1.5 4 .3 4-1.5a2 2 0 0 0-2-2",
    ]);
    pub(crate) const HEADING_4: Self = Self(&[
        "M12 18V6",
        "M17 10v3a1 1 0 0 0 1 1h3",
        "M21 10v8",
        "M4 12h8",
        "M4 18V6",
    ]);
    pub(crate) const HEADING_5: Self = Self(&[
        "M4 12h8",
        "M4 18V6",
        "M12 18V6",
        "M17 13v-3h4",
        "M17 17.7c.4.2.8.3 1.3.3 1.5 0 2.7-1.1 2.7-2.5S19.8 13 18.3 13H17",
    ]);
    pub(crate) const HEADING_6: Self = Self(&[
        "M4 12h8",
        "M4 18V6",
        "M12 18V6",
        "M17 16a2 2 0 1 0 4 0a2 2 0 1 0 -4 0Z",
        "M20 10c-2 2-3 3.5-3 6",
    ]);
    pub(crate) const HIGHLIGHTER: Self = Self(&[
        "m9 11-6 6v3h9l3-3",
        "m22 12-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4",
    ]);
    pub(crate) const IMAGE: Self = Self(&[
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z",
        "M7 9a2 2 0 1 0 4 0a2 2 0 1 0-4 0Z",
        "m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21",
    ]);
    pub(crate) const LINK: Self = Self(&[
        "m11 6 1.5-1.5a5 5 0 0 1 8.415 3.51A5 5 0 0 1 19.5 11.5L18 13",
        "m13 18-1.5 1.5a5 5 0 0 1-8.415-3.51A5 5 0 0 1 4.5 12.5L6 11",
        "m9 15 6-6",
    ]);
    pub(crate) const LIST_ORDERED: Self = Self(&[
        "M11 5h10",
        "M11 12h10",
        "M11 19h10",
        "M4 4h1v5",
        "M4 9h2",
        "M6.5 20H3.4c0-1 2.6-1.925 2.6-3.5a1.5 1.5 0 0 0-2.6-1.02",
    ]);
    pub(crate) const PILCROW: Self =
        Self(&["M13 4v16", "M17 4v16", "M19 4H9.5a4.5 4.5 0 0 0 0 9H13"]);
    pub(crate) const SQUARE_PLUS: Self = Self(&[
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2Z",
        "M8 12h8",
        "M12 8v8",
    ]);
    pub(crate) const QUOTE: Self = Self(&[
        "M16 3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2a1 1 0 0 1 1 1v1a2 2 0 0 1-2 2a1 1 0 0 0-1 1v2a1 1 0 0 0 1 1a6 6 0 0 0 6-6V5a2 2 0 0 0-2-2z",
        "M5 3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2a1 1 0 0 1 1 1v1a2 2 0 0 1-2 2a1 1 0 0 0-1 1v2a1 1 0 0 0 1 1a6 6 0 0 0 6-6V5a2 2 0 0 0-2-2z",
    ]);
    pub(crate) const SCISSORS: Self = Self(&[
        "M3 6a3 3 0 1 0 6 0a3 3 0 1 0 -6 0Z",
        "M8.12 8.12 12 12",
        "M20 4 8.12 15.88",
        "M3 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0Z",
        "M14.8 14.8 20 20",
    ]);
    pub(crate) const TEXT_ALIGN_CENTER: Self = Self(&["M21 5H3", "M17 12H7", "M19 19H5"]);
    pub(crate) const SIGMA: Self = Self(&[
        "M18 7V5a1 1 0 0 0-1-1H6.5a.5.5 0 0 0-.4.8l4.5 6a2 2 0 0 1 0 2.4l-4.5 6a.5.5 0 0 0 .4.8H17a1 1 0 0 0 1-1v-2",
    ]);
    pub(crate) const SQUARE_CHECK: Self = Self(&[
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2Z",
        "m16 9-5.5 5.5L8 12",
    ]);
    pub(crate) const SQUARE_DASHED: Self = Self(&[
        "M5 3a2 2 0 0 0-2 2",
        "M19 3a2 2 0 0 1 2 2",
        "M21 19a2 2 0 0 1-2 2",
        "M5 21a2 2 0 0 1-2-2",
        "M9 3h1",
        "M9 21h1",
        "M14 3h1",
        "M14 21h1",
        "M3 9v1",
        "M21 9v1",
        "M3 14v1",
        "M21 14v1",
    ]);
    pub(crate) const STRIKETHROUGH: Self = Self(&[
        "M16 4H9a3 3 0 0 0-2.83 4",
        "M14 12a4 4 0 0 1 0 8H6",
        "M4 12L20 12",
    ]);
    pub(crate) const ARROW_UP: Self = Self(&["m5 12 7-7 7 7", "M12 19V5"]);
    pub(crate) const ARROW_DOWN: Self = Self(&["M12 5v14", "m19 12-7 7-7-7"]);
    pub(crate) const INDENT_DECREASE: Self =
        Self(&["M21 5H11", "M21 12H11", "M21 19H11", "m7 8-4 4 4 4"]);
    pub(crate) const INDENT_INCREASE: Self =
        Self(&["M21 5H11", "M21 12H11", "M21 19H11", "m3 8 4 4-4 4"]);
    pub(crate) const TABLE_ROWS_SPLIT: Self = Self(&[
        "M14 10h2",
        "M15 22v-8",
        "M15 2v4",
        "M2 10h2",
        "M20 10h2",
        "M3 19h18",
        "M3 22v-6a2 2 135 0 1 2-2h14a2 2 45 0 1 2 2v6",
        "M3 2v2a2 2 45 0 0 2 2h14a2 2 135 0 0 2-2V2",
        "M8 10h2",
        "M9 22v-8",
        "M9 2v4",
    ]);
    pub(crate) const TABLE_COLUMNS_SPLIT: Self = Self(&[
        "M14 14v2",
        "M14 20v2",
        "M14 2v2",
        "M14 8v2",
        "M2 15h8",
        "M2 3h6a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H2",
        "M2 9h8",
        "M22 15h-4",
        "M22 3h-2a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h2",
        "M22 9h-4",
        "M5 3v18",
    ]);
    pub(crate) const TABLE: Self = Self(&[
        "M12 3v18",
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2Z",
        "M3 9h18",
        "M3 15h18",
    ]);
    pub(crate) const TYPE: Self = Self(&[
        "M12 4v16",
        "M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2",
        "M9 20h6",
    ]);
    pub(crate) const BOLD: Self =
        Self(&["M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8"]);
    pub(crate) const BOOK_OPEN: Self = Self(&[
        "M12 5v16",
        "M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2a5 5 0 0 1 4 -2z",
    ]);
    pub(crate) const CHECK: Self = Self(&["M20 6 9 17l-5-5"]);
    pub(crate) const CHEVRON_DOWN: Self = Self(&["m6 9 6 6 6-6"]);
    pub(crate) const CHEVRON_RIGHT: Self = Self(&["m9 18 6-6-6-6"]);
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
    pub(crate) const REPLACE_ALL: Self = Self(&[
        "M14 14a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1",
        "M14 4a1 1 0 0 1 1-1",
        "M15 10a1 1 0 0 1-1-1",
        "M19 14a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1",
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
    pub(crate) const EXTERNAL_LINK: Self = Self(&[
        "M15 3h6v6",
        "M10 14 21 3",
        "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6",
    ]);
    pub(crate) const INFO: Self = Self(&[
        "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0Z",
        "M12 16v-4",
        "M12 8h.01",
    ]);
    pub(crate) const KEYBOARD: Self = Self(&[
        "M10 8h.01",
        "M12 12h.01",
        "M14 8h.01",
        "M16 12h.01",
        "M18 8h.01",
        "M6 8h.01",
        "M7 16h10",
        "M8 12h.01",
        "M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1 -2 2H4a2 2 0 0 1 -2 -2V6a2 2 0 0 1 2 -2Z",
    ]);
    pub(crate) const MONITOR: Self = Self(&[
        "M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2H4a2 2 0 0 1 -2 -2V5a2 2 0 0 1 2 -2Z",
        "M8 21h8",
        "M12 17v4",
    ]);
    pub(crate) const ROTATE_CCW: Self = Self(&[
        "M3 12a9 9 0 1 0 9 -9a9.75 9.75 0 0 0 -6.74 2.74L3 8",
        "M3 3v5h5",
    ]);
    pub(crate) const HISTORY: Self = Self(&[
        "M3 12a9 9 0 1 0 9 -9a9.75 9.75 0 0 0 -6.74 2.74L3 8",
        "M3 3v5h5",
        "M12 7v5l4 2",
    ]);
    pub(crate) const SETTINGS: Self = Self(&[
        "M9.671 4.136a2.34 2.34 0 0 1 4.659 0a2.34 2.34 0 0 0 3.319 1.915a2.34 2.34 0 0 1 2.33 4.033a2.34 2.34 0 0 0 0 3.831a2.34 2.34 0 0 1 -2.33 4.033a2.34 2.34 0 0 0 -3.319 1.915a2.34 2.34 0 0 1 -4.659 0a2.34 2.34 0 0 0 -3.32 -1.915a2.34 2.34 0 0 1 -2.33 -4.033a2.34 2.34 0 0 0 0 -3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319 -1.915Z",
        "M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0Z",
    ]);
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
    pub(crate) const TEXT_SELECT: Self = Self(&[
        "M14 21h1",
        "M14 3h1",
        "M19 3a2 2 0 0 1 2 2",
        "M21 14v1",
        "M21 19a2 2 0 0 1-2 2",
        "M21 9v1",
        "M3 14v1",
        "M3 9v1",
        "M5 21a2 2 0 0 1-2-2",
        "M5 3a2 2 0 0 0-2 2",
        "M7 12h10",
        "M7 16h6",
        "M7 8h8",
        "M9 21h1",
        "M9 3h1",
    ]);
    pub(crate) const UNDO_2: Self = Self(&[
        "M9 14 4 9l5-5",
        "M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1 -5.5 5.5H11",
    ]);
    pub(crate) const TRASH_2: Self = Self(&[
        "M3 6h18",
        "M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6",
        "M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2",
        "M10 11v6",
        "M14 11v6",
    ]);
    pub(crate) const X: Self = Self(&["M18 6 6 18", "m6 6 12 12"]);
    #[cfg(any(windows, test))]
    pub(super) const ZOOM_IN: Self = Self(&[
        "m21 21-4.34-4.34",
        "M3 11a8 8 0 1 0 16 0a8 8 0 1 0 -16 0Z",
        "M8 11h6",
        "M11 8v6",
    ]);

    #[cfg(test)]
    pub(super) const ALL: &[Self] = &[
        Self::ALIGN_LEFT,
        Self::BRACES,
        Self::CLIPBOARD_PASTE,
        Self::CLIPBOARD_TYPE,
        Self::HEADING_2,
        Self::HEADING_3,
        Self::HEADING_4,
        Self::HEADING_5,
        Self::HEADING_6,
        Self::HIGHLIGHTER,
        Self::IMAGE,
        Self::LINK,
        Self::LIST_ORDERED,
        Self::PILCROW,
        Self::SQUARE_PLUS,
        Self::QUOTE,
        Self::SCISSORS,
        Self::TEXT_ALIGN_CENTER,
        Self::SIGMA,
        Self::SQUARE_CHECK,
        Self::SQUARE_DASHED,
        Self::STRIKETHROUGH,
        Self::ARROW_UP,
        Self::ARROW_DOWN,
        Self::INDENT_DECREASE,
        Self::INDENT_INCREASE,
        Self::TABLE_ROWS_SPLIT,
        Self::TABLE_COLUMNS_SPLIT,
        Self::TABLE,
        Self::TYPE,
        Self::BOLD,
        Self::BOOK_OPEN,
        Self::CHECK,
        Self::CHEVRON_DOWN,
        Self::CHEVRON_RIGHT,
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
        Self::REPLACE_ALL,
        Self::SAVE,
        Self::SEARCH,
        Self::EXTERNAL_LINK,
        Self::INFO,
        Self::KEYBOARD,
        Self::MONITOR,
        Self::ROTATE_CCW,
        Self::HISTORY,
        Self::SETTINGS,
        Self::SETTINGS_2,
        Self::SQUARE,
        Self::SUN,
        Self::TEXT_QUOTE,
        Self::TEXT_SELECT,
        Self::UNDO_2,
        Self::TRASH_2,
        Self::X,
        Self::ZOOM_IN,
    ];
}
