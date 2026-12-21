# Fenlune 代码结构

[中文首页](../README.zh-CN.md) · [贡献指南](../CONTRIBUTING.md) · [发布流程](RELEASE.md)

Fenlune 是一个 Rust 工作区。用户启动的 `Fenlune.exe` 通过 CPUI 处理窗口、输入和绘制。每个文稿标签持有一份 Markdown 正文，切换视图不会新建文件或复制一份可单独修改的预览稿。

## 从入口到文稿

```mermaid
flowchart TD
    Main["main.rs · 启动与窗口"] --> App["Fenlune · 应用状态"]
    App --> Side["侧栏与大纲"]
    App --> Tabs["Tabs · 标签集合"]
    App --> Flow["Workflow · 文件操作"]
    Tabs --> Doc["Document · 文稿与快照"]
    Tabs --> Editor["Editor · 输入与视图"]
    Editor --> Core["fenlune-editor · 编辑内核"]
    Editor --> Reader["Reader · 解析与排版"]
    Flow --> Save["文件读写与冲突检查"]
    Flow --> Export["检查、PDF 和 HTML 导出"]
```

| 要改的行为 | 从哪里开始 |
| --- | --- |
| 启动、窗口与系统交互 | [main.rs](../src/main.rs) 处理启动参数和更新辅助进程，[data.rs](../src/data.rs) 识别版本和数据目录，[app.rs](../src/app.rs) 负责界面调度。 |
| 侧栏和命令 | [sidebar.rs](../src/sidebar.rs) 管理最近文件、目录和大纲。[目录会话](../src/sidebar/session.rs) 记录根目录和展开状态。[快捷键](../src/app/shortcuts.rs) 为菜单、工具栏与键盘操作提供命令映射。 |
| 文稿和标签 | [tabs.rs](../src/tabs.rs) 管理标签 ID、激活顺序、修订号和行索引。[document.rs](../src/document.rs) 保存正文、文件格式、磁盘版本及图片基准目录。 |
| 输入、选择和撤销 | [editor.rs](../src/editor.rs) 连接输入法、剪贴板、表格和视图。[编辑内核](../crates/fenlune-editor/src/lib.rs) 只依赖 Rust 标准库，负责文字操作、选区与撤销重做。 |
| 排版与导出 | [reader.rs](../src/reader.rs) 解析 Markdown，[增量更新](../src/reader/update.rs) 处理局部变更。[公式](../src/reader/formula/README.md)、[PDF](../src/pdf.rs) 和 [HTML](../src/reader/html.rs) 有各自的排版及输出逻辑。 |
| 文件与后台任务 | [workflow.rs](../src/workflow.rs) 协调打开、保存、退出和路径选择。[文件操作](../src/workflow/files.rs) 处理改名和回收站，[交付任务](../src/workflow/delivery.rs) 负责检查及导出。 |
| Windows 集成 | [共享库](../src/lib.rs) 暴露 [Windows 集成模块](../src/integration/mod.rs)，主程序与[安装辅助程序](../packaging/windows/engine.rs) 共用关联和安装逻辑。 |

## 大文稿的排版

正文达到 256 KiB 后，[分段输入](../src/editor/window.rs)只排版源码视口附近的文字。即时模式的后台输入框跟随光标。跨段选区、搜索和撤销仍使用全文字节位置。

切换标签时，编辑器记录光标或可见段落在文稿中的位置和相对视口的高度。切回来时按实际栏宽重新定位。切回源码模式会释放预览数据，段落较多时由临时后台线程完成释放。

## 一次编辑如何保存

1. **打开。** [文件层](../src/file.rs) 读取原始字节并识别编码和换行。无 BOM、使用 LF 的 UTF-8 正文与磁盘快照[共享存储](../src/file/text.rs)，首次修改时才分离。需要转换换行或剥离 BOM 时，快照仍保留原始字节。再次打开同一文稿会切回已有标签。
2. **修改。** [编辑内核](../crates/fenlune-editor/src/lib.rs)返回文本变更，行内修改可增量更新字符数和后续行首偏移，跨行修改会重建行索引。保存和关闭仍会核对文稿状态。
3. **确认。** 保存流程按标签 ID 继续操作，避免用户切换标签后写错文稿。文件层先准备临时文件，替换已有目标前核对磁盘快照。若发现外部修改，返回界面让用户查看、另存或确认覆盖。再次变化会再次中止写入。
4. **完成。** 写入成功后更新文稿状态。若启用历史版本且实际写入，应用会把快照交给后台任务。取消、写入失败或选择另存时，还需检查原路径、当前标签与未保存内容是否符合预期。

## 用户数据的边界

| 数据 | 读写位置与用途 |
| --- | --- |
| 偏好和会话 | [配置](../src/app/config.rs) 与[设置面板](../src/app/settings.rs) 分别负责持久化和交互。安装版与便携版各用自己的数据目录。 |
| 未保存的编辑 | [恢复管理](../src/app/recovery.rs) 把待写内容交给[后台写入器](../src/app/recovery/writer.rs)。恢复副本为明文，恢复时保留原件，最近几秒的输入可能尚未写入。 |
| 已保存的历史 | [历史版本](../src/app/versions.rs) 通过[存储](../src/app/versions/store.rs)和[保留策略](../src/app/versions/policy.rs)管理压缩快照。选取旧版本只改变编辑区，保存后才会写回文稿。 |
| 删除的文稿 | [回收站](../src/file/trash.rs) 区分 Windows 回收站、Fenlune 回收站和永久删除。恢复时需要处理原目录不存在、文件名冲突和未知原位置。 |
| 本机与网络图片 | [图片路径](../src/document/images.rs) 用于解析本机资源，[图片缓存](../src/editor/pictures/cache.rs) 管理请求、重试和缓存。历史快照不含外部图片文件。 |

## 构建与分发

[Cargo.toml](../Cargo.toml) 声明应用和安装辅助程序两个二进制目标。[build.rs](../build.rs) 生成 Windows 资源。[打包脚本](../packaging/windows/package.py) 核对嵌入的许可文本、安装载荷与主程序，交付单文件便携版和安装器。[更新模块](../src/integration/update/release.rs) 用版本、程序类型、附件名、大小及摘要匹配对应下载。

改动跨越模块时，可以沿一条用户操作检查边界。例如调整「恢复历史版本」后，同时核对历史预览、撤销、未保存标记、磁盘冲突和重新打开后的正文。具体命令见[贡献指南](../CONTRIBUTING.md#提交改动)。
