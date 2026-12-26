---
maintenance: living
---

# Feed / 进料源专题

更新时间：2026-12-24

> 本文定义该专题的能力、开发范围与验收要求；具体迭代切片和优先级以 [当前状态](../../status/current.md) 为准。

## 用途

用途：定义当前 MVP 中 `Feed` 单元的输入、端口、参数、运行结果和诊断边界。
读者：负责 `rf-unitops`、Studio 模块设置、Canvas 放置、readiness 和结果审阅的开发者、用户、AI / Agent。
不包含：完整物料源库、动态进料、外部数据源绑定、批量工况和真实工厂历史数据接口。

## 专题层级

- 层级：二级功能
- 父专题：`docs/topics/flowsheet-modeling-and-solve.md`
- 关联专题：`docs/topics/modeling/material-stream.md`、`docs/topics/property-basis-and-components.md`

## 专题目标

- `Feed` 是当前受控流程图的物料源入口，负责把显式输入的 T/P/F/z 写入 outlet material stream。
- 用户能在普通空白项目中放置 Feed、补齐 source stream 状态、连接下游单元并运行。
- Feed 不承担完整物料数据库、边界条件调度或动态扰动。

## 输入与检查依据

项目用 SI 存储温压和流量，输入与回显遵循[单位系统](../units-and-quantity-system.md)。[规格检查](../modeling-assistance-and-specifications.md#六类单元的真实契约)优先使用已提交的单元温压，未覆盖项取出口流股。总摩尔流量与组成取自出口流股。

## 当前实现快照

PR76 计划按进料温压、流量和组成建立计算入口，结合本次装配的焓模型求值。工程选包和参数可用性须独立校验。见[按计划构造](../../../crates/rf-unitops/src/catalog.rs)和[单元计算](../../../crates/rf-unitops/src/pr76/units.rs)。计算入口包括 [CLI v17](../../reference/headless-cli-v17.md) 和 [egui 只读复算](../studio-main-workflow.md#用随附工程只读复算)。[无回路编辑](../studio-main-workflow.md#可编辑工程实施与验收)要求连接进料出口，在设备或出口流股上一次应用温度、压力、正摩尔流量和全部组分的归一摩尔分率。零分率须显式填写。组分配方未填全时不启动自动计算。

已完成：

- `Feed(outlet)` canonical material port。
- 运行前按[已应用计划](../../reference/units-and-conventions.md#studio-运行前必填输入)检查每股进料。固定温压分块回流允许单股停供，仍须提供有效温压与归一组成。两股都停供时，在初始化阶段报告 `solver.partitioned.nonpositive_fresh_flow`。
- Stream Inspector 可编辑基础 SI 字段和组成条目。
- 缺 source stream 或 composition 时 readiness 能定位到具体 stream / unit。
- Rust Core 已支持显式单相显热 Feed，复用有效温压与物料输入。缺热容可定位到组分与流股，温压越界时拒绝执行。既有 Feed 继续使用原序贯与物性入口。 [模型与适用域](../../thermo/mvp-model.md#单相稳态显热模型rust-core)

已知缺口：

- 当前只覆盖受控二元 / 少数组分体系。
- 不支持随时间变化的进料、外部文件批量导入或在线数据绑定。

## 范围

本专题纳入：

- Feed outlet port。
- Feed source stream 显式 T/P/F/z 输入。
- 组成归一、缺组成和缺基础状态的诊断。
- Feed 结果作为 downstream 单元 consumed stream。

本专题不纳入：

- 动态进料曲线。
- 多工况批量切换。
- 工厂实时数据接口。
- 完整物料源模板库。

## 设计边界

### 数据与状态

- 项目文档保存 Feed 单元显式温压和出口流股状态。运行按上述优先级取值，界面草稿须先提交。
- 单位继续使用 SI：K、Pa、mol/s、mole fraction。
- 组成表达以当前项目组分为边界，不从 Feed 自行扩展组分数据库。

### 命令与接口

- 字段修改走 Stream Inspector / document command。
- Feed 放置走 Canvas place unit command。
- 诊断定位走正式 Inspector target / focus command。

### UI 与交互

- Feed 放置入口在左侧 `模块`。
- Feed source stream 编辑主要在流股 Inspector。
- 结果审阅通过结果表、Result Inspector 和 downstream 单元 consumed stream。

### 修复未绑定出口与工程撤销

用[未绑定出口示例](../../../examples/flowsheets/failures/unbound-outlet-port.rfproj.json)的副本复核。初始工程只有 `feed-1`，没有流股。按 F5 后，运行 #1 在连接检查时报告 `solver.connection_validation.unbound_outlet_port`，目标为 `feed-1:outlet`。

1. 编辑 Feed 名称、源温度或源压力，保留未应用的草稿。按 F5 或点「运行当前流程」，应看到「本次未运行」和原诊断。点 `Create outlet stream` 或按 F8 复核将放弃的字段、原文和输入单位。
2. 确认框默认聚焦「返回编辑」。取消后仍可读回各项草稿。正式名称、温压、修订及空绑定保持不变，运行号仍为 #1。
3. 再次发起修复，选择「放弃受影响编辑后继续」。一笔工程修改创建 `stream-feed-1-outlet` 并绑定出口。草稿清零，正式温压未被覆盖。历史中的 #1 仍可审阅，原定位动作失效。
4. 焦点离开文本框后按 ⌘Z，工程修订递增，流股数回到 0，`outlet` 端口的 `stream_id` 恢复为 `null`。撤销不恢复已放弃的草稿或旧诊断。显式复算才会收到同一端口的新诊断。

按 ⇧⌘Z 重做可恢复同一流股。此示例的新流股为 0 mol/s，组成为空。「当前问题」列出摩尔流量和组成两项。补齐两项后再运行。[macOS 实窗和 CLI v4 对照](../../devlogs/2026-12/2026-W50.md#2026-12-13-未绑定出口修复确认与工程撤销)

### 补齐进料并复算

从同一示例首次创建出口流股后继续。保留 298.15 K、101325 Pa 和甲烷、乙烷两项工程组分。本例使用本机缓存的「二元烃 Lite」。工程没有显式选包，运行所用的包可在「计算过程」查看。

1. 打开「当前问题」，选「源输入非法」并定位摩尔流量。向 `stream-feed-1-outlet` 的「总摩尔流量」输入 5 mol/s，按 Enter 提交。返回后原问题已解决，只剩「缺少源组成」。此时按 F5 会提示「模型输入未完成」。
2. 选「缺少源组成」并定位。焦点落在「添加组分」，用 Tab 选择「添加 Methane」，按 Enter。首个分数为 1。此时本地问题可能为 0，但运行所用的二元包仍要求两项。若已运行并失败，展开 Feed 失败步骤，点「定位到流股组成」可回到已有分数。
3. 添加 Ethane，初值为 0。甲烷、乙烷分别输入 `0.2`、`0.6`，保留两项草稿。核对总和 0.8、预览 0.25 和 0.75，再点「归一化组成」。这一步同时提交组成。若需要纯甲烷，可保留显式的乙烷零分数。
4. 保存后按 F5。流程应在一个 Feed 步骤内收敛。退出 Studio 再重开同一文件，核对端口 1/1、流量和组成。此时没有求解快照。按 F5 后核对当前结果仍为 5 mol/s，甲烷、乙烷分别为 0.25、0.75 mol/mol。

本例只验证输入、保存和求解流程。[选包与进料核对范围](../property/component-catalog-and-selection.md#求解前核对进料组成) · [实窗、结果导出与 CLI v4 对照](../../devlogs/2026-12/2026-W50.md#2026-12-13-补齐进料并复算)

### 显式选包与进料补零

从上节第 2 步分出一份临时副本。保留 5 mol/s 和甲烷分数 1，工程已选甲烷和乙烷，进料只含甲烷条目。以下步骤使用 macOS 的手动运行模式。

1. 未选包时「当前问题」显示 0。按 F5，本例会用二元烃包执行，Feed 步骤报告进料只有一个组分，包要求两个。
2. 在「物性」选择「二元烃 Lite」，打开「流程运行」。无需复算即可看到 1 股差异。点「查看差异」，核对流股 `stream-feed-1-outlet` 缺少 `ethane`。工程已选乙烷，详情只提示补齐本股组成。
3. 保持焦点在问题行，按 `⌘Z` 撤销选包。当前计数回到 0，原差异尚未确认。按 `⇧⌘Z` 重做，当前差异恢复为 1 股。此时 F5 仍会失败。
4. 从「当前问题」定位本股组成，点「添加 Ethane」，保留初值 0。当前问题归零，物性页禁用乙烷移除。按 F5 后核对流量 5 mol/s、甲烷 1、乙烷 0。
5. 在「流程结果」按 `⌘Z` 撤销补零。旧快照过期，复制和导出禁用。F5 再次报告缺项。回到差异行按 `⇧⌘Z`，原问题已解决，仍需按 F5 才能再次取得和导出当前结果。

[工程组分缺项与进料缺项](../property/component-catalog-and-selection.md#求解前核对进料组成) · [实窗与逐修订复算](../../devlogs/2026-12/2026-W50.md#2026-12-13-显式选包与进料补零)

## 分阶段切片

| 阶段 | 目标 | 退出标准 |
| --- | --- | --- |
| M1 | 当前 MVP Feed 冻结 | Feed 可作为三类小流程源头完成运行、保存 / 重开 / rerun |
| M2 | 输入诊断复核 | 缺 T/P/F/z 或组成异常能定位到具体对象 |
| M3 | 扩展评估 | 若需要外部数据源或工况模板，先新开专题 |

## 验收标准

- Feed 能从空白项目放置并生成 outlet stream。
- 缺少 source stream 状态时不能被误判为可运行。
- 保存 / 重开后 Feed 输入不丢失。
- [双进料固定温压回流](../../guides/author-small-cases.md#核对零回流与零进料)分别核对 A、B 单独供料与全部停供。恢复供料并成功复算后才可输出新结果。
- Feed result 与 downstream consumed stream 数值一致。

## 验证计划

- focused test：Feed -> Flash Drum happy path、缺 source stream、缺 composition、保存 / 重开 / rerun。
- 仓库级：涉及核心建模改动时执行 `./scripts/check-repo.sh`。

## 状态记录

- 当前状态：Active
- 2026-11-23，macOS Studio 已验收已连接 Feed 的删除、撤销、重做和保存重开。源设备删除后，流股仍保留 T/P/F/z 和下游端口。恢复后按原流股 ID 复算，进料及三个下游结果均与基准一致。 [验收记录](../../devlogs/2026-11/2026-W48.md#2026-11-23-feed-删除与恢复)
- macOS 已验[先补第二股、逐股撤销和定位](mixer.md#双进料逐股撤销与定位)。[先补第一股](mixer.md#第二股进料失败定位与恢复)后，第二步失败时按 F8 或点「检查流股组成」可直接编辑 Feed B 出口流股的分数，工作台同步显示这股进料到 Mixer 的路径。
- 撤销 B 的补零后，A 仍完整。复算在 B 失败，路径保留连接方向，重做并复算成功后恢复显示 B 的流量。[跨运行返回与结果核对](mixer.md#双进料跨运行返回)
