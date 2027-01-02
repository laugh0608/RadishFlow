---
maintenance: living
status: partial
statusNote: 四组分样例基础交互阶段收口。31 项已复核，Tauri 完整建模、显示单位与跨工况对照仍有缺口。
---

# 工作台 03 功能映射与能力缺口审计

2027-01-02 · [Studio UI 专题](studio-ui-topic-plan.md#工作台粗稿-03) · [精细稿](designs/reviews/2026-12-26-studio-workbench-03-detail/workbench.html) · [第一批交互决策](#第一批交互决策) · [实施顺序](#实施顺序)

评审 R0 路径与 R1 交互。初审对照 `f971db39`，两端进展见[阶段结论](#基础交互阶段结论)。全仓优先级以[当前状态](../status/current.md#下一步)为准。[多专业工作区](studio-workspace.md)沿用首批决策。多级返回、固定面板共存与跨任务操作不在这 31 项验收内。

**改完负荷，核对两股出口的变化，再回到原表行。** 初审分类不计作完成率。

- 编辑区已接通[共享功率换算](#02-热负荷与输入单位)，精细稿的三档限制只用于合成演示。
- 编辑区拦截通用手动运行命令。暂停、恢复、撤销接收资格和结果发布均有 PR76 专用入口。已收敛时主按钮改为「查看结果」。
- PR76 编辑与只读复算各自保存结果，共用分相与衡算绘制。编辑区支持回图，只读表原地选行。egui 的 PR76 页未接通用双股对照和数值图层。

## 跨页任务图

```mermaid
flowchart TD
    home["首页或工程菜单"] -->|新建 PR76| pfd["工程浏览器与流程图"]
    home -->|打开可编辑工程| review["先查阅，复核本地绑定"]
    review --> pfd
    pfd <-->|按需选包| basis["物性与组分"]
    pfd <-->|选择对象| card["快改卡与详细设置"]
    card -->|应用| check["预检与调度"]
    review -->|恢复自动| check
    check -->|缺连接| pfd
    check -->|包级诊断| basis
    check -->|字段诊断| card
    check -->|当前结果已接收| table["流股表、组成与收支"]
    table <-->|回图与返回原行| port["物流连线与产品图符"]
    port -->|查看详情| card
    pfd -->|保存正式值后重开| review
    home -->|只读复算| disk["单独选工程和包，显式运行"]
    disk --> isolated["只读结果与诊断，返回原工作区"]
    home --> equipment["独立设备设计与校核"]
```

egui 可先搭图后选包。预检后根据输入情况进入待补全、暂停或运行。诊断能确定对象时回到原字段，只有包级信息时回物性页。设备库用于向 PFD 放置单元，独立设备任务另有入口。工程基础、工况及设置保留现有上下文，03 未展示的页面沿用[桌面主路径](../topics/studio-main-workflow.md#同一工程的桌面验收)。

[样例文件](../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json)中的身份按下表核查。只用位号做示例或搜索，正式动作带当前会话与对象类型，按实际 ID 解析，跨工程及同名重建后重新验证。

| 精细稿位号 | 样例 ID，按同一顺序 | 业务含义 |
| --- | --- | --- |
| F-101、E-101、VLV-101、V-101 | `u-feed`、`u-heater`、`u-valve`、`u-flash` | 进料、加热、节流、闪蒸四个单元 |
| S-01、S-02、S-03 | `s-feed`、`s-heated`、`s-throttled` | 进料出口和两股过程物流，连接两端引用同一流股 |
| S-04、S-05 | `s-vap`、`s-liq` | 样例指定的气、液产品。图符与流股共用身份，保持四单元五股物流 |

## 第一批交互决策

2026-12-26，项目所有者确认以下七项，作为 **E-101 改参至 S-04 回图** 的局部 R0／R1 实施依据。小标题按决策编号，正文列出对应的[功能映射](#功能映射)任务号。精细稿保留评审时的行为，差异以本节为准。首批面向无回路 PR76 编辑区，分项记录实现和验收范围。全局 R0、客户端迁移及新接口另审。

### 01 选择与开卡

对应任务 15、19。单击设备选中、高亮并显示快捷操作，单击普通物流线选中流股。双击对象或选中后按 Enter 打开属性卡。单击负荷标记直达规格，聚焦并选中数值。单击产品图符直达对应物流卡，连线与图符共用流股身份。

保留紧凑布局。首次开卡垂直居中，已有卡片时单击其他对象，在原位切换内容。切换 Tab 时保持卡头和标签坐标不动，正文向下伸缩，空间不足只滚正文。关闭后重新打开再居中。

**egui 实施进度**　[卡片与外送图符](studio-pr76-editing.md#工作台-03-选择与开卡)已接入。离屏已验拖动、切页、窄窗滚动、回焦和[首批串验](#第一批可复查脚本)。

### 02 热负荷与输入单位

对应任务 21、28。快改与详情按设备共用一份草稿。允许自由填写符合规格的数值，例如 36.5 kW、38 kW 和明确的 0 W。30、35、40 kW 三档只留给合成演示。正式值以 W 保存，切换 W／kW 按同一全精度候选换算，不能改工程、触发求解或改变项目显示单位。非法或未完成的文本保留原文和原单位，提示原因并禁止应用。

2026-12-26 已确认[公共功率单位五项决策](../topics/units/catalog-and-conversion.md#公共功率单位)。[PR76 输入框](../../apps/radishflow-studio/src/studio_gui_shell/pr76_specs/forms.rs)已接入[热负荷草稿](../topics/units/input-drafts-and-interactions.md#工作台-03-的热负荷草稿)。检查器、详情和画布按本视图显示已应用负荷。[离屏回归](../topics/units/requirements-traceability.md#2026-12-26-工作台功率接入)覆盖换算与保存重开。两端范围见[功能映射](#功能映射)。

### 03 提交、取消与草稿

对应任务 21–23。沿用[单位事件表](../topics/units/input-drafts-and-interactions.md#u2-事件表)和[设备整组事务](studio-pr76-editing.md#命令与事务)。快改和详情检查同一台设备的全部改动，包含非当前页面的待提交项。

| 操作 | 预期行为 |
| --- | --- |
| 只有热负荷发生有效变化，在该字段按 Enter | 等同点击应用。输入法确认候选词只结束组字，同一次按键不得提交 |
| 还改了出口压力、规格模式等 | 列出字段及前后值，按钮显示「应用 2 项修改」等实际项数。字段回车不提交，须显式确认整组。成功只记一次可撤销变更，失败保留整组草稿 |
| 按 Esc | 菜单展开时先关菜单。字段正在编辑时只取消该字段。详情页非编辑状态下返回快改卡，焦点回到「详细设置」，保留其余草稿。一次按键只处理一层 |
| 点击「还原」 | 放弃当前设备整组未应用修改，恢复已应用值。已提交的变更另走工程撤销 |
| 失焦、切页、切对象或保存 | 不隐式应用。切回可继续编辑。保存仅写正式值，提示未应用项。关闭或切换工程沿用离开保护 |

**egui 实施进度**　检查器与「详细设置」共用[加热器表单](../../apps/radishflow-studio/src/studio_gui_shell/pr76_specs/forms.rs)。摘要按模式、当前模式的规格值、出口压力逐项比较。切回原模式可继续编辑，隐藏的另一种规格值不写入工程。按钮确认整组，无需再开一个弹窗。[键盘处理](../../apps/radishflow-studio/src/studio_gui_shell/pr76_specs/keys.rs)只接受热负荷框内无修饰键的首次回车，组字和取消组字都不触发应用。

[离屏交互测试](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/interaction.rs)覆盖逐层 Esc、返回焦点、单位弹窗、输入法事件、整组撤销重做与失败重试。[四组分回放](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/replay.rs)用回车把 35 改到 40 kW，核对只启动一次新计算。保存、重开和撤销后的结果也已与 CLI v17 子进程对照。原生输入法另验。应用后的计算提示见下一项。

### 04 计算状态与主按钮

对应任务 09、22、24。右上角主按钮读取[编辑区状态](#状态与结果归属)。运行方式、待处理输入和任务进度分别显示，确保计算期间仍可取消，修复后能明确恢复。

| 状态 | 主按钮 | 点击后的行为 |
| --- | --- | --- |
| 已收敛且无待处理输入 | 查看结果 | 打开当前流程结果，不重复计算 |
| 有未应用草稿 | 查看草稿 | 定位到未应用字段 |
| 正式输入不完整 | 检查 | 定位缺项、端口或物性页 |
| 正在计算 | 取消 | 先撤销本次接收资格，再请求停止 |
| 正在取消 | 取消中… | 禁用重复操作，等待后台回收 |
| 已暂停，可恢复 | 恢复自动 | 重新检查最新已应用输入，满足条件才计算 |
| 计算失败 | 查看问题 | 展示诊断并定位原因。修复后仍暂停，由用户恢复 |

卡片底部在自动且应用后可计算时显示「应用并复算」，仍缺其他输入时显示「应用」，暂停时显示「仅应用」。多项修改显示实际项数，摘要一并说明应用后是否复算。无改动或输入非法时禁用应用。首批不增加强制复算，后续再评审状态菜单中的独立入口。

**egui 实施进度**　[顶栏主按钮](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/primary.rs)优先处理在途任务。求解和结果核验期间即使出现新草稿也能取消。回收前禁用重复取消和恢复。空闲时先处理草稿，再查阻断或缺项。暂停时若仍有有效结果，主按钮供查看，底部可恢复自动。重开且输入齐全时可直接恢复。自动调度前短暂显示「等待计算…」。

[草稿与问题定位](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/locate.rs)先处理会阻止整组应用的检查器、画布或计划编辑，再按设备 ID 找规格草稿。检查可定位到物性页、设备库、未连接端口或字段。进料温度触发合成 Cp 越界后，点「查看问题」回到进料温度，修复后仍须恢复。物性包绑定失败的原诊断保留至解除阻断。

[共享草稿预览](../../apps/radishflow-studio/src/pr76_edit_session/specs/mod.rs)在内存副本上应用当前设备的候选规格，并按候选流程图、负荷计划和已确认绑定预检。重开查阅时，首次有效应用会转为自动。还有其他设备草稿时先应用当前组，暂不启动。预览不读取包文件、不启动任务，不保证求解收敛。正式提交仍走原事务，后台照常复验物性包。

[主按钮离屏测试](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/tests/ui.rs)在求解和二次核验阶段分别延迟交付真实合成回执，验证撤权、禁用和回收。[规格回放](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/calculation.rs)覆盖跨页焦点、缺项与补齐、暂停应用、失败修复、重开、查看不重算，以及中英文 520、900、1440 点宽的顶栏按钮位置。原生取消见[第二批验收](#实施顺序)。

### 05 结果失效与恢复

对应任务 09、19、23、26–28。草稿阶段只要原结果仍有效，就标明读数对应的已应用工况。正式输入变化后，画布、悬停提示、卡片、表格与关注结果同步撤下旧数值，保留位号、连线、卡片位置和仍存在的表格行。用「—」配合计算中、已暂停或失败原因，保持布局稳定。只有匹配的成功回执可填回读数。

首批不展示跨工况变化量。精细稿的相邻档位差值仅供演示，正式对照基准、可比条件与保留方式归任务 31。

**egui 实施进度**　[编辑区读数](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/readings.rs)只取已接收的无回路结果。以四组分工程为例，草稿改到 40 kW 时仍标明已应用 35 kW。应用后，画布流量、连线和端口悬停、流股检查器、加热器实际热负荷与底部气液流量一起撤值。画布上的加热器规格仍显示已应用输入。详情页晚于底栏提交时，egui 请求重绘该帧，避免混用两次工况。

[结果表](../../apps/radishflow-studio/src/studio_gui_shell/project_read_only/pr76/results.rs)按现有流股、组分及设备 ID 保留行。失效时清除结果选行，禁用流股选择，隐藏原结果的包指纹。撤销到同值也要重新接收成功回执。工程中尚存的流股保留画布定位，删除后移除对应表行。读数沿用 SI，画布流量标签受可用空间限制。图层着色与跨工况差值未接入。

[离屏交互](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/readings.rs)核对详情回车当帧、同一位置悬停、360 点宽横向滚动后撤值及恢复的位置。[失效回归](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/tests/ui/readings.rs)核对五股物流、分相组成及三台设备衡算共 56 个数值格，覆盖暂停、撤销、两阶段取消、失败修复、绑定失效、删除与重开。零负荷显示 0 W。证据限合成工程与 egui 离屏。

### 06 设备结果与关注结果

对应任务 19、27。卡片分两区，均从同一次有效结果读取。

- **设备自身结果**按直接端口展示进出口温压、流量和实际热负荷等。E-101 对应 S-01 与 S-02。
- **关注结果**展示用户关心的其他对象变量。首批只在四组分样例中关联 V-101 的 S-04、S-05 气液出口流量。按实际流股 ID 读取与定位，其他工程不自动猜测关心哪个下游。缺失或失效时给出原因。

示例展示不自动写入[工程关注清单](../topics/variable-browser/watch-list.md#归属与保存位置)，不触发保存或工程升级。后续通用配置复用变量浏览与[稳定引用](../topics/variable-browser/stable-references.md)，另审由用户添加、移除与排序的交互。

**egui 实施进度**　[设备卡](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/readings/unit.rs)按当前物料端口读取同一次已接收结果。进料、加热器、阀和闪蒸罐可查直连流股的温度、绝压和摩尔流量。加热器实际热负荷取自该设备步骤的能量衡算。快改和详情共用读数及已应用工况提示。

样例按文档 `doc-pr76-acyclic`、组分 `comp-a` 至 `comp-d` 和加热器 `u-heater` 识别。若已声明物性包，须为 `synthetic-quaternary-v17`。每次显示都核对加热器经阀到闪蒸罐的两段连接，再分别核对 `vapor` 与 `liquid` 端口。单个出口改接只停用该关注项，中间路径改变则停用两项。仍可在设备自身结果中查看实际连接。

[离屏回归](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/unit_results.rs)覆盖中英文 240 点宽读数区、35 与 40 kW、改名与端口换序、同拓扑其他工程、改接、删除撤销及同路径重开。用「定位」或回车选中画布流股并聚焦检查器，保留草稿，不重算、不写文件。接收新结果后旧按钮失效。

### 07 表格选择、回图与返回原处

对应任务 15、26、27。单击选值、拖选片段留在表内。位号、定位、双击数据行回图并聚焦流股。可直接返回，或按 Enter 开详情再返回。画布直接开卡只提供普通「流股表」入口。

原页签、选行、焦点、双轴滚动与展开程度只存于视图。返回须核对会话、工程、结果和流股 ID。切案、撤值或对象删除时清除目标并说明原因，不按同名回退。见[回图后再看详情](#回图后再看详情)。

**Tauri 2**　[只读长表](../devlogs/2026-12/workbench-03-grid.md)单个 Tab 停靠点，方向键移格，Home / End 到行首末，Page Up / Down 翻页。Enter 回图，R 按字段或组分 ID 返回原格，位号入口回位号。删列清除原格。

**egui 实施进度**　[流股与摩尔组成表](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/table/grid.rs)支持 R 开表和展收。按组分 ID 转 mol%，缺项时合计为「—」。横滚条不挡末行。

[离屏回归](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/table.rs)覆盖 40 kW 下两股出口回图、整格和片段复制、运行页返回、删除、同修订撤销及同路径重开。[滚动回归](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/table/scroll.rs)在底表和结果页滚动后双击气相数值，返回时核对原格坐标和位号焦点。

## 功能映射

第二列按精细稿 `dispatch` 和 `input` 核对 58 个动作键、9 个输入键，不作 Rust 命令或 IPC 名。非按钮操作另列。

第三列按[现有依据](#代码与验证依据)列 egui／共享层及 Tauri 2 样例的实现范围。末列含已验条件和待补项。

### 工程、物性与入口

| 任务 | 稿内键 | 现有依据与差异 | 接线决定与补验 |
| --- | --- | --- | --- |
| 01 新建、打开、换场景 | `project` `new` | T1。egui 空白建图、最近项目续建。Tauri 可建空白案或示例、开本机案例或旧件 | 完整原型再验任意工程与最近项目。回流走只读。取消、打不开或有未决草稿时保护原会话。54 对象场景仅用于布局 |
| 02 暂存与重开 | `stash` | T1。egui 工程与布局分存，可重试。Tauri 重开跟随上次保存和工作基线，旧样例另建副本 | 快捷键文案改为实际动作。空图、半图可存。保留未应用提示，重开只读正式值。外部改写后拒绝覆盖，布局失败可单独重试 |
| 03 物性和组分 | `package` | T2。egui 按 ID 预览、检查引用并确认。Tauri 建模可选子集，示例须全选。换源后复核进料 | 复核候选与受影响流股。按组分 ID 保留配方，零分率仍算引用。换序、缺项、同 ID 同版本换内容、撤销后均复核 |
| 04 演示缺参与恢复 | `broken` `repair` | T2、T6。egui 离屏已验[缺参恢复](studio-pr76-editing.md#工作台-03-失败修复与显式恢复)。Tauri 已验 Cp 失败，未开放缺参修复 | 保留诊断和历史，定位到包，不猜参数对、不补零、不改包。重验、确认后显式恢复 |
| 05 工程树与筛选 | `tree` `finder` | T3。egui 有对象定位命令。Tauri 树和查找框共用四单元五股物流，重名须选择 | 树、搜索和画布共享正式选择。验证同名异 ID、空结果、删后过滤、远距定位和窄屏收回 |
| 06 设置、帮助与返回 | `settings` `about` `closedlg` | T3。egui 有设置和焦点路由。Tauri 已验帮助回焦和关闭确认内正反向 Tab 循环 | 取消、Esc 或点击遮罩按离开规则返回发起控件。目标消失回安全入口，后台控件不得收到确认键 |
| 07 本地命令和建议 | `cmd` `send` `suggest` | T3、T5。egui 有命令注册表。Tauri 仅对象定位和四个导航入口，无改参命令 | 先做只读定位、检查和打开表。重名显式选择，未知输入保留提示。「E-101 40 kW」只准备草稿。创建走放置及预检，禁用项不可绕过。空白工程别名在稿中被排除 |
| 08 助手、步骤与收展 | `assist` `expand` `closetray` | T3、T6。egui 有建模建议。Tauri 显示本地状态、草稿数和入口，未接模型 | 保持输入框位置和未发送文本。按当前对象显示证据、下一步、来源与返回目标。无分析显示「未分析」，通知不夺焦点。暂不引入模型会话 |
| 09 检查与状态菜单 | `check` `status` | T6。egui 有预检与问题定位。Tauri 随包、草稿、任务和结果切换主动作 | 点击检查只刷新依据或定位。区分待补全、阻断和运行失败。验顶部、助手、画布、表格同时更新，未检查不显示零问题 |

### 画布与对象

| 任务 | 稿内键 | 现有依据与差异 | 接线决定与补验 |
| --- | --- | --- | --- |
| 10 工具和菜单 | `tool` `object` | T3、T4。egui 有画布命令。Tauri v5/v6 可放置、接线 | 显式选择、在途放置和连线沿用画布状态。右键、Shift+F10 和「更多操作」核对同一目标。菜单开着时对象被删，执行前再查 |
| 11 设备库与放置 | `add` `addhere` `libraryQ` `insert` | T4。egui 与 Tauri v5/v6 可放四类 | 按工程能力筛选。Cooler、Mixer、Splitter 在此被拦截。泵和手动产品块无对应编辑命令。验证工具条、双击空白、右键、搜索回车与取消，拒绝后不留历史 |
| 12 连线与重连 | `wire` | T4。egui 预检 `Connect`、`ConnectExact`、`Reconnect`。Tauri v5/v6 预览确认 | 放置、连接分两步。按端口预览，确认写入。重连保留 ID。拒绝自连、反向、占用和过期候选。v5/v6 提交前拒环 |
| 13 断开和删除 | `remove` | T4、T5。egui 区分断开和删除，`delete_unit_with_plan` 联动负荷。Tauri v5/v6 预览影响 | 明示受影响端口、计划和引用。删单元保留相邻流股及另一端。验取消、撤销恢复负荷与端口、重连、旧结果撤下。文字框 Delete 只改文字 |
| 14 标注与复制 | `notehere` `saveLabel` `copy` | T4。稿中标注混入单元，复制只建同类。03 存储与复制语义另审 | 先定标注存放、布局历史、复制字段、端口和引用边界。新 ID 不继承结果或运行资格。未实现前只提供同类新建 |
| 15 定位与检查器 | `find` `edit` | T3、T7。egui 复用检查器命令。Tauri 查找、单击选中，双击或 Enter 开卡 | 定位选中并露出对象，编辑再开卡。连线、图符、相邻对象、树、表行都用同一正式选择。记住来源和焦点，见 26 |
| 16 拖动设备与布局 | — | T1、T4。egui 和 Tauri v5/v6 可移动并另存布局 | 验拖动、微移、指针中断、保存失败和重开。只改布局时输入修订、结果和计算次数不变。拖卡片不能移动设备 |
| 17 视口 | `plus` `minus` `zoom100` `fit` `grid` `focus` | T4。egui 有平移、适配、定位。Tauri 另有缩放、复位、网格与专注，v5/v6 记手动视口 | 验滚轮以指针为中心、Shift+滚轮横移、空格平移和缩放后命中。专注退出恢复上下文，临时定位不覆盖保存视口 |
| 18 流股图层 | `layers` `layer` `density` | T7。egui 有[流量与悬停](#05-结果失效与恢复)。Tauri 固定关键值，两端未接通用图层 | 保留未接入提示。先接位号和有效关键值，再接图例、变量与精简／标准／详细密度。换单位和缩放重排，旧化撤值保留方向，气液身份与数值色标可区分 |

**产品端按[物流与单元的关系](../topics/modeling/material-stream.md#物流与单元模块的关系)实现。** 已有有效上游且无物料下游可判外送。产品、放空等用途另取工程依据，未知就标外送。未绑流股的空口、无效引用或冲突要显示诊断。稿中 `isTerminal` 和样例数组编号仅用于绘图。补验删 S-04 留空口、撤销恢复、接下游时图符消失、断开后复现，显式边界不重复绘制或计量。撕裂、初值、调和和复制器引用独立处理。只被复制器读取不会占用物料下游。

### 卡片、输入与运行

| 任务 | 稿内键 | 现有依据与差异 | 接线决定与补验 |
| --- | --- | --- | --- |
| 19 设备与流股卡 | `section` `closecard` | T3、T5、T7。两端均有三页单卡、端口跳转和[关注结果](#06-设备结果与关注结果) | 首次居中，切页固定顶部，正文向下伸缩，不够时仅滚正文。拖动后再切页、窄窗、减少动效、关闭返回原对象、重开居中均复验。卡片切换不提交 |
| 20 固定对照 | `pin` `unpin` | T7。两端均为单卡，未接只读固定卡 | 固定仅保存当前会话中的对象引用。验证删对象、同名重建、换工程、换包和输入变化。不可展示旧值或把固定当成历史快照 |
| 21 快改与详细设置 | `detail` `qinput` `detailLoad` `qUnit` `detailUnit` `preset` `choose` | T5。两端按设备共用 W／kW 草稿，保留精确 SI 候选。三档预设仅供演示 | 命令写草稿另审。40 kW ⇄ 40000 W 无修订，验 0 W、38 kW、空值、`1e-`、非有限数与单位往返。非法草稿保留原文，禁止应用 |
| 22 应用与还原 | `apply` `revert` | T5。共用规格事务。建模可还原单格、整组应用或放弃 | 还原当前设备整组草稿。快改与详情共用校验，多项修改显式确认。同值不造历史，失败不部分提交。验定温切换、清规格和可选出口压力 |
| 23 撤销和重做 | `undo` `redo` | T5、T6。egui 联合回放文档和计划。Tauri 可撤销，v5/v6 可重做 | 验仅改计划、仅改文档、两者联动、分支截断和草稿离开保护。撤销回同值也要拒绝旧任务。输入框文本撤销不回放工程 |
| 24 执行与恢复 | `run` `pause` `stop` | T6。共用预检、调度与接收。两端均验暂停、取消与恢复，Tauri 取消用受控实窗 | 自动、查阅、暂停分别处理。取消先撤接收权，再等后台回收。恢复只取最新已应用输入。当前已有有效结果时不把恢复伪装成强制重算，另审手动重试 |
| 25 其他设备规格 | — | T5。两端有[完整进料](../devlogs/2026-12/workbench-03-feed.md)。Tauri 建模已验[单元规格](../devlogs/2026-12/workbench-03-m06.md)，旧件阀与闪蒸只读 | Feed 与出口共用温压、流量、归一组成整组应用。Valve 展示继承或指定压力。Flash 区分绝热和定温定压，压力缺项回字段，定温缺值不降级 |

### 数据表与结果审阅

| 任务 | 稿内键 | 现有依据与差异 | 接线决定与补验 |
| --- | --- | --- | --- |
| 26 打开、展开、回图 | `table` `wide` `closetable` | T7。两端按结果和流股身份[回图与返回](#07-表格选择回图与返回原处)，只读复算页就地选行 | 验 R 开表、单击单元格选择复制、位号或双击行回图、Enter 查卡、返回原表、收表回按钮。只读页不得操作隐藏工作区 |
| 27 流股与组成 | `tab` | T7。两端有总体组成与分相。Tauri 已按物料端口列来源去向，egui 表仍缺此列 | 补齐端口列和悬停摘要。按流股、相和组分 ID 对齐。缺焓与零值分开，零流、组分乱序和无结果保留可解释状态 |
| 28 显示单位 | `units` | T5、T7。两端 PR76 工况表固定 SI，Tauri 画布压力用 kPa。输入单位独立 | 表、卡、图层和对照共用显示单位。内部 K、Pa、mol/s，区分绝对温度和温差。切换显示不改输入、草稿单位或结果资格 |
| 29 同次双股对照 | `compare` `cmp0` `cmp1` | T7。通用页与 [Tauri PR76](studio-workbench-03-modeling.md#同次双流股对照)已接，egui PR76 未接 | 同次结果首选真实气液出口。已验改选、交换、缺相、端口变更、回图与失效 |
| 30 物料收支 | — | T7。两端有单元能量收支，未接工程边界物料表。稿中按样例下标汇总 | 从真实边界和相同结果汇总进出，含放空，排除内部回流。按未舍入值核算总量及各组分，核对与 CLI 一致。物料、能量分表 |
| 31 跨工况变化 | — | T6、T7。稿中取前一档样例。两端改参撤下旧值，跨工况基准另审 | 先审对照基准的来源、保留和可比条件。两次已接收且同对象、同口径才按原始 SI 求差。失败、撤销、换包或重开不得恢复旧资格。持久历史归[结果审阅](../topics/results-review-diagnostics.md) |

### 回图后再看详情

审计时用离线 Chromium 在 390、1280、1536 px 宽、900 px 高的窗口复查原稿。两条路径都从「摩尔组成」点 S-04 开始，回图时焦点都到了 S-04。

| 回图后的动作 | 精细稿实测 | 第一批验收 |
| --- | --- | --- |
| 直接点「返回流股表」 | 恢复「摩尔组成」，焦点回到 S-04 的位号按钮 | 保持现有行为，并检查滚动位置 |
| 按 Enter 看详情，再点卡片「流股表」 | 返回默认「流股表」，焦点落在标签而非原行。三种宽度一致 | 从表格进入的卡片提供明确的「返回原表」动作，按同一来源恢复。普通开表仍可使用默认页 |

稿内 `openCard` 会清除 `fromTable`，`showTable` 因此重置页签。原稿还允许单击普通行直接回图，正式实现按[决策 07](#07-表格选择回图与返回原处)分开处理选取和定位。

### 非按钮交互

- **选择与打开。** 单击选择，已有卡片时可跟随切换。双击或 Enter 开卡，负荷标记和产品图符单击直达。空白单击收起，双击打开设备库。悬停只读工具提示与当前读数，拖动和连线时收起。出口可点选或拖放，右键或 Esc 取消。中断指针捕获不得留下半条线或半次移动。
- **键盘。** 稿内 V/H/C/T 切工具，A/B/R 分别调设备、浏览器和表格，F、0、+、− 与 ? 控制视图和帮助。⌘ 或 Ctrl 配合 K、S、Z、Shift+Z 分别对应命令、保存、撤销和重做。正式按平台注册表核对冲突与可用性。输入法组字、文本框、模态确认优先，不截走字符或误触画布。
- **焦点。** ↑↓ 选建议，Enter 接受，空输入打开助手。← →、Home、End 在卡片标签间移动。原稿 Esc 会直接关闭详情，正式实现先按[决策 03](#03-提交取消与草稿)处理输入。其余浮层逐级退出。窗口缩放后重算可用区域，保留标题、标签、操作栏与正文滚动。

## 状态与结果归属

**先判工程模式，再取该模式的结果。** 正式选择、计算输入、当前任务、视图位置分开保存。检查器、画布和表格不能各算一次「是否收敛」。

| 路径 | 运行与读数来源 | 不允许的混用 |
| --- | --- | --- |
| 无回路 PR76 编辑 | [共享编辑会话](../../apps/radishflow-studio/src/pr76_edit_session/mod.rs)冻结输入，经 `execute_snapshot` 和 [FlowRunAcceptance](../../crates/rf-app/src/flow_run.rs) 接收。读 `session.state().result`，选行用 `selected` | `blocked_command` 会拦截 `run_panel.run_manual`、`run_panel.set_active` 和 `run_panel.resume_workspace`。禁用原因在菜单、快捷键与执行处保持一致 |
| 磁盘 PR76 只读，含回流 | [Pr76ReviewSession](../../apps/radishflow-studio/src/pr76_review.rs) 单独核对文件、包与运行，显式执行。只读走 `results::render`，编辑区独立处理回图，共用流股取值、分相和衡算绘制 | 不回填隐藏工作区，不把只读运行与取消的验收计入编辑区 |
| 通用流程和独立任务 | [通用查询](../../crates/rf-ui/src/result_query.rs)按 `FlowResultView::Current` 取值。独立物料与设备任务各有资格 | 不伪造通用快照来启用图层、比较、导出或物料收支。离线稿的 `last === model.q` 只适用于三档样例 |

[现有自动计算规则](studio-pr76-editing.md#自动计算与失效)同时跟踪查阅／自动／暂停、输入完备度、任务进度与结果资格。下表给出 03 各入口应共同遵守的行为。

| 条件或事件 | 允许操作、反馈与返回路径 | 验收要点 |
| --- | --- | --- |
| 新建空图、未选包、缺组分或端口 | 允许建图和保存，显示待补全，回物性页或端口 | 新建默认自动。无任务、无数值、不写失败历史 |
| 已选包失效、同路径替换或缺参数 | 暂停，撤下失效值，展示原始诊断、重新选择或复核 | 复验清单与载荷、指纹、时效、组分和能力。同名同版本不足以继续，修复后显式恢复 |
| 草稿未应用或非法 | 保留文本，定位到对象并允许还原。仍有效的已应用结果标清对应输入 | 写 40 kW 草稿时 35 kW 读数仍属已应用值。切页、保存和提示不得提交。待决编辑阻止新调度 |
| 已应用、撤销、重做或切换计划 | 撤下失效结果，清除依赖该结果的选行和返回目标，保留仍有效的画布对象定位。重新预检，缺 Flash 压力回字段 | 单改负荷即使文档修订不动，计划代次仍改变。补成 2 MPa 且其余齐全，自动模式只算一次 |
| 运行中继续改参 | 同时仅占一个流程任务位置。过时请求失去接收权，回收后再核对最新输入 | 重绘、保存和重复通知不多算。旧成功、旧失败都不覆盖新状态 |
| 暂停、取消中、已回收 | 停止调度，先撤销在途接收资格，再请求停止。回收前显示正在取消 | 空闲暂停保留仍有效的结果。暂停后先后应用 30、40 kW，仅恢复最后一档。进度取实际后台状态，不能靠计时器 |
| 求解失败 | 定位到有依据的设备或字段。例为进料 299 K 触发合成 Cp 温区错误，改回 330 K 再恢复 | 保留失败信息，不借用旧成功。修正后仍暂停，恢复成功才更新表格。EOS 声明范围另评 |
| 接收成功 | 核对会话、正式输入身份和修订、计划代次、包绑定代次及指纹、一次性运行 ID 和结果类型 | 只有本次有效结果可同时更新状态、表、图和卡。缺值显示原因，不填零。显示偏好不重算 |
| 切换、保存和重开 | 只保存有效正式输入。成功重开清历史，进入查阅。首次成功应用或显式恢复后再算 | 离开取消保留原会话。重开同路径也拒收旧回执。重新确认包本身不启动计算，旧固定卡和返回位置不可跨会话 |

## 基础交互阶段结论

2026-12-30，按 `4da31a46` 与本轮修复复核 31 项。**四组分无回路合成样例的基础交互阶段收口。** 代表任务从选包、定位 E-101、改负荷到核对气液组成、回图、返回原行，再到撤销、恢复和保存重开。沿用[双端七步](studio-workbench-03-comparison.md#2c-双端七步对照)和[重开证据](../devlogs/2026-12/2026-W53.md#2026-12-29-tauri-2-保存副本实窗验收)，本轮[实窗复验](../devlogs/2026-12/2026-W53.md#2026-12-30-工作台-03-基础交互收口)补齐卡片、复制与返回。

- **本轮必修已复验。** 17、19 重新按缩窗后的画布定位卡片。26 从平移工具回图恢复选择，快捷条可直接返回。草稿不误交，旧结果不回填。
- **[跨面板键盘与焦点](../devlogs/2026-12/workbench-03-keys.md)。** 05–10、17 的代表路径已验。Feed 重名须选，Esc 从命令框回到搜索，帮助回发起入口。R 只聚焦有当前读数的流股。回图后有来源时按 R 恢复原表。专注退出回原控件，关闭确认跳过禁用项。草稿保留，导航不重算。保留 egui 建图基线。
- **另审。** 14 标注与复制、31 跨工况基准，以及新增宿主命令、工程格式、回流编辑和迁移。未验真人体验、跨平台和真实物性。

## 实施顺序

按[软件主线四步](../radishflow-mvp-roadmap.md#软件主线的开发顺序)安排。新增范围按任务评审。编号对应上表。

| 顺序 | 范围与交付 | 退出依据 |
| --- | --- | --- |
| 1　改参与回图 | 09、15、19、21–24、26–28。功率单位、提交与取消、[计算主按钮](#04-计算状态与主按钮)、[结果失效与恢复](#05-结果失效与恢复)、[设备与关注结果](#06-设备结果与关注结果)、[表格回图](#07-表格选择回图与返回原处)和[选择与开卡](#01-选择与开卡)已离屏串验 | [实窗串验](studio-pr76-editing.md#工作台-03-首批实窗串验)已验改参、结果失效与两条返回路径。拒绝通用运行旁路、隐式整组提交和旧值回填 |
| 2　补齐正常与失败路径 | 01–04、09、11–13、16、25。离屏已验[保存重试](studio-pr76-editing.md#工作台-03-第二批-02-暂存与重开)、[续建与首次计算](studio-pr76-editing.md#工作台-03-半图续建与首次计算)、缺参修复、[取消与只读隔离](studio-pr76-editing.md#工作台-03-运行中取消与只读隔离) | 补齐只算一次，修复后显式恢复，拒收迟到回执。[macOS 实窗](studio-pr76-editing.md#工作台-03-原生实窗验收)已验空白建图、半图续建、取消和恢复，已对照 CLI v17 |
| 3　用同一工程评估客户端 | 已验共享会话、七步与两端采样。优先 Tauri 2，保留 egui 和采样 | 详细性能对比暂停。[样例重开](studio-workbench-03-comparison.md#保存副本重开)已验离屏和 macOS 实窗，[基础交互已收口](#基础交互阶段结论)，完整建模另验，迁移、回流编辑另审 |
| 4　按缺口扩展 | 补 05–08、10、17 的完整交互，依次做 18–20、27–30 的密度、单位、矩阵、同次比较和收支。31 先审可比性，14 先审存储与复制语义 | 逐项验收，换二元和四组分配套工程检查兼容性。批量编辑、导出、跨工况历史各按所属专题验证，不给首条路径增设前提 |

### 第一批可复查脚本

1. 以[四组分合成包与无回路工程](../reference/headless-cli-v17.md#复跑四组分合成样例)建立已接收的 35 kW 结果。核对五股物流。S-04、S-05 分别显示 4.8785、5.1215 mol/s。
2. 点 E-101 负荷标记，输入 40 kW，详情切 W 显示 40000。非编辑区按 Esc，焦点回「详细设置」。草稿仍在，读数标明对应 35 kW。切页时顶部不动。只改负荷，按 Enter 应用，旧读数同步撤下，自动模式只启动一次。
3. 成功后两股分别为 5.0713、4.9287 mol/s。核对 E-101 的 S-01／S-02 和关注区的 S-04／S-05。点「查看结果」不重算。从「摩尔组成」表选取、复制数值不会回图，点位号或双击行可定位 `s-vap`。按[两条返回路径](#回图后再看详情)检查页签、行、焦点、横纵滚动和展开程度，另从连接页定位 `u-flash`。用 `s-liq` 重复检查液相。
4. 移焦到文本框外，撤销回 35 kW，等新结果恢复首组读数。离屏另验迟到回执不能覆盖。以 35、40、撤销三份保存件核对 [CLI v17 对照测试](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/replay.rs)的端口、各相、分组分及能量收支。上述四位小数只用于显示核对，计算沿用原精度与断言。

**单独复验容易误操作的分支。** 每组从原工程副本开始，避免污染上面的三份保存件。

- 输入 `1e-` 再切单位，原文和单位不丢。以 38 kW 验证自由输入和全精度换算。输入法确认不触发提交。
- 详情修改出口压力，再从快改修改负荷。字段回车不应同时提交两项。分别检查 Esc 只取消当前字段、「还原」放弃整组、显式确认后一次撤销恢复两项。
- 暂停后应用 30、40 kW，只恢复最后一次。另验运行中取消、缺项定位、失败后修复再恢复。失效时表格保留位置但无旧读数，旧返回目标在结果失效、对象删除或换工程后均不可用。

### Tauri 2 对照边界

[第三批双端七步](studio-workbench-03-comparison.md#2c-双端七步对照)已核对五对保存件与受控取消。[建模 M01–M08](studio-workbench-03-modeling.md) 已验建案、布局、接线、选包、四类规格、合成工程计算恢复、历史分支与独立复算。任意工程另验。

| 职责 | 共用依据 | 已接入范围与缺口 |
| --- | --- | --- |
| Rust 与应用层 | [同一工程的运行职责](app-session-ownership.md#同一工程的运行职责)、文档事务、计划、接收资格、共享 PR76 执行入口 | [共享会话](studio-workbench-03-comparison.md#规格草稿与提交保护)已处理规格、单位、提交、调度与包复核。[接入已审](studio-workbench-03-comparison.md#tauri-2-接入评审) |
| 桌面宿主 | [案例库](../topics/case-library.md) | macOS 已验[内置选包](../devlogs/2026-12/workbench-03-package.md)、保存、分支、复刻、回库、恢复和[单版导出与预检](../devlogs/2026-12/workbench-03-export.md)及[导入复刻](../devlogs/2026-12/workbench-03-import.md) |
| 呈现 | 紧凑布局、按需展开 | 已验拖动、滚轮、拼音和[跨面板回焦](../devlogs/2026-12/workbench-03-keys.md)及[进料组成粘贴](../devlogs/2026-12/workbench-03-paste.md)。全局键盘、读屏与失焦恢复待验 |

[首轮校准](studio-workbench-03-comparison.md#接下来的事项)已结束。[重开实窗](../devlogs/2026-12/2026-W53.md#2026-12-29-tauri-2-保存副本实窗验收)已验退出后从保存件创建新会话。页面重载只重连原会话。54 对象的 HTML 回放仅验布局。

### 同期专题

- [设计规格](../topics/modeling/design-specifications.md)沿用 02 与 QS3 稿。DS0 核对 35 mol% 候选、45 mol% 的 `TargetNotBracketed`、取消与旧候选拒绝。正向计划只结束草稿，组成计划另移除目标与释放。采纳只改 α，另作正向复算。DS1-K 已验本机建模 PR76 加热器反算。
- [D3](../thermo/pr76-evidence.md#eos-温压声明复核) 独立核对许可、参数、EOS 适用域和实测精度。合成收敛不能证明物理适用性。AF1 与回流编辑继续按[主路径](../topics/studio-main-workflow.md)跟踪，均不改变无回路对照顺序。

## 代码与验证依据

T1–T7 是 egui 与共享层的实现和测试依据。Tauri 2 对照[样例限制](../../apps/radishflow-studio/src/pr76_workbench/files/saved.rs)、[命令](../../experiments/radishflow-tauri/src/protocol.ts)、[工具栏](../../experiments/radishflow-tauri/src/WorkbenchBars.tsx)、[属性卡](../../experiments/radishflow-tauri/src/ObjectCard.tsx)、[流股表](../../experiments/radishflow-tauri/src/StreamTable.tsx)与[实窗步骤](../../experiments/radishflow-tauri/README.md#工作台-03-属性卡与底表)。

| 组 | 实现入口 | 代表性测试与已核范围 |
| --- | --- | --- |
| T1 工程 | [编辑装载](../../apps/radishflow-studio/src/document_lifecycle_driver/pr76_edit.rs)、[保存](../../apps/radishflow-studio/src/studio_gui_shell/project_save.rs)、[离开保护](../../apps/radishflow-studio/src/studio_gui_shell/input_departure.rs) | [空图、半图与只读分流](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_authoring.rs)、[覆盖确认](../../apps/radishflow-studio/src/studio_gui_shell/tests/save_as.rs)、[关闭与重试](../../apps/radishflow-studio/src/studio_gui_shell/tests/project_close.rs) |
| T2 物性 | [候选](../../apps/radishflow-studio/src/flow_actions/pr76_basis.rs)、[本机确认](../../apps/radishflow-studio/src/studio_gui_shell/pr76_basis.rs) | [选包与恢复](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_basis_ui.rs)、[CLI 缺参与工程快照](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/examples.rs) |
| T3 导航 | [命令表](../../apps/radishflow-studio/src/studio_gui_command_registry/mod.rs)、[键盘](../../apps/radishflow-studio/src/studio_gui_shell/keyboard.rs)、[问题定位](../../apps/radishflow-studio/src/studio_gui_shell/modeling_problems/mod.rs) | [过滤、定位与禁用](../../apps/radishflow-studio/src/studio_gui_shell/tests/command_palette.rs)、[键盘事件](../../apps/radishflow-studio/src/studio_gui_shell/tests/keyboard_events.rs) |
| T4 建图 | [编辑限制](../../apps/radishflow-studio/src/studio_gui_shell/pr76_authoring.rs)、[动作预检](../../apps/radishflow-studio/src/flow_actions/mod.rs)、[画布](../../apps/radishflow-studio/src/studio_gui_shell/panels/canvas.rs) | [重连拒绝](../../apps/radishflow-studio/src/flow_actions/tests/reconnect.rs)、[移动与布局](../../apps/radishflow-studio/src/studio_gui_shell/tests/canvas.rs)、[删除确认](../../apps/radishflow-studio/src/studio_gui_shell/tests/unit_deletion.rs) |
| T5 规格 | [对象草稿](../../apps/radishflow-studio/src/pr76_edit_session/specs/form.rs)、[W／kW 输入](../../apps/radishflow-studio/src/pr76_edit_session/specs/field.rs)、[联合回放](../../crates/rf-ui/src/state/pr76_edit.rs) | [进料、负荷与定温切换](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui.rs)、[三份保存件对照](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/replay.rs) |
| T6 运行 | [分派](../../apps/radishflow-studio/src/studio_gui_shell/command_dispatch.rs)、[预检](../../apps/radishflow-studio/src/pr76_edit_session/preflight.rs)、[调度](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto.rs) | [暂停、同值撤销与迟到回执](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/tests.rs)、[压力、缺参、Cp 与图层限制](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/tests/ui.rs) |
| T7 读数 | [编辑结果](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/panel.rs)、[共用表](../../apps/radishflow-studio/src/studio_gui_shell/project_read_only/pr76/results.rs)、[通用图层](../../apps/radishflow-studio/src/studio_gui_shell/canvas_stream_layer.rs) | [只读会话](../../apps/radishflow-studio/src/studio_gui_shell/project_read_only/pr76/tests.rs)、[通用双股比较](../../apps/radishflow-studio/src/studio_gui_shell/tests/result_review/comparison.rs)、[独立物料任务](../../crates/rf-ui/src/material_balance/tests.rs) |

本轮从仓库根目录用 `cargo test --locked --offline` 分目标定向运行，共 449 项通过。下表按目标合并互不重叠的筛选组。Studio 指 `radishflow-studio`，壳内模块名前缀为 `studio_gui_shell::`。

| 目标 | 本次范围 | 通过 |
| --- | --- | ---: |
| `-p rf-app --test integration` | 文档、输入、计划、回执与查询 | 41 |
| `-p rf-ui --lib` | 单元删除、画布、恢复、独立物料 | 50 |
| Studio `--lib` | 命令表、快捷键、PR76 计划和只读会话、重连、QS1、宿主交互 | 75 |
| Studio `--bin radishflow-studio` | PR76 自动计算、物性、规格与只读，工程生命周期、画布、图层、键盘、建模问题与建议、结果、单位和离开保护 | 270 |
| Studio `--test headless_cli` | `v17::quaternary::examples::` 与 `v17::quaternary::review::` | 13 |

另用 Playwright 离屏复查[精细稿](designs/reviews/2026-12-26-studio-workbench-03-detail/README.md#数据和验证范围)。18 种窗口尺寸下两处产品图符共打开 36 次，另核对流股角色、删除与撤销、原坐标切页 35 次及改参等 27 项断言。上述检查通过，[经过详情再回表](#回图后再看详情)仍有差异。

[编辑区实窗](studio-pr76-editing.md#macos-编辑区实窗验收)与[状态复验](studio-pr76-editing.md#状态与草稿显示复验)沿用各自基线。初审未验真人体验、跨平台、真实物性或 Tauri 2。

<details>
<summary>复跑本轮 Rust 定向测试</summary>

在仓库根目录、依赖已缓存的环境下运行。此基线按下列命令顺序分别通过 165、105、50、35、41、40、6、7 项。后续模块改名时检查实际命中的用例。重连选择器的交互用例位于 `tests::canvas::stream_connections`。

```sh
cargo test --locked --offline -p radishflow-studio --bin radishflow-studio -- \
  studio_gui_shell::pr76_auto:: \
  studio_gui_shell::tests::pr76_ \
  studio_gui_shell::tests::command_palette:: \
  studio_gui_shell::tests::keyboard_events:: \
  studio_gui_shell::tests::project_lifecycle:: \
  studio_gui_shell::tests::save_as:: \
  studio_gui_shell::tests::project_close:: \
  studio_gui_shell::tests::canvas:: \
  studio_gui_shell::tests::reconnect_picker:: \
  studio_gui_shell::tests::unit_deletion:: \
  studio_gui_shell::tests::result_review:: \
  studio_gui_shell::tests::view_units::

cargo test --locked --offline -p radishflow-studio --bin radishflow-studio -- \
  studio_gui_shell::project_read_only::pr76:: \
  studio_gui_shell::pr76_basis:: \
  studio_gui_shell::pr76_specs:: \
  studio_gui_shell::canvas_stream_layer:: \
  studio_gui_shell::tests::canvas_navigation:: \
  studio_gui_shell::tests::modeling_problems:: \
  studio_gui_shell::tests::modeling_recommendations:: \
  studio_gui_shell::tests::input_departure:: \
  studio_gui_shell::tests::material_balance:: \
  studio_gui_shell::tests::basic::bottom_results_table

cargo test --locked --offline -p rf-ui --lib -- \
  tests::unit_deletion:: \
  tests::canvas:: \
  tests::recovery:: \
  material_balance::tests::

cargo test --locked --offline -p radishflow-studio --lib -- \
  flow_actions::tests::reconnect:: \
  flow_actions::qs1_tests:: \
  studio_gui_host::interaction_tests::

cargo test --locked --offline -p rf-app --test integration

cargo test --locked --offline -p radishflow-studio --lib -- \
  studio_gui_command_registry:: \
  studio_gui_shortcut_router:: \
  document_lifecycle_driver::flow_plan::tests::pr76 \
  pr76_review::

cargo test --locked --offline -p radishflow-studio --test headless_cli -- \
  v17::quaternary::examples::

cargo test --locked --offline -p radishflow-studio --test headless_cli -- \
  v17::quaternary::review::
```

</details>
