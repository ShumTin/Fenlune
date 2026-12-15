# Fenlune

Fenlune 是一款开发中的轻量级本地 Markdown 编辑器，使用 Rust 和 CPUI 构建。

支持打开和保存本地 UTF-8 文件。按 `Ctrl+E` 可在源码编辑和 Markdown 阅读之间切换，预览包括尚未保存的修改。链接和图片只显示说明与目标地址，不会自动联网。

## 在 Windows 上运行

安装 Visual Studio C++ 构建工具、Windows SDK 和稳定版 Rust（MSVC），在项目根目录运行 `cargo run --release --locked`。
