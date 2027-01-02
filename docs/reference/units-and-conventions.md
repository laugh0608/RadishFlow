---
maintenance: living
---

# Units And Conventions

更新时间：2026-12-26

## 目的

本文档用于收口当前仓库中最常用、最稳定的物理单位、字段后缀和表示约定。

它回答的是：

- 物理量默认用什么单位
- 流股组成怎么表示
- 相标签和相区间怎么表示
- 常见字段名中的后缀各自是什么意思

它不替代更完整的对象格式说明；项目文件和结果 DTO 的详细字段见独立 reference 文档。

## 单位系统演进边界

单位系统的设计与切片由 [单位总纲](../topics/units-and-quantity-system.md) 维护。U1 已交付共享量 / 单位定义与转换；U2 已接通项目单位、个人默认、临时视图覆盖及首批温压流量的输入单位选择、数值会话和保存保护。U3 首批已接通结果表、只读变量浏览、结果详情 / 比较及已有复制 / 文本导出；I5 按已确认条件补验，完整验收尚未收口。项目数值字段和 CLI v1 / v2 的 SI 含义保持不变。

非 SI 输入经公共转换边界进入核心 SI；纯显示切换不改变物理输入修订或结果有效性。草稿保留本次输入单位，不能按新显示单位重新解释。质量 / 摩尔、表压和体积基准等仍需必要上下文，当前不自动补充。

