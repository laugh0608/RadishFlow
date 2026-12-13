# Mixer 混合器专题

更新时间：2026-12-13

> 本文定义该专题的能力、开发范围与验收要求；具体迭代切片和优先级以 [当前状态](../../status/current.md) 为准。

## 用途

用途：定义当前 MVP 中 `Mixer` 的双入口、出口压力、混合结果、连接建议和诊断边界。
读者：负责 `rf-unitops`、`rf-flowsheet`、Studio Canvas suggestion、模块设置和结果审阅的开发者、用户、AI / Agent。
不包含：多入口任意混合器、反应混合、能量损失模型、压降网络和复杂管网求解。

## 专题层级

- 层级：二级功能
- 父专题：`docs/topics/flowsheet-modeling-and-solve.md`
- 关联专题：`docs/topics/modeling/material-stream.md`、`docs/topics/results-review-diagnostics.md`

## 专题目标

- 用户能在普通空白项目中搭建 `Feed + Feed -> Mixer -> Flash Drum`。
- 当前 Mixer 只覆盖 canonical `inlet_a / inlet_b / outlet`，并用显式 outlet pressure 作为必要参数。
- 连接建议不能在多来源场景中静默猜测入口。

## 规划衔接（尚未实现）

2026-09-16：Mixer 的参数单位与规格提示分别复用 [单位系统](../units-and-quantity-system.md) 和 [建模辅助](../modeling-assistance-and-specifications.md)。当前混合温度近似与已验证主路径保持原边界，后续工程能量模型在 P3 建立，不能因推荐功能增加而声称已完成焓平衡。

## 当前实现快照

已完成：

