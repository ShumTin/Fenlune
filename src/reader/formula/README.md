# 原生公式排版

Fenlune 在本机测量和绘制行内公式与公式块。阅读、即时预览和导出共用排版结果的结构，不需要浏览器、外部 TeX 程序或网络。

## 从 Markdown 到绘制指令

1. 阅读器按 Markdown 事件识别公式，保留源文范围。[语法检查](parse.rs)先限制输入长度和嵌套层数，再通过 Winc 的 `winc-preview` 解析数学语法。无法确认的语法保留原文。
2. [排版入口](typeset.rs)读取语法树，按子式的宽度、基线上方高度和下方深度排布。子式坐标相对父基线，向右、向下为正。数学轴和笔宽参考当前数学字体的减号墨迹。
3. [字形与间距](typeset/lettering.rs)处理字体、颜色、数学字母和相邻符号的间距。[上下标与复合结构](typeset/scripts.rs)给分数线、根号、上下限和重音留出净距。[矩阵与定界符](typeset/columns.rs)按实测列宽和行高放置单元格。
4. 排版结束时一次展开为文字和[矢量图形](typeset/curves.rs)。[屏幕渲染](../formula.rs)按当前缩放绘制，缓存会在字体系统变化时失效。[导出](export.rs)用相同的绘制指令生成透明位图，保留行内基线信息。

Markdown 原文始终由文稿保存。绘制指令、预览图和导出图片不会回写到源文件。

## 实现与验证

排版算法和图形路径由 Fenlune 独立实现。字体测量和绘制使用官方 CPUI 与 CPUI Render，语法解析使用 [Winc](https://github.com/DEEIX-AI/Winc)。依赖版本由 [Cargo.lock](../../../Cargo.lock) 锁定，Windows 包的第三方声明按实际依赖树生成。

数学轴、脚本层级和上下间距的概念可查阅 [MathML Core](https://www.w3.org/TR/mathml-core/) 和 [OpenType MATH](https://learn.microsoft.com/en-us/typography/opentype/spec/math)。当前排版通过字体度量和墨迹边界估算间距，只支持阅读器可解析的数学语法子集。

在仓库根目录运行 `cargo test --locked --bin fenlune -- formula math` 可检查公式识别、排版、导出、源码回显和缓存。
