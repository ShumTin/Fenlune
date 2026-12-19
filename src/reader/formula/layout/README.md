# 公式解析与排版来源

公式解析使用 [Winc](https://github.com/DEEIX-AI/Winc/tree/d92e169e1ad59ee0512ce444d9adfd29a1ac541d) 的 `winc-preview`，与代码高亮共用同一版本。排版由 Fenlune 在本地完成。

[Antheia-MD 0.3.0](https://github.com/zzhlunark/antheia-MD/tree/c0376358197b07279956cb8c73a880ff23147789)，Copyright 2026 zzhlunark and Antheia-MD contributors，按 Apache-2.0 授权。保留 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。

- `src/reader/formula/layout.rs` 及其子模块改编自 `crates/antheia-typeset/src/math.rs` 及对应的 grid、parts、support 模块。原排版接口在上游库内部使用，移植后直接测量 CPUI 字形，复用 Fenlune 的字体、基线、颜色和绘图坐标，修正带框公式宽度。
- 其中部分算法源自 [Winc](https://github.com/DEEIX-AI/Winc/tree/d92e169e1ad59ee0512ce444d9adfd29a1ac541d)，Copyright 2026 Chenyme and DEEIX AI，适用相同许可。发行包随附第三方声明。
