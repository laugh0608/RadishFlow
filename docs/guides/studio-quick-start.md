---
maintenance: living
---

# Studio Quick Start

更新时间：2026-12-21

## 目的

供首次从源码启动 Studio 的读者找到工作台和第一个示例。打开后按[首次求解](run-first-flowsheet.md)运行。仓库示例用于演示和回归，运行成功不能证明工程精度，详见[模型与样例边界](../thermo/mvp-model.md)。

## 当前能做什么

可以打开已有工程、从空白项目建模或直接运行示例。首次建议选择内置的 Feed → Heater → Flash Drum，所需输入和连接已随工程保存。

## 当前明确还不是的东西

示例不覆盖完整的自由连线、批量报表或第三方 CAPE-OPEN 模型加载。历史便携包与当前源码的能力不同，旧包的运行步骤见 [v26.5.1-dev 发布记录](../releases/v26.5.1-dev.md#历史-staging-入口)。

## 启动方式

按[开发环境说明](../development/toolchain-and-validation.md)准备工具链，在仓库根目录执行以下命令。它会编译并打开桌面窗口，开发代理代跑须先获得当次授权。关闭最后一个窗口即可退出。

```sh
cargo run --locked -p radishflow-studio
```

macOS 开发态使用 `eframe/wgpu` 与 Metal。直接运行调试二进制时可能出现 `com.apple.linkd.autoShortcut`、App Intents、`[WindowTab] Cannot index window tabs due to missing main bundle identifier` 或 task name port right 日志。仅在窗口、功能和退出码正常时，将这些日志视作未打包开发态提示。

## 第一次建议体验什么

在首页「示例项目」双击 [Feed → Heater → Flash Drum](../../examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json)。若未列出，用「打开项目」选择该文件。确认「物性」显示「二元烃 Lite」，然后按[首次求解步骤](run-first-flowsheet.md#2-确认项目内容)检查连接、运行并另存副本。synthetic 与 PME 工程有各自的[验证用途](../../examples/flowsheets/README.md)。

## 启动首页

「开始」提供新建、打开和两个小案例入口。「示例项目」和「最近项目」均可单击选中、双击打开。「环境」显示客户端、服务端和设备信息，「消息」提示示例目录或物性包缓存等问题。macOS 和 Windows 支持原生工程文件选择器，Linux 暂未接入。

未保存的工程不加入最近列表。提示「未加入最近项目」时，路径无法完整写入偏好文件。普通保存仍沿用原路径，请用文件选择器重新选取或另存到 Unicode 可表示的路径。不同路径可能显示相同，返回已打开的文档请用标为「当前」的卡片或「返回工作区」。

切换工程前先应用或取消单位设置。若有待保存内容或未提交输入，核对提示再决定是否继续。取消或打开失败会保留原工程与输入。

## 工作台顶部导航

「主页」回到首页，「文件」负责打开与保存。「物性」选择包和组分，「流程图」查看模型，「流程运行」执行和排查，「流程结果」核对读数。「工具」提供命令面板，「设置」切换语言及显示单位。「设备」另有独立任务。

## 独立分离器初步尺寸

首页「新建独立分离器」或「设备 → 初步尺寸」无需流程或物性包，创建后模式固定。填位号、工况、物系、适用条件及十项输入，显式采用来源并说明覆盖理由。依次「应用输入」→「检查输入」→「计算尺寸」。来源变动须重新确认和计算。结果只给条件式工艺尺寸，不保证效率或机械合格。[输入与计算表](../topics/equipment/separator-sizing-and-rating.md#当前计算表导出契约2026-10-20)

## 已有几何与有限工况矩阵

「已有几何校核」共用内径、LLL → NLL 工作液层高度及来源。按操作温压下的实际体积流量填写工况，图纸无温压时不虚构，轴向段缺项保留未知。逐行应用、检查并按 F5 校核。复制行只带正式输入和绑定，切行保留草稿，最后一行不能删除。矩阵显示覆盖率和控制工况，超限仍是有效结果。矩阵导出保留各行状态，仅当前有效行含计算值。工程重开须重算。[矩阵规则](../topics/equipment/separator-sizing-and-rating.md#事务草稿与有限多工况) · [采纳尺寸为设计几何](../architecture/designs/studio-equipment-adoption-brief.md)

## 从空白项目开始

点「新建项目」后先选择物性包和项目组分，流程图入口才可用。放置、连接预览与参数提交见[建模指南](author-small-cases.md#建模输入前置项)。

## 选择输入与显示单位

「设置 → 项目显示单位…」应用后可随工程保存。「本视图显示单位…」仅覆盖当前检查器。「设为新工程默认」取已应用的项目选择。「本次输入」决定草稿的解释，例如 `1.4 bar` 提交为 `140000 Pa`。切换显示单位不改变草稿含义，后缀冲突需先修正。键盘操作与输入法限制见[单位输入](../topics/units/input-drafts-and-interactions.md)，保存范围见[单位设置](../topics/units/unit-sets-and-persistence.md)。

## 修改、撤销和保存

输入框失焦不会提交。Enter 应用有效数值，Escape 先关菜单、再取消编辑。输入法组合时可用「取消编辑」。文本焦点优先使用输入历史，显示单位使用呈现历史，设备有独立历史。工程撤销与重做可从「工具」执行，macOS 用 `⌘Z / ⇧⌘Z` 或 `⌘Y`，Windows / Linux 用 `Ctrl+Z / Ctrl+Y`。若需放弃输入，请先核对确认框，取消可保留草稿。

「文件 → 保存 / 另存为」保存已提交值和项目显示设置，草稿须单独处理。普通新工程可写 v2，设备输入或旧格式无法表示的显示单位至少需要 v3，Splitter、对象创建身份和关注清单等需要 v4。已有 v3 / v4 工程不降级，同为 v4 也可能需要确认新增能力。取消升级保留原件。[工程版本与能力兼容矩阵](../topics/project-lifecycle-storage.md#工程版本与能力兼容矩阵)

## 固定温压回流与物料方程

在「流程运行」应用计划，再按 F5。QS1 为固定温压分块回流，QS2 为仿射联立，QS3 为物料 EO 正向或单比例反算。这三种物料计划均不求解热量和相平衡方程。计划可独立撤销和重做。保存为 v4 后，重开须重新运行。QS0「物料衡算（独立任务）」单独计算，保留原流程结果。

[搭建固定温压回流](author-small-cases.md#从空白工程搭建固定温压回流)时，先确认源汇端口，再为每个循环块选择一股回流。若提示切开后仍有环，先核对[串联连接](author-small-cases.md#恢复串联回流)。

[EO 示例](../../examples/flowsheets/fixed-tp-material-eo-binary-hydrocarbon.rfproj.json)目标 1.5 mol/s，求得比例约 0.526315789474。只有显式采纳才改原输入；随后 Stale、反算计划保留且不自动运行。正向重算须移除释放量和目标、应用后再 F5。更多示例与边界见 [QS3](../topics/modeling/equation-oriented-block.md)。

## 变量浏览与无界面运行

「工具 → 变量浏览器」可查输入和结果，用[关注清单](review-solve-results.md#用关注清单复核关键变量)跟踪多项变量。无界面运行请按工程能力选择 [CLI 协议](../reference/headless-cli.md#版本与兼容边界)，命令行使用 SI。

## 单元参数与连接诊断

按[运行前必填输入](../reference/units-and-conventions.md#studio-运行前必填输入)核对已提交值。仅有模板值时，仍需提交必填参数。错连时在检查器断开一端再重连，回流用[显式连接](author-small-cases.md#接回断开的撕裂流股)。[普通流股的修复](author-small-cases.md#修复参数和连接)

## Canvas 布局与视口

拖动单元或在空白处拖拽平移，点击「适应内容」重新居中。布局和偏移单独保存，不进入工程撤销历史，也不影响求解。[布局保存与恢复](run-first-flowsheet.md#5-保存并重新打开)

## 启动后应该看到什么

打开工程后，顶部为项目与运行状态，左侧「模块」和「项目」提供放置入口和对象树，中间画布展示连接，右侧「检查器」「模块设置」「模块结果」随选择切换。底部「计算过程」显示本次运行，可从这里打开「运行日志」或核对[结果表](review-solve-results.md#底部结果表)。

## 流股检查器组成编辑

`Draft` 表示草稿，`Unnormalized` 表示已提交的分数和不为 1。显式归一后还须逐股核对所选包需要的组分，见[进料组成检查](author-small-cases.md#建模输入前置项)。

## 运行反馈和退出

开发态 stderr 中的 `[radishflow-studio]` 记录操作和求解。GUI 回调发生 panic 时查看错误页和 stderr。F5 未启动运行或求解失败时，先读[常见阻塞点](run-first-flowsheet.md#8-常见阻塞点)。F8 与恢复按钮执行同一动作，请先分清「定位问题」和「修复模型」。[诊断与恢复](../topics/results-review-diagnostics.md#b2-2运行失败诊断与恢复)

关窗或在 macOS 按 `⌘Q` 前，先处理单位设置和导出覆盖确认。关闭确认默认聚焦「取消关闭」，Esc 返回编辑。若输入变化、保存失败或仍有草稿，Studio 会保留窗口。重新打开文件后撤销历史不保留。[离开保护](../topics/project-lifecycle-storage.md#u2-离开保护与保存状态)

## 下一步应该读什么

[运行第一个示例](run-first-flowsheet.md) · [从空白工程建模](author-small-cases.md) · [审阅与导出结果](review-solve-results.md) · [当前开发状态](../status/current.md)
