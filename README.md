# Fenlune

Fenlune 是用 Rust 和 CPUI 开发的本地 Markdown 编辑器。一次打开一篇 UTF-8 文档，无需账号或网络。

## 写作与阅读

- **源码**显示完整的 Markdown。按 `Ctrl+E` 切到阅读视图，再按一次回到编辑位置。
- **即时**只在当前段落显示 Markdown 标记。点击其他段落切换编辑位置。跨段选区、代码块等需要完整上下文时，自动返回源码。
- **阅读**展示当前草稿，包括尚未保存的修改。链接和图片只显示说明及目标地址，HTML 按文本展示。

使用 `Ctrl+N` 新建、`Ctrl+O` 打开、`Ctrl+S` 保存、`Ctrl+Shift+S` 另存为。文件名前的圆点表示有未保存的更改。保存时保留已有的 BOM 和统一的换行格式，遇到混合换行会先询问。如果原文件已被外部修改或删除，可另存为副本。

## 在 Windows 上运行

从源码构建需要 Visual Studio C++ 构建工具、Windows SDK 和稳定版 Rust（MSVC x64）。在项目根目录运行 `cargo run --release --locked`，也可以传入文件路径。

```powershell
cargo run --release --locked -- "D:\笔记\月光 草稿.md"
```

构建完成后可直接启动 `target\release\fenlune.exe`，或在 Windows 的“打开方式”中选择它。