- `Mixer(inlet_a/inlet_b/outlet)` canonical material ports。
- Unit Inspector 覆盖 `outlet_pressure_pa`。
- outlet pressure 高于两股 inlet pressure 较低值时停留在 invalid draft。
- 只有可建议的来源流股数与空入口数一致时，才给出 Mixer 入口建议。Flash 的终端出口需[显式重连](#闪蒸后混合)。
- `Feed + Feed -> Mixer -> Flash Drum` 已覆盖显式输入、保存 / 重开 / rerun 和结果审阅；B2-4 补齐不等流量编辑、两入口最低压力切换和 macOS 普通空白用户闭环。
- Rust Core 已接入显式单相绝热 Mixer。基于实际 Feed 焓流求出口温度，重新物化出口并核对组分与能量收支。 [模型与验收线](../../thermo/mvp-model.md#单相稳态显热模型rust-core)

已知缺口：

- 当前不支持任意数量入口。
- 不做反应、热损失或复杂压降网络。
- 既有工程的 Mixer 按摩尔流量加权入口温度。显式单相模型的工程保存与消费者接入待实施。 [热力学模型](../../thermo/mvp-model.md#单元近似与能量解释)

## 范围

本专题纳入：

- 两股物料混合。
- outlet pressure 参数。
- 双入口连接 completeness。
- Mixer outlet 作为 downstream flash consumed stream。
- 混合结果的 stream / unit 审阅。

本专题不纳入：

- 任意 N 入口混合器。
- 化学反应或相间传质模型。
- 管网压降、泵、压缩机或能量设备。
- 自动入口选择器。

## 设计边界

### 数据与状态

- inlet 绑定由 flowsheet connection 表达。
- outlet pressure 进入 `UnitOperationParameters`。
- Mixer outlet result 来自 solver step produced stream。

### 命令与接口

- 连接继续走受控 Canvas suggestion / DocumentCommand。
- 参数提交走正式 unit parameter command。
- 入口不足或参数缺失由 readiness / Run Panel 诊断定位。

### UI 与交互

- Mixer 放置入口在左侧 `模块` 的汇合与分离分类。
- 入口连接不通过自由端口选择器完成。
- 结果审阅通过右侧模块结果和底部结果表。

## 分阶段切片

| 阶段 | 目标 | 退出标准 |
| --- | --- | --- |
| M1 | 当前双入口 Mixer 冻结 | Mixer-Flash 主路径可运行、保存 / 重开 / rerun |
| M2 | 连接建议复核 | 多来源场景不静默猜测入口 |
| M3 | 任意入口评估 | 若推进 N 入口 Mixer，先开新专题 |

## 验收标准

- 两个 inlet 都有明确来源后才进入可运行路径。
- outlet pressure 约束不被忽略。
- Mixer outlet、Flash inlet consumed stream 和结果表数值一致。
- 保存 / 重开后连接和参数稳定。

## 验证计划

- focused test：Mixer-Flash happy path、缺 inlet、pressure invalid draft、多来源 suggestion、保存 / 重开 / rerun、结果一致性。
- 仓库级：涉及 Mixer 或 connection 语义时执行 `./scripts/check-repo.sh`。

## 状态记录

- 当前状态：Active
- 2026-12-13，macOS 已验[双进料逐股撤销与定位](#双进料逐股撤销与定位)及重做后复算。
- 2026-11-23，双入口 Mixer 的删除、撤销、重做和保存重开通过 macOS 实窗验收。删除版重开后可定位缺源的 Flash 入口，恢复版保留三个端口绑定与画布位置，重跑复现混合结果。 [验收记录](../../devlogs/2026-11/2026-W48.md#2026-11-23-mixer-删除与恢复)
- 后续衔接：Cooler 已于 2026-09-15 完成 B2-5 macOS 验收；下一优先项见当前状态。任意入口与混合能量模型待独立切片。


## B2-4：双进料建模与结果联动

- 普通空白项目选择二元烃 Lite 和两组分后，从模块面板放置 Feed、Mixer、第二个 Feed、Flash Drum；只有一股来源时不生成 Mixer 入口建议。补齐第二股后，用户分别接受 `inlet_a / inlet_b` 绑定，两入口齐全后才建议创建混合出口。三来源歧义继续由既有 local-rules 回归验证，未新增入口选择策略。
- 缺显式 outlet pressure 时 F5 提示补齐并定位 Mixer；两入口为 150000 / 120000 Pa 时，130000 Pa 草稿不可应用。保留压力草稿对两入口约束的重验沿用 B2-3，实现不变；新增测试覆盖最低压力来源切换、只提高另一股仍不能解禁、等于最低压力时可提交。
- macOS 不等流量案例：第一股为 300 K、150000 Pa、2 mol/s、甲烷 0.5；第二股为 330 K、120000 Pa、1 mol/s、甲烷 0.8。Mixer 显式 90000 Pa，产出 310 K、3 mol/s、甲烷 / 乙烷 0.6 / 0.4，Flash 入口消费同一结果。
- 显式断开第二股目标端后，运行报 `solver.connection_validation.unbound_inlet_port` 并定位 `mixer-1:inlet_b`；F8 定位 Mixer，选中原流股重连后恢复收敛。
- 保存 revision 26、原生重开清空快照、F5 rerun、当前复制及原生文本导出通过。模块结果、结果表和文本中的混合出口均为 310 K、90000 Pa、3 mol/s、567.615 J/mol；不将当前温度加权近似解释为总焓守恒。
- [同域 Mixer 回归](../../../apps/radishflow-studio/src/studio_gui_shell/tests/canvas/mixer.rs) 保留既有连接 / 保存 / 审阅覆盖，并验证流量从 2:1 改为 1:1 后旧结果不可导出；保存重开重跑得到 315 K、2 mol/s、甲烷 0.65，Mixer 产出与 Flash 消费引用相等，输出不改工程文件。
- Windows / Linux 原生路径、多来源歧义逐项实窗、零流量边界和独立物理准确性不在本轮实窗结论内。详细验证与文件证据见 [W38](../../devlogs/2026-09/2026-W38.md#2026-09-14-b2-4-mixer-双进料建模与结果联动)。

### 双进料逐股撤销与定位

使用[双进料 Mixer 接 Flash 示例](../../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json)的临时副本。保留二元烃包、两个工程组分、端口、温压和下游模板。仅调整两股进料的 `overall_mole_fractions`。将 Feed A 设为仅有 `ethane` 1，Feed B 设为仅有 `methane` 1。起点的两股各缺一个条目。

1. 手动模式下打开「流程运行」，点「2 股进料的组成与物性包不一致，查看差异」。选 Feed B 后按 Enter，焦点、详情和「定位」都应指向 `stream-feed-b`。选行不改工程。点「定位」后核对甲烷分数为 1。
2. 在 B 点「添加 Ethane」，保留 0。返回当前问题，只剩 A 缺甲烷。焦点在 B 的「原问题已解决」时按 `⌘Z`，两股差异恢复，焦点回到 B。按 `⇧⌘Z` 后再次只剩 A。若已移焦到其他控件，重检保留新焦点。
3. 从剩余差异定位 `stream-feed-a`，核对乙烷分数为 1。点「添加 Methane」并保留 0。问题归零后按 F5。A 和 B 分别提供 2 mol/s 乙烷和 3 mol/s 甲烷，Mixer 出口为 5 mol/s，甲烷、乙烷摩尔分数分别为 0.6、0.4。
4. 离开文本框，先撤销 A 的补零，旧结果过期，F5 在 A 失败。再撤销 B，回到两股缺项。依次重做 B、A，当前问题数从 2 降到 1 再到 0。每步核对另一股组成不变。按 F5 重新取得当前结果，核对混合出口和两股闪蒸产品。

这条路径检查输入、定位和结果时效。混合物料按组分摩尔流量核对。[选包与零分数语义](../property/component-catalog-and-selection.md#求解前核对进料组成) · [实窗、保存件与 CLI v4 对照](../../devlogs/2026-12/2026-W50.md#2026-12-13-双进料逐股撤销与定位)

### 第二股进料失败定位与恢复

沿用[双进料缺项副本](#双进料逐股撤销与定位)，这次先补 A。手动模式下分别核对运行号、输入修订和当前结果。

1. 打开副本后按 F5。运行 #1 在 Feed A 失败，后面三步未执行。按 F8 定位 `stream-feed-a`，核对乙烷为 1，添加 Methane 并保留 0。
2. 再按 F5。运行 #2 中第一步已完成，产出 `stream-feed-a`。第二步 Feed B 失败，Mixer 和 Flash Drum 未执行。此时没有当前快照，第一步的产出记录仅用于检查过程。
3. 从第二步点「定位到流股组成」。核对检查器聚焦 `stream-feed-b` 的甲烷分数 1，画布路径为 `Feed B · outlet` → `Mixer · inlet_b`。输入 `1e-` 后按 F5，应提示「本次未运行」。点「检查流股组成」或按 F8，焦点仍在 B，草稿原样保留。点「丢弃」后分数恢复为 1，计算过程仍是 #2。
4. 在 B 添加 Ethane 并保留 0。旧步骤显示原目标无法确认，不能再据此定位。按 F5，运行 #3 四步完成。回看 #2 时「当前结果」仍指向 #3。核对 B 为 3 mol/s，混合出口为 5 mol/s，甲烷和乙烷分数分别为 0.6、0.4。

[定位与结果资格](../runtime-messages/diagnostic-workbench-and-navigation.md#组成错误的定位) · [实窗与 CLI 对照](../../devlogs/2026-12/2026-W50.md#2026-12-13-第二股进料失败定位与恢复)

## 闪蒸后混合

[QS1 Q8 示例](../../../examples/flowsheets/feed-flash-mixer-binary-hydrocarbon.rfproj.json)采用无回路计划。Flash Drum 与 Mixer 之间有两股独立物流。调度时 Mixer 只需等待 Flash Drum 完成一次，运行时必须消费两股真实出口。

1. 可直接打开示例。自行搭建时选择二元烃 Lite，放置 Feed → Flash Drum → Mixer。Feed 为 300 K、650000 Pa、5 mol/s，甲烷和乙烷摩尔分数为 0.2、0.8。Flash 设为 300 K、650000 Pa，Mixer 出口设为 650000 Pa。
2. 接好 Feed 与 Flash，创建液、汽两股出口。选中液相流股，在检查器点「选择目标端口…」，选择 `mixer-1:inlet_a` 并确认重连。选中汽相流股，若只剩 `mixer-1:inlet_b`，点「重连流股」。两入口接好后创建混合出口。
3. 按 F5。结果表应有四股物流、三个步骤。Flash 的产出和 Mixer 的消费都应包含 `stream-flash-1-liquid`、`stream-flash-1-vapor`。两股流量约为 4.25804 和 0.741963 mol/s。用未舍入的流量乘各自摩尔分数，合计甲烷 1 mol/s、乙烷 4 mol/s，与进料和产品相符。
4. 保存重开后先核对端口和流股 ID。此时没有求解快照，再按 F5 复算。可用[同一文件的 CLI v4 回执](../../reference/headless-cli-v4-v6.md#闪蒸后混合的无回路结果)对照四股物流。

[macOS 验收记录](../../devlogs/2026-12/2026-W50.md#2026-12-13-qs1-q8-闪蒸后混合)覆盖两相物料收支。该计划仍用流量加权温度，验收不覆盖绝热混合或物性精度。

### 切换单相并恢复两相

在示例副本上保持 300 K、进料流量和组成不变。先按 F5 取得基准。每轮将 Feed 源压力、Flash 闪蒸压力和 Mixer 出口压力调到同一值。**降压时先改 Mixer，再改 Flash 和 Feed。升压时反向操作。** 每个值都要应用，三项改完再运行。

| 工况 | 压力 Pa | 液相 mol/s | 汽相 mol/s | 产品 mol/s |
| --- | ---: | ---: | ---: | ---: |
| 初始两相 | 650000 | 4.25804 | 0.741963 | 5 |
| 全汽 | 100000 | 0 | 5 | 5 |
| 全液 | 1000000 | 5 | 0 | 5 |
| 恢复两相 | 650000 | 4.25804 | 0.741963 | 5 |

流量取自结果表，显示值有舍入。零流量侧仍是连接到 Mixer 的中间流股。结果表应显示 `0 mol/s`、焓 `-`、相态「无」，检查器无该相的焓、相行或泡露点窗口。恢复两相后，两股出口的相行与焓都应恢复。每次保存重开均从无快照开始，按 F5 后核对同一工况。[实窗记录](../../devlogs/2026-12/2026-W50.md#2026-12-13-q8-单相切换与两相恢复) · [CLI 连续复算](../../reference/headless-cli-v4-v6.md#连续调压与重算)

### 修正闪蒸降压后的出口压力冲突

Mixer 出口压力不能高于两个入口中的最低压力。即使一股流量为零，仍要检查它的压力。在[示例](../../../examples/flowsheets/feed-flash-mixer-binary-hydrocarbon.rfproj.json)副本上按 F5 取得基准，保持 Feed 为 650000 Pa。

1. 只将 Flash 的闪蒸压力改为 100000 Pa。草稿不改变原快照，点「应用」后快照过期。按 F5，第三步 Mixer 报 `solver.step.parameter`，结果表不再提供上次的数值。
2. 在「当前问题」核对两股入口。液相接 `inlet_a`，汽相接 `inlet_b`，压力均为 100000 Pa。用工具栏「定位问题（不修改模型）」查看 `mixer-1:outlet`，已提交的出口压力仍为 650000 Pa。若此时保存重开，按 F5 可重现冲突。
3. 只修正 Mixer 出口压力。填 100001 Pa 时「应用」不可用。改为 100000 Pa 并应用，旧诊断清除，结果仍待更新。按 F5 后液、汽、产品流量依次为 0、5、5 mol/s。保存重开应无快照，复算时两股仍接入 Mixer。

[CLI v4 失败与恢复](../../reference/headless-cli-v4-v6.md#降压失败与修正) · [macOS 实窗记录](../../devlogs/2026-12/2026-W50.md#2026-12-13-q8-降压冲突与恢复)

### 撤销与重做压力修正

从保存的冲突工程开始，先按 F5 定位 Mixer 出口，再将出口压力修正为 100000 Pa，应用并复算。保持工程打开，离开文本框后使用工程的「撤销」和「重做」。文本框内的撤销只处理本次输入。

| 工程操作 | 复算前 | 按 F5 后 |
| --- | --- | --- |
| 撤销压力修正 | 出口恢复为 650000 Pa，原快照过期。仅查看压力不产生草稿 | 第三步 Mixer 失败，定位到本次运行的出口，入口上限仍为 100000 Pa |
| 重做压力修正 | 出口回到 100000 Pa，旧诊断失效，原快照仍过期 | 新快照可导出。液、汽、产品流量依次为 0、5、5 mol/s |

若已从失败诊断定位出口，重做并复算后点「返回原运行诊断」，应提示原诊断已失效。若有真实未提交输入，先应用或取消编辑。[数值输入与历史](../units/input-drafts-and-interactions.md#提交与重验事务) · [实窗与 CLI 复核](../../devlogs/2026-12/2026-W50.md#2026-12-13-q8-撤销与重做压力修正)

### 草稿阻止复算时返回编辑

将 Flash 和 Mixer 出口压力都设为 100000 Pa，手动运行至快照为「当前」。编辑 Mixer 出口压力，暂不应用，按 F5 或点「运行当前流程」。工具栏应提示「本次未运行」，保留所在页面、运行号和快照。当前结果仍对应已提交的 100000 Pa。

| 输入原文 | 提示 | 继续操作 |
| --- | --- | --- |
| `100001` | 输入无效 | 降至最低入口压力或以下，或取消编辑 |
| `1e-` | 输入未完成 | 补全数值或取消编辑 |
| `99000` | 输入尚未提交 | 应用或取消编辑 |

点「返回编辑」可重新打开检查器并聚焦原值。若同时编辑闪蒸温度，从「草稿 · 2」逐项选择。只取消温度后，仍可回到压力草稿。全部取消后可按原输入复算。应用 99000 Pa 后原快照过期，再按 F5 才得到新压力的结果。[macOS 实窗与保存件对照](../../devlogs/2026-12/2026-W50.md#2026-12-13-q8-草稿阻止复算与返回编辑)

### 取消草稿后定位原失败

从 Flash 出口 100000 Pa、Mixer 出口 650000 Pa 的冲突工程运行一次。第三步失败后，输入 `1e-` 按 F5，或填入 `100000` 后直接点「运行当前流程」。工具栏应同时显示「本次未运行」及上次失败的定位按钮，诊断数仍为 1。

1. 返回编辑并按 Esc。压力恢复为 650000 Pa，阻止运行的提示消失。
2. 在「流程运行」点「Inspect unit parameters」，检查器焦点应落在 Mixer 的 `outlet`。运行号和工程修订均不变。
3. 将压力改为 100000 Pa 并应用。原失败标记清除，按 F5 后新运行成功。点「返回原运行诊断」应聚焦失效提示。[实窗与回归](../../devlogs/2026-12/2026-W50.md#2026-12-13-q8-取消草稿后定位原失败)
