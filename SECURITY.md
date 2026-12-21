# 报告安全问题

[English](#report-a-security-issue) · [返回中文首页](README.zh-CN.md)

如果问题可能泄露本机文稿、意外覆盖文件、在未获允许时联网，或者影响安装、升级和文件关联，请先私下联系维护者。Fenlune 目前处于 Beta 阶段，尚未承诺旧预览版的维护期限。

## 联系维护者

1. 登录 GitHub，打开 [Fenlune 的 Security 页面](https://github.com/ShumTin/Fenlune/security)。如果有 **Report a vulnerability** 按钮，请使用该表单私下提交。
2. 如果看不到按钮，可以[新建一个 Issue](https://github.com/ShumTin/Fenlune/issues/new)，只写「希望私下报告安全问题，请提供联系渠道」。等维护者给出私密渠道后，再提交细节。公开 Issue、评论和拉取请求都可能被其他人看到。

## 私下提交的内容

- 「设置 → 关于」中显示的版本号、Windows 版本、安装版或便携版。如果问题涉及文件位置，请说明是否改过安装目录或回收站目录，无需提供真实路径。
- 使用虚构文稿复现所需的最少步骤、预期结果、实际结果和可能受影响的数据。
- 如需附图或日志，请先移除用户名、真实路径、文稿正文、令牌和密钥。请勿上传整个应用数据目录，里面可能有明文草稿、历史版本和回收站记录。

如果发现写入异常，先保留原文和副本，用合成样本继续排查。一般功能问题请按[贡献指南](CONTRIBUTING.md#报告问题)反馈。

## Report a security issue

Fenlune is in beta. There is no guaranteed support period for earlier previews.

Sign in to GitHub and visit [Fenlune Security](https://github.com/ShumTin/Fenlune/security). Use **Report a vulnerability** if available. Otherwise, [open an issue](https://github.com/ShumTin/Fenlune/issues/new) asking only for a private contact channel. Wait for a private channel before sharing any details.

In private, include the Fenlune version, Windows version, edition, expected and actual results, and the smallest example that reproduces the problem. Use fictional documents. Remove personal paths, secrets and private text. Never attach your data directory. It may contain plain-text drafts, revision history and trash records.
