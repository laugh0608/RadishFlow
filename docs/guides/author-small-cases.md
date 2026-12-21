---
maintenance: living
---

# Author Small Cases

更新时间：2026-12-21

## 用途

供已跑通[内置示例](run-first-flowsheet.md)的 Studio 用户手工搭建 [Mixer-Flash](#mixer-flash-小案例)、[Heater-Flash](#heater-flash-小案例) 或[固定温压回流](#从空白工程搭建固定温压回流)，并修复输入和连接问题。练习只核对演示模型的建模路径，精度边界见[模型说明](../thermo/mvp-model.md)。

## 作者入口是什么

在首页「开始」区点「创建 Mixer-Flash 小案例」或「创建 Heater-Flash 小案例」。若有未保存的更改，先选择继续或取消。继续后，Studio 新建未命名空白项目，在工作台左侧「模块」显示任务清单。

清单不写入 `FlowsheetDocument` 或撤销历史。请自行放置单元、按建议连线、填写流股输入和单元参数，再运行、保存并审阅结果。

## 任务清单如何理解

任务清单只读，按当前画布上的单元类型、流股两端、物性包、项目组分、Feed 出口组成、已提交的单元参数和最新 `SolveSnapshot` 判断进度。未完成时按画布建议补连，在检查器提交输入，再运行核对。清单不会改写项目或阻止手动运行。

各入口共用运行前检查。缺项目组分、Feed 出口 T/P/F/z 不全、组成引用未选组分或未归一、缺必要单元参数时，Studio 提示「模型输入未完成」并定位对象。物性包缺失、端口未接、流股引用失效、源汇重复、孤立流股及回路问题在「流程运行」查看诊断和恢复操作。

## 建模输入前置项

1. 空白项目不预选物性。先在「物性」页选「二元烃 Lite」及甲烷、乙烷。可按名称、化学式（如 `CH4`）或 ID 搜索。所选包与组分分别写入 `Flowsheet.thermo.property_package_id`（`binary-hydrocarbon-lite-v1`）和 `Flowsheet.components`。
2. 选包并选入至少一个组分即可点「进入流程图建模」。从「模块」选择单元，点击画布落点，核对连接建议的端点，再显式接受。必要入口绑定后才会出现对应出口建议。
3. 选中进料流股，在「检查器」添加组成。只能添加工程组分，首项初值为 1，后续为 0。`Draft` 需要提交，`Unnormalized` 需要修正或用 `Normalize composition` 显式归一化。移除工程组分前，在物性页核对引用它的流股，已提交的零分数也算引用。

只选甲烷的工程可以保存、重开并继续编辑。使用「二元烃 Lite」运行无回路序贯流程时，每股 Feed 的出口组成都需要甲烷和乙烷两项。若拓扑有效且包清单可用，「流程运行」会显示有差异的进料股数。点击后可定位到具体流股。对于纯甲烷进料，先在工程中选入乙烷，再逐股显式添加零分数乙烷。修正后手动运行即可核对结果。[求解前核对进料组成](../topics/property/component-catalog-and-selection.md#求解前核对进料组成)

## β 第二刀验收口径

以下两例保留 β 手工建模的验收方法。显式选包和组分，在检查器填写并提交组成和单元参数，运行后[保存、重开并复算](run-first-flowsheet.md#5-保存并重新打开)。核对连接、绑定和正式参数仍在，两次运行均应收敛。只看工程文件不能确认结果。

## 结果核对与案例说明 v0

手工练习和内置工程的输入不同。画布生成的流股 ID 也可能不同，例如 `stream-heater-1-outlet`。按端口与流向核对同一份 `SolveSnapshot`。内置案例的预期值与单元步骤见[结果核对](review-solve-results.md#小案例作者路径的结果核对)，交付文本见[复制与导出](review-solve-results.md#当前快照复制--导出)。

## Mixer-Flash 小案例

1. 从「创建 Mixer-Flash 小案例」进入，按[前置项](#建模输入前置项)选择物性包与两个组分。依次放置两个 Feed、一个 Mixer 和一个 Flash Drum。
2. 为两个 Feed 分别接受 `Create stream`，再接受 `Connect stream`，将出口分别接到 Mixer 的 `inlet_a` 与 `inlet_b`。
3. 创建 Mixer 出口，接到 Flash Drum 的 `inlet`，再创建 `liquid` 和 `vapor` 两条出口流股。
4. 在检查器按下表提交参数。模板值即使相同，仍须提交尚未写入的[必填参数](../reference/units-and-conventions.md#studio-运行前必填输入)。

| 对象 | 字段 | 输入 |
| --- | --- | ---: |
| Feed 1 outlet composition | methane / ethane | draft `0.2 / 0.6`，Normalize 后 `0.25 / 0.75` |
| Feed 2 outlet composition | methane / ethane | draft `0.7 / 0.1`，Normalize 后 `0.875 / 0.125` |
| Feed 1 | source temperature / pressure / molar flow | `305 K` / `130000 Pa` / 默认 `1 mol/s`，可按需显式修改 |
| Feed 2 | source temperature / pressure / molar flow | `315 K` / `120000 Pa` / 默认 `1 mol/s`，可按需显式修改 |
| Mixer | outlet pressure | `90000 Pa` |
| Flash Drum | flash temperature / pressure | `300 K` / `85000 Pa` |

按 F5。两股进料各为 1 mol/s 时，`stream-mixer-1-outlet` 应为 2 mol/s、90000 Pa，甲烷与乙烷摩尔分数为 0.5625 与 0.4375。检查 Flash 的两个出口和液相出口的 300 K、85000 Pa。改变任一进料流量后，须按新流量加权核对组成。

若要把 Flash 的液、汽出口分别接入下游同一 Mixer，见[闪蒸后混合](../topics/unitops/mixer.md#闪蒸后混合)。

## Heater-Flash 小案例

1. 从「创建 Heater-Flash 小案例」进入，按[前置项](#建模输入前置项)选择物性包与两个组分。依次放置 Feed、Heater 和 Flash Drum。
2. 创建 Feed 出口，接到 Heater 入口。创建 Heater 出口，接到 Flash Drum 入口，再为 Flash 创建 `liquid` 和 `vapor` 两个出口。
3. 在检查器提交下表输入，尤其要将 Heater 的出口温压写入正式参数。

| 对象 | 字段 | 输入 |
| --- | --- | ---: |
| Feed outlet composition | methane / ethane | draft `0.2 / 0.6`，Normalize 后 `0.25 / 0.75` |
| Feed | source temperature / pressure / molar flow | `310 K` / `130000 Pa` / 默认 `1 mol/s`，可按需显式修改 |
| Heater | outlet temperature / pressure | `358.5 K` / `90000 Pa` |
| Flash Drum | flash temperature / pressure | `300 K` / `85000 Pa` |

按 F5。先核对 Feed 的温压与组成，再看 Heater 出口是否反映所填温压。Flash 入口应来自 Heater。两个出口均为 300 K、85000 Pa，流量和等于 Feed 流量。

## 修复参数和连接

- Heater、Cooler、Valve 的出口压力不得高于已知入口压力，Mixer 取两股入口压力中较低者。检查器以有效 Feed 压力或上游显式出口压力为依据，无可靠依据时保留待检查。越界草稿不会写回或同步出口模板。Flash Drum 温压须为有限正值，不施加此入口压力上限。
- 选中流股后，`Disconnect source` 或 `Disconnect sink` 只解除唯一的一端。`Disconnect stream` 解除所有端口绑定并保留流股规格。`Delete stream` 还会删除该股。
- 单端流股只有一个合法候选时，「重连流股」直接提交。有多个时，点「选择源端口…」或「选择目标端口…」，选择后核对虚线并点「确认重连」。无候选时看悬停提示。普通候选只允许无环连接，回流见[显式连接](#接回断开的撕裂流股)。
- 单元改名可重名但不能全空白，应用后保留 ID、流股名称与绑定。删除单元前核对名称、ID 和关联流股。确认后相邻设备和流股保留，断开的端口须手动处理。已提交的删除、断开和重连可撤销或重做。

## 从空白工程搭建固定温压回流

两股新鲜进料先混合，再与回流混合。Splitter 将 60% 送回第二台 Mixer，其余经 Heater 外送。可用[固定温压回流工程]对照。

[固定温压回流工程]: ../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json

### 放置单元并连线

1. 点「新建项目」，在「物性」选择「二元烃 Lite」、Methane 和 Ethane，点「进入流程图建模」。
2. 从「模块」放置两台 Feed、两台 Mixer 和一台 Heater。在「流程运行」展开「建模：Splitter 与显式连接」，点「放置 Splitter」后到画布定位。
3. 在检查器提交两台 Feed 和 Heater 的出口温压 300 K、650000 Pa，两个 Mixer 的出口压力 650000 Pa，以及 Splitter 的 `outlet_a` 分流比例 0.6。
4. 在显式连接区逐行选源、汇端口，填流股 ID，点「确认连接」。每个入口只能接一股，已占用时核对入口编号。

| 流股 ID | 源端口 | 汇端口 |
| --- | --- | --- |
| `s-fa` | `feed-1.outlet` | `mixer-1.inlet_a` |
| `s-fb` | `feed-2.outlet` | `mixer-1.inlet_b` |
| `s-fresh` | `mixer-1.outlet` | `mixer-2.inlet_a` |
| `s-circulation` | `mixer-2.outlet` | `splitter-1.inlet` |
| `s-recycle` | `splitter-1.outlet_a` | `mixer-2.inlet_b` |
| `s-bleed` | `splitter-1.outlet_b` | `heater-1.inlet` |

### 创建产品流股并填写进料

显式连接须有汇端口，产品没有下游。接好 `s-bleed` 后回到画布，查看 **1 条建议**。

- 聚焦画布按 Tab，或在底部「建议」点「预览：创建出口流股」。核对 `heater-1.outlet` 后选「接受并创建」。
- 若已报出口未连接，也可定位 `heater-1:outlet`，执行 `Create outlet stream`。

任选其一，核对 **7 条流股、13/13 个端口**。ID 可能带后缀，按出口识别产品。

从项目树逐股选进料，在检查器添加组分并提交表中各值。先填 Feed 再连线时，流股可能保留模板温压。求解优先用 Feed 出口温压，流量和组成取自流股，可在「流程结果」核对。

| 流股 | 流量（mol/s） | 甲烷摩尔分率 | 乙烷摩尔分率 |
| --- | ---: | ---: | ---: |
| `s-fa` | 2 | 0.8 | 0.2 |
| `s-fb` | 3 | 0.2 | 0.8 |

### 应用回流计划并复算

1. 默认无环计划指出 `mixer-2` 与 `splitter-1` 成环。保留连线，在「流程运行」选「分块回流（固定温压）」，设 300 K、650000 Pa，预算 500。
2. 点「添加撕裂流股绑定…」，选 `s-recycle`。核对 `splitter-1.outlet_a → mixer-2.inlet_b`，点「应用计划」。待「拓扑与绑定已就绪」后保存 v4，按提示确认所需能力。F5 用已应用计划。
3. 按 F5，核对循环、回流、产品流量依次为 12.5、7.5、5 mol/s。产品甲烷、乙烷摩尔分率为 0.44、0.56。重开应无快照，按 F5 复核相同结果。

本例只核对固定温压下的物料收支。手算与实窗记录见 [W50](../devlogs/2026-12/2026-W50.md#2026-12-12-从空白工程搭建固定温压回流)。

### 对照回流初值草稿与实际运行

用[固定温压回流工程]副本，保留进料、回流比例 0.6 和默认尺度。初值是迭代前假设的回流组分摩尔流量。

1. 按 F5，查看「流程运行」第 4 块的「本次回流初值」。默认零初值需 48 次迭代、1 次独立复核。
2. 在 `s-recycle` 下勾选「显式组分初值」，填 `ethane` 1、`methane` 10 mol/s。用鼠标切换输入框，按 Enter 会尝试应用整份计划。
3. 保留草稿按 F5，仍为零初值、48 次迭代。保存只写正式计划，草稿留在当前窗口。
4. 点「应用计划」。旧结果过期，物理输入修订不变。按 F5 核对显式初值、49 次迭代、1 次独立复核、回流 7.5 mol/s、产品 5 mol/s。
5. 保存 v4 并重开。初值已恢复，无求解快照。按 F5 复核第 4 步结果。

### 修正回流初值与尺度草稿

另开[固定温压回流工程]副本，按 F5。在 `s-recycle` 下勾选「显式组分初值」和「显式逐组分尺度」。单位为 mol/s。

1. `methane` 初值填 `-10.00`，按 Enter。原文和焦点保留，提示标明流股、组分和范围。改过数值后，须应用或放弃草稿才能切换规则或移除绑定。
2. `methane` 尺度填 `0`，初值改为 `10`。两者须有限，初值非负，尺度为正。此时不能应用。F5 仍用零初值和默认尺度，迭代 48 次、复核 1 次。保存只写正式计划，保留草稿。
3. `methane` 尺度改为 `0.25`，保留 `ethane` 初值 0、尺度 1。按 Enter 应用，再按 F5。第 50 次仅绝对残差达标，第 51 次两项均达标，另复核 1 次。保存重开按 F5，回流仍为 7.5，产品仍为 5。

`methane` 改用 kmol/h 时，填初值 `36`、尺度 `0.9`，应用后 SI 值相同。单位后缀须与所选单位一致。

### 纠正块外的撕裂绑定

1. 在[固定温压回流工程]副本中把绑定从 `s-recycle` 改为 `s-bleed`，点「应用计划」。按 F5，核对 `splitter-1.outlet_b → heater-1.inlet`。它通往下游，位于循环块外。
2. 在 `s-bleed` 下点「移除此绑定」，保留连线。若提示循环块缺少绑定，用「添加撕裂流股绑定…」选 `s-recycle`。已有回流绑定则保留。
3. 应用前 F5 仍失败。点「应用计划」再按 F5，核对回流 7.5 mol/s、产品 5 mol/s。

### 纠正同块的多条撕裂绑定

若项目打开失败，错误指向 `tears[1].streamId` 且提示 `duplicate stream identity`，说明同一流股被重复列入计划。请在生成副本的一端去重后重新打开。原工作区和当前结果仍保留。以下步骤用于可打开的两股不同流股。

1. 在[固定温压回流工程]副本中再绑定 `s-circulation` 并应用。同块只能绑定一股，两种顺序按 F5 都会失败。
2. 保留从 `splitter-1.outlet_a` 返回 Mixer 的 `s-recycle`，只在 `s-circulation` 下点「移除此绑定」。保留两股连线。
3. 误删回流绑定时，用「添加撕裂流股绑定…」重选 `s-recycle`。只剩回流绑定后，应用并按 F5，核对回流 7.5 mol/s、产品 5 mol/s。

### 修正块内的撕裂方向

1. 在[固定温压回流工程]副本中保留连线，把绑定从 `s-recycle` 改为 `s-circulation` 并应用。
2. 「已应用计划」指出 `mixer-2.outlet → splitter-1.inlet` 方向不受支持。按 F5 无正式结果。
3. 移除正向绑定，改选 `s-recycle`，核对 `splitter-1.outlet_a → mixer-2.inlet_b`。应用后按 F5，回流为 7.5 mol/s。

### 恢复缺失的撕裂绑定

1. 在[固定温压回流工程]副本的「流程运行」里，点 `s-recycle` 下的「移除此绑定」。保留连线，应用、保存并重开。
2. `mixer-2`、`splitter-1` 缺少绑定，按 F5 无正式结果。用「添加撕裂流股绑定…」选 `s-recycle`，核对 `splitter-1.outlet_a → mixer-2.inlet_b`。
3. 应用前，运行和保存仍用未绑定的计划。点「应用计划」后保存并按 F5，核对 48 次迭代和 1 次独立复核。

### 改绑已不存在的撕裂流股

1. 若「流程运行」显示「失效的流股 ID」，先核对计划记录的端口。流股仍在、只断了连线时，按下节复接。
2. 在失效条目点「改绑回流流股…」。例如将 `s-old-return` 改绑到 `splitter-1.outlet_a → s-recycle → mixer-2.inlet_b`。没有候选时检查实际连接和其他绑定。若有数值草稿，先应用或放弃。
3. 核对初值和尺度，点「应用计划」再按 F5。应用前，运行和保存仍用旧 ID。保存修复后的计划，重开后须重新运行。

### 接回断开的撕裂流股

在副本中对 `s-recycle` 点「断开流股」。已接端口从 13 个降到 11 个，旧结果过期。保存重开后，流股和原绑定仍在，「流程运行」提示「拓扑与绑定未就绪」。

1. 展开「建模：Splitter 与显式连接」。普通重连只提供无环候选。
2. 选源端口 `splitter-1.outlet_a` 和汇端口 `mixer-2.inlet_b`，输入原流股 ID `s-recycle`，点「确认连接」。无需删除流股或重建撕裂绑定。
3. 核对已接端口恢复至 13/13，保存后按 F5。在「流程结果」读取回流 7.5 mol/s 和产品 5 mol/s。公开工程的回流输入仍为 79 mol/s，复算不会用结果覆盖它。

### 核对高回流收敛与迭代预算

打开[固定温压回流工程]副本。保留两股进料、零初值、默认尺度和 500 次迭代预算。在 `splitter-1` 的 `Outlet A split fraction` 输入下表比例，按 Enter 提交，再按 F5。每次在「流程运行」查看第 4 块，在「流程结果」查看三股流量，单位为 mol/s。

| 比例 | 循环 `s-circulation` | 回流 `s-recycle` | 产品 `s-product` | 迭代 / 独立复核 |
| --- | ---: | ---: | ---: | ---: |
| 0.9 | 50 | 45 | 5 | 229 / 1 |
| 0.95 | 100 | 95 | 5 | 469 / 1 |

保持 0.95，在「流程运行」把「迭代预算」改成 468，按 Enter 应用，再按 F5。第 468 次的缩放残差已达标，最大绝对残差约为 1.05146e-10 mol/s，仍超过 1e-10 mol/s。此次无独立复核，也无正式结果。

将预算改为 469，应用并复算。最后一次迭代同时通过两个门槛，随后独立复核 1 次，完整轨迹共 470 个样本。上表和 TXT 中的流量均有舍入。要核对回流组分误差，展开「末次组分」和「原始 SI 精度」，读取「Splitter 返回出口」，或用 CLI v4 查看 `returned.components`。

### 区分全回流与高回流失败

在工程副本中保持两股新鲜进料合计 5 mol/s、零初值和 500 次迭代预算。选中 `splitter-1`，在检查器的 `Outlet A split fraction` 输入下表数值，每次按 Enter 提交，再按 F5。在「流程运行」核对本次运行号和原因，展开「诊断依据」可读原始错误与代码。

| 回流比例 | 运行结果 | 如何判断 |
| --- | --- | --- |
| `1` | 全回流无有限稳态 | 外送量为零，新鲜进料持续流入，无法闭合物料收支。求解在回流迭代前停止。增加迭代预算无法解决。 |
| `0.99` | 迭代预算耗尽 | 仍有外送通道。第 500 次试算的最大绝对残差约为 0.0183974 mol/s，超过 1e-10 mol/s，未进入独立复核。 |
| `0.6` | 复算收敛 | 恢复原比例后，重新运行才会生成新快照。核对回流 7.5 mol/s、产品 5 mol/s。 |

两次失败均无正式结果。「流程结果」中的复制和导出按钮保持禁用。「上次导出」记录此前写出的快照及路径。要对照恢复结果，请在复算成功后另选文件名导出。

### 核对零回流与零进料

使用[固定温压回流工程]副本。先将 `splitter-1` 的 `Outlet A split fraction` 设为 0，按 Enter 提交，再按 F5。保留全部连接和撕裂绑定。在「流程运行」的第 4 块，零流试值采用本次混合进料 `s-fresh` 的组成，甲烷 0.44、乙烷 0.56 mol/mol。此时回流中两种组分的摩尔流量均为零，产品仍为 5 mol/s。

把分流比例恢复为 0.6。在左侧项目树选择 Fresh feed A 或 Fresh feed B，在检查器修改「总摩尔流量」，保留各自的温度、压力和组成。按表从上到下操作，每次提交后按 F5。表内流量均为 mol/s。

| A 进料 | B 进料 | 回流 | 产品 | 产品中甲烷 / 乙烷 |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 3 | 4.5 | 3 | 0.6 / 2.4 |
| 0 | 0 | — | — | 无正式结果 |
| 2 | 0 | 3 | 2 | 1.6 / 0.4 |
| 2 | 3 | 7.5 | 5 | 2.2 / 2.8 |

两股都停供时，「流程运行」提示新鲜进料总流量必须为有限正值。展开「诊断依据」可见 `solver.partitioned.nonpositive_fresh_flow`。恢复任一股供料后重新运行，成功后才可复制或导出新结果。

## 恢复串联回流

若[串联工程](../../examples/flowsheets/fixed-tp-q7-serial-recycle.rfproj.json)副本提示「切开 s-recycle 后仍有循环依赖」，先查连线。列出的是切开前的循环块成员。每块只支持一条绑定。

1. 若 `s-fresh` 与 `s-product-2` 的去向接反，分别点「断开流股」。
2. 在「建模：Splitter 与显式连接」用原 ID 复接 `mixer-1.outlet → s-fresh → mixer-2.inlet_a` 和 `splitter-2.outlet_b → s-product-2 → heater-1.inlet`。
3. 保留 `s-recycle`。第二块提示缺少绑定时，点「添加撕裂流股绑定…」选 `s-recycle-2`，再点「应用计划」。按 F5 核对两段回流分别为 7.5 和约 1.667 mol/s，最终产品为 5 mol/s。

## 常见误解

- 本文“接受 `Connect stream` / `Create stream`”均指先打开预览、核对端点或完整模板，再显式接受。Canvas 点击或 Tab 只进入预览；有草稿或预览已过期时不能提交。接受后经正式文档命令写回一次，忽略不消除输入问题，也不自动运行。
- 单元参数必须显式提交；仅在输入框中修改草稿不会改变运行结果。
- 如果拓扑已完成但 Feed composition 未提交，普通 Studio 入口会先以“模型输入未完成”阻断，并聚焦到该 Feed outlet stream；`solver.step.stream_input` 仍保留给已经进入求解阶段的流股输入失败或外部不一致项目诊断。

## 相关文档

[启动 Studio](studio-quick-start.md) · [保存与重开](run-first-flowsheet.md#5-保存并重新打开) · [审阅结果](review-solve-results.md) · [画布交互契约](../architecture/canvas-interaction-contract.md)
