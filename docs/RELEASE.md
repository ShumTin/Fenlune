# Windows x64 发布流程

[中文首页](../README.zh-CN.md) · [更新记录](../CHANGELOG.md) · [用户升级说明](GUIDE.md#手动升级与卸载)

Fenlune 从同一份主程序生成便携版和安装版。仓库的 [Windows CI](../.github/workflows/ci.yml) 只运行检查、测试和编译。打包、签名和对外发布是独立操作。

## 选择版本

| 阶段 | 版本示例 | 分发方式 |
| --- | --- | --- |
| 本地预览 | `0.4.0-alpha.78` | 本机和指定测试环境验证。 |
| Beta 或 RC | `0.4.0-beta.1`、`0.4.0-rc.1` | 若公开分发，标记为 GitHub 预发布，手动下载。 |
| 稳定版 | `1.0.0` | 使用三段数字版本，发布为最新稳定版。 |

上表中的版本号仅用于展示格式。版本以根目录 [Cargo.toml](../Cargo.toml) 中的 `package.version` 为准。标签采用 `v<版本>`。客户端忽略草稿、预发布、含预发布标识或构建元数据的版本，以及不高于当前版本的稳定版。

1. 确认目标提交和版本。更新主包版本后运行 `cargo check --workspace`，检查 [Cargo.lock](../Cargo.lock) 中的版本和依赖差异。工作区内核有独立版本。
2. 整理 [CHANGELOG.md](../CHANGELOG.md)，把本次变化归入对应版本。同步[英文首页](../README.md)、[中文首页](../README.zh-CN.md)、[使用手册](GUIDE.md)和[快速说明](../packaging/windows/使用说明.md)里的版本、下载状态、数据兼容性和已知限制。
3. 在目标提交上核对 `git status --short` 与 `git rev-parse HEAD`，确保包内没有无关改动。准备上一版可用程序、兼容的设置副本和测试文稿。用独立环境验证覆盖、删除、文件关联和升级。

## 核对第三方声明

使用 Windows x64 稳定版 Rust MSVC、Visual Studio C++ 构建工具、Windows SDK、Python 3.11 或更高版本、NSIS 和 7-Zip。示例使用 Windows 的 `py -3` 启动器，也可换成指向相应版本的 `python`。在仓库根目录运行。

```powershell
cargo fetch --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

[声明脚本](../packaging/windows/notices.py) 离线读取 Windows x64 的运行时依赖及许可文件。依赖或图标许可变化时，运行 `py -3 -B packaging/windows/notices.py`，核对 [assets/third-party.zlib](../assets/third-party.zlib) 后再冻结构建提交。CI 和打包脚本比较解压后的声明正文。

## 构建候选包

将下列示例路径替换为本机实际的 `makensis.exe`。脚本也需要能在 PATH 或 `%ProgramFiles%\7-Zip` 下找到 `7z.exe`。

```powershell
py -3 -B packaging/windows/package.py "C:\Program Files (x86)\NSIS\Bin\makensis.exe"
```

[package.py](../packaging/windows/package.py) 使用静态 CRT 构建并运行 Release 测试，核对程序版本、体积、内置许可和第三方声明。脚本固定使用 `x86_64-pc-windows-msvc` 目标，主程序与安装辅助程序均从 `target\x86_64-pc-windows-msvc\release\` 读取。它调用 [NSIS 脚本](../packaging/windows/setup.nsi) 生成安装包，回读安装载荷并逐字节比较，最后打印两份附件的 SHA-256。

默认输出到 `target\Fenlune-<版本>-windows-x64\`。如果目录已经存在，在命令末尾追加新的输出目录，保留此前的包和测试结果。

| 对外附件 | 核对项 |
| --- | --- |
| `Fenlune.exe` | 便携版单文件，主程序不超过 10 MiB。安装包内的主程序与它相同。 |
| `Fenlune-<版本>-windows-x64-setup.exe` | 将占位符替换为实际版本，不含标签前缀 `v`。安装后核对主程序、卸载程序、`LICENSE`、`NOTICE` 和数据目录。 |

`fenlune-setup.exe` 是安装辅助程序，留在安装包内。自动更新不读取 ZIP、额外的更新清单或独立校验文件。每个更新附件的大小须在 1 字节至 32 MiB 之间，具体规则见[更新附件匹配](../src/integration/update/release.rs)。

## 验收与留档

记录提交、版本、Windows 版本、缩放比例、签名状态、文件名、字节数及 SHA-256。重打包、签名等操作会改变产物时，使用最终文件重算摘要并复验受影响项。下例可在实际输出目录中运行。

```powershell
Get-ChildItem -File -Filter *.exe | Select-Object Name, Length
Get-FileHash -Algorithm SHA256 -Path .\*.exe
Get-AuthenticodeSignature -FilePath .\*.exe | Select-Object Path, Status
```

- **文稿往返**　使用包含中文、空格和表情的路径，依次打开、编辑、保存、关闭、重开。核对内容、编码和换行。另测磁盘冲突、取消、另存以及恢复草稿。
- **两种运行方式**　在干净环境分别启动，核对安装版 `<安装目录>\data` 和便携版 `%LOCALAPPDATA%\Fenlune`。实测升级、移动便携版、卸载和手动回退，确认个人文稿与已有数据保留。
- **Windows 集成**　核对右键菜单、打开方式、图标刷新、默认应用提示、文件拖入、输入法和不同显示缩放。涉及真实账户设置和删除时，先取得测试授权并限定影响范围。
- **交付**　检查 PDF、HTML、离线 HTML 和本机图片。确认候选包的更新行为符合其发布渠道，未测的设备或场景单独记录。

出现数据损坏、输入错位、未经允许的联网或可复现崩溃时，停止放行。修复后重新生成候选包。

## 发布和回读

1. 根据版本记录起草正文。列出适用系统、两种运行方式、升级及回退、数据目录、签名状态、已知问题、反馈渠道、两份附件的大小和 SHA-256。使用 [Beta 试用说明](../packaging/windows/Beta发布说明.md)时，把相对链接改为对应标签下的公开链接。
2. 确认发布授权、仓库 `ShumTin/Fenlune`、目标提交、标签、正文和最终附件。只上传上表的两个 EXE。预发布不设为最新稳定版。
3. 从 [Releases](https://github.com/ShumTin/Fenlune/releases) 回读附件，比对文件名、字节数和 [GitHub 生成的 SHA-256](https://github.blog/changelog/2025-06-03-releases-now-expose-digests-for-release-assets/)。对照[最新稳定版 API](https://docs.github.com/en/rest/releases/releases#get-the-latest-release) 核对 `tag_name`、`prerelease`、`browser_download_url` 和 `digest`。首次稳定版发布前，查询可能没有结果。
4. 有上一版客户端时，从较低版本分别验证安装版和便携版的更新。检查关闭前的保存提示、重新启动后的版本及数据位置。发布预览版后确认稳定渠道没有收到它。

## 若需回退

暂停分发受影响的版本，说明影响范围、备份方法和可用的旧版本。先保存并退出，另存新文稿和图片，备份当前应用数据目录。使用保留的旧程序和兼容的配置副本验证恢复情况。保留新数据，避免直接用旧目录覆盖。客户端不会自动降级，后续修复使用更高版本号发布。
