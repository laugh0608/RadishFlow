# 流程图建模与求解闭环

更新时间：2026-12-14

> 本文定义该专题的能力、开发范围与验收要求；具体迭代切片和优先级以 [当前状态](../status/current.md) 为准。

[基础编辑](studio-main-workflow.md#基础功能完善切片)的普通重连只提供无环候选。显式连接允许人工闭环，执行能力由已应用计划判断。动态与瞬态见[模拟平台规划](../architecture/simulation-platform.md)。

执行计划按真实依赖分块，已支持[限定范围的回流块](modeling/recycle-and-block-execution.md)。变量浏览树与画布分组不直接决定求解树。通用[递归分块与原子求解块](../architecture/simulation-platform.md#递归分块与原子求解块)和塔模型仍属后续规划。

## 用途

用途：定义受控流程图建模、单元参数、连接建议、readiness、Run Panel 和 solver 之间的开发边界。
读者：负责 `rf-model`、`rf-flowsheet`、`rf-unitops`、`rf-solver`、Studio 建模入口和运行门禁的开发者、用户、AI / Agent。
不包含：自由连线编辑器、任意端口选择器、自动布线系统、完整拖拽布局器、复杂回路收敛和动态模拟。

## 专题目标

- 普通空白项目在受控范围内搭建并运行小流程，而不是依赖固定 demo case gate。
- readiness 只拦截确定的建模输入缺失；结构性连接、拓扑、非法旧项目或求解阶段参数失败交给正式 Run Panel 诊断 / recovery。
- Rust Core 不引入 COM / CAPE-OPEN 语义，继续使用领域模型、单元、连接和 solver 边界表达能力。

## 子专题

本专题是流程图建模与求解的一级轨道。具体单元和建模对象由二级功能专题承载：

| 子专题 | 状态与验收来源 |
| --- | --- |
| Feed / 进料源 | [所属子专题](unitops/feed-source.md)；逐项状态在子专题或其附属切片文档维护 |
| Heater / Cooler 温压调节单元 | [所属子专题](unitops/heater-cooler.md)；逐项状态在子专题或其附属切片文档维护 |
| Flash Drum 闪蒸罐 | [所属子专题](unitops/flash-drum.md)；逐项状态在子专题或其附属切片文档维护 |
| Mixer 混合器 | [所属子专题](unitops/mixer.md)；逐项状态在子专题或其附属切片文档维护 |
| Valve 阀门 | [所属子专题](unitops/valve.md)；逐项状态在子专题或其附属切片文档维护 |
| Material Stream 物流股 | [所属子专题](modeling/material-stream.md)；逐项状态在子专题或其附属切片文档维护 |
| 模型目录、发现与运行实例 | [模型装配专题](modeling/model-catalog-and-runtime.md)；逐项状态在子专题或其附属切片文档维护 |
| 多策略求解与问题装配 | [多策略专题](modeling/solver-strategies-and-assembly.md)；逐项状态在子专题或其附属切片文档维护 |

后续涉及具体单元行为、参数、端口、结果或诊断时，应优先更新对应子专题；本文件只保留跨单元的建模 / 求解边界。

## 规划衔接与实施范围

2026-09-29 确认的 [QS0—QS4](modeling/solver-strategies-and-assembly.md#分阶段切片) 已按限定范围接入。工程模型保持同源，计算任务声明固定量、未知量和规格，运行装配拥有方程映射与数值工作区。切换策略重新检查能力和规格。下述 DS 设计规格求解可复用残差和诊断语义。

按 [MC0—MC3](modeling/model-catalog-and-runtime.md#分阶段切片) 分离模型定义、工程实例与运行实例。AF2a 已让 UI 和求解器共用 `rf-unitops::catalog`。创建单元后仍须检查计划能力。求解器负责拓扑、分块、迭代与结果汇总，固定温压回流支持每块一条显式撕裂边及多块串联。

2026-09-16 确认后续 [规格分析与建模辅助](modeling-assistance-and-specifications.md) 复用本专题的 readiness、连接诊断与正式命令。就绪、规格完整性、结构自由度和数值诊断分层，未分析不返回伪零自由度。[设备工程](equipment-design-and-rating.md) 只读引用与实际回写流程分别处理；影响出口 / 压降的采纳经正式重算，不能把一次单向回填视为收敛。

## 设计规格求解规划（尚未实现）

Studio 从求解器的实际执行顺序生成无回路稳态步骤记录。可在下一单元入口暂停、单步或继续，也可按一次手动运行的出口温度条件请求暂停。在停点正式应用新输入后，须按新输入重新运行。回流、EO 等方法按各自报告审阅，循环内部的观察与控制依各方法另行评审。[运行控制与条件监视](runtime-messages/run-control-and-watch-conditions.md)

2026-09-16 确认将从工程目标反推操作条件纳入稳态工程能力。此处的 Design Specification 是求解任务，区别于 [规格完整性检查](modeling-assistance-and-specifications.md)：检查判断条件是否足够 / 冲突，求解实际调整变量以达到目标。

任务由目标量及目标值、可调整输入、上下限、所选工况、固定条件、方法和容差组成。示例包括给定出口温度求公用工程流量、给定分离指标调整操作条件、在设备约束内研究处理能力。例子需对应真实模型；当前目标 T/P Heater 或演示 Flash 不代表这些反算已经可用。模型中必须释放相应规格，不能一面固定输入一面声明由求解器调整。

- 只允许调整明确可写且被选入任务的工程输入；目标输出仍只读，不能直接把结果改成目标值。
- 先验证目标与可调变量的依赖、单位 / 基准、规格独立性和上下限，再在冻结工况 / 输入副本上求解。试算不逐次写入活动文档或 Undo 历史。
- 首版可选一个可调变量与一个目标残差，使用适合模型的有界求根路径；存在回路时还需保证内层求解状态正确。数值方法随案例确认，不提前引入完整优化器。
- 返回实际目标残差、约束余量、迭代 / 内层失败信息和解的适用工况。用户显式采纳后经正式事务写入；源输入已变化时拒绝过期采纳。
- 一个可行解不等于最优或唯一解。多根须说明所采用的区间 / 初值或选择依据；在限定搜索范围未找到解、模型超域、数值失败、已证实规格冲突分别返回，不能将求解失败冒充无可行解证明。
- 最大处理量或最经济方案通常需要约束优化；不能凭一次目标求根或一次扫描直接宣称全局最大 / 最优。

| 切片 | 范围 | 退出标准 |
| --- | --- | --- |
| DS0 | 选定首个真实目标 / 可调变量、模型和独立基准 | 规格可释放、单位与边界清楚；与直接计算和检查任务区分 |
| DS1 | 有界单目标反算、诊断、候选采纳 | 已知解和边界工况一致；不可达 / 内层失败 / 多根选择可解释；试算不污染文档 |
| DS2 | 随设备和模型扩展多变量或约束优化 | 明确可行 / 局部最优 / 搜索失败语义；有独立基准及必要的敏感性检验 |

2026-10-31 已形成 [QS3 限定反算实现](modeling/equation-oriented-block.md)：固定温压 Mixer / Splitter 网络中释放一个分流比例、指定一个产品总摩尔流量，以条件线性消元和区间求根得到候选，再经显式正式事务采纳。D01—D08 核心、正式采纳及 GUI / CLI v6 已实现并完成本机验证；不代表多变量设计规格、优化或热 / 相平衡能力。

DS0 / DS1 在 P3 随模型能力进入，不等待完整 EO 或通用优化。验证覆盖已知反算、单位等价、边界 / 超域、无依赖目标、相关规格、内层失败、多根、源修订变化、采纳 / 撤销与保存重开。工况和来源复用 [工程基础](engineering-basis-and-cases.md)，结果诊断和输出复用结果专题；不在界面新增私有求解器。

### 工程规格的表达与诊断

MetCal 案例中的配比、产品指标和操作限值代表不同的工程意图。后续 DS0—DS2 评审先为每条关系确定用途、来源和作用对象，并按已有能力逐项接入。 [MetCal 工程工作流参考](../architecture/simulation-platform.md#metcal-工程工作流参考)

| 工程意图 | 规划落点 |
| --- | --- |
| 输入或依赖关系，例如辅料量按主料量的给定比例确定 | 记录引用字段、数量类型、单位 / 组成基准、适用工况和依据，明确哪些量给定、哪些量由模型计算。 |
| 等式目标，例如将产品摩尔分率调到给定水平 | 绑定目标及可调输入的稳定身份，先核对单位、自由度和可调范围，再试算并展示实际残差、候选与采纳依据。 |
| 校核限值，例如出口温度不得超过上限 | 先用已取得资格的结果报告限值、余量及控制工况；将限值用作求解约束时，另行声明未知量、可行域和数值验收。 |
| 优化目标，例如在明确限值内最大化产量 | 随 DS2 评审目标函数、可调量、约束与可行性证据，区分可行候选和经验证的最优性结论。 |

先复用 QS3 的类型化单变量反算和已有校核。关联多变量或自定义方程时，再评审表达与校验方式、依赖定位和失败语义。

### 由产品组成反求分流比例

双进料交叉回流混配工程要交付甲烷摩尔分率为 0.35 的产品 B。在 300 K、650000 Pa 下，进料 A 为 2 mol/s、甲烷占 0.8，进料 B 为 3 mol/s、甲烷占 0.2。保持 B 侧回流比例 β = 0.25，求 A 侧分流器送往 B 的比例 α，允许区间为 [0, 0.95]。Rust Core 可对这个固定温压、无反应工程执行组成反算。 [完整工程](../../examples/flowsheets/fixed-tp-cross-recycle-binary-hydrocarbon.rfproj.json) · [现有 QS3 规格](modeling/equation-oriented-block.md#规格反算主例-e2)

对正流量产品 B，逐组分消去循环流量可得其甲烷摩尔分率 `(0.6 + 1.6α) / (3 + 2α)`。它在允许区间内严格递增，唯一解为 α = 0.5，此时 B 为 24/7 mol/s，其中甲烷为 1.2 mol/s。Rust Core 将终端流股、生产者端口与组分绑定在一个目标中，由条件 LU 和二分求解单个释放参数。验收同时检查物料残差与产品摩尔分率绝对误差（≤ 1e-10 mol/mol），在实际生产者输出上复验。v4 保存与重开、共享执行、CLI v10 真实进程及 macOS Studio 实窗已通过代表验收。 [数值契约](modeling/equation-oriented-block.md#终端产品摩尔分率反算rust-core) · [Studio 操作](modeling/equation-oriented-block.md#产品组成反算-studio)

## 当前实现快照

已完成：

- 支持 `Feed -> Flash Drum`。
- 支持 `Feed -> Heater/Cooler/Valve -> Flash Drum`。
- 支持 `Feed + Feed -> Mixer -> Flash Drum`。
- 可[从空白工程搭建固定温压回流](../guides/author-small-cases.md#从空白工程搭建固定温压回流)，保存为 v4，重开后显式复算。
- Feed source stream T/P/F/z、composition 归一和必要单元参数进入 readiness。
- Canvas suggestion 可显式接受连接或创建 outlet stream。
- Unit Inspector 参数与单元显示名称提交走正式文档命令，并支持保存 / 重开 / rerun。
- 六类单元可经影响确认删除，保留流股和相邻绑定；删除与重命名有单次历史、Undo / Redo 和结果旧化回归。导航按当前对象身份校验；分层实窗证据见下文。

已知缺口：

- 受控连接恢复已满足当前 MVP，但不是自由连线编辑器。
- Cooler / Valve 有 focused 覆盖，但不新增同构 Home 作者入口。
- 通用多撕裂回路、塔器、动态模拟和复杂单元仍待后续评审。

## 用户路径

1. 在 Workbench 左侧 `模块` 放置受控单元。
2. 通过 Canvas suggestion 补齐 canonical material ports。
3. 在 Inspector / 模块设置提交 Feed source stream、composition 和单元参数。
4. 运行前 readiness 提示明确输入缺口。
5. 运行后 solver 生成当前 revision 的 `SolveSnapshot`。
6. 若结构、拓扑或求解阶段失败，Run Panel 诊断和 recovery action 指向具体 stream / unit / port。

## 范围

本专题纳入：

- 受控单元：Feed、Mixer、Heater / Cooler、Valve、Flash Drum。
- canonical material ports 和一股一源一汇校验。
- 建模 readiness 与 Run Panel 诊断的边界。
- Canvas suggestion、Inspector focus 和参数提交。
- 保存 / 重开 / rerun 的建模输入稳定性。

本专题不纳入：

- 自由连线、任意端口选择和自动布线。
- 完整拖拽布局编辑器；当前布局仍为 sidecar / GUI state。
- 完整 recycle 收敛、动态模拟、CFD。
- 复杂单元操作、严格塔器和完整物性数据库。
- CAPE-OPEN / COM 宿主语义。

## 设计边界

### 数据与状态

- `rf-model` 承载对象模型，不承载求解策略或 COM 语义。
- `rf-flowsheet` 承载 graph / port / connection 校验。
- `rf-unitops` 围绕 `MaterialStreamState` 和单元参数。
- `rf-solver` 按已应用计划装配和执行相应的稳态求解方法。
- Studio 只通过 document command 和 presentation 消费这些能力。

### 命令与接口

- 实际建模修改必须进入 `DocumentCommand` / command history；GUI 与统一变量写入共享输入事务，相同有效输入不新增历史或修订。
- 普通连接重建候选并校验端点，见 [B3-3](studio-main-workflow.md#b3-3受控创建连接与运行调用)。Studio 与 [CLI v4](../reference/headless-cli-v4-v6.md#qs1-c-cli-v42026-10-31已实现) 的显式连接允许闭环，拒绝覆盖占用端口。能提交连接不保证能求解。
- Canvas pending edit 在提交前不写项目语义。
- 连接 suggestion 的接受动作必须明确是连接流股还是创建流股。
- readiness 不扩成第二套 solver。

### UI 与交互

- 放置入口归左侧 `模块`。
- 对象树归左侧 `项目`。
- 选择语义和参数归右侧 Inspector / 模块设置。
- 运行反馈归 Run Panel、底部和诊断，不塞回 Canvas 私有状态。

## 分阶段切片

### B0 编辑能力复核（2026-09-13）

复核基线为 `15ac7b97`，平台为 macOS ARM64、Rust 1.96.0。真实窗口从 Home 的“新建项目”开始，未使用作者案例或预置流程；操作流水见 [W37 B0 记录](../devlogs/2026-09/2026-W37.md#2026-09-13-b0-基础能力复核)。下表状态只适用于写明的范围，测试通过不替代其他平台实窗验收。

| 能力与状态 | 代码 / 测试依据 | 本轮实窗结论与剩余边界 |
| --- | --- | --- |
| Feed、Flash 创建：已验证可用 | [Canvas 创建与六种单元矩阵](../../crates/rf-ui/src/tests/canvas.rs)、[空白项目 shell 测试](../../apps/radishflow-studio/src/studio_gui_shell/tests/canvas.rs) | Palette 进入放置态，点击画布提交；得到 `feed-1`、`flash-1`，端口和选择同步。Heater / Cooler / Valve / Mixer 创建矩阵测试通过，四种单元本轮实窗待验证 |
| 参数编辑：部分可用 | [Inspector 测试](../../crates/rf-ui/src/tests/inspector.rs)、上述空白项目测试 | Feed 温度 `-1 K` 草稿显示错误且无应用入口；修正为 `250 K` 后关联流股同步。Flash `200 K / 100000 Pa` 提交后进入求解。Feed F/z、其他单元参数有测试，本轮未逐字段实窗提交；不能称所有参数均已 GUI 验收 |
| 受控连接：已验证可用 | [连接应用](../../crates/rf-ui/src/state/actions.rs)、[重连端口规则](../../crates/rf-ui/src/state/reconnect.rs)、[恢复测试](../../crates/rf-ui/src/tests/recovery.rs) | 建议创建 Feed source stream，连接 Flash inlet，再创建 liquid / vapor 两出口。完整连接时重连禁用；无自由端口选择器，不能将受控建议等同任意连线 |
| 单端断开与唯一目标重连：已验证可用 | 上述恢复测试、[GUI 消费测试](../../apps/radishflow-studio/src/studio_gui_host/interaction_tests.rs) | 实窗断开目标端保留源端与 T/P/F/z，重连恢复同一流股和目标。源端与整股断开的后续实窗结果见[补充验收](#流股源端与整股断开2026-11-23) |
| 无效 / 歧义连接保护 | 恢复测试覆盖缺端无操作、无端整股断开无操作、歧义 source 和形成环的 sink 不提交 | B0 复核时逐项实窗拒绝路径待验。后续 macOS 证据见[重连保护](#重连保护2026-11-23) |
| 流股删除及关联清理：已验证可用 | `apply_delete_stream_and_disconnect_ports_mutation`、恢复与 GUI 消费测试 | 删除已连接 Feed 流股，两单元保留、两端绑定清除、流股从 3 条变 2 条、选择清空；一次 Undo 恢复同一流股与两端绑定，rerun 通过 |
| 单元删除 / 重命名：缺失 | [DocumentCommand](../../crates/rf-ui/src/commands.rs) 只有对应类型；`DeleteUnit` 仅被历史容器测试使用，`RenameUnit` 另见自动运行测试标签 | 未找到模型删除方法、领域动作或 Studio 用户命令消费；实窗单元操作只有聚焦和移动等，没有删除 / 重命名。历史中记录一个命令标签不证明该动作可执行 |
| Undo / Redo：部分可用 | [文档历史 driver](../../apps/radishflow-studio/src/document_history_driver.rs)、恢复测试 | 命令面板撤销 / 重做目标端断开及撤销流股删除通过；快捷键注入未观察到文档变化，焦点和原生键盘路径待专项验证，不据此判定快捷键实现缺陷 |
| 结果旧化与 rerun：已验证可用 | 空白项目 `blank_project_editing_inputs_invalidates_current_results_until_rerun` 与连接旧化测试 | 求解后断开即显示过期；Undo 恢复拓扑仍保持过期，重连不冒充新结果；删除撤销后 rerun 生成新快照并恢复当前。所有状态都来自文档 revision 与快照身份 |
| 流股导航反馈：部分可用 | [Canvas 导航与 presentation](../../apps/radishflow-studio/src/studio_gui_canvas_presentation/mod.rs) | Inspector 能选中并操作真实存在的 Feed 流股，但 Canvas 显示 `Canvas navigation anchor expired`；记录为反馈不一致，根因与其他流股范围待定位，不等同流股已丢失 |

保存 / 重开能力分层结果见 [生命周期 B0 复核](project-lifecycle-storage.md#b0-保存与重开复核2026-09-13)。本轮证据使用演示物性验证软件行为，流量有限、非负、组成归一及出口总摩尔流量一致；不作为真实物性精度或独立能量模型认证。

### 流股源端与整股断开（2026-11-23）

macOS Studio 已验证 Feed–Valve–Flash 中间流股的三个状态。断开源端保留 Flash 入口，唯一可用的 Valve 出口可重连到原流股。整股断开清空两端绑定，项目树仍可按原 ID 打开检查器，显示“未连接任何端口”和原工程规格。此时画布没有对应连线，重连按钮禁用。

一次撤销可恢复整股断开前的两个绑定，重做可再次断开。重连或撤销后需显式运行才会生成当前快照。保存重开后，两种断开状态均可诊断到具体缺失端口，恢复版复算后四股物流的结果与基准一致。 [W48 实窗记录](../devlogs/2026-11/2026-W48.md#2026-11-23-流股断开与唯一源端重连)

### 重连保护（2026-11-23）

11 月 23 日验收的一键重连要求流股缺失一端且恰有一个合法物料端口。已占用端口、同一单元的对端和会形成单元依赖回路的端口均不参与选择。当时多个合法候选会禁用一键重连。检查器和画布中的禁用按钮可悬停查看原因，命令面板只列出可执行的流股编辑操作。

macOS 实窗分别从缺源、缺目标两个方向验证了多候选、同设备自环、两设备回路和端口已占用，另验了整股无端点。九份工程在尝试重连后经原生面板另存，修订号、端口归属及流股输入均与各自基准一致。 [W48 实窗记录](../devlogs/2026-11/2026-W48.md#2026-11-23-流股重连保护)

### 缺一端的流股：选择重连端口（2026-11-24）

Studio 支持为缺一端的流股选择合法物料端口。工程给出流股 ID 和固定端，用户确认所选端口后补齐连接。普通重连保持无环，运行页人工建立回流仍使用显式连接。[现行画布约定](../architecture/canvas-interaction-contract.md) · [显式连接与计划就绪性](modeling/recycle-project-and-consumers.md#qs1-c04splitter-编辑显式连接与计划就绪性)

#### 双进料 Mixer 上的两个选择

以下两行分别从[原始示例](../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json)开始。在所列两处各断开一次后，从项目树选回已有流股 `stream-feed-a`。原进料 A、B 分别为 2 和 3 mol/s。

| 操作 | 工程给出的固定端 | 用户可选的缺失端 | 按原接线恢复 |
| --- | --- | --- | --- |
| 断开两股进料的**目标端**（两个 Mixer 入口） | 源端 `feed-a:outlet` | `mixer-1:inlet_a`、`mixer-1:inlet_b` | A 选 `inlet_a`，B 随后可一键接回唯一的 `inlet_b` |
| 断开两股进料的**源端**（两个 Feed 出口） | 目标端 `mixer-1:inlet_a` | `feed-a:outlet`、`feed-b:outlet` | A 选 `feed-a:outlet`，B 随后可一键接回唯一的 `feed-b:outlet` |

两行都允许用户有意选择第二项。每次确认只编辑所选流股。另一股即使只剩一个候选，也要由用户对它执行重连。名称相同的单元靠 ID 区分，同一单元的两个入口靠端口名区分。

#### 候选与提交规则

- 现有流股须恰有一个已绑定的物料端口。缺源端只列空闲物料出口，缺目标端只列空闲物料入口。两端须属于不同单元，补边后仍满足一源一汇，且不会形成单元依赖回路。判断依据是当前工程的完整拓扑。
- 零候选时说明缺少合法入口或出口，并按实际情况指出占用或成环原因。唯一候选沿用「重连流股」，由用户一次点击提交。多个候选显示「选择源端口…」或「选择目标端口…」。双端齐全、整股无端点和重复绑定分别提示当前状态或拓扑异常，均无可提交的选择。
- 展示与提交共用同一份领域候选规则。选项携带单元 ID、规范端口和方向，按单元 ID、端口名稳定排序。打开选择区时捕获工程、会话、输入修订、原流股 ID 及固定端；确认时按当前编辑资格、草稿与画布编辑状态重新校验，并核对固定端及所选候选。端口已占用、形成回路、修订已变或切换工程时，旧请求均不能写入。成功提交复用已有物料连接事务，一次递增修订、一次进入历史。工程持久化沿用已有端口绑定，CLI、FFI 和工程格式均沿用现有契约。[端口候选与重连](../../crates/rf-ui/src/state/reconnect.rs) · [工程编辑校验](../../apps/radishflow-studio/src/flow_actions/mod.rs) · [物料连接事务](../../crates/rf-ui/src/state/actions.rs)

#### Studio 局部交互

检查器和画布操作区按同一候选结果提供入口。任一入口都在所选流股的检查器内打开同一选择区。顶部显示流股名、ID 和固定端。列表每行显示单元名及完整的 `单元ID:端口`。初始无选中项，「确认重连」禁用。点选一行后显示完整的「源 → 目标」预览，只有明确确认才写工程。键盘可遍历候选和按钮，Escape 或「取消」放弃本次选择并回到入口。切换流股或工程则清除选择。窄区允许长 ID 换行，选中与拒绝状态均有文字或控件标记。

成功后继续选中原流股，显示实际两端。已有当前快照随编辑过期。若同一工程内提交被拒，显示原因并清除失效选择，用户可重新查看最新候选，即使只剩一项也需重新选择和确认。打开、选择、取消和拒绝本身都不改工程、历史或结果状态。只读工程只展示连接信息。

局部评审稿 v1 展示缺目标端待选、缺源端已选和端口被占用三个状态。每栏以 400 px 检查器为基准，采用 Studio 的 Inter / 思源黑体，正文字号 14 px。画板于 2026-11-24 确认。[可编辑画板](../architecture/designs/reviews/2026-11-24-stream-reconnect/boards.html) · [静态预览](../architecture/designs/reviews/2026-11-24-stream-reconnect/reconnect-zh.png)

#### 双进料 Mixer 验收结果

| 在 A 上选第二项并另存 | 重开后 A 的完整绑定 | 重开后另一股和空闲端口 |
| --- | --- | --- |
| 缺目标端，从检查器进入 | `feed-a:outlet → mixer-1:inlet_b` | B 只连 `feed-b:outlet`，`mixer-1:inlet_a` 空闲 |
| 缺源端，从画布进入 | `feed-b:outlet → mixer-1:inlet_a` | B 只连 `mixer-1:inlet_b`，`feed-a:outlet` 空闲 |

两份第二项工程均在撤销、重做后原生另存，修订号为 5。再撤销一次，A 选择原端口，B 一键接回唯一候选，两份完整工程修订号为 8。四份文件均经 macOS Studio 新进程重开，按 ID 核对两个 Feed 出口、两个 Mixer 入口及全工程流股规格。完整工程重开后显式复算，五股物流的温度、压力、摩尔流量、摩尔焓、组成及相态逐股复现基准。[W48 实窗记录](../devlogs/2026-11/2026-W48.md#2026-11-24-双进料-mixer-多候选重连)

自动回归覆盖两个方向的零、一、多个候选，检查重名对象、重复绑定、占用、自环及间接成环。确认操作会拒绝只读工程、待处理编辑、过期修订和同工程重开的旧请求。界面回归还核对取消时的辅助功能焦点，以及端口被另一股占用后刷新到唯一候选时的确认状态。[工程动作回归](../../apps/radishflow-studio/src/flow_actions/tests/reconnect.rs) · [界面回归](../../apps/radishflow-studio/src/studio_gui_shell/tests/canvas/stream_connections.rs)

#### 重连候选与画布端口联动

检查器和画布共用同一批候选。选择区打开时，菱形标出流股的固定端，空心圆标出可选端口。鼠标指向或键盘聚焦候选行时，对应端口出现外框。明确选中后，端口变为实心，虚线箭头从源端指向目标端。切换候选时替换预览。[ChemFlow 交互参考](../architecture/simulation-platform.md#chemflow-v191-交互参考)

标记按单元 ID、规范端口名和方向定位，复用设备图形的实际位置、端口槽位及视口变换。预览覆盖所选流股原先的断端提示。双进料布局中，Feed A 到 Mixer 的虚线绕过中间的 Feed B。浏览、预览和取消均保留工程修订、撤销历史及求解状态。确认使用原有重连事务。切换对象、工程输入失效或提交被拒时撤下预览。[画布实现](../../apps/radishflow-studio/src/studio_gui_shell/panels/canvas/reconnect.rs)

macOS Studio 已按上表复验两个方向。缺目标端用键盘选择第二项，缺源端用鼠标选择第二项，画布两端均与新进程重开的绑定一致。恢复原接线后，五股物流复算与各自基准一致。自动回归还核对悬停、候选替换、取消、端口重新被占用和平移后虚线与正式连线的端点。[界面回归](../../apps/radishflow-studio/src/studio_gui_shell/panels/canvas/reconnect/tests.rs) · [W48 实窗记录](../devlogs/2026-11/2026-W48.md#2026-11-24-重连候选与画布端口联动)

### Mixer 双入口旧名恢复与重连（2026-11-30）

两个 Mixer 入口都使用旧名称时，macOS Studio 运行报告 `invalid_port_signature`。按目录恢复后，`inlet_a` 和 `inlet_b` 留空，原流股及其 Feed 出口保留。取消候选预览保留 `r1`，再明确选择 A 的目标端口，B 便可接回唯一空闲入口。撤销两次只回退接线，重做后原生另存为 `r7`。

新进程重开后，检查器按原流股 ID 显示 `feed-a:outlet → mixer-1:inlet_a` 和 `feed-b:outlet → mixer-1:inlet_b`。显式复算的五股物流与健康工程导出逐行一致。两个入口互换也可能得到相同混合结果，因此验收分别核对端点和数值。 [W49 验收](../devlogs/2026-11/2026-W49.md#2026-11-30-mixer-双入口恢复验收)

Studio 自动回归将旧端口次序倒转，从运行失败恢复入口开始，经重连控件取消预览和确认接线。撤销、重做、保存及重新装载后复核完整流程图，再对照健康工程的五股运行结果。 [自动回归](../../apps/radishflow-studio/src/studio_gui_shell/tests/failure_recovery_lifecycle.rs)

### B1-1 单元删除与关联清理（2026-09-13）

具体缺口是误放单元后不能直接删除，也无法移除已有设备继续编辑。首刀补完整的单元删除事务，复用已验证的流股断开 / 删除、文档历史与状态投影。重命名、自由连线、快捷键和文件选择器分别收口，不一次扩成完整编辑器。

已确认并实现的范围与行为：

- 为六种现有单元提供统一“删除单元”动作，经现有 driver / document command 提交；项目树和画布选择共享同一入口与可用性。
- 删除前展示对象名称 / ID 和关联流股影响；确认后仅删除所选单元及其自身端口绑定，保留所有流股 ID、规格与其他单元上的绑定。孤立或缺源流股交由现有 readiness / Run Panel 说明，用户可显式删除流股，不自动级联删除相邻设备或流股。
- 单元删除或工程格式升级确认框打开期间，Studio 从辅助功能树隐藏后台工作区，仅向确认控件分派辅助功能请求。先前取得的后台运行按钮引用也受此限制。
- 一个成功删除对应一个 history entry 和一次 revision 推进；取消、对象已失效或校验失败不改变文档、历史、脏状态与当前结果。错误使用结构化领域上下文，不通过展示字符串驱动事务。
- 提交后清理已失效选择、Inspector 草稿及连接建议；旧结果保持过期且不可作为当前结果读取。画布不显示已删除单元，Undo 后对象、参数、连接和位置可恢复；布局继续属于 sidecar，不混入工程输入。
- 保存重开后删除结果不复活；历史沿用现有会话语义，不新增跨重开的撤销承诺。删除后重新创建对象时，不得错误继承旧对象的草稿、结果或布局。
- 继续使用 SI、稳定对象 ID 和正式命令事务，保留未来变量树 / 录制动作可复用语义；不引入脚本运行时、COM 自动化、求解树、动态模型、公共万能 API 或项目格式占位字段。

最小验收：

1. 从空白项目分别创建六种单元，删除未连接单元；取消不变，成功后计数 / 选择正确，Undo / Redo 可重复。
2. 在 `Feed -> Heater -> Flash` 删除中间 Heater；两关联流股保留原规格和外侧绑定，其他设备不变。缺源 / 缺输入能定位，不静默重接；Undo 一次恢复全部关联并可 rerun。
3. 删除 Feed、有多个 inlet 的 Mixer、双出口 Flash，逐项验证全部自身绑定的影响；测试 stale ID、重复点击、未提交草稿、删除后新建及历史分支截断。
4. 已求解项目执行删除 / Undo / Redo：过期结果不能重新标成当前；修复后 rerun 生成新身份并满足现有守恒 / 非有限输入回归。
5. 已保存项目和空白项目都覆盖删除后的保存重开，再覆盖 Undo 后保存重开；验证 ID、参数、端口、sidecar 与 rerun。底层测试必须使用真实临时文件，实窗必须记录平台及文件选择器路径。
6. 定向模型 / command / driver / shell 测试通过后执行 `check-repo`；真实窗口验收不以 mock picker 代替。macOS 原生 picker 已独立补齐，Windows / Linux 新增路径仍需分别验证。

项目所有者确认后已实现以上事务与 Studio 入口。`Flowsheet::remove_unit` 保留所有流股；AppState 通过 `DeleteUnit` 提交单次变更；确认绑定文档 ID、revision 和当前选择，失效或重复确认不提交。会话内保留已分配单元 ID，历史分支截断也不复用；已删除布局留在会话中供 Undo，写入 sidecar 时只保留当前单元。项目格式不变。

| 验证层 | 状态与证据 |
| --- | --- |
| 六类单元及事务边界 | 已验证可用：[rf-ui 删除测试](../../crates/rf-ui/src/tests/unit_deletion.rs) 与 [shell 删除测试](../../apps/radishflow-studio/src/studio_gui_shell/tests/unit_deletion.rs) 覆盖六类空白创建 / 删除、全部端口关联保留、取消 / 失效确认、草稿清理、历史分支、ID 和布局恢复 |
| 中间设备 GUI 删除闭环 | 已验证可用：macOS 普通空白 Feed–Heater–Flash，影响确认 / 取消、删除、Undo / Redo、旧化、保存删除版与恢复版、原生重开 / rerun；删除版报告 `solver.connection_validation.missing_upstream_source`，不静默补线 |
| 双入口 Mixer 删除与恢复 | macOS 已验证取消、确认、撤销、重做以及两份工程的原生另存 / 重开。确认框列出 Mixer 的三条端口绑定，删除版保留工程内五股物流的 ID、规格及其他单元的端口绑定。恢复版重开后复现原画布位置与混合结果。 [W48](../devlogs/2026-11/2026-W48.md#2026-11-23-mixer-删除与恢复) |
| 双出口 Flash Drum 删除与恢复 | macOS 已验证取消、确认、撤销、重做及两份工程的原生另存与重开。删除版保留六股物流及两只下游阀门的入口绑定。恢复版保留三个端口和画布位置，重跑后按原流股 ID 复现液、气出口流量、组成与相态。 [W48](../devlogs/2026-11/2026-W48.md#2026-11-23-flash-drum-删除与恢复) |
| 进料源 Feed 删除与恢复 | macOS 已验证取消、删除、撤销、重做及两份工程的原生另存与重开。删除版保留进料流股的温度、压力、流量、组成及 Cooler 入口绑定，运行时能定位缺源流股和端口。恢复版重现 Feed 的位置，四股物流按 ID 复算一致。 [W48](../devlogs/2026-11/2026-W48.md#2026-11-23-feed-删除与恢复) |
| 中间设备 Cooler 删除与恢复 | macOS 已验证取消、删除、撤销、重做及两份工程的原生另存与重开。删除版保留两侧流股和外侧端口，运行时定位到缺源的 Flash 入口。恢复版读回出口温压和画布位置，四股物流的复算结果与基准一致。 [W48](../devlogs/2026-11/2026-W48.md#2026-11-23-cooler-删除与恢复) |
| Valve 删除与恢复 | macOS 已验证取消、删除、撤销、重做及两份工程的原生另存与重开。删除版保留两侧流股和外侧端口，运行时能定位缺源的 Flash 入口。恢复版读回阀门出口压力，Valve 产出与 Flash 消费的同一流股在两个模块结果中读数一致。 [W48](../devlogs/2026-11/2026-W48.md#2026-11-23-valve-删除与恢复) |
| 原生持久化 | macOS 本轮主路径已验证，扩展边界见 [生命周期 B1](project-lifecycle-storage.md#b1-macos-原生项目文件选择器2026-09-13)；Windows / Linux 本轮待验证 |

B0 表保留当时基线：“删除缺失”由本节覆盖，“重命名缺失”由 B1-3 覆盖；导航误报与快捷键待验证结论分别由后续导航修复、焦点复核更新。

### B1-2 Canvas 导航反馈（2026-09-13）

已修复存在的单元 / 流股被误报 `Canvas navigation anchor expired`。根因有两处：同一帧前面的控件已更新选择，画布却仍用旧快照校验新导航；拓扑变化使布局序号改变，旧逻辑只比较锚点字符串，没有按对象身份重新解析。

- 画布几何绘制与导航校验共同读取当前 presentation；项目树、本帧早先的工具栏动作不再造成误报。
- 使用对象种类及 ID 在当前对象列表定位；同一对象的布局锚点变化时重新请求定位。普通非导航命令不清除有效导航状态，清空或改变选择不称为对象已消失。
- 真正删除流股后仍给出失效提示；Undo 恢复后清除旧警告，重新选择可再次定位。选择与反馈不写入工程输入，不改变求解、文件格式或已有布局策略。
- 定向测试覆盖旧帧绘制、普通空白 Feed–Heater–Flash 连接后的布局重排、清空选择、删除 / Undo；macOS 实窗验证项目树 Heater、流股定位、断开重连、直接点击画布 Feed、删除恢复与 rerun。当时的实窗验收覆盖 macOS 视口内目标。

2026-11-29 在同一份 Feed–Heater–Flash 工程中，从项目树依次定位近端 Feed、远端 Heater、长流股中点并返回 Feed。macOS 实窗核对了设备框和流股中点标记。自动定位保留已保存的手动视口，重开工程可恢复。 [W48 验收](../devlogs/2026-11/2026-W48.md#2026-11-29-画布远距离设备与流股定位)

同一远距离工程也覆盖画布直接点选。长斜流股的线身和标签均可打开流股检查器。点击两端之间的空白处可清除选择，在该处拖动可平移视口。 [指针与平移验收](../devlogs/2026-11/2026-W48.md#2026-11-29-长斜流股点选与空白平移)

### B1-3 单元重命名（2026-09-13）

已接通六类现有单元的 Inspector 名称编辑，复用草稿、应用与放弃入口，并以正式 `RenameUnit` 命令提交。名称沿用现有流股规则：拒绝空字符串与全空白，允许重名，完整保留非空白输入中的中文和空格；名称是显示属性，对象身份继续使用 ID。

- 有效改名只改变所选单元的 `name`，保留 ID、参数、端口、绑定、相邻对象、流股名称和布局。项目树、画布、Inspector 和命令面板从当前文档刷新显示。
- 一次提交对应一条历史和一次 revision；相同名称、无效输入、放弃草稿与失效对象不提交。Undo / Redo 使用既有文档历史；有效改名后结果旧化，Undo 不将旧快照重新当作当前结果，rerun 生成当前快照。
- 名称随项目保存，位置仍由 sidecar 保存；项目格式、依赖和会话历史持久化边界不变。不增加 ID 重命名、自动级联命名、自由连接或变量树 / 录制框架。

| 验证层 | 状态与证据 |
| --- | --- |
| 六类单元名称事务 | 已验证可用：[rf-ui 重命名测试](../../crates/rf-ui/src/tests/unit_rename.rs) 覆盖中文含空格、单次历史 / revision、Undo / Redo、空白 / 同名 / 取消 / 失效对象、允许重名 |
| 显示、连接与持久化 | 已验证可用：[shell 重命名测试](../../apps/radishflow-studio/src/studio_gui_shell/tests/unit_rename.rs) 覆盖已连接 Heater 的文档除名称外完全一致、树 / 画布 / Inspector 同步、结果旧化、真实临时文件保存重开、sidecar 和 rerun |
| Heater | macOS 实窗重开先前由普通空白创建的 Feed–Heater–Flash 项目，验证空白拒绝与放弃、中文改名、命令面板显示、撤销与重做、原生另存、跨进程重开和复算，并复核中文提示与三字段显示。[W37](../devlogs/2026-09/2026-W37.md#2026-09-13-b1-3-单元重命名) |
| 双入口 Mixer | macOS 已验证草稿、一次改名与撤销 / 重做、四处名称同步。两进一出仍绑定原流股，原生另存后在新进程读回原 ID 和位置，五股物流复算与基准一致。[W48](../devlogs/2026-11/2026-W48.md#2026-11-24-mixer-重命名) |
| 双出口 Flash Drum | macOS 已验证相同的草稿、名称显示、历史和保存重开路径。液、气两个端口分别保留原流股，重开后显式重跑，两个出口的流量、组成和相态均与各自基准一致。[W48](../devlogs/2026-11/2026-W48.md#2026-11-24-flash-drum-重命名) |
| Feed | macOS 已验收同名进料单元与流股的区分。改名单元后，流股仍名为 Feed，出口仍连接 Cooler。重开后源温压和位置均保留，四股物流复算一致。[W48](../devlogs/2026-11/2026-W48.md#2026-11-24-feed-重命名) |
| Cooler | macOS 已验证改名后的进出口仍连接原流股。新进程读回出口温压与手动位置，复算后冷却出口及其余三股物流均复现基准。[W48](../devlogs/2026-11/2026-W48.md#2026-11-24-cooler-重命名) |
| Valve | macOS 已验证改名后的阀前、阀后流股及出口设定压力。重开后按原 ID 找到阀门并复算，四股物流均与基准一致。[W48](../devlogs/2026-11/2026-W48.md#2026-11-24-valve-重命名) |
| 平台覆盖 | 至 2026-11-24，六类内建单元均已通过 macOS 重命名实窗验收。Windows / Linux 原生路径待验。 |

### 快捷键与文本焦点复核（2026-09-13）

在 B1-3 提交 `2c15af67` 上完成代码、定向测试与 macOS 实窗复核，复用由普通空白创建的 Feed–Heater–Flash 项目；未修改产品键位或焦点契约。下表保留当时事实；2026-09-28 首批数值字段改用会话历史与 Escape 取消，菜单 / IME 优先，见 [U2 交互及合成事件证据](units/input-drafts-and-interactions.md#i4-首批控件与验证范围)，新增路径实窗未验。

| 能力 | 状态与证据 |
| --- | --- |
| 文本草稿撤销 / 重做 | 已验证可用：名称与数值输入中 `⌘Z / ⇧⌘Z` 只改变草稿，项目名称 / 工程数值及当前求解快照保持；[路由](../../apps/radishflow-studio/src/studio_gui_shortcut_router.rs) 把历史键交给 TextInput，shell 焦点测试覆盖文本优先级 |
| 项目树 / 画布文档历史 | 已验证可用：两处 `⌘Z / ⌘Y` 撤销 / 重做名称提交，revision 每次加一、连接和位置保留，旧快照不恢复为当前；重开后无会话历史，面板正确禁用 Undo / Redo |
| Enter 与取消 | 已验证可用（现有语义）：有效名称与温度 Enter 提交，`-1 K` Enter 不提交；显式“丢弃”恢复文档值。名称 / 数值 Escape 退出文本焦点但保留草稿，不承诺按 Escape 丢弃编辑；命令面板 Escape 关闭面板 |
| 保存与重开 | 已验证可用：带 `350 K` 草稿另存为，真实文件仍为已提交 `345 K`；随后 Enter 提交 `350 K`、`⌘S` 保存，跨进程重开保留名称、参数、绑定、sidecar，rerun 收敛 |
| 平台键位展示 | 部分可用，已确认显示缺口：macOS 面板显示 `Ctrl+S / Ctrl+Z / Ctrl+Y`，实际使用 `⌘`。输入层把 egui command 映射到 registry Ctrl，展示层直接输出 Ctrl，未区分主修饰键与物理 Ctrl |
| macOS `⇧⌘Z` 文档重做 | 缺失：实窗无动作，registry 仅注册 Ctrl+Y；`⌘Y` 能重做，因此不登记为全部文档重做不可用 |
| 扩展路径 | 待验证：Windows / Linux 原生键盘、IME 候选确认与 Enter 同帧、长按重复事件、跨窗口焦点、对话框组合及其余单元逐项实窗；未测项不登记为缺陷 |

定向运行 `cargo test --locked -p radishflow-studio shortcut`（25 项）与 `focus_context`（4 项），共 29 项通过。未改产品代码，无需重复上一轮 1,142 项全仓基线；详细 revision 与临时文件证据进入周志。

### B1-4：平台快捷键展示与文档重做

2026-09-14 已实现并通过 macOS 实窗验收。上节 2026-09-13 的复核表保留当时事实，其中平台标签与 macOS 标准重做缺口由本节覆盖；Windows / Linux 原生窗口仍待验证。

[快捷键模型](../../apps/radishflow-studio/src/studio_gui_command_registry/shortcuts.rs) 显式区分 `Primary` 与物理 `Ctrl`，统一标签格式化。registry 为 macOS 选择 `Primary+Shift+Z` 主绑定及 `Primary+Y` 别名，两者指向同一个 `edit.redo`；其他平台保留 `Primary+Y`。输入收集使用按键事件自身的修饰键，保留额外 Control / Command，避免同帧松键改变组合或把 Command+Tab 误当 Ctrl+Tab，同一组合每帧最多派发一次。

新建、打开、覆盖、关闭及单元删除确认优先于文本和画布焦点，拦截文档快捷键。

- 保存、撤销、重做在 macOS 使用 `⌘S / ⌘Z / ⇧⌘Z`，兼容 `⌘Y`。Windows / Linux 沿用 Ctrl+S / Ctrl+Z / Ctrl+Y。仅调整现有绑定与展示。
- 文本框及数值会话各自处理 Undo / Redo。问题行等按钮获焦时可撤销和重做工程操作。弹出菜单和模态确认拦截工程历史。Escape 按 U2 取消首批数值编辑，名称等旧控件保持原语义。
- 自动化验收：平台绑定 / 标签一致；主修饰键和物理 Ctrl 不混淆，Ctrl+Tab 等原有动作不被重写；主键与兼容键各触发同一命令且只提交一次；文本、面板和对话框内不泄漏文档历史命令。
- 实窗验收：macOS 名称 / 数值文本撤销和文档重做使用同一常用组合，各自保持正确作用域；树和画布历史、旧化、保存重开一致，面板提示与实际键位一致。Windows / Linux 需分别补原生运行证据，未执行时明确保留待验证。
- 本轮证据：30 项快捷键定向测试通过；全仓 1,147 项测试和严格 clippy 通过。macOS 普通空白来源 Feed–Heater–Flash 验证文本历史、树 / 画布 `⌘Z / ⇧⌘Z / ⌘Y`、revision 单增、结果旧化、新建确认隔离、`⌘S` 保存与跨进程重开 rerun。命令面板显示 `⌘S / ⌘Z / ⇧⌘Z`。沙盒端口限制、实窗修订和文件证据见 [W38](../devlogs/2026-09/2026-W38.md#2026-09-14-b1-4-平台快捷键与-b2-首轮复核)。

| 阶段 | 目标 | 退出标准 |
| --- | --- | --- |
| M1 | 现有三类小流程冻结 | 三类路径 focused test、保存 / 重开 / rerun 和结果审阅均通过 |
| M2 | 建模缺口治理 | 覆盖选定案例的建模缺口，输入定位、连接与运行门禁行为有回归证据 |
| M3 | 连接能力评估 | 若要推进更自由的连接，先单独开“流程图连接编辑器”专题 |

## 验收标准

- 三类小流程均可从普通空白项目完成。
- readiness 能定位缺 package、缺项目组分、缺 Feed composition、缺 source stream 和必要单元参数。
- 结构性问题和求解阶段问题由 Run Panel 诊断处理。
- 保存 / 重开后建模输入不丢失。
- Rust Core 不出现 COM / CAPE-OPEN 语义倒灌。

## 验证计划

- focused test：三类小流程 happy path、参数缺失、composition 归一、保存 / 重开 / rerun、诊断定位。
- 仓库级：核心阶段执行 `./scripts/check-repo.sh`。
- 人工 smoke：只有新增用户可见建模入口或 connection 行为时执行。

## 接下来的事项

- [x] macOS [双进料同路径重开与会话隔离](unitops/mixer.md#同路径重开后的会话隔离)。
- [x] macOS 已验[逐股撤销与定位](unitops/mixer.md#双进料逐股撤销与定位)、[跨运行返回及移出后重选](unitops/mixer.md#双进料原失败移出与重选)和[选包补零](unitops/feed-source.md#显式选包与进料补零)。
- [x] macOS 已验[出口修复确认与撤销](unitops/feed-source.md#修复未绑定出口与工程撤销)、[补齐进料并重开复算](unitops/feed-source.md#补齐进料并复算)及[复算受阻后返回草稿和原端口](unitops/mixer.md#草稿阻止复算时返回编辑)。
- [x] macOS 与 CLI v4 已验 [Mixer 降压纠错](unitops/mixer.md#修正闪蒸降压后的出口压力冲突)、[撤销重做](unitops/mixer.md#撤销与重做压力修正)、[Q8 闪蒸后混合](unitops/mixer.md#闪蒸后混合)三步顺序、逐股消费、组分收支、[单相切换与两相恢复](unitops/mixer.md#切换单相并恢复两相)及逐档保存重开。零流出口仍接入 Mixer。[原循环拒绝](modeling/recycle-and-block-execution.md#验证矩阵)保持。
- [x] macOS [Q3 同股重复被拒后保留原工程与 Current](../devlogs/2026-12/2026-W50.md#2026-12-13-重复撕裂绑定与原工程保护)。空绑定和同块不同股仍可打开、纠正。已验[失效 ID 改绑](../guides/author-small-cases.md#改绑已不存在的撕裂流股)、撤销、重做、保存重开与复算。
- [x] macOS 已验[撕裂后仍有环](../guides/author-small-cases.md#恢复串联回流)、[块外撕裂](../guides/author-small-cases.md#纠正块外的撕裂绑定)、[同块两种绑定顺序](../guides/author-small-cases.md#纠正同块的多条撕裂绑定)、[撕裂方向](../guides/author-small-cases.md#修正块内的撕裂方向)和[缺失绑定](../guides/author-small-cases.md#恢复缺失的撕裂绑定)的诊断与恢复。
- [x] macOS 已验[显式回流初值](../guides/author-small-cases.md#对照回流初值草稿与实际运行)、[初值与尺度草稿](../guides/author-small-cases.md#修正回流初值与尺度草稿)、[零流](../guides/author-small-cases.md#核对零回流与零进料)、[高回流与预算](../guides/author-small-cases.md#核对高回流收敛与迭代预算)、[失败恢复](../guides/author-small-cases.md#区分全回流与高回流失败)及[断开后保存、重开与复接](../guides/author-small-cases.md#接回断开的撕裂流股)。[分项记录与 CLI v4 对照](../devlogs/2026-12/2026-W50.md#2026-12-12-日终复核)
- [x] macOS 已验[从空白工程搭建固定温压回流](../guides/author-small-cases.md#从空白工程搭建固定温压回流)，覆盖[显式连接](modeling/recycle-project-and-consumers.md#qs1-c04splitter-编辑显式连接与计划就绪性)、端口占用、创建产品与 v4 重开复算。[实窗与回归](../devlogs/2026-12/2026-W50.md#2026-12-12-从空白工程搭建固定温压回流)
- [x] 双进料 Mixer 已验[重连候选与画布端口联动](#重连候选与画布端口联动)。
- [ ] Windows / Linux 原生验证节点补验单元重命名输入、撤销 / 重做、原生另存、重开及复算。

## 状态记录

- 当前状态：Active
- 2026-11-23，六类内建单元通过 macOS 删除、撤销、重做和保存重开验收（B1-1）。远距离定位见 B1-2，重命名见 B1-3。Windows / Linux 实窗待验。
- B1-4 已通过 macOS 验收。结果输出见 [B2-1](results-review-diagnostics.md#b2-1轻量结果输出闭环)。
