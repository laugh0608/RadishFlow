# Run First Flowsheet

更新时间：2026-12-13

> 本文用于运行与验证当前 MVP 用户路径。内置样例与历史 `official` 称谓表示仓库演示 / 回归案例，运行成功不构成工程精度验证；解释结果前请阅读 [模型与样例边界](../thermo/mvp-model.md)。

## 目的

本文档面向第一次实际运行 `RadishFlow Studio` 的读者，目标是用仓库内置示例完成一次可复现的求解和结果审阅流程。

推荐示例：

- `examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json`

这个示例的好处是结构简单，同时已经覆盖：

- 流股输入
- 单元串联
- `Flash Drum` 两相分离
- 结果、步骤和诊断审阅

## 0. 前提

如果从历史内部便携 staging 体验，进入 staging 目录后直接启动：

```powershell
.\radishflow-studio.exe
```

包内示例位于 `examples/flowsheets`。当前 staging 是 Windows 便携目录形态，不是安装器、正式 demo 或 release 节点；不会执行 COM 注册、PME 自动化或第三方 CAPE-OPEN 模型加载。

如果从仓库开发态体验，建议当前工作区至少可通过最小构建检查：

```powershell
cargo check --workspace
```

如需完整仓库级验证，执行：

```powershell
pwsh ./scripts/check-repo.ps1
```

然后启动 Studio：

```powershell
cargo run -p radishflow-studio
```

## 1. 打开示例项目

启动后默认进入 Home Dashboard。第一次运行建议先在首页打开内置示例：

- 左侧 `开始` 区域的 `打开示例项目`
- 中央 `示例项目` 列表中的示例 tile；单击选择，双击打开
- 有最近项目时，也可以从 `最近项目` 选择或双击打开已记录的项目
- 若已经有当前工作区，也可以从 `最近项目` 区的当前工作区 tile 返回当前文档；这个 tile 不会把未保存项目写入 recent projects

进入工作台后，仍可通过顶部 `文件` 菜单打开项目：

- `打开示例`：内置示例入口
- `打开项目...` 在 macOS 和 Windows 上使用原生文件选择器
- `工具` / 命令面板中的打开项目相关命令

如果当前工作区有未保存变更，打开示例、打开项目或新建项目都会先进入确认流程。选择继续后才丢弃当前未保存内容；取消则留在原项目。

第一次建议直接打开：

```text
examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json
```

official hydrocarbon 示例文件已经在 `flowsheet.thermo.property_package_id` 中保存稳定 id `binary-hydrocarbon-lite-v1`。Studio 的 Home、独立 `物性` 页和左侧 `项目输入` 会把它显示为可读 label `二元烃 Lite`；如果看到 `未选择`，应优先检查项目文件或 package choice 状态，而不是从运行结果反推物性包状态。

如果你更想先看更复杂一点的路径，也可以改用：

```text
examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json
```

## 2. 确认项目内容

成功打开后，当前项目应至少包含：

- `Feed`
- `Heater`
- `Flash Drum`
- `stream-feed`
- `stream-heated`
- `stream-liquid`
- `stream-vapor`

此时你通常可以在 Canvas 和检查器中先确认：

- `Feed.outlet -> Heater.inlet`
- `Heater.outlet -> Flash Drum.inlet`
- `Flash Drum.liquid / vapor` 两个出口流股已存在

## 3. 触发运行

优先在 `流程图` 或 `流程运行` screen 的上下文工具栏点击 `运行当前流程`。

「运行当前流程」派发 `run_panel.run_manual` 命令。若按钮不可用，先看悬停提示、顶部「流程运行」和底部「当前问题」。从「计算过程」或活动栏可打开「运行日志」。也可通过「工具」打开命令面板查找运行命令。

若要逐个检查无回路稳态流程，在 `流程运行` 选择「运行并在首步前暂停」。活动栏出现「已暂停」后可看到已完成数和下一单元。选「单步（一个单元）」执行该单元，或选「继续本次运行」算到结束。在普通运行中点「暂停」会等到下一个单元入口。结果表始终标出结果所属的运行。暂停时可查看输入或编辑草稿，正式应用新输入后需重新运行。

