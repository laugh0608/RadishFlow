---
maintenance: living
status: partial
statusNote: PR76 无回路编辑区已支持从外送图符定位流股，通用初值、调和与复制器仍属规划。
---

# Material Stream 物流股专题

更新时间：2026-12-26

> 迭代切片和优先级见[当前状态](../../status/current.md)。

## 用途

供模型、流程求解和 Studio 开发者核对物料流股的身份、连接、输入、结果与诊断。本文给出后续交互的设计依据，能量流、信号流、动态状态历史及工业数据采集另议。

## 专题层级

- 层级：二级功能
- 父专题为[流程图建模与求解](../flowsheet-modeling-and-solve.md)，与[结果审阅](../results-review-diagnostics.md)、[物性基础](../property-basis-and-components.md)协同。

## 专题目标

- Material Stream 是当前 flowsheet 的物料连接和结果审阅基础对象。
- 用户能显式输入 source stream 的 T/P/F/z，并在运行后审阅 current snapshot 的 stream result。
- 连接、readiness、结果表和 Inspector 使用同一 stream id / command 口径。

## 物流与单元模块的关系

2026-12-26 确认设计方向。**每股物料都是独立的工程对象，拥有稳定的流股 ID。** 单元模块通过端口生产或接收物料。画布可以把一股物流画成连线，也可以在它的末端绘制产品图符。两处选择、表格行和检查器都指向同一股物流，显示图符不新增计算单元。

[对象模型](../../../crates/rf-model/src/lib.rs)分别保存流股与单元，`UnitPort` 引用 `StreamId`。[物料连接](../../../crates/rf-flowsheet/src/lib.rs)校验通过后，每股物流恰有一个上游物料出口，至多有一个下游物料入口。[工作台 03 建模案例](../../architecture/studio-workbench-03-modeling.md#m04-拓扑事务)允许先保存未接完的流股，缺少来源时不能作为外送。断开或删除设备保留流股身份，改接须核对来源与已有规格。以下三类信息可以同时存在，应分别判断。

### 物料去向与边界

| 场景 | 画布与检查器应表达的含义 |
| --- | --- |
| 进料单元 F-101 供给 S-01 | 单元提供进料条件，流股承载物料状态。温压覆盖、流量与组成沿用 [Feed 输入规则](../unitops/feed-source.md#输入与检查依据)。 |
| S-02、S-03 连接两个单元 | 过程物流可单独查询、定位和引用。上游出口与下游入口引用同一流股，编辑范围由[字段写入规则](../variable-browser/single-value-editing.md)决定。 |
| 已有有效上游，未绑定物料下游 | 拓扑可推断流程出口。产品、放空等用途取决于工程定义。用途未知时只显示外送，保留继续连接的入口。 |
| 单元出口未绑流股、流股缺上游、引用失效或端点重复 | 保留原连接诊断和修复入口。不能据此生成产品。断开目标端后保留原 ID 和[重连能力](../flowsheet-modeling-and-solve.md#候选与提交规则)。 |

工作台 03 精细稿用 S-04、S-05 表示[四组分无回路样例](../../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json)的气、液产品。[PR76 编辑区](../../../apps/radishflow-studio/src/studio_gui_shell/panels/canvas/outlets.rs)在画布空间允许时，为只绑定一个受支持物料出口的流股显示外送图符。出现下游绑定或多个来源时不画该图符。图符与物流线定位同一流股，不增加设备或复制状态。样例仍为 4 个单元、5 股物流。[回流样例](../../reference/headless-cli-v17.md)还含放空，不能把每个出口都当成产品。若画布已有显式产品块，同一出口只画一次。

### 求解角色与赋初值

[撕裂计划](recycle-and-block-execution.md#依赖图块计划与撕裂)在原流股和源、汇端口上指定迭代位置。求解时切断迭代依赖，物料去向仍保留。撕裂流仍是内部物流，外部衡算不多算一进一出。

后续设计赋初值与物流调和时，应分列已提交的工程规格、指定初值、迭代估计、调和候选和当前有效结果。各自标明来源与适用工况。初值只供相应计划启动，候选须经确认才能写入允许修改的规格。改接端口或切换计划后重新核对绑定和结果资格。已有的[单撕裂初值](../../../crates/rf-solver/src/pr76_recycle.rs)只覆盖限定求解路径。

### 状态引用与实际分流

若物流复制器只读状态，S-04 可以同时显示「产品外送」和「被引用」。引用不占用物料入口，不改变物料去向，也不增加一次外部流量。实际分走物料应使用[分流器](../flowsheet-modeling-and-solve.md#子专题)，按各出口追踪物料收支。

复制器进入实现前，再明确可引用字段、取值时机、依赖顺序、循环引用处理和失效提示。源流股删除或结果过期后，引用方应指出原来源与失效原因，禁止按同名对象自动重绑或继续显示旧值为当前结果。身份规则参照[稳定引用](../variable-browser/stable-references.md)。

### 后续开发与验收

1. **先核对画布和命令。** 从产品图符、连线和表格回到同一流股。断开、重连、删除和撤销分别核对端口、图符、对象计数与旧结果失效。用[未绑定出口](../unitops/feed-source.md#修复未绑定出口与工程撤销)作反例。
2. **接入初值或调和时**，用带回流的工程核对源、汇和撕裂位置。更换端口后拒绝旧绑定，试算失败或放弃候选时保留原规格。
3. **接入状态引用时**，对照只读引用与真实分流。前者增删引用后外部总量不变，后者逐出口核对总量和组分。另验来源失效、重名重建和恢复。

上述方向不改变当前工程格式、求解计划或公开接口。第二、三项未排期。

## 规划衔接

工程规格和结果保持 SI / 摩尔基准。输入、显示换算和已覆盖的单位集见[单位系统](../units-and-quantity-system.md)。质量、摩尔及体积基准之间的换算另需物性上下文。[设备任务](../equipment-design-and-rating.md)引用流股时必须携带工况来源与有效性。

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

- 当前物料流股专题未覆盖质量分率、体积分率和动态历史。
- 物流线视觉不代表自由连线编辑器已完成。

## 范围

本专题纳入：

- Material stream identity、T/P/F/z、overall / phase result。
- source-only / sink / terminal stream 语义。
- 每股物流校验一个物料源和至多一个物料汇。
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

单元只读入口状态，隔离试算并显式返回出口状态。TP、PH 等路径按单元规格和[物性包能力](../../reference/headless-cli-v17.md)选择。验收时让多个试算读取同一入口，核对彼此独立、出口与下游输入一致。变更温度、压力、组成或物性配置后，旧相态与焓不得作为新状态结果使用。

## 分阶段切片

| 阶段 | 目标 | 退出标准 |
| --- | --- | --- |
| M1 | 当前 MVP stream 冻结 | 在三类小流程中逐股验证进料、过程和终端物流的允许输入、只读限制与结果审阅 |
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

- 2026-11-23，AF5 流股检查器通过 M3 两区转供示例的 macOS 实窗验证。见 [W48](../../devlogs/2026-11/2026-W48.md)。
- 2026-12-26，[工作台 03 精细稿](../../architecture/designs/reviews/2026-12-26-studio-workbench-03-detail/README.md#从进料追到产品)已离屏核对进料、过程与产品物流定位，以及删除后空端口诊断与撤销。原生产品图符和命令映射仍待验证。
