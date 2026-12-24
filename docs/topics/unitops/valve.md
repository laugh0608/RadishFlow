---
maintenance: living
---

# Valve 阀门专题

更新时间：2026-12-24

> 本文定义该专题的能力、开发范围与验收要求；具体迭代切片和优先级以 [当前状态](../../status/current.md) 为准。

## 用途

用途：定义当前 MVP 中 `Valve` 的出口压力调节、连接、求解结果和诊断边界。
读者：负责 `rf-unitops`、Studio 模块设置、流程图建模、结果审阅和测试的开发者、用户、AI / Agent。
不包含：严格节流阀 sizing、Cv/Kv、两相阀模型、噪声、临界流、控制阀动态和控制系统。

## 专题层级

- 层级：二级功能
- 父专题：`docs/topics/flowsheet-modeling-and-solve.md`
- 关联专题：`docs/topics/modeling/material-stream.md`、`docs/topics/results-review-diagnostics.md`

## 专题目标

- 用户能在普通空白项目中搭建 `Feed -> Valve -> Flash Drum`，显式提交 outlet pressure 并运行。
- 当前 Valve 是受控压力调节单元，不提前实现完整控制阀设备模型。
- Valve outlet stream 必须作为正式中间结果进入 downstream flash 和结果审阅。

## 规划衔接（尚未实现）

2026-09-16：Valve 的压力显示 / 输入未来复用 [单位系统](../units-and-quantity-system.md)，表压需显式参考上下文；参数与适用性提示复用 [建模辅助](../modeling-assistance-and-specifications.md)。演示温度保持模型不等于等焓节流或阀门 Cv 选型，详细设备能力另定专业切片。

## 当前实现快照

PR76 阀门校验出口压力为正且不高于入口。正流量时以入口摩尔焓做 PH 等焓节流，零流量走独立分支。该模型不提供 Cv 选型。见[按计划构造](../../../crates/rf-unitops/src/catalog.rs)和[单元计算](../../../crates/rf-unitops/src/pr76/units.rs)。计算入口包括 [CLI v17](../../reference/headless-cli-v17.md) 和 [egui 只读复算](../studio-main-workflow.md#用随附工程只读复算)。[无回路工程](../studio-main-workflow.md#可编辑工程实施与验收)可编辑并保存阀出口压力。未填时沿用入口压力。自动计算前检查已填的压力。

已完成：

- Valve 支持 inlet / outlet material path。
- Unit Inspector 覆盖 `outlet_pressure_pa`。
- outlet pressure 高于已连接 inlet pressure 时停留在 invalid draft。
- Valve-Flash 已有 focused 覆盖；B2-3 完成 macOS 普通空白建模、参数联动、保存重开重跑和轻量结果输出复核。

已知缺口：

- 当前不支持 Cv/Kv、阀开度、临界流、控制回路或动态阀门。
- Studio 演示路径保持入口温度并降低压力，未通过 PH Flash 求等焓出口状态；受控压力调节不等同于绝热节流。数值边界见 [热力学模型](../../thermo/mvp-model.md#单元近似与能量解释)。
- 不新增同构 Home 作者入口。

## 范围

本专题纳入：

- outlet pressure 参数。
- pressure constraint。
- Valve outlet 作为 downstream flash consumed stream。
- 保存 / 重开 / rerun 和结果审阅。

本专题不纳入：

- 控制阀 sizing。
- 阀门开度、Cv/Kv 和临界流。
- 控制系统、动态模拟。
- 噪声、空化或机械设备选型。

## 设计边界

### 数据与状态

- outlet pressure 进入 `UnitOperationParameters`。
- 当前不引入能量流股或控制信号流股。
- Valve result 来自当前 `SolveSnapshot`。

### 命令与接口

- 参数提交走正式 unit parameter command。
- invalid draft 不写回项目。
- Feed 参数或流股输入提交后，保留的单元数值草稿按最新文档重算约束；入口上限变动可使草稿失效或恢复可应用。保留原始输入，不自动提交，不额外增加文档修订或历史；缺失显式参数的同值草稿仍需应用。
- 求解失败由 Run Panel 诊断，不由 UI fallback 掩盖。

### UI 与交互

- Valve 放置入口在左侧 `模块` 的调节单元分类。
- 参数编辑在右侧 `模块设置`。
- 结果审阅在右侧 `模块结果` 和底部结果表。

## 分阶段切片

| 阶段 | 目标 | 退出标准 |
| --- | --- | --- |
| M1 | 当前压力调节模型冻结 | Valve-Flash 可运行、保存 / 重开 / rerun |
| M2 | 结果一致性复核 | Valve outlet 和 downstream flash consumed stream 同源 |
| M3 | 控制阀模型评估 | 若推进 Cv / control loop，先开新专题 |

## 验收标准

- outlet pressure 必须显式提交。
- pressure constraint 可阻断 invalid draft。
- Valve outlet result 可审阅。
- 不把 Valve 扩成控制系统入口。

## 验证计划

- focused test：Valve-Flash happy path、参数缺失、pressure invalid draft、保存 / 重开 / rerun、结果一致性。
- 仓库级：涉及 Valve 或 solver 语义时执行 `./scripts/check-repo.sh`。

## 状态记录

- 当前状态：Active
- 2026-09-14，B2-3 修复跨对象保留压力草稿的动态校验，完成下述 macOS 用户闭环。
- 2026-11-23，macOS Studio 已验收 Valve 的删除、撤销、重做和保存重开。恢复后，出口压力设定为 665000 Pa，显式复算复现 Valve 产出、Flash 入口和两相出口结果。 [验收记录](../../devlogs/2026-11/2026-W48.md#2026-11-23-valve-删除与恢复)
- 后续衔接：Mixer / Cooler 已分别完成 B2-4 / B2-5 macOS 验收，下一优先项见当前状态；PR76 等焓节流的内核回归不改变上述 Studio 验收范围。


## B2-3：空白建模与参数联动

- 普通 `新建项目` 选择内置二元烃物性包及 Methane / Ethane，再从模块面板放置 Feed、Valve、Flash Drum，接受正式连接与出口建议。
- Valve 缺少显式出口压力时，F5 提示补齐并定位单元；150000 Pa 高于 130000 Pa 入口时无效且不可应用。上游降为 85000 Pa 后，已提交的 90000 Pa 出口由正式求解诊断拒绝，F8 定位 Valve。
- 修复并复验：95000 Pa 保留草稿在入口 85000 / 120000 Pa 间切换时，分别变为无效 / 可应用；不会自动改写 Valve 参数或其出口模板。
- 最终 revision 22 保存并通过原生打开命令重载；重载清空运行快照，F5 重跑收敛。Valve 结果与 Flash 消费流股均为 310 K、95000 Pa、1 mol/s、601.388 J/mol，组成各 0.5；当前复制与原生文本导出通过。
- [压力草稿回归](../../../crates/rf-ui/src/tests/unit_pressure_drafts.rs) 覆盖 Feed / stream 两类入口编辑、四类受限单元、无效数值、缺显式参数及单次提交 / Undo / Redo；既有空白保存重跑矩阵增加 Valve / Cooler 导出断言。
- macOS 全仓 1,162 项测试及严格 clippy 通过。Windows / Linux 原生路径未复验；这些证据验证软件状态一致性，不替代物理准确性或完整节流模型验收。过程与环境见 [W38](../../devlogs/2026-09/2026-W38.md#2026-09-14-b2-3-valve-空白建模与参数联动)。
