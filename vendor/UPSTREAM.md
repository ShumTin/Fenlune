# 本地依赖和移植来源

## CPUI 与 CPUI Render

`vendor/cpui` 和 `vendor/cpui-render` 取自 crates.io 发布的 0.3.0，对应 [CPUI 源码](https://github.com/DEEIX-AI/cpui/tree/6987c46fff839ce23111bcb3754d167e0b4d6978)。两者均按 Apache-2.0 授权，保留各自的 LICENSE 与 NOTICE。只纳入库源码、清单、说明及许可文件，关闭发布，省略示例和独立测试目标。

当前上游输入框仅可选择界面或等宽字体，文字排版固定为四列制表位。Fenlune 通过 Cargo 的本地依赖覆盖让应用与测试使用同一份实现。修改过的源码均有文件头说明。

- 输入框接收 FontKind，光标、选区、折行、绘制与重绘判断使用同一个字族。
- FontSystem 可替换共享字族，字体变更或制表位调整会使测量缓存失效，并触发窗口重绘。
- 整行排版、富文本和正文命中共用可调的制表位，未配置时保留上游四列行为。

升级时先核对上游是否已提供这些接口。更换版本后要重新验证多窗口、输入法、字体回退和 Tab 的命中位置。

## Antheia 的公式解析与排版

[Antheia-MD 0.3.0](https://github.com/zzhlunark/antheia-MD/tree/c0376358197b07279956cb8c73a880ff23147789)，Copyright 2026 zzhlunark and Antheia-MD contributors，按 Apache-2.0 授权。保留 [LICENSE](antheia/LICENSE) 与 [NOTICE](antheia/NOTICE)。

- Cargo 固定引用 `antheia-md` 的公式解析器。
- `src/reader/formula/layout.rs` 及其子模块改编自 `crates/antheia-typeset/src/math.rs` 及对应的 grid、parts、support 模块。原排版接口在上游库内部使用，移植后直接测量 CPUI 字形，复用 Fenlune 的字体、基线、颜色和绘图坐标，修正带框公式宽度。
- 其中部分算法源自 [Winc](https://github.com/DEEIX-AI/Winc/tree/d92e169e1ad59ee0512ce444d9adfd29a1ac541d)，Copyright 2026 Chenyme and DEEIX AI，适用相同许可。发行包随附第三方声明。
