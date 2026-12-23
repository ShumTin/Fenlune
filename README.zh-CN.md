<p align="center">
  <img src="assets/fenlune.svg" width="120" height="120" alt="">
</p>

<h1 align="center">Fenlune</h1>

<p align="center">一款界面简洁、响应迅速的本地 Markdown 编辑器。</p>

<p align="center"><a href="README.md">English</a> · <strong>简体中文</strong></p>

<p align="center">
  <a href="https://github.com/ShumTin/Fenlune/blob/main/LICENSE"><img src="docs/images/badge-license.svg" width="121" height="22" alt="Apache 2.0 许可"></a>
  <a href="https://doc.rust-lang.org/edition-guide/rust-2024/index.html"><img src="docs/images/badge-rust.svg" width="81" height="22" alt="Rust 2024"></a>
  <a href="https://github.com/DEEIX-AI/cpui"><img src="docs/images/badge-cpui.svg" width="70" height="22" alt="界面框架 CPUI"></a>
</p>

<p align="center">
  <a href="#开始使用"><img src="docs/images/download.svg" alt="下载与安装 Fenlune · Windows x64"></a>
</p>

<p align="center">
  <a href="https://github.com/ShumTin/Fenlune/releases/tag/v0.4.0-beta.3">0.4.0-beta.3</a> ·
  <a href="packaging/windows/使用说明.md">快速上手</a> ·
  <a href="docs/GUIDE.md">使用手册</a> ·
  <a href="CHANGELOG.md">更新记录</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/editor-dark.png">
  <img src="docs/images/editor.png" alt="在 Fenlune 中编辑《潮汐手记》，左侧为文件树，右侧有引用、表格和任务清单">
</picture>

## 开始使用

当前 Windows x64 试用版为 **[0.4.0-beta.3](https://github.com/ShumTin/Fenlune/releases/tag/v0.4.0-beta.3)**。两个下载文件均未签名。试用前请备份重要文稿和图片，阅读[试用说明](packaging/windows/Beta发布说明.md)。

从旧版 Beta 升级时，请先保存文稿并退出 Fenlune，再手动下载以下任一文件。

- **[下载安装版](https://github.com/ShumTin/Fenlune/releases/download/v0.4.0-beta.3/Fenlune-0.4.0-beta.3-windows-x64-setup.exe)**　安装到当前 Windows 用户。安装或升级时自动创建开始菜单入口。桌面快捷方式、资源管理器右键菜单和打开方式仍可选。
- **[下载便携版](https://github.com/ShumTin/Fenlune/releases/download/v0.4.0-beta.3/Fenlune.exe)**　直接运行 `Fenlune.exe`。设置和草稿保存在 `%LOCALAPPDATA%\Fenlune`，不会随 EXE 一起移动。

安装版的数据保存在安装目录下的 `data` 文件夹。两版的设置、历史和恢复副本相互独立。安装会保留你已选的默认应用，详见[文件关联](docs/GUIDE.md#双击打开-markdown)。

双击正文上方的文件名可改名，也可以在「设置 → 编辑器」中隐藏它。在「外观」调节字号时可实时预览正文。

## 从笔记到成稿

按 `Ctrl+N` 新建文稿，`Ctrl+O` 打开本机文件，`Ctrl+S` 保存。也可以把 Markdown 文稿或文件夹从资源管理器拖进窗口。请使用 UTF-8 文稿。

- **管理文件**　按 `Ctrl+Shift+O` 打开文件夹，重启后可继续浏览原来展开的目录。按 `F2` 在侧栏重命名文件。删除默认移至 Windows 回收站。
- **编辑表格**　在正文中按 `Ctrl+T` 插入表格，用 `Tab` 和 `Shift+Tab` 在单元格间移动。粘贴的图片可以保存到文稿旁。
- **找回修改**　磁盘上的文件有变化时，可以查看磁盘内容、另存当前稿，或确认覆盖。恢复历史版本后，按 `Ctrl+Z` 可撤销，按 `Ctrl+S` 才写入原文件。
- **交付文稿**　导出可搜索的 PDF、HTML 或离线 HTML。离线 HTML 嵌入可读取的本机图片，把网络图片保留为说明和链接。

[起始页](docs/images/welcome.png) · [表格与大纲](docs/images/table.png) · [外观设置](docs/images/settings.png)

按 `Ctrl+E` 在即时、阅读和分栏模式之间切换。在右上角的更多菜单里还可以选择源码视图。

Fenlune 支持 [README 常用 HTML 和静态 SVG](docs/GUIDE.md#readme-中的-html)，包括本页开头的三枚徽章。在阅读和分栏预览里单击徽章跳转，即时模式下按住 `Ctrl` 单击。

![深色分栏模式，左侧编辑 Markdown，右侧预览公式和带语法高亮的 Rust 代码](docs/images/split.png)

写作无需账号。默认会检查稳定版更新，并在网络图片进入可见区域时加载。按 `Ctrl+,` 打开设置，可以在「关于」关闭自动更新，在「图片」（旧版为「图片与截图」）改为点击后加载。恢复副本以明文保存在本机，详见[应用数据目录](docs/GUIDE.md#应用数据目录)。

## 从源码运行

在 Windows x64 上安装稳定版 Rust MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。在项目根目录执行以下命令。首次构建需要联网获取依赖。

```powershell
cargo run --release --locked --bin Fenlune
```

[贡献指南](CONTRIBUTING.md) · [代码结构](docs/ARCHITECTURE.md) · [构建与发布](docs/RELEASE.md) · [报告问题](https://github.com/ShumTin/Fenlune/issues) · [私下报告安全问题](SECURITY.md)

## 许可

代码采用 [Apache License 2.0](LICENSE)。对外发布修改版时，请按 [NOTICE](NOTICE) 更换产品名称和应用图标。可在「设置 → 关于 → 开源许可」离线查看第三方声明。