U3 只读数量采用 6 位有效数字与目录单位标签，去除无意义尾零，极小 / 大值使用科学计数法；这属于显示舍入，不改变 SI 原值或编辑原文。结果页与变量浏览跟随项目单位，Inspector 最新结果可使用现有临时视图覆盖；复制 / 导出固定采用发起时捕获的项目单位，不消费临时覆盖。组成 / 相分率标注摩尔基准，比较温差使用独立温差语义；缺失与转换失败分别表示。具体范围见 [输出一致性](../topics/units/output-and-consumer-consistency.md#u3-首批实现与验证2026-10-07)。

## U1 公共转换入口

实现位于 `rf-types::units`，不依赖 UI 或求解器。例如：

```rust
use rf_types::units::{MeasurementUnit, QuantityKind, to_canonical};
let temperature_k = to_canonical(
    26.85, QuantityKind::AbsoluteTemperature, MeasurementUnit::Celsius,
)?;
```

字段元数据给出 QuantityKind，目录给出规范 / 可用单位及稳定 ID，调用者不按标签自行查系数。量与首批单位列表、偏好归属及迁移边界以 [单位专题](../topics/units/catalog-and-conversion.md#u1-实现范围与调用) 为准。

转换后的值仍需正式输入校验；转换成功不表示组成归一、温压合法或模型就绪。温差使用独立单位身份，表压 / 质量与摩尔 / 标准体积等识别项只提供缺上下文错误，不自动补标准条件。

## 物理单位

当前核心模型、项目数值字段与 CLI 使用以下规范单位；GUI 已接入字段可按明确标签输入和显示非 SI 值。

| 量 | 当前单位 | 典型字段 |
| --- | --- | --- |
| 温度 | `K` | `temperature_k` |
| 压力 | `Pa` | `pressure_pa` |
| 总摩尔流量 | `mol/s` | `total_molar_flow_mol_s` |
| [功率](../topics/units/catalog-and-conversion.md#公共功率单位) | `W` | `heat_duty_w`、`heat_duties_w`，PR76 加热器可按 kW 输入和显示 |
| 摩尔焓 | `J/mol` | `molar_enthalpy_j_per_mol` |
| 摩尔热容 | `J/(mol*K)` | `liquid_heat_capacity_j_per_mol_k`、`vapor_heat_capacity_j_per_mol_k` |
| 泡点压力 | `Pa` | `bubble_pressure_pa` |
| 露点压力 | `Pa` | `dew_pressure_pa` |
| 泡点温度 | `K` | `bubble_temperature_k` |
| 露点温度 | `K` | `dew_temperature_k` |

补充约束：

- 压力默认按绝压理解
- 温度默认按绝对温标理解
- `°C`、`bar`、`kmol/h` 等只在已接入的输入 / 显示边界转换；核心字段、持久化数值与既有 API 仍为 SI

## 当前 MVP 单元参数字段

下表列出检查器中的常用参数。温压字段以 SI 单位为后缀，分流比例为无量纲量。

| 单元 | 字段 | 单位 | 语义 |
| --- | --- | --- | --- |
| `Feed` | `outlet_temperature_k` | `K` | source outlet 温度，同步 Feed outlet 模板 |
| `Feed` | `outlet_pressure_pa` | `Pa` | source outlet 绝压，同步 Feed outlet 模板 |
| `Heater` / `Cooler` | `outlet_temperature_k` | `K` | 目标 outlet 温度 |
| `Heater` / `Cooler` | `outlet_pressure_pa` | `Pa` | 目标 outlet 绝压，不高于已连接 inlet pressure |
| `Mixer` | `outlet_pressure_pa` | `Pa` | 目标 outlet 绝压，不高于两股已连接 inlet pressure 的较低值 |
| `Valve` | `outlet_pressure_pa` | `Pa` | 目标 outlet 绝压，不高于已连接 inlet pressure |
| `Flash Drum` | `outlet_temperature_k` | `K` | flash temperature，同步 liquid / vapor outlet 模板 |
| `Flash Drum` | `outlet_pressure_pa` | `Pa` | flash pressure，同步 liquid / vapor outlet 模板 |
| `Splitter` | `outlet_a_split_fraction` | `1` | 分到 A 出口的比例，有限且在 `[0, 1]` 内 |

Studio 将参数写入工程模型，提交温压时同步对应的出口流股模板。Feed 的温压逐项取已提交的单元参数，未指定时才取流股值。单元参数存在但无效时直接报告问题。其他单元要求显式提交的参数见[运行前必填输入](#studio-运行前必填输入)。

当前不引入完整单元参数表，也不把这些字段扩展成第二套单位系统。

### 检查器显示值与正式参数

检查器按下表区分参数来源。Feed 的有效温压另按上面的优先级检查。

| 层级 | 来源 | 是否已显式指定 |
| --- | --- | --- |
| 已提交单元参数 | `UnitOperationParameters` 中的字段，例如 `outlet_temperature_k` | 是 |
| outlet stream 模板值 | 已连接 / 已创建 outlet stream 当前的 `temperature_k` 或 `pressure_pa` | 否，除非用户提交后写入单元参数 |
| 内置默认显示值 | 单元类型给出的正有限默认值 | 否，除非用户提交后写入单元参数 |

因此，检查器显示一个可用数值不等于该参数已被显式指定。模板 / 默认值标为“继承”，未编辑时不计入未提交输入，但可应用成为正式参数；此时即使物理值相同，也生成 `DocumentCommand::SetUnitParameter`，写入 `UnitOperationParameters`、推进 revision 并刷新 readiness。已指定值的真正等价输入则不新增工程修订。

温度 / 压力约束按转换后的绝对 SI 值判断：温度高于 `0 K`、压力高于 `0 Pa`；`-10 °C` 可对应合法的 `263.15 K`。这些物理边界不是当前输入单位标签，界面仍明确标出本次输入单位与提交后显示单位。

这条规则适用于当前可编辑单元参数：Feed source T/P、Heater / Cooler outlet T/P、Valve outlet P、Mixer outlet P，以及 Flash Drum flash T/P。无效草稿仍不能写回项目；已进入项目文件的无效参数则由正式求解诊断报告。

## Studio 运行前必填输入

Studio 依据当前流程图和已应用计划检查建模输入。拓扑无效时暂不检查依赖连接的进料字段，仍检查项目组分和流股组成。撕裂绑定另由分块计划检查。

| 对象 | 必填输入 | 约束 |
| --- | --- | --- |
| Project | `Flowsheet.components` | 至少选择项目组分；composition 引用的 component 必须在项目组分列表中 |
| Feed 有效温度 | 单元 `outlet_temperature_k` 或流股 `temperature_k` | 有限且大于 0 K，单元值优先 |
| Feed 有效压力 | 单元 `outlet_pressure_pa` 或流股 `pressure_pa` | 有限且大于 0 Pa，单元值优先 |
| Feed 出口流股 | `total_molar_flow_mol_s` | 单位 mol/s。固定温压分块、物料 EO 和 Mixed 计划允许有限非负值，其余计划要求逐股有限且大于零 |
| Feed 出口流股 | `overall_mole_fractions` | 零流量也须有组成。分率须为 `[0, 1]` 内的有限值，总和归一到 `1`，引用已选项目组分 |
| `Heater` / `Cooler` | `outlet_temperature_k`、`outlet_pressure_pa` | 通常显式提交。单相显热计划可继承压力，指定热负荷时由求解确定出口温度，两种热规格互斥 |
| `Flash Drum` | `outlet_temperature_k`、`outlet_pressure_pa` | 分别表示 flash temperature / pressure，必须进入 `UnitOperationParameters` |
| `Mixer` / `Valve` | `outlet_pressure_pa` | 显式提交。单相显热计划的 Mixer 可继承压力 |
| `Splitter` | `outlet_a_split_fraction` | 固定温压分块须显式提交。物料 EO 反算中由计划释放的比例由求解确定 |

固定温压分块按本次新鲜进料总量检查供料，初始化时要求总量有限且大于零。输入通过后仍须检查方法适用范围。物性包、缓存和授权由运行入口处理。[进料规则与适用范围](../topics/modeling-assistance-and-specifications.md#六类单元的真实契约) · [零流案例](../guides/author-small-cases.md#核对零回流与零进料)

## 流股组成约定

当前流股组成统一表示为摩尔分率：

- 字段名：`overall_mole_fractions`
- 语义：各组分在整体流股中的摩尔分率
- 当前阶段不引入质量分率或体积分率切换

当前稳定规则：

- 分率必须有限
- 分率必须非负
- 分率和必须归一到 `1`

### 进料组成和物性包清单

空组成与显式零分数含义不同。流股检查器添加首项时初值为 1，后续新增项为 0。若包要求甲烷和乙烷，纯甲烷应包含 `methane=1` 与 `ethane=0` 两项。归一化只调整已有项的比例，不能补齐缺少的组分。

无回路序贯计划显式选包并可读到清单时，「当前问题」可按进料提示组分差异。差异提示本身不阻止显式运行。实际执行还会校验物性系统要求，未核对清单时也可能在 Feed 失败。[项目组分与逐股检查](../topics/property/component-catalog-and-selection.md#求解前核对进料组成)

各层对已填写分数的要求如下。

- `rf-thermo` / `rf-flash` 的直接数值 API 会拒绝未归一组成
- UI 草稿态允许用户先编辑，再显式归一或提交
- 运行前若文档流股总体组成未归一，Studio 当前会阻塞运行

## 相标签约定

当前阶段只保留三类正式相标签：

- `overall`
- `liquid`
- `vapor`

它们分别用于：

- `overall`：整体流股或整体结果摘要
- `liquid`：液相结果
- `vapor`：气相结果

当前不引入：

- 多液相标签
- 固相标签
- 自定义相名体系

## 相区间约定

当前 `phase_region` 使用以下稳定词汇：

- `liquid-only`
- `two-phase`
- `vapor-only`

它表示的是在当前 `T / P / z` 条件下，体系落在的最小相区间判断。

与之配套的结构化窗口为：

- `bubble_dew_window`

当前窗口内至少包含：

- `phase_region`
- `bubble_pressure_pa`
- `dew_pressure_pa`
- `bubble_temperature_k`
- `dew_temperature_k`

当前 UI 和结果审阅层应继续只读消费这些 DTO，不在 shell 或展示层再分叉第二套相平衡判断。

再补三条稳定约束：

- `phase_region` 属于窗口语义，不直接等价于最终会显示几行 phase rows
- zero-flow 的单相 flash 对侧 outlet 当前允许 `bubble_dew_window` 缺席
- 结果消费层看到缺席窗口时应按缺席处理，不补造默认边界

## 结果字段读取约定

当前结果区里最容易混淆的是 `H`、`phase rows` 和 `bubble_dew_window`。

稳定规则：

- `H` 只表示已物化的 `molar_enthalpy_j_per_mol`
- 若某股流没有 `H`，当前 consumer 应按缺失处理，不在 shell 中补算
- `bubble_dew_window` 表示当前 overall composition 的平衡边界窗口
- source stream、非 flash 中间流股、flash outlet，以及 step 输入/输出都应继续沿同一份结果 DTO 被消费

更完整的结果 DTO 语义见：

- `docs/reference/solve-snapshot-results.md`

## 字段后缀约定

当前仓库中的字段命名会尽量把单位直接写进后缀。

常见后缀如下：

| 后缀 | 含义 | 示例 |
| --- | --- | --- |
| `_k` | Kelvin 温度 | `temperature_k` |
| `_pa` | Pascal 压力 | `pressure_pa` |
| `_mol_s` | 每秒摩尔流量 | `total_molar_flow_mol_s` |
| `_j_per_mol` | 摩尔量上的能量 | `molar_enthalpy_j_per_mol` |
| `_j_per_mol_k` | 摩尔热容 | `liquid_heat_capacity_j_per_mol_k` |

规则：

- 字段名应优先表达真实物理量和单位
- 不应把单位只留在注释或调用约定里
- 新增字段若属于稳定边界，优先沿用这一套后缀风格

## 当前 MVP 默认假设

以下约定当前已经进入正式口径：

- 温度单位：`K`
- 压力单位：`Pa`
- 流量单位：`mol/s`
- 组成表示：摩尔分率
- 相标签：`overall / liquid / vapor`
- 焓值参考温度：当前 MVP 基线固定为 `298.15 K`

当前热力学 / 闪蒸的焓值仍是 MVP 显热基线，不代表完整参考态、潜热或工程准确性。公式、Mixer / Valve 近似、样例身份与数据适用范围统一见 [热力学模型](../thermo/mvp-model.md)，使用 SI 字段后缀本身不证明物理模型有效。

## 相关文档

- `docs/guides/studio-quick-start.md`
- `docs/guides/run-first-flowsheet.md`
- `docs/guides/review-solve-results.md`
- `docs/reference/solve-snapshot-results.md`
- `docs/thermo/mvp-model.md`
- `docs/mvp/scope.md`
