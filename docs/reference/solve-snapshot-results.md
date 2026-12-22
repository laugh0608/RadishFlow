# Solve Snapshot Results Reference

更新时间：2026-12-19

## 目的

本文档说明 `rf-ui::FlowResultRecord` 及各方法载荷的稳定语义；`SolveSnapshot` 专指无回路载荷。下文 step 细则只适用于该载荷。

它回答的是：

- `SolveSnapshot.streams` 和 `StepSnapshot` 里的流股各自代表什么
- source stream、非 flash 中间流股、flash outlet、step 输入/输出的正式边界是什么
- `comparison`、`unit-centric` 和 `diagnostic action` 这些结果消费面分别依赖什么
- `Results` command section、palette、menu、command list 和 runtime action button 如何共享同一条定位语义
- `StudioGuiWindowModuleResultsModel` 如何从当前合格的 `FlowResultRecord` 派生选中单元结果
- 当前快照文本复制 / 导出如何重验来源
- 结果消费层不应该做哪些“二次组装”或私有状态分叉

它不是运行指南，也不展开 UI 操作步骤。

## 结果对象总览

当前与 Studio 结果审阅直接相关的主要对象是：

- `SolveSnapshot`
- `StreamStateSnapshot`
- `StepSnapshot`
- `BubbleDewWindowSnapshot`
- `PhaseStateSnapshot`

当前 `StepSnapshot` 至少包含：

- `index`
- `unit_id`
- `summary`
- `execution`
- `consumed_streams`
- `streams`

当前 Studio 结果消费面还会围绕同一份快照派生：

- stream-centric 结果视图
- unit-centric 结果视图
- `StudioGuiWindowModuleResultsModel`
- stream comparison
- diagnostic target / focus action
- `Results` command section 中的 stream / unit result navigation
- case-level review summary
- 当前快照文本 formatter，用于复制或导出 `.txt`

## 方法载荷与共同入口

`FlowResultRecord` 包含 Acyclic(SolveSnapshot)、Partitioned(PartitionedFlowSnapshot)、Simultaneous(SimultaneousFlowSnapshot)、EquationOriented(EquationFlowSnapshot)、Mixed(MixedFlowSnapshot) 和 SinglePhaseRecycle(SinglePhaseRecycleSnapshot)。共同 `FlowSnapshotHeader` 保存来源、ID、输入 revision、sequence、状态、诊断和生产者流股。`unit_result()` 返回真实消费／产出。无回路方法从 `StepSnapshot` 提取单元结果，有回路或分区方法按各自的最终单元复核提供结果。

