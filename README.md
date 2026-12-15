# Fenlune

Fenlune 是一款开发中的轻量级本地 Markdown 编辑器，使用 Rust 和 CPUI 构建。

当前为输入原型。按 `Ctrl+E` 可在源码编辑和只读查看之间切换。只读视图显示原文，暂不渲染 Markdown。

**草稿仅保存在内存中，关闭窗口后会丢失。** 请勿用于编辑需要保留的内容。

## 在 Windows 上运行

安装 Visual Studio C++ 构建工具、Windows SDK 和稳定版 Rust（MSVC），在项目根目录运行 `cargo run --release --locked`。
