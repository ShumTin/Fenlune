<p align="center">
  <img src="assets/fenlune.svg" width="120" height="120" alt="">
</p>

<h1 align="center">Fenlune</h1>

<p align="center">A fast, uncluttered Markdown editor for local files.</p>

<p align="center"><strong>English</strong> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="https://github.com/ShumTin/Fenlune/blob/main/LICENSE"><img src="docs/images/badge-license.svg" width="121" height="22" alt="License Apache 2.0"></a>
  <a href="https://doc.rust-lang.org/edition-guide/rust-2024/index.html"><img src="docs/images/badge-rust.svg" width="81" height="22" alt="Rust 2024"></a>
  <a href="https://github.com/DEEIX-AI/cpui"><img src="docs/images/badge-cpui.svg" width="70" height="22" alt="UI CPUI"></a>
</p>

<p align="center">
  <a href="#getting-started"><img src="docs/images/download-en.svg" alt="Get Fenlune for Windows x64"></a>
</p>

<p align="center">
  <a href="https://github.com/ShumTin/Fenlune/releases/tag/v0.4.0-beta.3">0.4.0-beta.3</a> ·
  <a href="packaging/windows/使用说明.md">Quick start (中文)</a> ·
  <a href="docs/GUIDE.md">Guide (中文)</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/editor-dark.png">
  <img src="docs/images/editor.png" alt="Editing field notes in Fenlune with a file tree, a quote, a table and a task list">
</picture>

## Getting started

**[0.4.0-beta.3](https://github.com/ShumTin/Fenlune/releases/tag/v0.4.0-beta.3)** is a preview for Windows x64. Both downloads are unsigned. Back up important documents and images before trying it. The app and [release notes](packaging/windows/Beta发布说明.md) are in Simplified Chinese.

To upgrade from an earlier beta, save your work, exit Fenlune and download one of the files below. Beta updates are manual.

- **[Windows installer](https://github.com/ShumTin/Fenlune/releases/download/v0.4.0-beta.3/Fenlune-0.4.0-beta.3-windows-x64-setup.exe)** installs Fenlune for the current user and adds it to the Start menu. The desktop shortcut, File Explorer integration and Open with registration are optional.
- **[Portable Fenlune.exe](https://github.com/ShumTin/Fenlune/releases/download/v0.4.0-beta.3/Fenlune.exe)** runs directly. Settings and drafts stay in `%LOCALAPPDATA%\Fenlune` when you move the executable.

The installed edition keeps its data in the `data` folder under the installation directory. Each edition has its own settings, history and recovery copies. The installer preserves any default app you’ve chosen. See [file associations in Chinese](docs/GUIDE.md#双击打开-markdown).

Double-click the filename above the document to rename it, or hide it under Settings → Editor (编辑器). Preview body text as you adjust its size under Appearance (外观).

## From notes to a finished document

Use `Ctrl+N` to start a draft, `Ctrl+O` to open a local file and `Ctrl+S` to save. You can also drag Markdown files or folders from File Explorer into Fenlune. Use UTF-8 for your documents.

- **Manage files.** Press `Ctrl+Shift+O` to open a folder. Fenlune restores expanded folders on restart. Use `F2` to rename a file in the sidebar. Deleted files go to the Windows Recycle Bin by default.
- **Edit tables.** Press `Ctrl+T` in the editor to insert a table, then use `Tab` and `Shift+Tab` to move between cells. Pasted images can be saved alongside the document.
- **Recover your work.** If a file changes on disk, inspect its contents, save a separate copy or confirm an overwrite. After restoring an earlier version, press `Ctrl+Z` to undo the change or `Ctrl+S` to save it to disk.
- **Share a document.** Export a searchable PDF, HTML or offline HTML. Offline HTML embeds accessible local images and keeps descriptions and links for remote images.

[Start screen](docs/images/welcome.png) · [Tables and outline](docs/images/table.png) · [Appearance settings](docs/images/settings.png)

Press `Ctrl+E` to cycle through live editing, reading and split views. The menu in the upper right also offers a source view.

Fenlune renders common README HTML and static SVGs, including the badges above. Click a linked badge in reading or split preview, or use `Ctrl+click` in live editing.

![Dark split view showing Markdown on the left and rendered math and highlighted Rust code on the right](docs/images/split.png)

Writing works offline without an account. By default, Fenlune checks for stable releases and loads remote images when they become visible. Press `Ctrl+,` to open Settings. Turn off automatic updates under About (关于) and switch remote images to click-to-load under Images (图片, previously 图片与截图). Recovery copies are stored locally in plain text. See [data locations in Chinese](docs/GUIDE.md#应用数据目录).

## Run from source

Install the stable Rust MSVC toolchain for Windows x64, Visual Studio C++ Build Tools and the Windows SDK. Run this command in the repository root. The first build needs network access to fetch dependencies.

```powershell
cargo run --release --locked --bin Fenlune
```

[Contributing](CONTRIBUTING.md) · [Architecture](docs/ARCHITECTURE.md) · [Build and release](docs/RELEASE.md) · [Report a bug](https://github.com/ShumTin/Fenlune/issues) · [Report a security issue privately](SECURITY.md#report-a-security-issue)

## License

The code is licensed under the [Apache License 2.0](LICENSE). If you distribute a modified build, change the product name and application icon as described in [NOTICE](NOTICE). Third-party notices are available offline under Settings → About → Open source licenses (设置 → 关于 → 开源许可).