TXT 的 `sequence` 只计已接收的成功快照。Studio 运行号来自运行记录，工程修订表示输入版本。路径摘要和 V2 流股图例按当前结果的 `FlowRunId` 查找运行号。若记录不可用，路径摘要显示输入修订，图例显示快照序号和修订。[回路复验](../devlogs/2026-12/2026-W50.md#2026-12-09-v2-流股图例运行号复验)

[同一窗口重开原文件](../devlogs/2026-12/2026-W51.md#2026-12-14-双进料同路径重开与会话隔离)后，运行号可继续递增，计算过程只列出本次工程会话的运行。重开前的 #4 和重开后复算的 #5 都可产生 r2、序号 1 的同名快照。复制与导出须校验当前会话的结果资格，旧操作即使快照 ID 相同也失效。

[Feed B 组成草稿](../topics/unitops/mixer.md#带组成草稿重开)未提交时，复算受阻，已提交输入的 Current 快照仍可复制和导出。取消打开或读取失败保留此资格，成功重开后须重新计算。若稳态计划草稿同时阻止运行与输出，须先处理计划草稿。[输出检查](../../apps/radishflow-studio/src/studio_gui_shell/result_export.rs)

「查看运行」选择审阅对象，不切换当前快照。原运行移出后须另选记录才能审阅步骤，导出仍按当前结果资格判定。[双进料复验](../devlogs/2026-12/2026-W50.md#2026-12-13-双进料原失败移出与重选)中，前两次失败，随后同一修订连续成功八次。审阅 #3 或 #10 时导出的均为 r2、序号 8 的快照。

固定压力单气相显热回流使用 `SinglePhaseRecycleSnapshot`。正式流股取闭合后实际生产值，单元复核提供实际消费与产出，`result` 保留撕裂试值和返回值、残差轨迹及能量证据。CLI v12 与 Studio 走同一结果资格链。 [显热回流契约](../topics/modeling/recycle-and-block-execution.md#固定压力单相显热回流)

QS1 的 `PartitionedFlowSnapshot` 按块保留撕裂绑定、初值策略、实际尺度及各次残差。界面从本次报告读取初值，按项目单位显示。零组分流量初值与显式初值分别标注。末次试值总流量为零时，显示本次求得的新鲜进料 ID 及试值组成。修改草稿不会重写这些读数。[初值与实际运行](../guides/author-small-cases.md#对照回流初值草稿与实际运行)

每完成一次迭代或独立复核，求解器在该块的同一条轨迹追加一个样本，更新末次完整求值的试值、返回值和逐组分残差。下一次求值中断时，已有样本保留在诊断中。最后一次预算内迭代达标仍须另做一次独立复核。只有整图成功才发布生产者流股。[执行与中断回归](../devlogs/2026-12/2026-W50.md#2026-12-12-固定温压高回流收敛与预算边界)

QS2 记录响应、耦合、LU / 条件 / 后向误差；QS3 记录变量 / 方程、规格 / 区间轨迹、条件系统与完整 Jacobian、原值 / 求得比例及实际 I/O。部分失败证据不能作为正式流股发布。方法边界分别见 [QS1-C](../topics/modeling/recycle-project-and-consumers.md)、[QS2-C](../topics/modeling/simultaneous-project-and-consumers.md)、[QS3](../topics/modeling/equation-oriented-block.md)。QS0 独立物料任务与设备结果不属于 FlowResultRecord。

QS4 的 M1、M2、M3 均使用 `MixedFlowSnapshot`，保留 Local / EO 分块、原身份的跨块边界、实际单元复核和全局分量衡算。M2 另带实际撕裂尺度、候选与独立复核的残差轨迹，以及最后一轮汇端消费的假设值和源端的实际返回值。闭合和全局分量衡算通过后，正式流股取复核轮的实际生产值。 [QS4 验收契约](../topics/modeling/mixed-partition-execution.md#m2首个跨块回流算例与验收)

M3 的复核报告按实际 A→B 运行顺序记录各区入口、尺度、候选与独立复核轨迹、最后实际消费与返回值及区域衡算。A 区通过后才传递实际产出供 B 使用。两区及全局通过后，正式生产流股才一并发布。失败时，已取得的区域证据归本次诊断。Studio 与 CLI v15 均从 `Missing` 打开工程，显式运行并接收合格结果后才显示 `Current`。 [M3 结果契约](../topics/modeling/mixed-serial-recycle.md#查询和结果资格) · [Studio 验收](../topics/modeling/mixed-serial-recycle.md#studio-工作台接入评审)

预算耗尽或复核失败时，当次块进度、试值和已有残差只供失败诊断。取消先受理时拒收迟到载荷，沿用原结果资格。Studio 从 `FlowResultView` 的 Current 显示合格数值，CLI v9 在同一显式运行请求中投影 `execution_kind: mixed_recycle` 及实际物性包来源。重开工程从 Missing 开始。 [M2 CLI 结果投影](../topics/modeling/mixed-partition-execution.md#m2-cli-首片评审)

## `SolveSnapshot` 的稳定语义

`SolveSnapshot` 表示“某个文档修订号上的一次不可变求解结果”。

它是无回路方法的结果载荷，不是独立物理基准；`Converged`、相区、H 和泡露点窗口的含义受当前物性与单元近似约束。统一解释见 [热力学模型](../thermo/mvp-model.md)。

当前稳定边界：

- `streams` 表示这次求解后已物化的全局流股结果集合
- `steps` 表示按执行顺序记录的单元求解步骤
- consumer 应把它当成正式结果真相源，而不是中间缓存

当前允许存在的 selector state 只应承担“决定看哪一块结果面”的职责，例如：

- `selected_stream_id`
- `comparison_stream_id`
- `selected_unit_id`

这些状态不应被用来缓存第二份结果，也不应驱动第二次热力学判断。

## 当前资格、来源与动作守卫

`FlowResultRecord` 的数值不可变，但能否作为当前结果由 `WorkspaceState::flow_result()` 决定；文档 ID、revision、snapshot ID 或 sequence 相等都不能单独证明同属一次会话。`FlowResultView` 区分 Current、Stale、Missing、Failed，输入或计划 A→B→A、重开及重算都不能仅凭相同内容恢复旧资格；仅 Current 提供正式数值；Failed 携带该次诊断及来源，不能回退到上次成功值。未记录资格的旧快照明确视为不可用。

启动重算、请求取消和回收任务时，上一次已接收结果的资格仍取决于正式输入和计划。显热回流在独立复核入口取消后，日志将取消回执归入该次运行。输入与计划未变时仍可导出原快照；改过分流比后旧快照保持 Stale，须显式重跑成功才能导出新表。[三次运行的日志与快照对照](../devlogs/2026-11/2026-W49.md#2026-12-05-af3-显热回流独立复核实窗取消)

`FlowResultOrigin` 按本次运行保存输入和计划的资格。Studio 和 CLI 从同一回执读取来源，`plan.method` 对应提交时冻结的方法。对于有执行身份的回执，可按 `solver_implementation` 复核运行停在哪里。

| 回执值 | 含义 |
| --- | --- |
| 带版本的求解器名 | 已调用该实现。求解器返回失败时仍可核对方法和诊断。 |
| `not-invoked` | 已知运行在调用求解器前停止。如果物性包已加载且有记录，仍能查看其版本与指纹。 |
| `unrecorded` | 工作线程的终态载荷缺失或与冻结计划不符。回执保留运行身份、计划和诊断，求解器与包来源均无法核实。 |

没有执行记录时，CLI 的 `origin.execution` 为 `null`。例如同步缓存完整性检查失败，由应用命令记录启动诊断。Studio 的来源详情也会提示未记录。

跨帧结果动作和待写输出携带 `FlowResultGuard`，激活 / 写入时重新查询当前工作区；定位还检查目标存在。设备使用独立 `EquipmentResultGuard` 和原计算 / 矩阵输出捕获机制，按相关工况资格重验，不用流程 revision 作为设备全局锁。RunId / CalculationId 不透明且不持久化，技术详情 / 文本只说明身份已记录、会话内使用，不输出内存地址或可恢复令牌。

固定温压分块求解因物料衡算被拒绝时，已接收的 `Failed` 回执保留单元、回流区或整图在判定处的实测读数。Studio 显示该次失败的诊断，CLI v16 经 `diagnostic_evidence.material_balance` 返回同一证据。 [字段与结果资格](headless-cli.md#v16-分块物料衡算失败回执)

H3 流程关联复核从同一次无回路 `Current` 读取冷热侧入口，复核结果及其守卫归应用层会话。保存的流股引用在新会话中从 `Missing` 起步，须重新取得流程结果及校核。显式解除并保存后，独立工况从文件读取六个 SI 入口值，原快照来源只在解除确认页展示。 [H3 解除关联](../topics/equipment/heat-exchanger-design-and-rating.md#h3-解除关联转为独立工况)

### 无界面资格判定

[工作区](../../crates/rf-ui/src/result_query.rs)提供当前输入与计划身份、借用的历史和失败记录，以及具体求解方法与配置的匹配检查。[求解会话查询](../../crates/rf-app/src/result_query.rs)不复制数值载荷，不读当前选包来补写旧来源。手工快照可以有本地输入身份，但没有执行记录。仅撤销待处理回执不会改变已接收结果的输入身份。

| 情况 | 允许读取的内容 |
| --- | --- |
| 按快照 ID 逆序找到最新记录，观测修订、正式输入、计划代次、方法与文档修订都相符 | `Current` 借出快照、摘要和来源。单凭历史查找命中不能授权输出 |
| 同会话的计划已换代或输入失效 | `Stale` 保留原来源，计划换代优先报 `PlanChanged`，其余报 `InputChanged`。手动重跑请求不改变旧来源 |
| 其他会话、当前记录缺少来源或没有可用记录 | `Missing` 不给出数值或诊断。已失效的无来源历史记录只能报 `Stale(UnqualifiedSnapshot)`，不补认身份 |
| 失败来源属于当前输入和计划，诊断修订匹配且摘要与已接收记录一致 | `Failed` 只给出本次诊断与来源。摘要冲突时不采用旧成功记录 |

**迟到回执与过期结果回答不同的问题。** 在同一会话内，若正式输入和计划代次都已改变，[接收旧回执](../../crates/rf-app/src/flow_run.rs)先发现输入身份或修订失效，首次拒收为 `InputChanged`，重投为 `AlreadySettled`。查询此前已发布的成功快照时，计划代次不符优先返回 `Stale(PlanChanged)`。只改输入才返回 `Stale(InputChanged)`。CLI v4 的 [`reason`](headless-cli-v4-v6.md#计划修订与过期来源)描述查询时的过期原因。

运行面板、Studio 控制状态与 CLI 从合格结果读取摘要，求解状态和日志分别保留。画布诊断与快捷命令只借用当前快照。CLI v1、v2 通过工作区变量查询读取当前值。历史查看不改变当前资格。见[无界面边界测试](../../crates/rf-app/tests/result_query.rs)、[面板回归](../../crates/rf-ui/src/tests/run_panel.rs)、[重开拒收](../../apps/radishflow-studio/src/solver_bridge/execution_tests.rs)与[双进料跨入口对照](../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed.rs)。

### 结果动作重验

[无界面守卫](../../crates/rf-app/src/result_guard.rs)只保存重验所需的身份与摘要。创建守卫不赋予输出资格。动作执行时，[Studio](../../apps/radishflow-studio/src/result_review.rs)从当前工作区重新查询，逐项核对。

| 捕获时的结果 | 执行时的条件 |
| --- | --- |
| `Current` | 仍为当前结果，来源、快照 ID、序号和载荷类型均相同。具体方法由工作区核对，载荷类型只在进程内比较 |
| `Failed` | 仍为同一次失败，来源和诊断摘要均匹配。修复还要复核恢复动作与输入确认，失败不能用于导出数值 |
| `Stale`、`Missing` 或缺少来源 | 不生成可用守卫。需要守卫的命令缺少身份时拒绝执行 |

正式运行由回执记录执行身份。本地手工快照与未取得运行身份的失败，每次发布都有独立标识，克隆保留原标识。重新发布同号快照或相同错误会使旧动作失效。该标识不写入工程，也不补造执行证据。只请求复算或浏览旧运行不替换已接收结果。

[诊断定位](../../apps/radishflow-studio/src/studio_gui_window_model/result_navigation.rs)另查目标是否存在。[复制与导出](../../apps/radishflow-studio/src/studio_gui_shell/result_export.rs)另查计划草稿和输出目标，覆盖确认后写盘前再验一次。设备结果和历史步骤继续按各自身份处理。见[无界面回归](../../crates/rf-app/tests/result_query.rs)、[按下后重开或重算](../../apps/radishflow-studio/src/studio_gui_shell/tests/result_export/buttons.rs)和[历史移出与重选](../../apps/radishflow-studio/src/studio_gui_shell/tests/modeling_problems/dual_feed/trace_return.rs)。

[分块回流的撤销与重做](../topics/variable-browser/stable-references.md#分块回流失败后的撤销与重做)覆盖两种历史。全停失败后，首次成功回放输入就撤下当前失败证据。存在早先的成功快照时只能查到过期来源，否则为 `Missing`。重做恢复相同输入也须重新运行。旧失败可留在运行历史中供查阅。

[同修订分支](../topics/variable-browser/stable-references.md#分块回流的同修订分支)可以生成同名、同序号的快照。各分支只接受自身正式输入的运行回执。撤销后即使各分支的输入值重新一致，过期字段范围也取决于各自上次成功的快照。

[计划代次对照](../topics/variable-browser/stable-references.md#分块回流的计划代次)进一步固定输入和数值。两份 r4、序号 4 的结果可以分别来自恢复后的原计划和上限 48 的计划。执行复制、写入 TXT 或确认覆盖时均复核原动作所指的运行。计划撤销再重做，即使配置摘要恢复，旧动作仍然失效。

## `StreamStateSnapshot` 的稳定语义

单条 `StreamStateSnapshot` 当前稳定包含：

- `stream_id`
- `label`
- `temperature_k`
- `pressure_pa`
- `total_molar_flow_mol_s`
- `overall_mole_fractions`
- `phases`
- `bubble_dew_window`

其中：

- `phases` 表示当前已物化的相结果
- `bubble_dew_window` 表示当前 overall composition 在给定 `T / P` 下的平衡边界窗口

如果 `bubble_dew_window` 缺席，consumer 应按“当前没有窗口 DTO”处理，而不是猜测默认边界。

## `StepSnapshot` 的稳定语义

当前 step 级结果要分成两类看：

- `consumed_streams`：该单元实际消费的输入流股快照
- `streams`：该单元实际产出的输出流股快照

它们都应由 solver step 直接物化。  
当前 workspace run path、Studio window-model、Result Inspector 和 Module Results 都应继续只读消费这两组结构化 DTO。Module Settings 可以展示与选中单元相关的诊断目标，但不应重建 step 输入/输出结果，也不应把 latest-result 内容混入参数设置面。

当前不应做的事：

- 不按 stream id 从全局 `SolveSnapshot.streams` 反查并重建 step 输入
- 不按 stream id 从全局 `SolveSnapshot.streams` 反查并重建 step 输出
- 不在 UI / shell 中为 step stream 合成 placeholder 结果

## 四类常见流股的正式边界

### 1. Source stream

source stream 当前不是“只有文档态输入，没有结果态”的对象。  
在 solved path 上，它应能按正式数值链路物化：

- `T / P / F / z`
- 已物化的相结果
- `overall` phase 上的 `H`（若已物化）
- `bubble_dew_window`（若已物化）

当 source stream 被 first consumer 消费时，consumer step 的对应输入流股应继续保持同一份 DTO 语义。

### 2. 非 flash 中间流股

`Heater`、`Cooler`、`Valve`、`Mixer` 的 flowing outlet 当前都属于正式结果对象，而不是给 downstream flash 准备的临时桥接值。

当前这类流股应继续沿同一条正式链路透传：

- upstream unit output
- `SolveSnapshot.streams`
- downstream step `consumed_streams`
- Studio consumer

这几处不应各自维护第二套 `H / phase_region / bubble_dew_window` 口径。

当前 official demo case 与空白作者路径都应按这条链路核对 `Heater -> Flash`、`Mixer -> Flash`、`Cooler -> Flash` 和 `Valve -> Flash`：上游单元产出的中间流股、全局 stream 结果和 flash step 消费的输入流股必须保持同一份数值语义。

### 3. Flash outlet

`Flash Drum` outlet 需要区分 flowing outlet 和零流量对侧 outlet。

flowing outlet：

- 可带 phase rows
- 可带 `H`
- 可带 `bubble_dew_window`

零流量对侧 outlet：

- 当前允许 `bubble_dew_window` 缺席
- 当前允许 phase rows 缺席
- 当前允许 `H` 缺席

consumer 不应为了“显示完整”而补造这些缺席字段。

固定 K TP 按实际相状态生成出口。主相的分率摘要可能舍入为 `1.0`。判断出口是否有相，用 `phases` 与实际摩尔流量，并在显示时保留非零微量。已验证的精确泡露点可以有 `two_phase` 窗口，同时对侧为零流量且无相、焓和泡露点窗口。[TP 返回约定](../thermo/mvp-model.md#固定-k-tp-求解与返回约定)

### 4. Step 输入/输出流股

step 输入/输出当前的职责是表达“这一步执行时实际看到的流股快照”，不是全局 stream map 的另一种索引视图。

因此：

- 若上游 output 与下游 consumed 指向同一股流，它们应保持同一份结果语义
- step DTO 的作用是锁定这个一致性，不是给 consumer 再做一轮拼装

## comparison / unit-centric / diagnostic action 的稳定语义

### comparison

当前 comparison 的正式边界是：

- 只比较当前同一份 `SolveSnapshot` 内已经存在的两股 `StreamStateSnapshot`
- 同次工作区读取提供流股名、ID 与物料端口身份；仅在当前结果来源与修订吻合时并排展示源设备／出口、目标设备／入口
- 数值来自已有 summary / composition / phase rows，按项目单位展示；差值为对比股减基准股。任一侧缺值则差值显示 `-`，真实零值带单位显示
- 只暴露定位到这两股流的 focus action

因此 comparison 不应：

- 触发重新求解
- 为缺失字段补造默认值
- 引入跨快照或跨运行的隐式结果混合

### unit-centric

unit-centric 视图当前只是在同一份快照里按单元重新组织结果面。  
它应继续只读消费：

- 最新 unit result
- related steps
- related diagnostics
- consumed / produced stream results

它不应自己再从全局 stream map 组一套“更完整的单元结果”。

### Module Results

`StudioGuiWindowModuleResultsModel` 是 Studio window-model 针对当前选中单元派生的 unit-centric presentation。它只读取 `WorkspaceState::flow_result()` 判定为 Current 的 `FlowResultRecord`，并围绕 selected unit 暴露：

- `selected_unit_result`
- consumed / produced stream chip
- related steps
- related diagnostics
- diagnostic actions

当前状态语义：

- `NoUnitSelected`：没有选中单元，不展示模块结果。
- `NoCurrentResult`：当前工作区查询无 Current 结果，提示按当前资格检查或重跑；不能仅比较 revision。
- `Stale`：当前查询判定已有快照失效；展示 stale notice，不渲染旧 selected unit result、stream chip、related steps 或 diagnostic actions。
- `NoUnitResult`：当前载荷中没有该单元的实际结果，可展示 related steps / diagnostics，但不补造 unit result。
- `Current`：当前载荷中存在该单元结果，正常展示 selected unit result 和关联对象。

这层 DTO 不承担完整报表、跨快照历史、重新求解或结果补算职责。若 Module Results 与 Result Inspector / 底部结果表对同一单元的 consumed / produced stream 表达不一致，应优先按消费层 bug 排查，而不是让 Module Results 自行拼装另一套结果。

### case-level review summary

case-level `review_summary` 是 Studio window-model 从同一份 Current `FlowResultRecord` 派生的审阅摘要，用于让用户先按流程链路确认“哪些结果对象应该被看见”。

当前分组语义：

- `source_stream_results`：source unit 产出、且被下游单元消费的流股，例如 Feed outlet。
- `intermediate_stream_results`：既由上游单元产出、又被下游单元消费的非 source 流股，例如 heater / cooler / valve / mixer outlet。
- `terminal_stream_results`：由单元产出、但不再被下游单元消费的终端产品流股，例如 Flash Drum liquid / vapor outlet。
- `unit_results`：每个单元的真实执行位置（顺序 step、依赖块或 EO verification）、状态、摘要及消费 / 产出流股；底部结果表的单元区应消费这层摘要，而不是在 shell 内另扫一遍 steps。
- `diagnostic_count`：当前快照中的诊断条目数量。

这层摘要不改变 `SolveSnapshot.streams`、`StepSnapshot.consumed_streams` 或 `StepSnapshot.streams` 的正式语义，也不承担结果推导、重新计算或报表模板职责。若某个流股在 `Review` 分组和 step 明细中表现不一致，应优先按消费层 bug 排查，而不是让 `Review` 自行补造结果。

底部结果表的定位行为也必须复用正式 focus command：点击 stream 行应派发 `inspector.focus_stream:*` 并进入右侧 `检查器`，点击 unit 行应派发 `inspector.focus_unit:*` 并进入右侧 `模块结果`，底部仍停留在 `结果表`。这保证底部结果表、Canvas 当前选择、右侧 `画布选择` 和 Inspector / Module Results 消费同一条定位语义。

选中流股时，检查器首屏同时列出工程中已提交的温度、压力、摩尔流量（SI）及该流股的求解状态。只有当前快照包含同一流股 ID 时才按检查器显示单位列出求解值。尚无结果、结果过期、求解失败或当前快照缺少该流股时，检查器保留工程输入并提示相应原因。 [流股检查器](../topics/modeling/material-stream.md#当前实现快照)

### diagnostic target / focus action

项目树和结果页共用 `inspector.focus_stream:*` 与 `inspector.focus_unit:*` 按 ID 定位工程对象。项目树以当前工程对象为准，结果页的定位动作还须核对其来源快照和目标。 [画布导航契约](../architecture/canvas-interaction-contract.md)

它们通常来自：

- stream comparison 的 `Inspect`
- unit-centric 视图的输入/输出流股 action
- `DiagnosticTargets`
- `Module Settings` / `Module Results` / `Result Inspector` / step 列表中的相关 action
- 底部结果表中的 stream / unit 行定位
- `Results` command section、command palette、menu 和 command list 中的 result navigation

稳定边界：

- action target 应从当前方法载荷、related steps 或 related diagnostics 派生；捕获的结果动作须先重验守卫和目标，再走正式 focus command，失效不能静默定位同 ID 的新对象
- `Results` command section 只能把当前载荷内已有的 stream / unit target 暴露为 `inspector.focus_stream:*` / `inspector.focus_unit:*`
- palette、menu、command list、runtime action button 与底部结果表都应继续走 host `dispatch_ui_command`，不为各自入口复制一套 target 解析
- 顶部 `结果工具栏` 可以扫读 focus command 是否可用，但不应把当前 snapshot 的所有 stream / unit focus command 直接展开成一排长按钮；具体对象定位应由结果表、右侧相关 action、项目树或命令面板承担
- `DiagnosticTargets` section 只汇总这组已存在 target，不另造 shell 私有状态机
- runtime 最终渲染面的 `Inspect` 标签和 `source | target | summary` 文本只负责展示这组 action，不重写其语义

当前稳定诊断口径：

- 三单元及以上回路触发通用 `solver.topological_ordering` 时，相关单元包含受阻的下游单元，相关流股及入口只引用回路内部连接。Studio 使用端口身份生成只定位的动作。[定位契约与待验路径](../topics/results-review-diagnostics.md#b2-2运行失败诊断与恢复)
- Feed 步骤的组成校验失败可报告 `solver.step.execution`。只有结构化上下文明确标记一股组成且诊断关联该股时，`rf-ui` 才保存 `FlowFailureRecord.composition_stream`。当前失败和目标仍有效时，通用执行输入检查可定位该股组成。已有端口目标和修复动作保持原语义。[定位规则](../topics/runtime-messages/diagnostic-workbench-and-navigation.md#组成错误的定位)
- `solver.step.stream_input` 表示下游单元消费的输入流股缺少可用规格。例如已连接流股没有可消费的分数，优先定位相关流股与入口端口。
- `solver.step.parameter` 表示已进入项目文档的单元参数不满足当前单元约束，例如 pressure / temperature 不是正有限值，或 outlet pressure 高于已连接 inlet pressure。target 应携带 unit / port / stream context，修复入口是 Unit Inspector 的参数字段。
- `flash.phase_fraction_indeterminate` 表示所有正含量组分的 K 恰为 1，相分率无唯一解。`flash.phase_fraction_uncertain` 表示数值计算无法认证端点符号或将可信括区缩至目标精度。序贯运行保留原诊断码，附上实际失败单元与相关流股。Studio 的计算过程显示失败诊断，当前结果资格按本次运行与输入修订判定。[Studio 实窗回执](../devlogs/2026-12/2026-W50.md#2026-12-07-p3-固定-k-tp-的-studio-结果与诊断)

UI / shell 不应通过解析错误文本反推出这些分类；分类、summary 和 target 应来自结构化 diagnostic DTO。

### text copy / export

当前快照复制和文本导出只消费同一份 Current `FlowResultRecord`，并把已物化的流股摘要、case-level review summary、单元结果、求解步骤和诊断格式化为纯文本。

结果 DTO 数值始终为 SI。常规数量按 U3 生成 6 位有效数字文本；方法证据保留各自科学计数法与精度，不能把文本当成无损 SI 协议；缺失和转换错误分开表示，温差不使用绝对温度偏移。`light_text_export()` 返回结构化错误或完整文本，转换失败不会生成带错误占位的成功产物。

文本头包含 `snapshot_id`、`sequence`、`document_revision`、状态与摘要，以及 `display_units`、`number_format`。结果页和 Runtime 共用输出操作。复制、TXT 和回流 CSV 按钮绑定界面上显示的 `FlowResultGuard`。按住期间收到新快照，或重开工程后遇到相同快照编号，旧点击均失效。 [快照更换回归与实窗验收](../devlogs/2026-12/2026-W50.md#2026-12-10-af5-流程快照更换期间的复制与导出)

复制或选路前捕获工程身份、快照、项目单位及输出内容。TXT 采用发起时的项目单位，回流 CSV 使用 SI。检查器的临时单位覆盖及等待期间的单位变更均不改写已捕获文本。文件写入前再次核对当前工作区、执行身份、快照及修订。 [选择器、覆盖与失败恢复](../topics/results-review-diagnostics.md#b2-1轻量结果输出闭环)

稳定 section 口径：

- `Streams`：来自当前载荷 common.streams 的流股摘要
- `Review`：按 source / intermediate / terminal streams、latest unit results 和 diagnostics count 汇总同一份快照
- `Units` 按单元列出真实执行位置、状态、摘要及实际输入输出流股。非顺序方法的 step 列可为块号、`EO verification` 或 `Recycle verification`。显热回流的每一行取自与结果检查器共用的最终复核记录。
- `Steps`：仅 Acyclic 来自 StepSnapshot；其他方法不造步骤，另附分块 / 联立 / EO 的真实证据
- `Sensible energy balances (SI)` 逐行输出快照已记录的单元进出口焓流、热负荷、残差及尺度（W）和无量纲缩放残差。显热回流额外输出整图衡算，取自 `overall_energy_balance`。
- `Final tear verification (SI)` 取显热回流的 `verification.residual` 与该次冻结的尺度。组分残差取最大绝对值，焓流残差保留返回值减试值的符号。两段方法证据使用固定 SI，残差使用科学计数法。
- `Diagnostics`：来自当前快照的诊断条目
- `Execution origin` 展示冻结的执行来源。使用物性包的运行记录实际包、方法和指纹。无回路和回流的单气相显热求解记录工程气相热容来源。准备失败前未取得包与旧快照未记录执行来源各有独立提示。

稳定边界：

- 不创建独立的物理结果真相；待确认输出仅保留本次操作的不可变呈现数据
- 不重新计算热力学、相平衡、焓值或诊断
- 不写项目文件或 layout sidecar
- 不进入 `CommandHistory`
- 不承担完整结果报表、模板、批量导出或跨快照历史职责

### 显热回流工程表（CSV）

Studio 把当前显热回流快照与对应的已应用计划整理成一张固定 SI 的表。整图按外部进料与产品核算，各单元取最终复核的实际进出量，Feed 单列供给。输出使用同一快照守卫，阻止运行与输出的计划草稿也会阻止导出。选路和写入时检查目标路径，保护当前工程及其布局文件。[字段、单位与使用示例](../guides/review-solve-results.md#导出显热回流工程表)

## `H`、`phase_region` 和 `bubble_dew_window`

### `H`

当前结果区里说的 `H` 指：

- `molar_enthalpy_j_per_mol`

它来自已物化的相结果或 `overall` phase。  
当前 shell / UI 不应自行重算焓值。

### `phase_region`

`phase_region` 当前使用以下稳定词汇：

- `liquid-only`
- `two-phase`
- `vapor-only`

它属于 `bubble_dew_window` 的窗口语义，不是 phase rows 的直接替身。

### `bubble_dew_window`

窗口内至少包含：

- `phase_region`
- `bubble_pressure_pa`
- `dew_pressure_pa`
- `bubble_temperature_k`
- `dew_temperature_k`

对 two-phase flash outlet，当前允许窗口继续落在饱和边界附近；这时窗口语义和“实际只显示哪几行 phase rows”不必强行做成同一个概念。

## 对结果消费层的约束

当前稳定规则是：

- 只读消费 solver 已物化 DTO
- 不在集成层重算 `H`
- 不在集成层重算 `bubble/dew`
- 不在 UI / shell 中再组装第二套 step input/output
- 不在 UI / shell 中把 selector state 变成第二份结果缓存
- 不在 UI / shell 中新造一套 independent diagnostic/focus 语义
- 缺失字段按缺失处理，不伪造“更完整”的显示值

如果需要排查漂移，优先先比对：

1. `SolveSnapshot.streams`
2. step `consumed_streams`
3. step `streams`
4. 最终 Studio 展示

## 相关文档

- `docs/guides/review-solve-results.md`
- `docs/reference/units-and-conventions.md`
- `docs/architecture/app-architecture.md`
- `docs/thermo/mvp-model.md`
