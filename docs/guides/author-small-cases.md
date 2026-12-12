# Author Small Cases

更新时间：2026-12-12

> 本文用于运行与验证当前 MVP 用户路径。内置样例与历史 `official` 称谓表示仓库演示 / 回归案例，运行成功不构成工程精度验证；解释结果前请阅读 [模型与样例边界](../thermo/mvp-model.md)。

## 用途

从 Studio 首页可以按任务清单搭建 [Mixer-Flash](#mixer-flash-小案例) 和 [Heater-Flash](#heater-flash-小案例)，也可以用「新建项目」手工搭建[固定温压回流](#从空白工程搭建固定温压回流)。
读者：第一次跑通内置示例后，想自己从空白项目搭一个小流程的用户、测试人员和开发者。
不包含：项目向导设计、自动建模、自由连线、自动布线、完整参数表、完整报表系统或发布计划。

## 作者入口是什么

Home 左侧 `开始` 区当前提供两个小案例作者入口：

- `创建 Mixer-Flash 小案例`
- `创建 Heater-Flash 小案例`

点击后，Studio 会：

1. 若当前工作区有未保存更改，先进入继续 / 取消确认。
2. 创建一个未命名空白项目。
3. 进入 Workbench 并切到左侧 `模块` 面板。
4. 在 `模块` 面板显示对应小案例任务清单。

它不会自动生成 flowsheet，不会替用户放置单元，不会写 `FlowsheetDocument`，也不会进入 undo。后续仍需要用户按现有 `模块 -> 放置单元 -> suggestion -> 流股输入 -> 单元参数 -> 运行 -> 保存 -> 结果审阅` 工作流完成案例。

## 任务清单如何理解

任务清单是只读提示层。每个任务的完成状态来自当前 canvas view：

- 当前已存在的 unit kind，例如 `feed`、`mixer`、`heater`、`flash_drum`
- 当前 material stream 的 source / sink 端点绑定
- 当前项目级物性包和项目组分是否已选择
- 当前 Feed outlet composition 是否已经提交
- 当前 Feed / Mixer / Heater / Flash Drum 的必要参数是否已经提交
- 当前是否已有最新 `SolveSnapshot`

清单不会成为真相源，也不会反向修正文档。如果清单显示未完成，应回到 Canvas suggestion、Inspector 参数或运行结果中完成正式操作。

手动运行按钮不再由这个清单阻断。无论是否从 Home 小案例入口进入，运行前都会使用通用 `Flowsheet` readiness 处理建模输入缺失：缺项目组分、Feed source stream T/P/F/z 未就绪、composition 引用未选项目组分或未归一、必要单元参数未提交，都会显示“模型输入未完成”并聚焦到具体对象。缺 property package 仍交给正式 Run Panel package resolution 诊断；缺 material port 绑定、坏 stream reference、重复 source / sink、orphan stream、cycle 等结构性连接 / 拓扑问题继续由正式 Run Panel 诊断 / recovery 承载。

## 建模输入前置项

空白项目不会预写默认物性包或默认组分。开始放置单元前，先完成项目级输入选择：

- 在顶部「物性」页选择内置包，在「项目组分」按名称、分子式或 ID 搜索。例如输入 `CH4` 可找到甲烷。选择包和至少一个工程组分后可进入流程图建模。
- 左侧 `项目` 面板显示当前物性包 label 和 `项目组分` 摘要，供建模时扫读；项目级输入编辑仍以独立 `物性` 页和同一 command surface 为准。
- 界面中选择 `二元烃 Lite` 会写入稳定 id `Flowsheet.thermo.property_package_id = "binary-hydrocarbon-lite-v1"`。
- 所选组分写入 `Flowsheet.components`，供流股检查器添加组成条目。移除工程组分前，可在物性页查看仍引用它的流股。已提交的零摩尔分数也算引用。
- Feed composition 的数值修改仍在选中对应 stream 后，通过右侧 `检查器` 的字段草稿、`Normalize composition` 和提交命令完成。

小案例作者入口会直接进入 Workbench 并打开左侧 `模块` 清单；如果尚未选 package / 项目组分，先从顶部 `物性` 返回独立物性页完成选择，再通过 `进入流程图建模` 或顶部 `流程图` 回到建模工作台。

只选甲烷的工程可以保存、重开并继续编辑。使用「二元烃 Lite」运行无回路序贯流程时，每股 Feed 的出口组成都需要甲烷和乙烷两项。若拓扑有效且包清单可用，「流程运行」会显示有差异的进料股数。点击后可定位到具体流股。对于纯甲烷进料，先在工程中选入乙烷，再逐股显式添加零分数乙烷。修正后手动运行即可核对结果。[求解前核对进料组成](../topics/property/component-catalog-and-selection.md#求解前核对进料组成)

## β 第二刀验收口径

下面两条案例用于验收“建模输入能力 v0”，重点不是自动生成流程，而是确认用户能用受控输入能力复现 official demo case：

- 项目级输入必须显式选择 `二元烃 Lite`、methane、ethane；项目文件中对应稳定 id 为 `binary-hydrocarbon-lite-v1`。
- Feed composition 和 Unit 参数必须通过 Inspector draft / commit / normalize 进入项目。
- 保存 / 重开后再次运行必须收敛。
- 结果核对必须来自最新 `SolveSnapshot`，而不是读取静态示例文件。

## 结果核对与案例说明 v0

本节面向已经运行成功的用户，说明如何把结果从“有数值”核对到“路径、相态和焓值都可解释”。这里的 official demo case 指仓库内置示例文件：

- `examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json`
- `examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json`

Home 作者入口从空白项目复现时，流股 ID 会按当前 canvas 生成，例如 `stream-feed-1-outlet`、`stream-heater-1-outlet`、`stream-mixer-1-outlet`。这些 ID 不需要和 official demo 文件完全相同；核对时看同一类对象和同一条 `SolveSnapshot` 链路：

- `Streams`：关键输入流股、非 flash 中间流股、flash outlet 的 `T / P / F / H / composition / phases / bubble_dew_window`
- `Review`：按 source / intermediate / terminal stream 分组，并汇总 latest unit results 的消费 / 产出流股
- `Units` / `Steps`：每个单元实际消费和产出的流股引用
- `Flash Drum`：flash inlet 是否来自上游中间流股，以及 liquid / vapor outlet 的流量分割和相态
- `复制当前结果` / `导出当前结果...`：应包含同一份快照里的 `Streams / Review / Units / Steps / Diagnostics`，不写项目文件，也不重新求解

## Mixer-Flash 小案例

目标流程：

```text
Feed 1 -> Mixer.inlet_a
Feed 2 -> Mixer.inlet_b
Mixer.outlet -> Flash Drum.inlet
Flash Drum -> liquid / vapor
```

建议步骤：

1. 在 Home 点击 `创建 Mixer-Flash 小案例`。
2. 打开顶部 `物性` 页，选择 `二元烃 Lite` 与 methane / ethane；`进入流程图建模` 可用后返回 `流程图`。
3. 在左侧 `模块` 面板依次放置两个 `Feed`、一个 `Mixer`、一个 `Flash Drum`。
4. 为两个 `Feed` 分别接受 `Create stream` suggestion，创建出口流股。
5. 为 `Mixer` 接受两个 `Connect stream` suggestion，把两个 Feed outlet 接到 `inlet_a / inlet_b`。
6. 接受 `Mixer` 的 `Create stream` suggestion，创建 mixer outlet。
7. 为 `Flash Drum` 接受 `Connect stream` suggestion，把 mixer outlet 接到 flash inlet。
8. 接受 `Flash Drum` 的 liquid / vapor 两个 outlet suggestion。
9. 在右侧 `检查器` 中提交这组 SI 输入：

| 对象 | 字段 | 输入 |
| --- | --- | ---: |
| 物性包 | package | `二元烃 Lite`，项目文件保存 `binary-hydrocarbon-lite-v1` |
| 项目组分 | components | methane, ethane |
| Feed 1 outlet composition | methane / ethane | draft `0.2 / 0.6`，Normalize 后 `0.25 / 0.75` |
| Feed 2 outlet composition | methane / ethane | draft `0.7 / 0.1`，Normalize 后 `0.875 / 0.125` |
| Feed 1 | source temperature / pressure / molar flow | `305 K` / `130000 Pa` / 默认 `1 mol/s`，可按需显式修改 |
| Feed 2 | source temperature / pressure / molar flow | `315 K` / `120000 Pa` / 默认 `1 mol/s`，可按需显式修改 |
| Mixer | outlet pressure | `90000 Pa` |
| Flash Drum | flash temperature / pressure | `300 K` / `85000 Pa` |

如果单元检查器里已经显示 outlet stream 模板值或内置默认值，但对应 unit parameter 还没有显式写入项目，仍需要提交一次该字段；即使输入值和当前显示值相同，提交也会写入正式单元参数。字段来源与 readiness 关系见 `docs/reference/units-and-conventions.md`。

10. 在 `流程图` 或 `流程运行` 上下文工具栏点击 `运行当前流程`。
11. 在顶部 `流程结果` screen、右侧 `模块结果` 和底部 `结果表` 检查收敛结果；底部表应同时显示流股结果和单元最新步骤。
12. 保存项目，重开后再次运行，确认结果仍可复现。
13. 需要交付文本结果时，在结果审阅区复制当前 `SolveSnapshot` 或导出 `.txt`；先看 `Review` section，再看 `Streams / Units / Steps` 明细。

当前可用的最小核对点：

- `stream-mixer-1-outlet` 总摩尔流量应为两股 Feed 入口之和。
- `stream-mixer-1-outlet` methane / ethane 组成应为 `0.5625 / 0.4375`。
- `stream-mixer-1-outlet` pressure 应为 `90000 Pa`。
- flash liquid outlet 的 temperature / pressure 应为 `300 K` / `85000 Pa`。
- `Flash Drum` 应有 liquid / vapor 两个出口结果。
- 保存重开后，unit / stream / port 绑定和已提交单元参数应保持。

Official demo case 的结果核对路径：

| 核对对象 | 预期 |
| --- | --- |
| 输入流股 | `stream-feed-a` 为 `300 K / 650000 Pa / 2 mol/s / z=0.2 methane, 0.8 ethane`；`stream-feed-b` 为 `300 K / 650000 Pa / 3 mol/s / z=0.2 methane, 0.8 ethane` |
| Mixer step | `mixer-1` 消费 `stream-feed-a`、`stream-feed-b`，产出 `stream-mix-out` |
| 中间流股 | `stream-mix-out` 为 `300 K / 650000 Pa / 5 mol/s / z=0.2 methane, 0.8 ethane`，并带有已物化 `H` 与 `bubble_dew_window` |
| Flash step | `flash-1` 消费 `stream-mix-out`，产出 `stream-liquid`、`stream-vapor` |
| Flash 分割 | liquid 与 vapor 均为非零流量，二者总摩尔流量之和等于 `stream-mix-out` |
| 相态 / 焓值 | liquid outlet 应有 Liquid phase row，vapor outlet 应有 Vapor phase row；两股 flowing outlet 都应带 `H`，窗口 `phase_region` 为 two-phase |

## Heater-Flash 小案例

目标流程：

```text
Feed -> Heater.inlet
Heater.outlet -> Flash Drum.inlet
Flash Drum -> liquid / vapor
```

建议步骤：

1. 在 Home 点击 `创建 Heater-Flash 小案例`。
2. 打开顶部 `物性` 页，选择 `二元烃 Lite` 与 methane / ethane；`进入流程图建模` 可用后返回 `流程图`。
3. 在左侧 `模块` 面板依次放置一个 `Feed`、一个 `Heater`、一个 `Flash Drum`。
4. 为 `Feed` 接受 `Create stream` suggestion，创建出口流股。
5. 为 `Heater` 接受 `Connect stream` suggestion，把 Feed outlet 接到 heater inlet。
6. 接受 `Heater` 的 `Create stream` suggestion，创建 heater outlet。
7. 为 `Flash Drum` 接受 `Connect stream` suggestion，把 heater outlet 接到 flash inlet。
8. 接受 `Flash Drum` 的 liquid / vapor 两个 outlet suggestion。
9. 在右侧 `检查器` 中提交这组 SI 输入：

| 对象 | 字段 | 输入 |
| --- | --- | ---: |
| 物性包 | package | `二元烃 Lite`，项目文件保存 `binary-hydrocarbon-lite-v1` |
| 项目组分 | components | methane, ethane |
| Feed outlet composition | methane / ethane | draft `0.2 / 0.6`，Normalize 后 `0.25 / 0.75` |
| Feed | source temperature / pressure / molar flow | `310 K` / `130000 Pa` / 默认 `1 mol/s`，可按需显式修改 |
| Heater | outlet temperature / pressure | `358.5 K` / `90000 Pa` |
| Flash Drum | flash temperature / pressure | `300 K` / `85000 Pa` |

如果单元检查器里已经显示 heater outlet stream 模板值或内置默认值，但对应 unit parameter 还没有显式写入项目，仍需要提交一次 `Heater` 的 outlet temperature / pressure；同值提交也会写入正式单元参数。字段来源与 readiness 关系见 `docs/reference/units-and-conventions.md`。

10. 在 `流程图` 或 `流程运行` 上下文工具栏点击 `运行当前流程`。
11. 在顶部 `流程结果` screen 或右侧 `模块结果` 中先看 heater outlet，再看 flash liquid / vapor outlet；底部 `结果表` 可同时核对 Heater 与 Flash Drum 的消费 / 产出流股。
12. 保存项目，重开后再次运行。

当前可用的最小核对点：

- Feed outlet 结果中 methane / ethane 组成应为 `0.25 / 0.75`，temperature / pressure 应为 `310 K` / `130000 Pa`。
- `Heater` outlet 结果应反映已提交的 outlet temperature / outlet pressure。
- `Flash Drum` 的 inlet 应消费 heater outlet，而不是 Feed source stream。
- flash liquid / vapor outlet 的 temperature / pressure 应为 `300 K` / `85000 Pa`，两股 outlet 的总摩尔流量之和应等于 Feed outlet 总摩尔流量。
- 若 heater outlet pressure 高于已连接 inlet pressure，草稿会保持 invalid，不写回项目。

Official demo case 的结果核对路径：

| 核对对象 | 预期 |
| --- | --- |
| 输入流股 | `stream-feed` 为 `300 K / 120000 Pa / 5 mol/s / z=0.35 methane, 0.65 ethane`，并带有已物化 `H` 与窗口 |
| Heater step | `heater-1` 消费 `stream-feed`，产出 `stream-heated` |
| 中间流股 | `stream-heated` 为 `345 K / 95000 Pa / 5 mol/s / z=0.35 methane, 0.65 ethane`，并带有已物化 `H` 与 `bubble_dew_window` |
| Flash step | `flash-1` 消费 `stream-heated`，产出 `stream-liquid`、`stream-vapor` |
| Flash 分割 | 当前 official hydrocarbon 条件为 vapor-only：`stream-liquid` 总摩尔流量为 `0`，`stream-vapor` 总摩尔流量等于 `stream-heated` |
| 相态 / 焓值 | `stream-liquid` 允许缺席 phase rows、`H` 和窗口；`stream-vapor` 应有 Vapor phase row、已物化 `H`，窗口 `phase_region` 为 vapor-only |

## 从空白工程搭建固定温压回流

两股新鲜进料先混合，再和回流混合。Splitter 将 60% 送回第二台 Mixer，其余经 Heater 外送。可用[已建好的工程](../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json)对照端口和结果。

### 放置单元并连线

1. 点「新建项目」，在「物性」选择「二元烃 Lite」、Methane 和 Ethane，点「进入流程图建模」。
2. 从「模块」放置两台 Feed、两台 Mixer 和一台 Heater。在「流程运行」展开「建模：Splitter 与显式连接」，点「放置 Splitter」，再到画布选位置。
3. 在检查器提交两台 Feed 和 Heater 的出口温压，各为 300 K、650000 Pa。两台 Mixer 的出口压力均设为 650000 Pa。将 Splitter 的 `outlet_a` 分流比例设为 0.6。
4. 回到「流程运行」的显式连接区。逐行选择源端口、汇端口，输入流股 ID 并点「确认连接」。同一入口只能接一股物流。遇到端口已占用提示时，核对入口编号后重新选择。

| 流股 ID | 源端口 | 汇端口 |
| --- | --- | --- |
| `s-fa` | `feed-1.outlet` | `mixer-1.inlet_a` |
| `s-fb` | `feed-2.outlet` | `mixer-1.inlet_b` |
| `s-fresh` | `mixer-1.outlet` | `mixer-2.inlet_a` |
| `s-circulation` | `mixer-2.outlet` | `splitter-1.inlet` |
| `s-recycle` | `splitter-1.outlet_a` | `mixer-2.inlet_b` |
| `s-bleed` | `splitter-1.outlet_b` | `heater-1.inlet` |

### 创建产品流股并填写进料

产品流股没有下游，显式连接表单要求选择汇端口。接好 `s-bleed` 后，回到流程图，画布应显示 **1 条建议**。

- 让画布获得焦点后按 Tab，或在底部「建议」点「预览：创建出口流股」。核对源端为 `heater-1.outlet`，选「接受并创建」。
- 若已运行并收到出口未连接的诊断，也可定位 `heater-1:outlet`，执行 `Create outlet stream`。

任选一条路径，核对 **7 条流股、13/13 个端口**。新流股 ID 可能带后缀，请按连接的出口识别产品。

在项目树分别选中两股进料，在流股检查器中添加组分并提交下表各值。先填 Feed 参数再连线时，流股的工程输入可能保留模板温压。求解优先采用 Feed 已提交的出口温压，流量和组成取自流股。可在「流程结果」核对实际值。

| 流股 | 流量（mol/s） | 甲烷摩尔分率 | 乙烷摩尔分率 |
| --- | ---: | ---: | ---: |
| `s-fa` | 2 | 0.8 | 0.2 |
| `s-fb` | 3 | 0.2 | 0.8 |

### 应用回流计划并复算

1. 默认无环计划会指出 `mixer-2` 与 `splitter-1` 成环。保留这两条连接，在「流程运行」选择「分块回流（固定温压）」。设为 300 K、650000 Pa，迭代预算 500。
2. 点「添加撕裂流股绑定…」，选 `s-recycle`。核对方向为 `splitter-1.outlet_a → mixer-2.inlet_b`，点「应用计划」。看到「拓扑与绑定已就绪」后保存 v4 工程，按提示确认所需能力。F5 使用已应用的计划。
3. 按 F5，核对循环流量 12.5 mol/s、回流 7.5 mol/s、产品 5 mol/s。产品甲烷和乙烷摩尔分率分别为 0.44、0.56。重开时应无求解快照，再按 F5 复核相同结果。

本例只核对固定温压下的物料收支。手算与实窗记录见 [W50](../devlogs/2026-12/2026-W50.md#2026-12-12-从空白工程搭建固定温压回流)。

### 对照回流初值草稿与实际运行

使用[固定温压回流工程](../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json)副本，保持进料、回流比例 0.6 和默认残差尺度。初值是第一次迭代前假设的回流组分摩尔流量。

1. 按 F5，在「流程运行」的第 4 块查看「本次回流初值」。默认零组分流量需要 48 次迭代和 1 次独立复核。
2. 在 `s-recycle` 下勾选「显式组分初值」，按字段名填 `ethane` 1、`methane` 10 mol/s。用鼠标切换输入框。按 Enter 会尝试应用整份计划。
3. 先保留草稿，按 F5。第 4 块仍显示零组分流量和 48 次迭代。此时保存只写已应用计划，草稿留在当前窗口。
4. 点「应用计划」。旧结果过期，物理输入修订不变。再按 F5，核对本次初值、49 次迭代和 1 次独立复核。回流仍为 7.5 mol/s，产品仍为 5 mol/s。
5. 保存 v4 后关闭并重开。显式初值已恢复，尚无求解快照。按 F5 复算，核对与第 4 步相同的迭代次数和流量。

### 修正回流初值与尺度草稿

另开一份[固定温压回流工程](../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json)副本。按 F5，在 `s-recycle` 下勾选「显式组分初值」和「显式逐组分尺度」。下文单位为 mol/s。

1. `methane` 初值填 `-10.00`，按 Enter。保留原文和焦点，提示标明流股、组分和初值范围。改过数值后，切换规则或移除绑定前须应用或放弃草稿。
2. 将 `methane` 尺度填为 `0`，再把初值改为 `10`。初值非负、尺度为正，两者都须有限。此时不能应用。F5 仍用零初值和默认尺度，迭代 48 次，复核 1 次。保存只写正式计划，保留草稿。
3. 将 `methane` 尺度改为 `0.25`，保持 `ethane` 初值为 0、尺度为 1，按 Enter 应用。再按 F5。第 50 次迭代的绝对残差达标，缩放残差仍超限。第 51 次两项均达标，另做 1 次复核。保存重开后按 F5，回流仍为 7.5，产品仍为 5。

也可将 `methane` 两项改用 kmol/h，填初值 `36`、尺度 `0.9`，应用后 SI 数值相同。单位后缀须与所选单位一致。

### 恢复缺失的撕裂绑定

1. 在[固定温压回流工程](#从空白工程搭建固定温压回流)副本的「流程运行」里，点 `s-recycle` 下的「移除此绑定」，再点「应用计划」。保留全部连接，保存并重开。
2. 「已应用计划」指出 `mixer-2`、`splitter-1` 缺少绑定。此时按 F5 无正式结果。用「添加撕裂流股绑定…」选择 `s-recycle`，核对 `splitter-1.outlet_a → mixer-2.inlet_b`。
3. 只选流股时，运行和保存仍沿用未绑定的计划。点「应用计划」后保存并按 F5，核对 48 次迭代和 1 次独立复核。

### 接回断开的撕裂流股

在副本中对 `s-recycle` 点「断开流股」。已接端口从 13 个降到 11 个，旧结果过期。保存重开后，流股和原绑定仍在，「流程运行」提示「拓扑与绑定未就绪」。

1. 展开「建模：Splitter 与显式连接」。普通重连只提供无环候选。
2. 选源端口 `splitter-1.outlet_a` 和汇端口 `mixer-2.inlet_b`，输入原流股 ID `s-recycle`，点「确认连接」。无需删除流股或重建撕裂绑定。
3. 核对已接端口恢复至 13/13，保存后按 F5。在「流程结果」读取回流 7.5 mol/s 和产品 5 mol/s。公开工程的回流输入仍为 79 mol/s，复算不会用结果覆盖它。

### 核对高回流收敛与迭代预算

打开[固定温压回流工程](../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json)副本。保留两股进料、零初值、默认尺度和 500 次迭代预算。在 `splitter-1` 的 `Outlet A split fraction` 输入下表比例，按 Enter 提交，再按 F5。每次在「流程运行」查看第 4 块，在「流程结果」查看三股流量，单位为 mol/s。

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

使用[固定温压回流工程](../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json)副本。先将 `splitter-1` 的 `Outlet A split fraction` 设为 0，按 Enter 提交，再按 F5。保留全部连接和撕裂绑定。在「流程运行」的第 4 块，零流试值采用本次混合进料 `s-fresh` 的组成，甲烷 0.44、乙烷 0.56 mol/mol。此时回流中两种组分的摩尔流量均为零，产品仍为 5 mol/s。

把分流比例恢复为 0.6。在左侧项目树选择 Fresh feed A 或 Fresh feed B，在检查器修改「总摩尔流量」，保留各自的温度、压力和组成。按表从上到下操作，每次提交后按 F5。表内流量均为 mol/s。

| A 进料 | B 进料 | 回流 | 产品 | 产品中甲烷 / 乙烷 |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 3 | 4.5 | 3 | 0.6 / 2.4 |
| 0 | 0 | — | — | 无正式结果 |
| 2 | 0 | 3 | 2 | 1.6 / 0.4 |
| 2 | 3 | 7.5 | 5 | 2.2 / 2.8 |

两股都停供时，「流程运行」提示新鲜进料总流量必须为有限正值。展开「诊断依据」可见 `solver.partitioned.nonpositive_fresh_flow`。恢复任一股供料后重新运行，成功后才可复制或导出新结果。

## 常见误解

- 作者入口不是自动建模系统：它只打开空白项目和清单。
- 任务清单不是文档语义：它只从当前 canvas / solve snapshot 推导状态。
- 本文“接受 `Connect stream` / `Create stream`”均指先打开预览、核对端点或完整模板，再显式接受。Canvas 点击或 Tab 只进入预览；有草稿或预览已过期时不能提交。接受后经正式文档命令写回一次，忽略不消除输入问题，也不自动运行。
- 单元参数必须显式提交；仅在输入框中修改草稿不会改变运行结果。
- 如果拓扑已完成但 Feed composition 未提交，普通 Studio 入口会先以“模型输入未完成”阻断，并聚焦到该 Feed outlet stream；`solver.step.stream_input` 仍保留给已经进入求解阶段的流股输入失败或外部不一致项目诊断。
- 结果复制 / 导出只消费当前 `SolveSnapshot`，不写项目，也不是完整报表系统；其中 `Review` 只是对同一份快照的 case-level 摘要，不是第二套结果。

## 相关文档

- `docs/guides/studio-quick-start.md`
- `docs/guides/run-first-flowsheet.md`
- `docs/guides/review-solve-results.md`
- `docs/architecture/canvas-interaction-contract.md`
