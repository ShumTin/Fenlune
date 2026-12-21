# <img src="assets/fenlune.svg" width="30" alt=""> Fenlune

[简体中文](README.md) · **English** · Windows x64 · Alpha

Fenlune is a lightweight Markdown editor for Windows x64. Open a folder of existing notes and start writing. Place the caret inside bold text or a link to see its Markdown syntax. Move away to see the formatted text again.

[Releases](https://github.com/ShumTin/Fenlune/releases) · [Quick start in Chinese](packaging/windows/使用说明.md) · [User guide in Chinese](docs/GUIDE.md) · [Changelog](CHANGELOG.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/editor-dark.png">
  <img src="docs/images/editor.png" alt="Editing field notes in Fenlune with a file tree, a quote, a table and a task list">
</picture>

## Getting started

The current source version is **0.4.0-alpha.78**. Local preview builds are unsigned. There are no public packages yet. You can [run from source](#run-from-source) now. Back up important documents and images before trying the preview. The application interface is in Simplified Chinese.

Once a build is available on [GitHub Releases](https://github.com/ShumTin/Fenlune/releases), download one file.

- **Installer.** Run `Fenlune-<version>-windows-x64-setup.exe` to install for the current Windows user. File Explorer integration and Open with registration are optional.
- **Portable.** Run `Fenlune.exe` directly. Settings and drafts stay in `%LOCALAPPDATA%\Fenlune` when you move the executable.

The installed edition keeps its data in the `data` folder under the installation directory. Each edition has its own settings, history and recovery copies. Installing Fenlune leaves your default app unchanged. See [file associations in Chinese](docs/GUIDE.md#双击打开-markdown).

## From notes to a finished document

Use `Ctrl+N` to start a draft, `Ctrl+O` to open a local file and `Ctrl+S` to save. Use UTF-8 for your documents.

- **Manage files.** Press `Ctrl+Shift+O` to open a folder. Fenlune restores expanded folders on restart. Use `F2` to rename a file in the sidebar. Deleted files go to the Windows Recycle Bin by default.
- **Edit tables.** Press `Ctrl+T` in the editor to insert a table, then use `Tab` and `Shift+Tab` to move between cells. Pasted screenshots can be saved alongside the document.
- **Recover your work.** If a file changes on disk, inspect its contents, save a separate copy or confirm an overwrite. Restoring a historical version is undoable. Press `Ctrl+S` to write it back to disk.
- **Share a document.** Export a searchable PDF, HTML or offline HTML. Offline HTML embeds accessible local images and keeps descriptions and links for remote images.

[Start screen](docs/images/welcome.png) · [Tables and outline](docs/images/table.png) · [Appearance settings](docs/images/settings.png)

Press `Ctrl+E` to cycle through live editing, reading and split views. The menu in the upper right also offers a source view.

![Dark split view showing Markdown on the left and rendered math and highlighted Rust code on the right](docs/images/split.png)

Writing works offline without an account. By default, Fenlune checks for stable releases and loads remote images when they become visible. Press `Ctrl+,` to open Settings. Turn off automatic updates under About (关于) and switch remote images to click-to-load under Images and screenshots (图片与截图). Recovery copies are stored locally in plain text. See [data locations in Chinese](docs/GUIDE.md#应用数据目录).

## Run from source

Install the stable Rust MSVC toolchain for Windows x64, Visual Studio C++ Build Tools and the Windows SDK. Run this command in the repository root. The first build needs network access to fetch dependencies.

```powershell
cargo run --release --locked --bin Fenlune
```

[Contributing](CONTRIBUTING.md) · [Architecture](docs/ARCHITECTURE.md) · [Build and release](docs/RELEASE.md) · [Report a bug](https://github.com/ShumTin/Fenlune/issues) · [Report a security issue privately](SECURITY.md#report-a-security-issue)

## License

The code is licensed under the [Apache License 2.0](LICENSE). If you distribute a modified build, change the product name and application icon as described in [NOTICE](NOTICE). Third-party notices are available offline under Settings → About → Open source licenses (设置 → 关于 → 开源许可).