若只想在某个出口过热时停下，在「流程运行」选已连接的物料出口，填入 K 或 °C 阈值，点「按此条件运行」。建模工程尚无快照时也能选择出口。以双进料 Mixer 为例，填入 38.85 °C，只有本步实际出口温度超过 312 K 才会在 Flash 前暂停。末步命中会直接完成。打开「计算过程」可按运行编号查看冻结阈值、实测值和判断。出现「监视值不可用」时，点「检查条件」回到出口选择器，也可用 F5 单独发起普通运行。

成功时，当前工作流应从“项目已打开”推进到“已有一份最新 `SolveSnapshot`”。  
失败时，也应至少得到结构化诊断，而不是只有无上下文报错文本。

## 4. 查看结果

手动运行受理后，底部「计算过程」跟随本次运行。当本次运行产生当前结果时，点「查看结果」进入结果表。也可从顶部「流程结果」进入，再按下面四处核对。

1. `流程结果` 页或结果审阅区的流股结果选择区
2. 右侧 `模块结果` 中的单元结果，以及结果审阅区的流股对比区
3. 底部「结果表」与「计算过程」中的运行号、步骤和诊断
4. 右侧 `检查器` 中当前对象的关联结果

如果需要快速交叉核对整条 case，可以再导出当前快照文本。导出中的 `Review` section 会按 source / intermediate / terminal streams、latest unit results 和 diagnostics count 汇总同一份 `SolveSnapshot`，便于先确认输入流股、中间流股、Flash 出口和单元消费 / 产出关系。

当前你应该特别注意以下结果字段：

- `T / P / F / H`
- `phase_region`
- `bubble_dew_window`
- `liquid / vapor / overall` 相结果

其中：

- `T` = `temperature_k`
- `P` = `pressure_pa`
- `F` = `total_molar_flow_mol_s`
- `H` = `molar_enthalpy_j_per_mol`

按对象读时，建议再多看一层：

- 先看 source stream，例如 `stream-feed`
- 再看 non-flash intermediate，例如 `stream-heated`
- 再看 step 输入/输出是否与全局流股结果保持同一份 DTO 语义
- 最后再看 `stream-liquid / stream-vapor` 这类 flash outlet 的窗口边界和缺席语义

如果你想按这条顺序系统地读一遍结果，继续阅读：

- `docs/guides/review-solve-results.md`

### 离线核对 Antoine 包与 TP Flash 结果

在仓库根目录执行下面两条命令即可重算公开的 Feed–Heater–Flash 示例。请求指定随库提供的二元烃包和本地示例索引。索引中的账户是夹具标识，运行只读取本地文件。 [请求](../../examples/automation/bundled-tp-flash.request.json) · [示例索引](../../examples/automation/bundled-tp-flash.index.json)

```sh
cargo build --locked -p radishflow-studio
target/debug/radishflow-studio --headless execute examples/automation/bundled-tp-flash.request.json
```

