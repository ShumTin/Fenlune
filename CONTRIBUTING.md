# 参与 Fenlune

[中文首页](README.zh-CN.md) · [代码结构](docs/ARCHITECTURE.md) · [Windows 检查](.github/workflows/ci.yml)

## 报告问题

先在 [Issues](https://github.com/ShumTin/Fenlune/issues) 搜索相似报告。普通问题请附上「设置 → 关于」中的版本、Windows 版本、安装版或便携版、复现步骤、预期和实际结果。涉及显示或输入时，请补充屏幕缩放、输入法和当前视图。

尽量把问题缩小到一篇可公开的虚构文稿。截图请遮挡私人路径和最近记录。如果可能暴露文稿、影响文件完整性或更新安全，请按[安全报告说明](SECURITY.md)私下联系。

提出功能建议时，请描述正在完成的写作任务、目前在哪一步受阻，以及希望看到的行为。

## 在 Windows 上开发

需要 Windows x64、稳定版 Rust MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。首次构建会获取锁定的 crates.io 依赖和 Winc 源码。下列命令均在仓库根目录运行。

```powershell
rustup component add rustfmt clippy
cargo run --locked --bin Fenlune
```

直接运行构建出的主程序会使用当前用户的便携版数据目录。验证删除、恢复、升级或默认应用时，请使用专门的测试环境和虚构文稿。日常开发可以先运行目标模块的测试。

| 改动 | 局部检查 |
| --- | --- |
| 文本、选区与撤销 | `cargo test --locked -p fenlune-editor` |
| 侧栏与文件管理 | `cargo test --locked --bin Fenlune sidebar::` |
| 保存冲突 | `cargo test --locked --bin Fenlune tests::conflict::` |
| Windows 集成与更新 | `cargo test --locked -p fenlune --lib` |

## 提交改动

1. 先查看相邻实现和已有测试。改接口时同时检查导出位置与调用方。将功能变更和无关的整理分开提交。
2. 为出错场景添加能在修复前失败的回归检查。文件操作要核对落盘内容和取消后的状态。界面操作要区分输入当帧和重绘后的状态。
3. 更新使用说明、快捷键或默认行为时，同步[英文首页](README.md)、[中文首页](README.zh-CN.md)和[使用手册](docs/GUIDE.md)中受影响的内容。面向用户的变化写进[更新记录](CHANGELOG.md)的「未发布」。
4. 修改依赖时核对 `Cargo.lock`。Windows 运行时依赖或图标许可变化后，先获取依赖，再按[声明核对步骤](docs/RELEASE.md#核对第三方声明)更新内置文本。

提交前运行以下检查。只改文档时，请至少检查相对链接、截图、命令和中英文说明是否一致。

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --bins --release --locked
git diff --check
git diff --cached --check
```

在拉取请求里说明改动理由、验证方法、结果和未覆盖的平台或场景。局部测试请写出筛选条件。界面变更附上脱敏的前后截图。请勿提交私有配置、密钥、真实文稿、编译产物或验收日志。

安装包构建和发布说明见[发布流程](docs/RELEASE.md)。代码贡献适用本项目的 [LICENSE](LICENSE)，分发修改版请同时阅读 [NOTICE](NOTICE)。
