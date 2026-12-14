# Material Stream 物流股专题

更新时间：2026-12-13

> 本文定义该专题的能力、开发范围与验收要求；具体迭代切片和优先级以 [当前状态](../../status/current.md) 为准。

## 用途

用途：定义当前 MVP 中物流股的字段、单位、组成、连接、结果和诊断边界。
读者：负责 `rf-model`、`rf-flowsheet`、Stream Inspector、Canvas connection、readiness 和结果审阅的开发者、用户、AI / Agent。
不包含：完整物流数据库、多基准组成切换、能量 / 信号流股、动态状态历史和工业数据采集。

## 专题层级

- 层级：二级功能
- 父专题：`docs/topics/flowsheet-modeling-and-solve.md`
- 关联专题：`docs/topics/results-review-diagnostics.md`、`docs/topics/property-basis-and-components.md`

## 专题目标

- Material Stream 是当前 flowsheet 的物料连接和结果审阅基础对象。
- 用户能显式输入 source stream 的 T/P/F/z，并在运行后审阅 current snapshot 的 stream result。
- 连接、readiness、结果表和 Inspector 使用同一 stream id / command 口径。

## 规划衔接（尚未实现）

2026-09-16 确认 [单位系统](../units-and-quantity-system.md) 扩展：当前 T/P/F/z 和结果保持 SI / 摩尔基准，未来输入与显示统一换算；质量 / 摩尔及体积基准另需上下文。本篇旧范围描述当前实现，不永久排除单位集，具体切片由单位专题拥有。[设备任务](../equipment-design-and-rating.md) 引用流股时必须携带工况来源与有效性。

## 当前实现快照

已完成：

- SI 字段：temperature K、pressure Pa、total molar flow mol/s。
- composition 使用项目组分下的 mole fraction。
- Stream Inspector 支持字段级 draft、commit、batch commit、受控添加 / 删除组成条目。
- `inspector.focus_stream:*` 是正式 stream 定位入口。
- 结果表和 Result Inspector 可审阅当前 snapshot stream result。
- 从结果表定位流股后，Stream Inspector 在编辑字段前列出「工程输入（SI）」和「当前求解结果」。前者读取工程内已提交的 T/P/F，后者按流股 ID 读取当前快照，并沿用检查器的显示单位。组成、相态和焓仍可按原流股审阅。
- 选中正式显热回流计划的撕裂流股时，检查器显示计划的生产端和消费端。实际连线不符时提示核对端口；有当前结果时显示该次独立复核的两侧读数与残差。[回流审阅](recycle-and-block-execution.md#回流审阅与工程交付)

已知缺口：

- 当前不支持质量分率、体积分率、多单位集或动态历史。
- 物流线视觉不代表自由连线编辑器已完成。

## 范围

本专题纳入：

- Material stream identity、T/P/F/z、overall / phase result。
- source-only / sink / terminal stream 语义。
- 一股一源一汇连接校验。
- stream result、phase rows、composition 和 enthalpy 只读审阅。

本专题不纳入：

- 能量流股、信号流股。
- 多单位集和组成基准切换。
- 完整流线编辑器。
- 动态历史、趋势图和数据采集。

## 设计边界

### 数据与状态

- 项目文件保存 stream 规格和连接，不保存当前运行结果作为文档语义。
- 运行结果来自 `SolveSnapshot`。
- 组成以项目组分为边界，不从 stream 自行扩展组分目录。

### 命令与接口

- stream 字段修改走 Stream Inspector command。
- stream 连接走 flowsheet connection command / Canvas suggestion。
- stream focus 走 `inspector.focus_stream:*`。

### UI 与交互

- 来源流股的温度、压力、摩尔流量与组成在检查器编辑。定位组成时，已有分数就聚焦首个分数字段。空组成聚焦「添加组分」，Tab 进入候选。没有工程组分时聚焦选用提示。定位只移动焦点，后续添加不再执行上次定位。
- 首个组分初始摩尔分数为 1，之后新增项为 0。已有分数保持原值。[从空组成补齐进料](../unitops/feed-source.md#补齐进料并复算)
- 对象树和结果表都可以定位 stream，但不维护第二套选择真相源。
- 整股断开后，流股保留原 ID 与 T/P/F/z。项目树和命令面板仍可打开它的检查器，画布只绘制至少连接一个端口的流股。
- Canvas 显示物流线，但不承担完整自由连线编辑。

### 物流状态与热力学服务

`MaterialStreamState` 表达状态数据，`UnitPort` 引用 stream ID，单元通过 `UnitOperationServices` 使用物性 / 闪蒸；不在画布或结果面板另算一次。当前求解器传递已物化入口并收集出口，UI 读取快照；流程级物性绑定见 [物性上下文](../property-basis-and-components.md#物性配置与运行上下文规划)。

内部 Stream、画布连线和 CAPE-OPEN Material Object 不等同。后者是在互操作边界提供标准数据访问及热力学服务入口的对象；“不在每股物流重复实现算法”不意味着它不能暴露计算方法。具体标准语义与适配职责见 [CAPE-OPEN 概念映射](../../capeopen/boundary.md#流程模拟概念与标准边界)。

后续模型扩展继续保持入口只读、试算状态隔离和出口显式返回；变更 T/P/z 或物性配置后，旧相态与焓不得作为新状态结果使用。当前支持 TP 路径，不把“出口需要一致状态”解释为所有设备只能做 TP Flash；PH 等规格须待对应能力实现。验收补充同一入口被多个试算消费时无污染、物性变更后结果旧化、出口与下游输入一致，沿用已有回归并按新增能力扩展。

## 分阶段切片

| 阶段 | 目标 | 退出标准 |
| --- | --- | --- |
| M1 | 当前 MVP stream 冻结 | 三类小流程中 source/intermediate/terminal stream 都可输入和审阅 |
| M2 | 诊断和结果复核 | 缺输入、组成异常、结果旧化和 focus command 一致 |
| M3 | 新流股类型评估 | 若推进 energy/signal stream，先开新专题 |

## 验收标准

- source stream 缺 T/P/F/z 或 composition 时 readiness 能定位。
- intermediate stream 和 downstream consumed stream 数值一致。
- terminal stream 可作为最终结果审阅。
- 编辑文档后旧 stream result 不再冒充当前结果。
- 修改运行计划使结果过期、求解失败或重开工程时，检查器保留工程输入并显示对应状态。当前快照缺少该流股时显示原因。各状态下只有当前快照中匹配的流股显示求解数值。

## 验证计划

- focused test：source stream 输入、composition normalize、stream focus command、intermediate / terminal result、stale snapshot。
- 仓库级：涉及 stream 模型或连接语义时执行 `./scripts/check-repo.sh`。

## 状态记录

- 当前状态：Active
- 最近更新：2026-11-23，AF5 流股检查器通过 M3 两区转供示例的 macOS 实窗验证。见 [W48](../../devlogs/2026-11/2026-W48.md)。
- 下一步：完善 material stream 的输入、连接与结果契约，并覆盖当前用户路径的诊断和回归。