本例在 345 K、95000 Pa 下闪蒸 5 mol/s 进料。Antoine 关系为 `ln(P_sat / kPa) = A − B / (T[K] + C)`，A 对应该单位约定下的自然对数，B、C 以 K 计。将饱和压换算为 Pa 后，用 `K_i = P_sat,i / P` 求理想相平衡。两相时求使 `Σ z_i(K_i−1)/(1+β(K_i−1)) = 0` 的气相分率 β，得到 `x_i = z_i/(1+β(K_i−1))`、`y_i = K_i x_i`。单相时按相区端点取值。公开演示包在此工况给出气相出口 5 mol/s、液相出口 0 mol/s。此处的超临界纯组分饱和压外推仅供演示。 [模型和适用范围](../thermo/mvp-model.md#已实现公式与输入约定)

在 `queries[0].value` 核对 `status = current`。其中 `origin.execution.package` 给出实际 ID、版本、来源类型、规范化 payload 指纹和热力学／闪蒸实现。出口读数在 `fields[].variable`，按流股 ID 和字段查找。对任何包都应先核对来源，再比较数值和各组分进出衡算。工程按包 ID 选包，历史重放还需同一工程字节、实现和相同版本的内容指纹。

如果这份请求运行失败，可按回执确认所需资源。

| CLI v3 回执 | 如何恢复 |
| --- | --- |
| 退出码 3，`error.details.reason = cached_package_missing` | 显式选择的 ID 在索引中缺席。核对工程所需包，恢复匹配版本的本地记录和文件。 |
| 退出码 4，`steps[0].diagnostic.message` 含 `has expired` | 包已登记，但资源已到期。取得有效且匹配的包。复现历史结果时还需核对上次回执里的版本与内容指纹。 |
| 同为退出码 4，正文含 `requires remote evaluation` | 所选包要求远端求值。运行这个离线示例需使用支持本地装配的包。 |
| 退出码 4，`error.details.reason = local_cache_unavailable`，正文指出摘要或长度不符 | 核对索引、清单和参数文件是否来自同一份包，再恢复匹配的一套。即使旧清单留空，索引声明的值仍须匹配。长度和 SHA-256 都按规范化的 payload JSON 计算。 |

包到期或要求远端求值时，查看 `queries[0].value.origin.execution`。其中 `solver_implementation` 为 `not-invoked`，`package` 为 `null`。若同步缓存完整性检查失败，步骤为 `start_failed`，整个 `origin.execution` 为 `null`。这三种失败均可读取诊断。恢复资源后重新执行同一条命令，核对求解器名、包指纹和出口流量。 [CLI 结果资格与来源](../reference/headless-cli.md#新版-v3查询)

## 5. 保存并重新打开

如果只是验证运行链路，建议再顺手做一次保存与重开：

- 从顶部 `文件` 菜单点击 `保存`
- 或通过命令面板执行 `file.save`
- 或从顶部 `文件` 菜单点击 `另存为...` 到新的 `*.rfproj.json` 路径

未命名工程首次点击 `保存` 会进入与 `另存为...` 相同的保存选择器。选择已有工程后，在 Studio 中核对目标路径再确认覆盖。若还需升级工程格式或能力，请一并核对升级提示。

在 macOS 上按 `Cmd+Q` 并选「保存并关闭」时，选择已有工程会先出现系统替换提示，再由 Studio 显示要覆盖的路径。默认焦点在「取消另存为」。按 Escape 可回到关闭确认，重新选择文件。核对路径后可按 Tab 选中「覆盖保存」，再按 Enter 保存。若仍有未提交的字段，窗口会列出草稿，选择「取消关闭」即可返回编辑。

等待确认时，如果工程输入变化，或目标文件被外部改写、删除，原覆盖确认会失效。看到「保存目标已失效」时，可重新选择路径。显热回流工程若提示另存为失败，可检查目标后点击「重试另存为」。Studio 会按当前工程和目标文件重新准备保存。目标已存在时，还需再次确认覆盖。 [保存验收](../topics/project-lifecycle-storage.md#验收标准)

当前项目保存涉及两类文件：

- 项目真相源：`*.rfproj.json`
- Canvas 布局 sidecar：`*.rfstudio-layout.json`

其中：

- `*.rfproj.json` 保存流程语义、参数、连接和文档元信息
- `*.rfstudio-layout.json` 保存 Canvas placement 等 shell / layout 相关状态

如果当前项目已有 Canvas placement 或 viewport offset，保存并重开后应能恢复这份 sidecar 状态。单元拖动、空白画布平移和 `Fit to content` 只更新这份 sidecar，不改变项目流程语义。

在未命名工程中平移画布或点击「适应内容」，首次保存后再打开，画布会回到上次手动调整的位置。用「另存为」创建副本也会带上这个位置。如果一直使用自动居中，副本重开时会按窗口大小居中。

点击「适应内容」后，画布会显示新偏移和保存结果。如果提示布局保存失败，调整后的位置仍保留在画布上。修复提示中的布局文件后，可再次保存工程，或点击「适应内容」重新计算并保存偏移。

使用「保存并关闭」时，如果窗口提示「画布布局尚未保存」，工程正文已写入。修复提示中的布局文件后，点击「重试保存布局并关闭」即可补写画布布局。也可以选择「放弃布局更改并关闭」，或点击「取消关闭」返回工程。

## 6. 从空白项目建模

如果想验证“不是只会打开示例”，可以用当前 MVP α 支持的最短空白路径：

1. 在首页点击 `新建项目`，或进入工作区后点击顶部 `文件 -> 新建空白`，进入未命名空白项目的独立 `物性` 页。
2. 空白项目不会预选求解输入；先在界面选择内置 `二元烃 Lite` package，再选择 methane / ethane。它们会分别写入 `Flowsheet.thermo.property_package_id = "binary-hydrocarbon-lite-v1"` 和 `Flowsheet.components`，并决定后续 Stream Inspector 中可添加的组成条目。
3. 当 `物性` 上下文工具栏中的 `进入流程图建模` 变为可用时，点击它，或点击顶部 `流程图`。进入工作台后，空 flowsheet 的首要建模入口在左侧 `模块` 面板，左侧 `项目` 面板继续扫读项目输入、对象树和审阅状态。
4. 左侧切到 `模块`，放置 `进料` 和 `闪蒸罐`；需要中间设备时可加 `加热器 / 冷却器 / 阀门`，需要双入口时可加第二个 `进料` 和 `混合器`。按钮文案当前是 `放置进料`、`放置闪蒸罐` 等，项目对象名仍可显示为 `Feed`、`Flash Drum` 等领域名。
5. 每次放置单元后，在 Canvas 中点击落点提交；这只提交当前放置意图，不是完整拖拽布局编辑器。
6. 使用 Canvas suggestion 中的 `Connect stream` / `连接流股` 或 `Create stream` / `创建流股` 动作补齐 `source -> sink` 端口绑定和必要 outlet stream。`Heater / Cooler / Valve`、`Mixer` 和 `Flash Drum` 的 outlet stream 建议会等必要 inlet 绑定后才出现。
7. 从左侧 `项目` 的 `对象树` 或 Canvas 画布实体选择 stream / unit，右侧 `检查器` 会显示当前对象。
8. 在流股检查器中编辑名称、温度、压力、总摩尔流量和组成。先在物性页选择项目组分，再到每股进料按需添加。添加首个组分时分数为 1，后续新增项为 0。编辑分数后显式提交、归一化或丢弃。
9. 单元检查器当前已暴露首批高频参数：Feed 的 source temperature / pressure、Heater / Cooler 的 outlet temperature / outlet pressure、Mixer / Valve 的 outlet pressure 与 Flash Drum 的 flash temperature / flash pressure；字段使用 SI 单位并显示约束提示，Mixer outlet pressure 不能高于两股已连接 inlet pressure 的较低值，Heater / Cooler / Valve outlet pressure 若高于已连接 inlet pressure 会停留在无效草稿态。其余内容仍以端口、关联步骤、关联诊断和最新 `SolveSnapshot` 中的单元结果为主，不等同于完整单元参数表。若字段显示的是 outlet stream 模板值或内置默认值，但单元参数尚未显式提交，仍应点提交；即使输入值与显示值相同，也会写入正式单元参数。通过 Inspector 提交上游 Feed / 流股压力后，保留的下游压力草稿会按新入口上限重新校验，不必重输；有效草稿仍需显式应用。字段来源与 readiness 关系见 `docs/reference/units-and-conventions.md`。
10. 在「流程图」或「流程运行」点击「运行当前流程」。若进料的 `T / P / F / z`、组分引用、组成归一或必要单元参数尚未就绪，Studio 会显示「模型输入未完成」并定位流股或单元。补齐后再次运行，按「计算过程」中的运行编号核对结果。需要复制或导出时进入「流程结果」。物性包解析、连接、拓扑和求解阶段的参数错误由运行面板给出诊断和恢复入口。

如果误接或漏接了流股，可以选中对应 material stream 后使用右侧检查器或 Canvas 操作区中的受控恢复动作：

- `Disconnect stream`：解除所有 material port 绑定并保留流股规格。
- `Disconnect source` / `Disconnect sink`：只解除唯一 upstream source 或 downstream sink 端点。
- 若只缺一端，Studio 会列出方向匹配、空闲且不会成环的合法端口。唯一候选点击「重连流股」即提交。多个候选时，打开「选择源端口…」或「选择目标端口…」，在检查器选中所需端口，核对画布虚线后点击「确认重连」。
- `Delete stream`：解除绑定后删除流股。

确认的连接变更可撤销、重做。浏览候选和取消选择均保留原有绑定与文档修订。

当前仍不支持自由拉线、任意端口点击创建、任意端口重连、自动布线、完整组件库、第三方物性包加载、完整物性包浏览器或完整单元参数表。当前只支持受控内置 `二元烃 Lite` package 与 methane / ethane 项目组分选择；这些能力不等同于完整组分数据库或完整物性包系统。

## 7. MVP β 小案例作者路径

如果你已经能跑通内置示例，下一步建议从空白项目手工复现一个小案例。当前推荐先用 `Feed + Feed -> Mixer -> Flash Drum`，因为它同时覆盖双入口连接、单元参数、保存重开和结果导出；也可以从首页选择 `创建 Heater-Flash 小案例`，用同一任务清单机制复现 `Feed -> Heater -> Flash Drum`。更完整的小案例作者说明见 `docs/guides/author-small-cases.md`。

建议步骤：

1. 在首页点击 `创建 Mixer-Flash 小案例`，或手动新建空白项目后切到左侧 `模块`。该入口只负责打开作者任务清单，不会自动生成 flowsheet。
2. 放置两个 `Feed`、一个 `Mixer` 和一个 `Flash Drum`。
3. 依次接受本地 suggestion，形成：
   - `Feed 1 -> Mixer.inlet_a`
   - `Feed 2 -> Mixer.inlet_b`
   - `Mixer.outlet -> Flash Drum.inlet`
   - `Flash Drum.liquid / vapor` 两个出口流股
4. 在单元检查器中提交一组 SI 参数：
   - `Feed 1` source temperature = `305 K`，source pressure = `130000 Pa`
   - `Feed 2` source temperature = `315 K`，source pressure = `120000 Pa`
   - `Mixer` outlet pressure = `90000 Pa`
   - `Flash Drum` flash temperature = `300 K`，flash pressure = `85000 Pa`
5. 在 `流程图` 或 `流程运行` 上下文工具栏点击 `运行当前流程`，确认运行收敛，`stream-mixer-1-outlet` 总摩尔流量为两股入口之和。
6. 保存项目，关闭或重新打开该项目，再次运行。
7. 在结果审阅区复制当前 `SolveSnapshot`，或导出为轻量 `.txt`；文本中的 `Review` section 可快速核对 source / intermediate / terminal streams 与 latest unit results。

这条路径的目标不是新增项目向导，而是验证用户能按现有 `模块 -> 放置单元 -> suggestion -> 单元参数 -> 运行 -> 保存重开 -> 结果导出` 工作流复现一个小案例。连接仍通过正式 suggestion 和 `DocumentCommand` 完成；参数仍只覆盖当前已暴露的 MVP 高频字段；导出只消费当前结果 DTO，不写项目、不进入 undo，也不是完整报表系统。

如果选择 `创建 Heater-Flash 小案例`，操作顺序相同，但目标链路改为 `Feed -> Heater -> Flash Drum`。清单会要求放置一个 `Feed`、创建 Feed outlet、放置并连接 `Heater`、创建 Heater outlet、连接到 `Flash Drum`、创建 liquid / vapor outlet，然后运行并检查结果。该路径的详细核对点见 `docs/guides/author-small-cases.md`。

## 8. 常见阻塞点

如果当前示例没有直接跑通，优先检查以下几类问题：

- 若提示「本次未运行」，检查单元和流股的待提交输入。仅获焦的数值框不算草稿。已改动的值即使合法也要先应用或取消。点「返回编辑」或从清单返回字段，核对输入单位。草稿阻止本次 F5 时，运行号不变，原来仍有效的失败诊断可以继续定位。
- 先检查组成是否为空、引用是否已选入项目以及分数和是否为 1。若已归一仍在 Feed 失败，核对实际物性包要求的组分 ID。二元烃包下的纯甲烷还需要显式填写乙烷 0。只有工程也缺乙烷时才需先去物性页。详见[进料组成检查](../topics/property/component-catalog-and-selection.md#求解前核对进料组成)。
- 当前运行环境下是否出现多包可选且未显式指定 package
- 项目是否被改成了不完整连接或不一致端口绑定
- 本文的无环示例要求 Feed 有效温度、压力和总摩尔流量均为有限正值，组成引用已选组分并归一。另用固定温压分块回流时，参见[单股停供与全部停供](author-small-cases.md#核对零回流与零进料)。
- Flash Drum、Heater 和 Cooler 是否已提交出口温压，Mixer 和 Valve 是否已提交出口压力。
- Mixer / Heater / Cooler / Valve outlet pressure 是否高于已连接 inlet pressure 约束。若越界值已存在于项目文档，运行诊断会归类为 `solver.step.parameter`
- 已连接到下游单元的 stream 是否已经写入至少一项 overall mole fraction；若缺少可消费组成，运行诊断会归类为 `solver.step.stream_input`，并应优先定位到相关 stream 和 inlet port
- 若上次失败提供「检查流股组成」，按 F8 定位并核对流股 ID、分数和画布路径。补齐后显式复算。选中旧失败只改变正在审阅的运行，导出时请核对当前结果号。[双进料示例](../topics/unitops/mixer.md#双进料跨运行返回)
- 启动 Studio 的终端 stderr 是否有 `[radishflow-studio]` 审计线或 GUI panic 提示

当前系统的默认处理原则是：

- 不做隐式自动补偿
- 不在运行前偷偷改写文档
- 优先通过结构化诊断暴露问题
- Run Panel recovery action 只执行明确的局部恢复；不能自动修复时，应聚焦到相关 unit / port / stream，帮助用户进入可编辑位置
- 普通重连只列无环候选。修正错连时，选中流股并断开需要更换的一端，再选空闲端口。复接回流时用「流程运行」中的[显式连接](author-small-cases.md#接回断开的撕裂流股)，核对原流股 ID 与源汇端口。
- 优先查看「流程运行」「当前问题」和「计算过程」的诊断。开发态 stderr 可辅助排查。

连接类诊断当前应按下面理解：

- `missing_upstream_source`、`unbound_outlet_port`、cycle / self-loop 等失败会尽量在 Run Panel、failure detail、Canvas attention 和端口 attention 中保留相关 unit / port / stream target
- 错误引用、孤立流股或重复源汇绑定有明确修复建议时，核对要断开、删除、创建或绑定的对象。
- 使用 `Create outlet stream` 修复未绑定出口时，若有受影响草稿，先核对确认框列出的字段。取消保留草稿和原连接。确认后可执行一次工程撤销恢复原绑定，已放弃的草稿不恢复。新建的出口还需检查流量和组成。[恢复步骤](../topics/unitops/feed-source.md#修复未绑定出口与工程撤销)
- 若诊断里引用的 stream 已不存在，界面不应渲染一个不可达 stream target，而应指向持有坏引用的 unit / port

组成相关提示可按下面理解：

- `Draft`：当前输入值还只是草稿，尚未写入项目文档
- `Unnormalized`：组成已经写入文档，但总和不是 1
- `Normalize composition`：显式把当前组成归一化；它不会代替用户猜测新增或删除组分
- `Remove` / add component：只在当前 flowsheet 已有组件目录内操作，不触发项目级组件迁移

## 9. 下一步建议

如果这次运行已经走通，下一步建议按下面顺序继续：

1. 修改一个流股字段并重新运行
2. 在结果检查器对比不同流股结果
3. 阅读 `docs/guides/review-solve-results.md`
4. 阅读 `docs/reference/units-and-conventions.md`
5. 阅读 `docs/reference/solve-snapshot-results.md`
6. 阅读 `docs/thermo/mvp-model.md`

如果你接下来更关心系统边界，而不是继续点 UI，则直接转到：

- `docs/architecture/overview.md`
