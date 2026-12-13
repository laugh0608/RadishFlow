# Review Solve Results

更新时间：2026-12-13

> 本文用于运行与验证当前 MVP 用户路径。内置样例与历史 `official` 称谓表示仓库演示 / 回归案例，运行成功不构成工程精度验证；解释结果前请阅读 [模型与样例边界](../thermo/mvp-model.md)。

## 目的

在 Studio 运行流程后，用本文核对流股、端口、单元和诊断，并从当前快照复制或导出读数。无回路示例从进料读到 Flash 出口，显热回流可直接查看[物料收支](#查看显热回流的全流程物料收支)和[工程表](#导出显热回流工程表)。

## 方法与审阅范围

后文四类流股和 step 路径以无回路示例为主。QS1 / QS2 / QS3 的 Current 结果同样可审阅真实流股 / 单元，但执行位置分别为依赖块或 EO verification，不能要求每个单元都有顺序 step。运行页另展示撕裂迭代、响应 / LU 或方程 / 规格证据；失败部分证据不是正式结果。输入与计划都参与资格，Stale / Missing / Failed 不展示旧正式数值。

EO 的原比例与求得值并列；采纳必须显式预览 / 确认，完成后 Stale 且计划不变。操作见 [快速入门](studio-quick-start.md#固定温压回流与物料方程)，数据契约见 [结果参考](../reference/solve-snapshot-results.md)。

## 推荐示例

建议优先使用当前 official hydrocarbon 示例：

- `examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json`
- `examples/flowsheets/feed-cooler-flash-binary-hydrocarbon.rfproj.json`
- `examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json`

如果只是第一次上手，先从第一条开始；如果你更想看 non-flash intermediate 的 `bubble_dew_window`，第二条更直观。

这些 official hydrocarbon 示例项目已经保存 `binary-hydrocarbon-lite-v1`，界面会显示为 `二元烃 Lite`。结果审阅只读取当前工作区认定为 Current 的流程结果，不从运行结果反推或修正物性包选择；如果 Home、独立 `物性` 页或左侧 `项目输入` 仍显示 `未选择`，应回到项目文件 / Property page choice 状态排查。

如果你是从 Home 的 `创建 Mixer-Flash 小案例` 或 `创建 Heater-Flash 小案例` 进入，先按 `docs/guides/author-small-cases.md` 完成放置、连接和参数提交，再回到本文档审阅结果。

## 先看哪四处

手动运行后，在「计算过程」核对所选运行与「当前结果」的编号。两者对应时点「查看结果」进入结果表。如果正在回看较早的步骤，后台自动重算会保留所选运行和步骤。也可直接从顶部「流程结果」查看当前快照。

1. 在顶部「流程结果」确认快照状态、比较流股及其端口。
2. 在右侧「模块结果」核对所选单元的实际输入和输出流股。
3. 在底部「结果表」核对流股与单元行，沿关联步骤和诊断定位对象。
4. 在右侧「检查器／模块设置」核对工程已提交的参数、端口和连接。前三处的结果读数取自同一份有效快照。

## 从画布查看流向与诊断

在「流程图」的项目树中点选设备或流股。若目标在画布外，视口会移到设备框或流股中点，橙色标记指示所选对象。目标已完整可见时，画布保持原位。也可直接点击可见线身或标签选中流股。点击空白处可清除选择，从空白处拖动可平移画布。重开工程时会恢复上次手动平移或「适应内容」保存的位置。

在 `流程图` 选择流股，「二维流向与路径」会标出流股及直接端点。当前结果为正流量且系统偏好允许时，可用「播放方向示意」。零流量或结果缺失、过期、失败时保留静态连接方向。在 macOS 开启系统「减弱动态效果」会立即停播，关闭后可显式点击再次播放。用「在流程结果中查看」核对流股行，再返回画布恢复原流股与动作焦点。

运行后，在画布工具栏的「图层」下拉菜单选择结果图层。用 Tab 聚焦，Enter 展开，再用方向键选择，Enter 应用或 Esc 取消。切换图层保留所选流股，打开或重开工程时恢复「连接方向」。结果图例显示当前运行号、修订和数值范围，画布区较短时可在工具栏下方纵向滚动查看。项目显示单位只换算读数与范围。结果过期、缺失或失败时撤下着色和读数，保留静态连接与诊断入口。

「摩尔流量」按 `0…最大值` 着色。零流量使用色带低端，单股流量缺失或无效时使用中性虚线。

选择「流股温度」可按当前快照中有流量流股的温度范围着色。等温时图例显示单色和一个温度读数。零流量流股以中性虚线表示，已记录的温度仍可在「流程结果」查看。切换项目的 K／°C 显示单位会换算温度读数，着色保持一致。

选择「流股绝对压力」可按当前快照的有效绝压范围着色，等压时显示单色和一个读数。图例同时显示所选流股的当前绝压。零流量流股的有效绝压计入标尺，线身使用带色虚线，读数标注「零流量」。中性虚线表示压力缺失或无效。切换项目的 Pa／kPa／MPa／bar 显示单位只更新读数。

从运行诊断定位到端口时，流程图会移到目标设备。看设备标注里的端口名和端口上的橙色圆环，例如 Mixer 的第二入口 `inlet_b`。端口表用箭头标出同一行。选择「返回原运行诊断」可回到发起定位的列表。诊断仍有效时恢复发起动作焦点。正式输入修复、结果已替换或目标被删除时，原列表会说明原因。 [R2 实窗验收](../architecture/designs/reviews/2026-11-15-studio-r1/README.md#macos-实窗验收)

## 小案例作者路径的结果核对

从 `Mixer-Flash` 作者路径运行后，先按下面链路核对：

- 输入流股：两股 Feed outlet 的 `T / P / F / composition / H / bubble_dew_window`
- 中间流股：mixer outlet 的总摩尔流量应为两股 Feed outlet 之和，composition 应为摩尔流量加权结果
- `Mixer` Module Results：输入流股应包含两个 Feed outlet，产出流股应是 mixer outlet
- `Flash Drum` Module Results：输入流股应是 mixer outlet，产出流股应包含 liquid / vapor
- Flash 分割：liquid / vapor 两股 outlet 的总摩尔流量之和应等于 flash inlet
- 相态 / 焓值：flowing outlet 应能看到 phase row 和 `H`；two-phase case 中 liquid / vapor outlet 的窗口分别落在 bubble / dew 边界
- 结果审阅区的复制 / 导出文本应来自同一份 Current 流程结果

从 `Heater-Flash` 作者路径运行后，先按下面链路核对：

- 输入流股：Feed outlet 的 `T / P / F / composition / H / bubble_dew_window`
- 中间流股：heater outlet 的温度和压力应反映已提交的 `Heater` outlet temperature / outlet pressure
- `Heater` Module Results：输入流股应是 Feed outlet，产出流股应是 heater outlet
- `Flash Drum` Module Results：输入流股应是 heater outlet，不应直接消费 Feed outlet
- Flash 分割：liquid / vapor 两股 outlet 的总摩尔流量之和应等于 flash inlet；若是 vapor-only 条件，零流量 liquid outlet 允许缺席 phase rows、`H` 和窗口
- 相态 / 焓值：flowing vapor outlet 应能看到 Vapor phase row、`H` 和 vapor-only 窗口
- flash liquid / vapor outlet：应能在 stream result 和 unit result 中互相定位

这些核对只读消费运行后的 `SolveSnapshot`。如果结果不符合预期，先回到 `检查器` / Module Settings 查看单元参数是否已经提交、端口是否绑定、是否存在关联诊断，再检查 Canvas suggestion 是否已经把对应 source / sink 端点补齐。

official hydrocarbon demo 的稳定数值口径详见 `docs/guides/author-small-cases.md` 中的“结果核对与案例说明 v0”。本文只说明阅读顺序，不复制每个示例的输入表。

## 先定 selector，再看 comparison / unit

在「流程结果」选择基准流股，再在「流股对比」选择另一股。先核对名称、稳定 ID 和端口。例如双进料 Mixer 的两股料都进入同一设备，要区分 `inlet_a` 和 `inlet_b`。差值按对比股减基准股计算。把基准切到对比股会清空对比选择。切换所选单元可查看同次运行的输入和输出。

流股选择和「检查」只定位已有读数。改动接线后须显式重跑才能核对新端口。Flash 空出口的零流量显示为零；任一侧缺少摩尔焓时，该侧焓值和两股焓差均显示为 `-`。结果表、复制和导出沿用相同口径。[双流股端口对照与缺值回归](../topics/results-review-diagnostics.md#双流股端口对照与缺值回归)

## 1. 先看 source stream

第一次建议先选 `stream-feed`。

当前稳定预期是：

- source stream 本身就应带 `T / P / F / z`
- 若当前 solved path 已物化 `overall` phase，则应能看到 `H`
- 若当前 thermo path 已物化窗口，则应能看到 `phase_region` 与 `bubble_dew_window`

source stream 的这些字段不是给 downstream consumer 现算的临时值。  
当它被第一个单元消费时，consumer step 的输入流股应继续表达同一份结果语义。

## 2. 再看非 flash 中间流股

对 `Feed -> Heater/Cooler/Valve/Mixer -> Flash` 这类链路，第二步建议看：

- `stream-heated`
- `stream-cooled`
- `stream-throttled`
- `stream-mix-out`

当前这些 non-flash intermediate stream 也应能稳定展示：

- `T / P / F / H`
- `phase_region`
- `bubble_dew_window`

阅读原则：

- 先把它当作“当前流股自己的正式结果”
- 再去看 downstream flash inlet 的 consumed stream
- 两边应保持同一份 DTO 语义，而不是一边来自 unit output、一边来自 consumer 现算

## 3. 再看 unit step 输入/输出

切到选中单元的 Module Results 后，重点看某个 step 的：

- `consumed_streams`
- `streams`

当前稳定语义是：

- `consumed_streams` 表示这个单元实际消费的输入流股快照
- `streams` 表示这个单元实际产出的输出流股快照

它们都应由 solver 直接物化，再沿 `rf-solver -> rf-ui::SolveSnapshot -> workspace run / Studio consumer` 透传。  
Studio 不应再通过全局 stream 列表按 id 回填、拼装或猜测第二套 step 输入/输出结果。

Module Results 当前还会把 selected unit result、consumed / produced stream chip、related steps、related diagnostics 和 diagnostic actions 放在同一块摘要中。它只是同一份有资格的流程结果的 unit-centric presentation，不是完整报表，也不是跨快照结果缓存。若项目文档编辑后旧快照变为 stale，Module Results 只显示 stale notice，不继续展示旧 selected unit result。

## 4. 最后看 flash outlet

`Flash Drum` outlet 是最容易误读的一类结果。

当前建议分别看：

- `stream-liquid`
- `stream-vapor`

### Two-phase 场景

在 two-phase 样例里，flowing liquid/vapor outlet 当前通常都应有：

- `bubble_dew_window`
- phase rows
- `H` 摘要

并且有两条专门的边界语义：

- liquid outlet 的 `bubble_pressure/temperature` 应与该 outlet 当前 `P/T` 对齐
- vapor outlet 的 `dew_pressure/temperature` 应与该 outlet 当前 `P/T` 对齐

### Single-phase 场景

在 single-phase 场景里，零流量对侧 outlet 当前应保持缺席语义，而不是伪造完整结果。

常见表现是：

- `bubble_dew_window` 缺席
- phase rows 缺席
- `H` 摘要缺席

这不是 UI 漏显示，而是当前稳定边界的一部分。

## 5. 用 Module Results、`检查`、`诊断目标` 和 `结果` commands 交叉核对

从对比表「检查」液相或气相出口，再从 Flash 的「模块结果」选择同一流股，核对端口与步骤记录。「诊断目标」只列当前结果、步骤或诊断携带的对象。在命令面板或菜单搜索 `result`、`snapshot` 或流股名称，也可定位同一对象。上述入口共用 `inspector.focus_stream:*` 和 `inspector.focus_unit:*`，定位时沿用已有快照。

「模块设置」提供参数、端口、连接和诊断动作，模块帮助尚未接入。底部「结果表」的「相态」列给出短摘要，如「气相 1 mol/mol」或「无」。

## 底部结果表

底部 `结果表` 当前分两段展示当前 revision 的同一份 Current 流程结果：

- 上半段是流股表：按流股列出 `T / P / F / H / 相态`，点击流股会派发 `inspector.focus_stream:*` 并切到右侧 `检查器`。
- 下半段是单元表：按 `review_summary.unit_results` 列出每个单元的真实执行位置、状态、消费流股和产出流股；无回路位置为 step，其他方法按载荷显示块、EO verification 或 Recycle verification，点击单元会派发 `inspector.focus_unit:*` 并切到右侧 `模块结果`。

点击结果表不会离开底部 `结果表` tab，也不会触发重新求解；它只通过正式 focus command 同步 Canvas 当前选择、右侧 `画布选择`、Inspector / Module Results。小案例作者路径运行后，建议先在流股表确认关键 outlet，再在单元表确认 upstream / downstream 消费关系是否正确。

## 结果显示单位

结果表、模块结果和只读变量浏览使用项目显示单位；Inspector 最新结果可使用已有的临时视图覆盖。例如同一结果 `300 K / 100000 Pa / 1 mol/s` 在工程单位集显示为 `26.85 °C / 1 bar / 3.6 kmol/h`。只读数量采用 6 位有效数字，组成与相分率保留摩尔基准标签；缺失、过期和转换失败不会变成有效结果。切换显示不修改原始 SI，也不使已有结果过期。

比较先使用原始 SI 求差，再按差值量转换；温差不套用绝对温度的偏移。输入编辑原文和既有输入摘要不受本批只读格式调整影响。范围与验证见 [U3 输出一致性](../topics/units/output-and-consumer-consistency.md#u3-首批实现与验证2026-10-07)。

## 用关注清单复核关键变量

从「工具 → 变量浏览器」进入工程分类或变量树。工程尚未启用稳定引用时，先点「启用稳定引用…」，可将带对象身份的工程保存到新副本。选中支持的输入或结果字段，在详情点「加入关注」，随后可在清单中调序、定位或移除。先在清单核对顺序，首次保存时再核对确认框中的项数和旧版只读提示。

清单随工程保存与另存，重开可恢复顺序。结果缺失或过期时可定位字段，重新运行后再复制当前值。引用失效时仍保留该项，可查看原因并移除。 [关注清单规则](../topics/variable-browser/watch-list.md)

要批量编辑进料，在清单中勾选至少两条连接到 Feed 出口的「输入／总摩尔流量」，再点「编辑所选流量」。已勾选的流股若断开来源端，核对页会提示原因。返回清单后该项仍在，但勾选已清除。恢复连接后重新勾选，检查草稿并显式应用。保存工程，重开后按 F5 复算。[双进料实窗与 CLI v12 对照](../devlogs/2026-12/2026-W50.md#2026-12-12-双进料显热回流实窗验收)

## 查看计算来源与结果资格

在流程结果区或底部结果表展开 `计算来源`，核对执行时输入修订、实际物性包及其版本；进一步展开 `技术详情` 查看包指纹、schema 和实现标识。这里描述该次执行，不跟随当前选包变化。未记录来源或准备阶段未加载物性包会明确提示，不能据此猜测使用了哪个包。

当前有效结果才提供正式数值。输入变更、换工程或重开后，按提示重新运行；重开相同文件也不能继续使用上次会话的定位或输出。诊断与结果中的定位入口会重新核验结果及目标，失效时返回当前结果重新发起；已有输入草稿保留。

若诊断为 `invalid_port_signature`，选择 `Restore canonical ports`，再到检查器的端口表核对每股物流。例如 Flash 缺少 `liquid` 时，原本接在 `vapor` 的气相产品会留在原口。旧名称能唯一对应时会接回原流股；无法确定的端口会留空，已有流股保留在工程中。修复后再运行，可查看仍需连接的端口。

若诊断提供 `Create outlet stream`，即使草稿阻止复算，仍可从原诊断发起修复。核对确认框中的字段、原文和单位。点「返回编辑」或按 Esc 可保留草稿和原连接。若提示修复失效，请从当前诊断重新发起。

「放弃受影响编辑后继续」会丢弃列出的草稿，一次创建流股并绑定出口。焦点离开文本框后，工程撤销可移除新流股，已放弃的草稿不会恢复。接好出口后，从「当前问题」[补齐进料并复算](../topics/unitops/feed-source.md#补齐进料并复算)。即使显示 0 项，也要核对实际物性包要求的组分是否齐全。

固定温压分块流程报物料衡算超限时，先看失败发生在单元、回流区还是整图，再核对入口和出口流股。详情给出出口减入口的差额（mol/s）、各超限组分的绝对与缩放门槛，以及总量的独立判定。可点流股 ID 定位，脚本可用 CLI v16 读取同次失败的数值。 [Q10 回执与示例](../reference/headless-cli.md#v16-分块物料衡算失败回执)

设备页采用独立的工况资格：过期结果默认收起到 `历史依据 · 不可作为当前结果`，可查看旧证据但不能当作当前尺寸或校核结论。失败展示该次问题和来源，重新检查适用条件、修改正式输入后再计算。设备表的格式与版本见[设备计算表参考](../reference/equipment-calculation-tables.md)。

### 查看显热回流的全流程物料收支

在「流程运行」按 F5，成功后查看「全流程物料收支」。各行列出流股 ID、摩尔流量、温度和焓流。新鲜进料取各 Feed 出口，外送产品取分流器终端出口，内部回流单列。「产品减进料」先按原值求差再换算单位，即使两侧显示相等，也能读出微小差额。

双进料算例中，两股新鲜进料分别为 2 和 3 mol/s。回流比从 60% 改为 50% 并重跑后，内部回流从 7.5 降至 5 mol/s，两次外送产品均约为 5 mol/s。

展开「全流程组分收支」，按登记组分核对进料、产品和差额。各股总摩尔流量乘该组分摩尔分数即为组分流量，多股进料的供给相加。页面使用项目流量单位，工程表的 `overall_material` 保留三项 SI 原值。[导出显热回流工程表](#导出显热回流工程表)

### 查看显热回流的逐单元物料衡算

在「流程运行」的当前结果中展开「逐单元物料衡算」，按单元名称和 ID 选择要核对的设备。每行显示总量或一个登记组分的入口、出口及「出口减入口」，单位跟随项目设置。Feed 行显示该进料的外部供给量。

双进料算例在 60% 回流时，回流混合器的入口约为 12.5 mol/s，包括 5 mol/s 新鲜料和约 7.5 mol/s 的撕裂试值。分流器出口合计采用本次实际返回的回流和外送产品。界面与 SI 工程表的 `unit_material` 段均取自该次最终复核记录，先用原值算差额，再舍入显示。

### 查看显热回流的能量收支

在「流程运行」查看当前结果的「全流程显热衡算」。入口焓流合计来自新鲜进料，出口焓流来自外送产品。热负荷为正表示加热，为负表示冷却。能量残差按「出口焓流 − 入口焓流 − 热负荷」计算，单位为 W。缩放残差等于能量残差除以同一行的残差尺度，无量纲。

展开「逐单元显热衡算」，按名称和 ID 核对各设备在最终复核中的读数。双进料算例中，380 K 加热工况的热负荷约为 +7,800 W。混合器和分流器也有衡算记录，热负荷为零。Feed 的焓流列在新鲜进料中。同次运行的 SI 工程表保留完整精度，整图和单元分别对应 `overall_energy` 和 `unit_energy`。[导出显热回流工程表](#导出显热回流工程表)

### 在流程图中复核显热回流

在流程图点选回流线，或在「流程运行」求解成功后点击「在流程图中查看撕裂流股」。右侧检查器列出正式计划的端口。公开双进料算例中，`recycle` 从 `split.outlet_a` 返回 `recycle-mixer.inlet_b`。

「独立复核」列出消费端采用的试值和生产端实际返回值。摩尔流量跟随检查器的显示单位，焓流以 W 表示。两侧显示值可能因舍入相同，复核时读下方的最大组分残差及焓流残差，后者保留“返回减试值”的符号。改过输入或求解失败后，须重跑取得当前结果才能再读这些数值。

### 显热回流失败后如何恢复

在「流程运行 → 稳态运行计划 → 流程结果」先看终止原因和「失败阶段」，再看「最后完成的撕裂评价」所属的流股和评价序号。焓流残差等于该次生产端返回值减去消费端试值，负号表示返回焓流更低。失败运行的残差仅供诊断。

在失败摘要下方的「在流程图中定位」选择设备、流股或端口。比如，100% 回流时可以选分流器 `split` 或回流线 `recycle`；迭代预算耗尽时，可直接选 `recycle-mixer.inlet_b` 查看消费端。点「← 返回原运行诊断」可回到原按钮。若期间修改输入或重新运行，返回时会提示原诊断已失效。

- **预算耗尽。** 把公开双进料回流工程的迭代预算改为 1，使用默认零初值，第一轮最大组分残差为 1.8 mol/s，焓流残差约为 +10,313.1 W。要复现成功工况，将预算恢复为示例的 500，应用计划，再按 F5。
- **初始化时焓流超出适用范围。** 此时页面提示「尚无已完成的撕裂评价」。核对初始组分流量、带符号的焓流及工程规定的温区，也可选回零流零焓初值。应用后重跑，看到 Current 后再查看产品流股或导出衡算。 [公开工程](../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json)

## 当前快照复制 / 导出

「流程结果」和运行审阅区只能复制或导出同一份 Current 快照。缺少结果或结果过期时先运行，求解失败时到「流程运行」查看诊断。若提示计划草稿阻止输出，先应用或放弃草稿。「上次复制」与「上次导出」显示当时的快照 ID，当前能否输出以本次结果状态为准。

切换「查看运行」只改变步骤审阅。导出仍取当前快照，运行号与成功快照序号可能不同。

文本头包含快照 ID、`sequence`、`document_revision`、`display_units` 和 `number_format`。正文包含以下内容。

- 流股摘要
- Review 摘要：source / intermediate / terminal streams、latest unit results、diagnostics count
- 单元结果摘要
- 无回路求解步骤或其他方法的真实证据
- 诊断条目
- 执行来源段：实际包、方法与修订，以及来源未记录时的明确说明

其中 `Review` 区按 case-level 审阅顺序汇总 source、intermediate、terminal stream，并列出 latest unit results 的状态、消费流股和产出流股；`Units` 区按单元列出真实执行位置、状态、summary、输入流股和输出流股，便于人工复核 unit-centric 结果。它们都从当前同一份有资格的流程结果派生，不是独立结果模型。

核对显热回流时，在 `Units` 中找到 `Recycle verification` 行。例如，公开双进料工程的 `recycle-mixer` 消耗 `mixed` 和 `recycle`，产出 `cycle-mixed`。这些读数来自最终复核。`Execution origin` 中的 `property_source: project vapor heat capacities` 表示该次显热运行使用工程指定的气相热容。对使用物性包的流程，同一段给出实际包 ID、版本及内容指纹。 [双进料显热回流示例](../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json)

在 `Sensible energy balances (SI)` 中，按单元 ID 核对进出口焓流和热负荷（W）。正热负荷表示加热，负值表示冷却。能量残差是出口焓流减入口焓流再减热负荷，缩放残差为该差值除以同一行的尺度。无回流工程列出实际记录衡算的单元。回流工程还提供 `flowsheet` 行，供核对从新鲜进料到最终产品的整体能量收支。

要查看回流闭合程度，读 `Final tear verification (SI)`。它给出最终独立复核的撕裂流股、评价序号、最大组分残差（mol/s）、带符号的焓流残差（W）及各自的尺度和缩放残差。按该方法，同时检查组分绝对残差 ≤ 1e-10 mol/s、焓流残差绝对值 ≤ 1e-6 W，以及两项缩放残差的绝对值均 ≤ 1e-10。公开双进料回流工程中，`heater` 的热负荷约为 +7,800 W，`recycle` 最终焓流残差约为 +2.32e-7 W。 [显热回流判据](../topics/modeling/recycle-and-block-execution.md#固定压力单相显热回流)

显热回流在独立复核阶段取消后，日志把取消记在该次运行名下。正式输入和计划未变时，工程表仍对应上一次成功的快照。改过分流比时，须显式重跑成功后才能导出。

按住复制、TXT 或回流 CSV 按钮期间，如果新运行替换了当前快照，松开会取消这次操作。核对新快照后可重新点击。复制与 TXT 导出使用发起时的项目单位。文件选择或覆盖确认期间切换显示单位，下次发起时生效。常规数量按 6 位有效数字显示，方法证据使用各自精度。转换失败会显示错误，原始结果仍保留。

稳定边界：

- 不写 `*.rfproj.json`
- 不写 layout sidecar
- 不进入 undo / redo
- 不触发重新求解
- 不生成跨快照历史、模板化报表或批量导出任务

macOS 和 Windows 使用原生保存对话框，Studio 自动补齐 `.txt`。Linux 可使用复制。选择已有文件后，Studio 显示最终路径，焦点落在「取消导出」。直接按 Enter 或按 Esc 会保留原文件。要覆盖，按 Tab 移到「确认覆盖」，核对路径后按 Enter。回流 CSV 也可按相同步骤操作。

要在等待确认时退出 Studio，先取消或完成导出，再关闭窗口。等待期间若目标被外部改写或删除，Studio 提示「导出覆盖确认已失效」。重选已有文件须再次确认，重选已删除的路径可新建文件。

结果页若提示有稳态计划草稿，请到「流程运行」应用或放弃。放弃后可直接导出仍为「当前」的快照。应用新配置后先重跑。选路或确认期间切换、重开工程、修改输入或重跑会使旧输出失效。目录不可写或磁盘空间不足时，恢复写权限或释放空间后可重新导出。 [结果输出与故障验收](../topics/results-review-diagnostics.md#b2-1轻量结果输出闭环)

归档审阅可保留结果文本，复算还须保存工程文件。

### 导出显热回流工程表

打开单相显热回流工程并按 F5。结果为「当前」时，在「流程结果」点击「导出回流工程表（CSV，SI）」。默认文件名为 `sensible-recycle.csv`，读数取自本次运行的 SI 原值。macOS 已实窗验收，Windows 使用原生保存面板，Linux 可复制结果文本。

按 `section` 筛选，用 `object_id`、`component_id` 定位行。字段与单位见 `field`、`unit`，读数见 `value` 或 `text`。

| 要复核什么 | 在表中看哪里 |
| --- | --- |
| 本次运行与设计条件 | `run` 记录快照、工程修订、方法、计划指纹和物性来源。`conditions`、`unit_specification`、`tear_input` 给出固定压力、温区、热容、设备规格及撕裂初值。 |
| 流股和端口 | `stream` 按流股 ID 列出两端端口、温压、摩尔流量、组成和焓流。末端产品标为 `external_product`。 |
| 物料收支（mol/s） | `overall_material` 的 `inlet_flow`、`outlet_flow`、`outlet_minus_inlet` 对应新鲜进料、外送产品及产品减进料。`unit_material` 的同名字段取最终复核进出量，Feed 用 `external_feed` 表示供给。组分 ID 为空时取总量，登记组分含零值。 |
| 显热收支 | `unit_energy`、`overall_energy` 给出记录的焓流、热负荷及残差。 |
| 回流是否闭合 | `tear_assumed`、`tear_returned` 分列消费端试值与生产端返回值。`tear_verification` 给出各组分的返回减试值、焓流残差、缩放尺度，并区分迭代次数与独立复核序号。 |

修改输入、重开工程或运行失败后，须重新取得当前结果才能导出。选中已有文件会要求确认覆盖，确认前若运行或目标文件发生变化，旧导出失效。公开算例的 60% 和 50% 回流工况可分别导出核对。[两档评审样表](../../examples/flowsheets/two-feed-single-vapor-recycle-q2.csv)

## 如何读关键字段

### `H`

- `H` 指 `molar_enthalpy_j_per_mol`
- 当前来源是已物化的相结果或 `overall` phase
- Studio 只展示已有值，不在 shell 中补算

如果某股流没有 `H`，当前应该按“未物化”处理，而不是再猜一个默认焓值。

### `phase_region`

- `phase_region` 表示当前 `T / P / z` 下的最小相区间判断
- 它属于 `bubble_dew_window` 的一部分

它不等于“当前一定会显示几行 phase rows”。  
例如 flash outlet 在边界态上可以合法地携带 `two-phase` 窗口，同时实际只显示一股 flowing phase 结果。

### `bubble_dew_window`

当前它至少应包含：

- `phase_region`
- `bubble_pressure_pa`
- `dew_pressure_pa`
- `bubble_temperature_k`
- `dew_temperature_k`

阅读时优先把它当成“当前流股 overall composition 的平衡边界窗口”，不要把它误当作另一个独立求解器或 UI 私有推断结果。

## 调试时的最小核对顺序

如果你怀疑某条结果链路有漂移，建议按这个顺序核对：

1. 全局 `stream` 结果
2. upstream unit step 的输出流股
3. downstream unit step 的输入流股
4. 顶部 `流程结果` screen、右侧 `模块结果` / Module Results 与当前对象 `检查器` / Module Settings 的展示

如果 1 到 3 已经不一致，先查 solver / snapshot。  
如果 1 到 3 一致、但 4 不一致，优先查 Studio consumer。

## 相关文档

- `docs/guides/run-first-flowsheet.md`
- `docs/reference/units-and-conventions.md`
- `docs/reference/solve-snapshot-results.md`
- `docs/thermo/mvp-model.md`
