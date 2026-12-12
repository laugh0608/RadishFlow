# Feed / 进料源专题

更新时间：2026-12-12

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
- 下一步：完善 Feed 输入、组分与状态校验及诊断，保持建模和运行请求的一致性。
