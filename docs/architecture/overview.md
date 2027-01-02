---
maintenance: living
---

# Architecture Overview

更新时间：2027-01-02

## 用途

用途：说明仓库实际分层、稳定边界、已实现能力与尚未落地的目标边界。
读者：需要定位模块职责、追踪依赖或判断架构现状的维护者。
不包含：逐日开发流水、命令级验证记录、完整接口设计和产品排期。

本文区分架构目标与已有实现，后续开发按稳定分层逐步补齐差异。当前迭代优先级见 [当前状态](../status/current.md)。

[本机案例库](../topics/case-library.md)纳入长期基础架构。案例清单在工程格式之外管理工作副本、版本树、复刻来源与兼容检查。工程保留内部对象身份，切换案例重新建立会话和本机依赖确认。工作台 03 已用四组分模板接入[列表与工作副本](../topics/case-library.md#首版落盘与授权)、[版本分支](../topics/case-library.md#案例内的历史分支)、[本机复刻](../topics/case-library.md#从指定版本复刻独立案例)和[写入中断恢复](../topics/case-library.md#写入中断与恢复)。按正式清单重建列表，隔离未引用的写入残留。v4 工程契约保持不变。

**离线交付。** [单版本契约 v1](../reference/case-delivery-v1.md)的导出、独立预检与导入已接入 macOS 工作台 03，限内置四组分合成模板。一个 `*.rfcase.json` 只携带指定冻结版本的原始正文、依赖声明和获准来源。原生宿主掌握选择器与一次性确认。[共享工作台](../../apps/radishflow-studio/src/pr76_workbench/files/library/format.rs)核对交付格式、v4 工程、能力与实际内置资源。独立预检只返回报告，不写案例库。[导入](../topics/case-library.md#接收与写入隔离)确认后复刻为独立 V0，确认本机包后手动恢复计算。求解器不读取交付件。[完整案例](../topics/case-library.md#完整案例导出规划)另行规划全树和工作副本的交接。

长期定位已扩展为覆盖稳态、动态、瞬态与多种求解策略的流程模拟平台。组分、物性分析、画布、单元 / 反应、运行、算法、报告和统一 API 的职责与扩展契约见 [模拟平台长期规划](simulation-platform.md)。本文继续如实记录现有实现，不以目标能力替换当前 crate 职责；近期按基础功能闭环逐步改善依赖与状态边界。

## 系统组成与实际状态

| 部分 | 已有实现 | 能力边界 |
| --- | --- | --- |
| Rust Core | 对象模型、演示物性、单气相显热、PR76 EOS 与 TP / PH / 泡露点、图校验、顺序模块及有限回流 / 联立模块 / 物料 EO、混合 DAG、单撕裂跨块回流与两区串联回流 | QS1—QS3 限定固定温压 Feed / Mixer / Splitter；QS4 组合 Local 与正向物料 EO，数值验证限于专题定义的案例和适用域 |
| Rust Studio | `eframe/egui` 桌面壳、草稿与命令、运行控制、结果审阅、项目生命周期 | 已接入 [rf-app 文档提交、撤销重做和流程回执](app-session-ownership.md#文档历史回放)。[纯 CLI 构建](../reference/headless-cli.md#构建与启动)可关闭桌面依赖。egui 支持[无回路 PR76 建图、选包、组分配置、进料与加热器改参、联合撤销、保存与自动计算](../topics/studio-main-workflow.md#可编辑工程实施与验收)，已保存的 PR76 计划也可从只读页执行。[Tauri 2 优先候选](studio-ui-topic-plan.md#桌面设计与原型顺序)独立构建，复用共享会话。已验合成工程建模、版本复算与[结果审阅](studio-workbench-03-modeling.md#步骤-4-功能缺口与验收安排) |
| .NET 10 CAPE-OPEN Bridge | C ABI 调用、PMC、注册工具、contract / smoke 与 SampleHost | 自有 Unit Operation PMC；PME 兼容结论限于已记录的宿主和场景；`.NET 10` 专职保留给 CAPE-OPEN / COM 适配 |
| 外部 Control Plane | 本仓库已有客户端 DTO、HTTP transport、缓存与租约编排 | 2026-12-14 确认服务端改用 Go 开发并落位于 `../Private/RadishFlowCommercial/`，参考 `Radish` 的仓储、服务、API 分层（尚未开工）；客户端测试不代表 OIDC、部署和真实授权闭环已完成 |

已有小流程覆盖 `Feed -> Flash Drum`、`Feed -> Heater/Cooler/Valve -> Flash Drum`、`Feed + Feed -> Mixer -> Flash Drum`。用户路径和验收证据见 [Studio 主路径](../topics/studio-main-workflow.md) 与 [MVP β 验收记录](../mvp/beta-acceptance-checklist.md)。

[Q8 闪蒸后混合](../topics/unitops/mixer.md#闪蒸后混合)也走无回路顺序求解。Flash Drum 的液、汽出口分别接入同一个 Mixer，排序只计一个上游单元依赖。执行时按入口绑定读取两股实际产物，即使一股流量为零也保留该股。自环和单元间循环仍由无回路入口拒绝。

## 用户入口与计算关系

用户通过 Studio 或 CLI 提交操作；应用编排负责命令、工程修订、运行和存储，工程模型描述单元与流股，流程求解器负责依赖和执行，单元调用热力学服务。单位、错误、诊断和存储是横向能力，不必组成只能逐层向下调用的阶梯。账户 / 授权控制能力访问，不拥有物流或设备方程。

```mermaid
flowchart TD
    User[用户] --> UI[现行 Studio · egui]
    UI --> App[共享命令与应用编排]
    CLI["radishflow-studio --headless"] --> App
    Script[脚本与批处理] -.-> RFCLI[规划 · 独立 rf-cli]
    RFCLI -.-> App
    UI -.->|规划 · ACP 会话| Agent[外部 Agent · 如 RadishFlow Copilot]
    Agent -.->|Copilot 独立实验 · 指定保存件| CLI
    Agent -.->|独立授权| MCP[规划 · MCP 工具服务]
    MCP -.-> App
    App --> Doc[文档与历史、运行接收、结果资格、对象与变量查询、规格会话 rf-app]
    Doc --> Model[工程对象 rf-model]
    App --> Store[存储 rf-store]
    App --> Solver[流程求解 rf-solver]
    App --> Tasks[Studio · QS3 与 PR76 反算任务]
    Tasks --> Checks[任务与策略兼容性检查]
    Methods[求解策略与数值选项] --> Checks
    Checks -->|QS3 物料 EO| Solver
    Checks -->|PR76 隔离试算| PR
    Tasks -->|气量残差与负荷区间| Bounded[rf-solver · 有界标量搜索]
    Model --> Solver
    Solver --> Graph[连接校验 rf-flowsheet]
    Solver --> Unit[单元计算 rf-unitops]
    CLI -->|v17| PR[Studio · PR76 计划转换与受控执行]
    UI -->|无回路 PR76 设备输入与本机包确认| Edit[Studio 共享会话 · 规格草稿与单位]
    Edit -->|检查草稿和原检查点后整组应用| Joint[rf-ui 文档与计划联合撤销]
    Joint -->|文档变更| Doc
    Joint -->|保存正式输入与计划| Store
    Joint -->|无回路正式输入| Auto[Studio 共享编辑会话 · 预检、调度与接收]
    User --> Web[独立原型 · React + TypeScript 工作台]
    Web -->|invoke| Tauri[优先候选 · Tauri 2 单窗口与文件授权]
    Web <-->|按对象与端口定位| StreamNav[视图内变量浏览、流股表与流程图]
    StreamNav -->|同次结果与真实物料端口| Compare[双股对照与回图返回]
    Input[视图内预编辑与回车保护] -->|确认组字只更新草稿| Web
    Tauri -->|Channel 快照与增量| Web
    Tauri -->|串行调用| Workbench[Studio 2A 共享命令与生命周期]
    Workbench -->|本机建模资格、出口温度或下游气量| Tasks
    Workbench -->|规格与物性包确认| Edit
    Workbench -->|确认采纳后仅写加热器计划负荷| Joint
    Workbench -->|按采纳后的正式计划显式复算| Auto
    Workbench -->|按运行 ID 撤销接收资格、回收与发布| Auto
    Workbench -->|旧样例副本| Store
    Workbench -->|保存、建版、分支和本机复刻| Library[本机案例库 · 工作副本和冻结快照]
    Library -->|工程正文 v4| Store
    Library -->|只读指定快照| Delivery[单版本交付 v1 · 导出与独立预检]
    Tauri -->|原生选址或选件| Delivery
    Delivery -->|报告与发布回执| Workbench
    Delivery -->|确认导入为独立 V0| Library
    Auto --> PR
    Auto -->|运行接收| Doc
    UI -->|PR76 只读页| Review[Studio 只读会话 API]
    Review --> PR
    BaseLib[规划 · D3 四种轻烃基础库] -.->|公开包与真实工程| PR
    Review -->|运行接收| Doc
    PR --> Solver
    Unit --> Flash[rf-flash · 演示 TP 及 PR76 TP / PH / 泡露点与两相 TPD]
    Unit --> Thermo[物性 rf-thermo]
    Flash --> Thermo
    Flash -.-> Study[研究 · 多相扩展与独立验证]
    Solver --> Results[结果快照与诊断]
    Results --> UI
    PME[外部 PME] --> Bridge[.NET CAPE-OPEN 适配]
    Bridge --> FFI[rf-ffi C ABI]
    FFI --> Solver
```

实线表示现有主要调用及数据关系，各入口只消费已支持的计划。[无回路编辑](studio-pr76-editing.md#命令与事务)可保存未完成工程，包路径和指纹留在本机。CLI v17 与 egui 只读页各自提供包文件，使用已保存的 PR76 v4 计划，计算结果不写入工程。编辑区的[自动计算](studio-pr76-editing.md#自动计算与失效)使用已应用的输入和本机确认的包，无须先保存。固定 K 的相分率与 PR76 两相稳定性分别已有实现，虚线为规划交付或后续研究。见[交互架构图](architecture-map.html)与[闪蒸规划](../thermo/mvp-model.md#自适应闪蒸规划)。

[RadishFlow Copilot](../topics/engineering/radishflow-copilot.md#go-运行时与数据流) 选用 Go 开发独立运行时，负责模型通信、任务编排和证据记录。独立实验先通过 Studio 无界面接口复算保存件。后续[工具与会话](../topics/command-line-and-automation.md#共享工程操作)分别接入，在工作台查询当前工程时必须绑定 Studio 会话。Copilot、独立 `rf-cli` 与私有控制面均不进入本机离线计算的必需依赖。

[Studio 多专业工作区](studio-workspace.md)沿用单文档工作区。多个视图共享已应用的工程输入，各自保留位置与焦点。应用层核对[对象与关系](plant-relationships.md#从选中到返回)及计算依据，Studio 管理选区、固定查看和导航，Copilot 记录[调查目标与证据](copilot-context.md#一次调查由谁负责)。查看其他视图不改变调查对象，恢复任务时重新核对副本、版本和权限。

`rf-app` 负责文档与历史、[正式输入事务](app-session-ownership.md#文档提交边界)、编辑版本、流股与单元输入校验、运行接收判断、求解状态转换、[流程结果资格](app-session-ownership.md#流程结果资格查询)和[结果动作重验](../reference/solve-snapshot-results.md#结果动作重验)，并负责[流程对象、单元与流股变量查询及规格检查会话](#变量与规格查询迁移评审)。`rf-ui` 与 Studio 保管具体求解载荷，协调输入保护、界面刷新和任务执行。现有 FFI 只开放部分能力。画布图元、工程中的 `UnitNode`、执行 `UnitOperation` 的计算对象分别承担呈现、持久配置和计算职责。

## Rust 模块职责

| 模块 | 实际职责 | 说明 |
| --- | --- | --- |
| `rf-types` | ID、相标签、错误与诊断上下文、相区容差及量 / 单位目录与转换 | 单位基础无 UI、IO 或 COM 语义；规范 SI 不变 |
| `rf-model` | 组分、流股、单元、端口、flowsheet 及工程基础 / 来源、独立设备任务、有限工况矩阵与固定几何采纳证据 | 不负责求解调度；工程结构解析不证明方法有效性 |
| `rf-thermo` | Antoine、理想 K 值、常热容相焓、泡露点估算、物性 provider，以及 `pr76` 参数契约、[EOS 温压声明检查](../thermo/pr76-domain-review.md)、立方 EOS、残余焓与分段多项式/NASA9 理想气体 Cp 模型 | 只接收已解析数值数据，不依赖 store |
| `rf-property-package` | 包发现、资源资格、stored 转换、冻结数据、本地服务装配（v1 演示包与 PR76 v2 本地上下文）和来源描述 | Studio / CLI / FFI 共享；不拥有应用选包 / 授权与结果发布 |
| `rf-flash` | TP Flash、固定 K 的 Rachford–Rice 可信括区、相分率与相组成，以及 `pr76` 组成相关 TP / PH / 泡露点与 Michelsen TPD 稳定性分析 | 分别保留汽、液分率并报告退化与数值不确定。[数值边界](../thermo/mvp-model.md#固定-k-tp-求解与返回约定) |
| `rf-unitops` | 七类内建单元 / 工厂（含演示路径、单相显热路径与 PR76 守恒单元路径）、规格规则、组分衡算 / 响应 / 方程能力，以及独立设备计算 | 各模型分别声明支持的能力；演示路径的 Mixer、Valve 和焓模型仍保留简化假设 |
| `rf-flowsheet` | 端口、流股引用、一源一汇校验及文档侧有来源的入口压力上下文 | 终端产品流可没有 sink；不借用未运行模板伪造压力依据 |
| `rf-solver` | 稳态计划、共享执行分派与[有界标量搜索](../../crates/rf-solver/src/bounded.rs)。QS0 独立物料任务，QS1 分块回流，QS2 仿射联立，QS3 物料 EO，QS4 混合 DAG 及固定温压单撕裂与两区串联回流，单气相显热无回路/回流，以及 PR76 无回路、单撕裂回流与 `pr76_execution` 共享入口 | 按显式计划执行并验收各方法的适用域 |
| `rf-store` | 项目 v1—v4（含 `radishflow.pr76-steady-state` 能力）、sidecar、偏好、授权缓存、v1 与 PR76 v2 物性包载荷及设备 / 正式流程计划编解码 | 按消费者声明识别能力，可读外层的未知必需能力触发整份只读，外层超出范围可直接拒绝。工程与 CLI 独立版本化，见 [存储专题](../topics/project-lifecycle-storage.md) |
| `rf-ffi` | engine 句柄、JSON 输入输出、错误映射与字符串释放 | 对外只暴露窄 C ABI，不向内核引入 COM |
| [`rf-app`](../../crates/rf-app/src/lib.rs) | 工程文档、提交与修订、[文档命令历史、游标与回放](../../crates/rf-app/src/command_history.rs)、[流程运行身份、计划代次和一次性接收](../../crates/rf-app/src/flow_run.rs)、[流股校验与求解会话](app-session-ownership.md#流股校验与求解会话)、[单元规格与继承值校验](app-session-ownership.md#单元规格与继承值校验)、[结果查询及动作守卫](../reference/solve-snapshot-results.md#无界面资格判定)、[对象与变量查询、规格检查会话](#变量与规格查询迁移评审) | 只直接依赖 `rf-model`。文件解码留在 `rf-store`，冻结计划、任务调度与结果发布留在调用层 |
| `rf-ui` | AppState、文档命令分派、草稿、共享输入事务、[离开检查点](app-session-ownership.md#第三批实施边界)、工程查询、来源与结果呈现 | 只读消费求解结果，不另算热力学 |
| `rf-canvas` | 当前只有占位函数 | 尚未成为实际独立画布实现 |
| `apps/radishflow-studio` | 应用组合、受控动作、CLI 消费者、GUI 渲染与平台 IO | 当前画布代码位于 Studio，而非 `rf-canvas` |
| `tests/rust-integration` | 示例流程与 Studio / solver 的跨层回归 | 结果传递一致性与独立数值准确性是不同验证目标 |
| `xtask` | 仓库治理、文本门禁和 Rust 基线检查 | `.sh` / `.ps1` 是平台包装入口 |

典型计算调用方向为 `Studio／CLI／rf-ffi -> rf-solver -> rf-unitops -> rf-flash / rf-thermo`。`rf-flowsheet` 提供连接校验，`rf-model / rf-types` 提供领域数据。

Studio 后台与通用 CLI 计划经应用桥接调用 `rf-solver::execution::execute_flow`。`rf-ffi` 在旧工程校验和选包后调用同一入口。CLI v17 和 [Studio 只读会话](app-session-ownership.md#只读会话与结果有效期)经[共享入口](../../apps/radishflow-studio/src/solver_bridge/pr76.rs)调用 [`execute_pr76_flow_plan_controlled`](../../crates/rf-solver/src/pr76_execution.rs)。输入冻结、物性加载、任务调度及结果接收的归属见[共享稳态执行契约](../topics/modeling/solver-strategies-and-assembly.md#共享稳态执行契约)。

`rf-model::equipment` 拥有设备任务、输入与固定采纳证据。`rf-unitops::separator_sizing` 复用来源绑定并返回只读候选。`rf-ui::engineering` 管理独立分离器的正式事务、历史与结果资格，`editor` 管理草稿和影响确认。Studio 设备页消费同一应用状态，通过 `rf-store::project_v3` 保存正式输入。独立分离器可直接检查、计算和导出，C1 固定采纳及其证据已各自接通。 [分离器专题](../topics/equipment/separator-sizing-and-rating.md)

`rf-unitops::heat_exchanger` 负责双侧热工、初步面积及同心套管校核。CLI v13 和 Studio 只读复核使用 `rf-ui::engineering::concentric_tube` 计算已保存的独立工况。Rust 应用层的 `H3FlowReview` 对同一份 v4 工程的 Current 流程快照核对两侧创建身份与物性资格，临时解析入口并复用该校核。CLI v14 复用该路径。Studio 支持已保存关联的复核、首次建立和更换；v4 保存正式流股引用，新会话须显式重跑并复核。 [H3 流程关联](../topics/equipment/heat-exchanger-design-and-rating.md#h3-流程关联保存与重开)

AF4a 的 `rf-ui::project_query` 从单一工作区只读发现流程、设备、基础和来源，分别校验流程身份与设备 checkpoint。AF5a 保留两类结果载荷，Current 才提供数值；执行来源随已接收结果保留，不由当前选包补填。AF4b 已接通流程 / 设备正式动作及运行回执；AF4c 已通过独立 v3 协议覆盖查询、正式编辑 / 确认、同步计算和 C1 采纳，旧 CLI 适配保持。AF5b 的 `FlowResultReview` 将共享查询投影到 GUI，结果动作与输出以领域身份重验；设备历史独立折叠，计算表输出冻结执行来源。

Studio 的 `modeling_specifications` 提供只读 A1 报告与会话身份；`modeling_recommendations` 持有同一检查会话，负责候选、预览、忽略和正式接受，GUI 共用该状态。接受经 `rf-ui` 输入 / 连接事务写回，检查与推荐不自动求解、不持久化，也不新增 CLI 协议。共享规则在 UI、预检与 solver 各自阶段消费，保留既有外部失败分类。

多策略沿“同一工程 → 计算任务 → 能力 / 规格检查 → 问题装配 → 执行 → 有资格的结果”组织。QS0 为独立会话任务。QS1—QS4 与无回路方法共用正式 `FlowPlanConfiguration`、工程 v4、运行拥有者和结果守卫。QS4 的 M1（混合 DAG）、M2（固定温压单撕裂跨块回流）和 M3（固定温压两区串联回流）共用 `Mixed` 计划类型，各有独立的 v4 存储能力。Studio 可编辑、保存和运行三种计划，CLI 分别从 v7、v9、v15 接入。通用 EO、自动策略选择及更一般的跨块回路另审。 [多策略专题](../topics/modeling/solver-strategies-and-assembly.md) · [QS4](../topics/modeling/mixed-partition-execution.md) · [M3 工作台验收](../topics/modeling/mixed-serial-recycle.md#studio-工作台接入评审)

## 模型发现与装配现状

| 方向 | 当前实现 | 限制 |
| --- | --- | --- |
| 内建单元 | `rf-unitops::catalog` 静态描述与工厂统一原六类及 Splitter、规格和服务需求；solver 委托构造 | 七类内建模型，不扫描插件或加载第三方库 |
| 物性包 | `rf-property-package` 发现 manifest、按需装载指定包并冻结本地上下文 | 现有简化物性 / TP Flash 共用工厂；数据包不是通用可执行插件 |
| 物性绑定 | 流程保存一个 package ID，单次求解注入一套服务 | 尚无完整工段 / 单元多物性绑定 |
| 对外 CAPE-OPEN | 外部 PME 发现和调用自有 Unit Operation PMC | 与 RadishFlow 加载外部 PMC 的宿主方向不同，后者未实现 |

模型定义、工程实例、运行实例及目录 / 工厂的演进和验收见 [模型目录专题](../topics/modeling/model-catalog-and-runtime.md)。静态装配是当前合理起点，但 `UnitOperation` 的固定枚举和温压参数结构尚不是开放模型协议。

## 稳定边界与实现偏移

### Core 与持久化

目标边界仍是：热力学计算与 provider 接口不承担网络、授权流程或文件缓存编排；缓存布局和持久化属于 `rf-store`，应用层负责组合。

AF2b 已将 [CachedPropertyPackageProvider](../../crates/rf-property-package/src/provider.rs)、资格、DTO 转换与服务工厂迁入 `rf-property-package`；依赖方向为应用 / FFI → 包装配 → store + thermo + flash。`rf-thermo` 不再依赖 `rf-store`；运行只装载已选包，独立上下文拥有数据，后续求值不读磁盘或时钟。

包描述区分实现支持与数据缺口，来源证据保存规范化 payload 指纹和实现标识；不承担 entitlement、用户选包或后台任务身份。接口、兼容变化与验收见 [AF2b](../topics/property-basis-and-components.md#af2b-物性装配与运行上下文)。

### 文档、编辑与结果

- `rf-ui` 先在候选流程上校验输入，相同有效值跳过提交。普通命令与检查器共用 [`FlowsheetDocument::commit_command`](app-session-ownership.md#文档提交边界)，每次提交推进一次修订并记录前后快照。
- [撤销与重做](app-session-ownership.md#文档历史回放)由 `rf-app` 替换流程、推进修订并移动游标，不追加历史。会话事务在回放成功时撤销旧运行资格。工作区在回放前保护草稿，成功后刷新界面。
- [流程结果](../reference/solve-snapshot-results.md#方法载荷与共同入口)按方法保存无回路、分块、联立、EO、Mixed 或单气相显热回流的成功快照。失败另存诊断与来源。发布前检查回执，读取时按会话、输入、计划代次和方法重验资格。UI 和导出不重算相态或焓值，结果不写入工程。
- 项目使用 `*.rfproj.json`，布局使用 `<project>.rfstudio-layout.json`；授权缓存与 token 不进入项目文件。
- Studio 已内嵌 Inter / SourceHanSansSC 字体，不依赖固定的系统 CJK 字体名称。

`rf-app` 读取单元和流股数值，`rf-ui` 组织变量描述与写入，受控创建 / 连接 / 运行调用和本地 CLI 置于 Studio 应用层。CLI 复用现有事务与运行链路。关闭默认 `desktop` 特性后不编译原生壳。接口范围见 [无界面参考](../reference/headless-cli.md)。 AF4b 的 `Studio::flow_actions`、`rf-ui::EquipmentAction` 与 `Studio::run_actions` 分别承接流程编辑、设备输入 / 检查和计算回执；各自校验领域输入上下文，编辑不需要物性缓存。GUI 复用正式事务与草稿守卫，旧 CLI 适配保持。AF5b 的 `FlowResultReview` 将共享查询投影到 GUI，结果动作与输出以领域身份重验；设备历史独立折叠，计算表输出冻结执行来源。`headless::protocol` 使用专用严格 DTO 和同次原始字节指纹，影响确认在隔离副本准备并按摘要重放；独立设备运行入口不接收流程缓存，仍使用相同运行资格和结果模型。

Studio 的 `headless/` 由[协议分派](../../apps/radishflow-studio/src/headless/protocol/dispatch.rs)选择查询、执行与计划类型。v8 只开放查询。[工程读取](../../apps/radishflow-studio/src/headless/project/mod.rs)按协议限制能力，`flowsheet/` 处理流程编辑和求解计划，`recycle/` 处理已保存的回流方案，`equipment/` 负责设备编辑与校核，`results/` 提供公共结果及衡算诊断。协议号与工程文件版本分别维护。

U1 的公共单位定义与转换位于 `rf-types::units`；`rf-ui` 变量元数据引用量类型。U2 已接通项目呈现保存、个人默认、数值会话及首批控件 / 视图覆盖，剩余交互与验收见 [单位专题](../topics/units-and-quantity-system.md)；CLI 保持规范 SI 契约。

详细状态与交互契约见 [App Architecture](app-architecture.md)；字段与结果语义见 [结果参考](../reference/solve-snapshot-results.md)。

### 变量与规格查询迁移评审

[流程对象查询](../../crates/rf-app/src/flow_objects.rs)只读正式文档。先按 ID 枚举单元，再按 ID 枚举流股。对象名相同或两类 ID 文本相同时，仍按类型和 ID 查找。端口按声明顺序返回已绑定的流股，保留重复与悬空引用。已有流股返回空列表。[变量浏览器](../../crates/rf-ui/src/variable_browser/mod.rs)沿用原入口，将不存在的源对象映射为 `ObjectMissing`。见[枚举回归](../../crates/rf-app/tests/flow_objects.rs)和[端口回归](../../crates/rf-ui/src/variable_browser/tests.rs)。

[规格检查状态](../../crates/rf-app/src/specification_check.rs)管理文档会话、检查代次和状态。工作区接收时先核对本次请求身份，再按 `same_input` 核对打开会话、文档、修订、正式输入身份和计划代次。非本次回执直接丢弃，当前请求的输入已变才标为过期。接收完成即释放请求身份。报告身份、契约版本或工作区计划不符时进入失败态。刷新也核对正式输入，修订号相同的分支不能共用报告。仅撤销求解接收资格不触发重检。见[无界面回归](../../crates/rf-app/tests/specification_check.rs)。

[Studio](../../apps/radishflow-studio/src/modeling_specifications/session.rs)仍核对选包组分，执行[检查规则](../../apps/radishflow-studio/src/modeling_specifications/checks.rs)，保管报告、问题和变化记录。失败保留旧依据，但不能发布为当前结论。[建议会话](../../apps/radishflow-studio/src/modeling_recommendations/session.rs)在输入分叉时撤销旧预览和忽略标记。见[接收回归](../../apps/radishflow-studio/src/modeling_specifications/session_tests.rs)和[建议回归](../../apps/radishflow-studio/src/modeling_recommendations/tests/lifecycle.rs)。

[流股变量查询](../../crates/rf-app/src/stream_query.rs)读取正式文档和经过资格判定的结果。温度、压力、摩尔流量及组成均使用 SI 数值。绑定到非 Feed 单元出口的流股按模板标记，名称仍属文档输入。先按项目组分顺序列出摩尔分数，未指定的组分不补零，再保留流股已填写的其他组分。结果仅列项目的总体组成，分相组成按快照原序读取。

[工作区适配](../../crates/rf-ui/src/result_query.rs)借出快照中的流股和相字段。`StreamResults` 仅对当前结果提供数值。过期结果保留快照 ID、修订和序号，已存在的数值标为过期，缺失的相焓仍为缺失。失败或重开后不从历史补数。旧的独立文档与快照入口只检查修订，调用方仍须保证同一会话。[变量浏览器](../../crates/rf-ui/src/variable_browser/variables.rs)负责单位、约束、文案与写入入口。[工程字段列表](../../crates/rf-ui/src/project_query/fields.rs)直接复用整组变量，设备检查点和各方法求解载荷仍归调用侧。

[双进料回归](../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed.rs)用同一工程对照浏览器、工程批量与单字段查询和 CLI v4，分别核对草稿、正式提交、失败和冷重开。[历史重选](../../apps/radishflow-studio/src/studio_gui_shell/tests/modeling_problems/dual_feed/trace_return.rs)核对变量来源始终指向当前成功快照。[无界面回归](../../crates/rf-app/tests/result_query.rs)覆盖额外组分、同修订分支、过期与缺失。

[单元变量查询](../../crates/rf-app/src/unit_input.rs)按规格顺序读取正式 SI 参数。`UnitInputValue` 区分未指定、有效以及含原值与原因的无效输入。未指定的温压可以在[检查器](../../crates/rf-ui/src/state/unit_inspector.rs)显示继承值或编辑默认值，正式变量仍为空。分流比无默认值，零是有效输入。

[内置规则适配](../../crates/rf-ui/src/state/unit_inputs.rs)把同一份字段清单交给变量浏览器、参数动作与 [Studio 检查器](../../apps/radishflow-studio/src/studio_gui_host/core/unit_properties.rs)。浏览器读取一组单元变量时，只解析一次入口压力依据，用于校验与上限显示。缺少任一必要入口时不推断上限。提交仍须依当前文档重验。七类内置单元的标签、编辑与 CLI 投影留在调用侧。见[跨入口回归](../../apps/radishflow-studio/tests/headless_cli/unit_queries.rs)。

[稳定变量查询](../../crates/rf-app/src/variable_reference.rs)共用变量标识、物理量和可引用的字段范围。按文档、类型化对象和创建标识区分当前关注、已保存复制与已有引用读取。身份通过后，[宿主](../../crates/rf-ui/src/variable_browser/stable_reference.rs)再查对象是否实际提供字段。身份分配与保存、引用文本、剪贴板和 CLI 错误映射留在原入口。依赖及工程格式不变。

[两种双进料工程](../topics/variable-browser/stable-references.md#两种双进料工程的回归)分别验证三方共读与回流计划的能力保护。[关注清单与 CLI v8](../topics/variable-browser/stable-references.md#关注行与正式字段读取)分别在一次绘制和一次请求中复用同对象的标量，逐条检查身份。[普通目录](../topics/variable-browser/stable-references.md#普通目录的可见字段读取)按对象合并可见字段，保留组分、相态和编辑提交后的重新读取。[目录索引](../topics/variable-browser/stable-references.md#目录索引与显示切换)只读取字段元数据。显示单位与语言切换不重新枚举字段。[多流股目录](../topics/variable-browser/stable-references.md#多流股快照查找)先核对快照资格，再按需建立只在本次遍历中使用的位置索引。

[CLI v3](../topics/variable-browser/stable-references.md#cli-v3-当前结果查询)复用同一查找方式，按文档顺序只读取流股结果字段。同一请求内，[运行回执复用](../topics/variable-browser/stable-references.md#cli-v3-运行回执复用)以当前资格和实际运行身份为准。[CLI v4](../topics/variable-browser/stable-references.md#cli-v4-请求内结果复用)只在计划与快照匹配时复用当前运行的无回路或分块成功结果。分块失败时，还须核对当前失败证据与报错步骤，才可复用[该次失败回执](../topics/variable-browser/stable-references.md#分块回流停供与恢复)。已完成块不单独发布。仅 [v4 `execute`](../topics/variable-browser/stable-references.md#cli-v4-编码与写出) 使用 64 KiB 编码缓冲，每条查询仍完整输出。独立 `query` 与其他计划协议未启用回执复用，旧版 `inspect` 继续返回输入和结果。

### Rust 与 CAPE-OPEN

Rust 不处理 COM、`IDispatch`、`VARIANT` 或 `SAFEARRAY`。互操作仅通过句柄、基础数值、UTF-8 和 JSON。`.NET` 负责 marshalling、ECape 异常、宿主生命周期与注册。

Bridge 包含 Interop、Adapter、UnitOp、Registration、ContractTests、SmokeTests 与 SampleHost。真实注册保持 dry-run / preflight / 显式执行门控。已有 DWSIM / COFE 验证不等于所有 PME 或任意线程调用均已受支持；native 句柄生命周期契约见 [适配层专题](../topics/capeopen-pmc-adapter.md)。官方接口和验证入口见 [CAPE-OPEN 边界](../capeopen/boundary.md) 与 [PME runbook](../capeopen/pme-validation.md)。

### 计算任务与求解策略

[计算任务](../topics/flowsheet-modeling-and-solve.md#计算任务与求解策略)表达用户要得到的结果。[求解策略](../topics/modeling/solver-strategies-and-assembly.md#工程任务与问题装配)决定怎样组织模块和方程。[共享预检](../topics/modeling/design-specifications.md#ds1-g-多模型任务与能力预检)统一草稿代次、输入快照与策略判断。[DS1](../topics/modeling/design-specifications.md#ds1-q-补充验收与收口审查)收口限三个合成场景。egui 用 QS3 按目标组成反求分流比。Tauri 2 本机建模按加热器出口温度或下游闪蒸气量反求加热负荷。

[气量任务](../../apps/radishflow-studio/src/design_specifications/heater/vapor/solve.rs)用隔离的 PR76 正向计算求残差。`rf-solver` 只接收有界标量问题，不持有工程或界面状态。有限取样不能证明全区间唯一性。[工作台调度](../../apps/radishflow-studio/src/pr76_workbench/design/scheduling.rs)让两类试算与正式运行共用一个后台名额。采纳只应用经确认的计划负荷，达标须由新的正式复算核对。保存件不携带候选和结论。宿主外按 [CLI v17](../reference/headless-cli-v17.md)独立复算。

### 外部控制面

目标采用 OIDC Authorization Code + PKCE、独立控制面与派生物性资产分发，本地求解热路径不改为远端 RPC。2026-12-14 确认控制面服务端改为 **Go** 实现，落位于 `../Private/RadishFlowCommercial/`，参考 `Radish` 的仓储、服务、API 分层模式；主仓保持零 Go 依赖，仅保留客户端 DTO、缓存与下载编排。已存在的客户端与缓存代码不表示服务端、身份安全存储集成或真实业务授权已经交付。

[认证授权架构](auth-entitlement-architecture.md) 保留目标契约；[控制面专题](../topics/platform/control-plane-service.md) 记录规划范围与未开工状态。

## 2026-12-14 底座重构与路线决策

2026-12-22 修订[宽底座实施顺序](../radishflow-mvp-roadmap.md#宽底座实施顺序)，原顺序 2 的 D3 与顺序 3 的软件建设并行。[顺序 1 已阶段性收口](app-session-ownership.md#接下来的事项)。Studio 仍负责会话装配和宿主替换。以下为目标职责。

1. **会话与界面分开。** [字段归属](app-session-ownership.md#rf-ui-字段表)已覆盖 Studio 和 `rf-ui` 的重开路径。目标由 `crates/rf-app` 持有工程会话、文档生命周期、草稿提交与离开保护、命令事务和 Undo / Redo、变量查询与规格检查、后台运行、快照和控制面客户端编排。外壳保留窗口、面板、绘制、选中、输入焦点和平台交互。CLI 与 `egui` 平级调用，应用层不反向依赖界面，不复制可写文档。
2. **用小流程贯通各入口。** 从[同一工程的运行职责](app-session-ownership.md#同一工程的运行职责)开始，复用装配、执行和诊断。选包与方法能力由数据和领域层提供，桌面与 CLI 分别负责交互和协议。换组分时核对数据驱动范围，扩方法时核对受影响的单元、计划和接口。
3. **补齐桌面工作流。** 后续桌面优先考虑 Tauri 2，沿用 [PR76 共享编辑会话](studio-pr76-editing.md#共享编辑会话)。egui 继续承担现行入口、对照和回退。两端保留采样工具，详细性能对比暂停。[候选选择](studio-ui-topic-plan.md#桌面设计与原型顺序)不改变构建、文件权限或发布范围。并行的 [D3](../thermo/pr76-evidence.md#首版交付物与离线复算)在公开仓准备免费、开放、离线可用的四种轻烃基础库，沿相同入口复算真实 PR76 工程。
4. **私有控制面后接入。** D3 真实流程离线跑通和原型评估完成后，再在 `../Private/RadishFlowCommercial/` 启动 Go 服务。[私有扩展](commercial-boundary.md#基础真实物性库与私有扩展)的获准制品进入[项目后端加密库](../topics/platform/control-plane-service.md#项目后端加密库)。可提前核对[四个接口与摘要规则](../topics/platform/control-plane-service.md)，公共构建与计算无需 Go、登录或私仓。`.NET 10` 继续专职 CAPE-OPEN / COM 适配。

## 已确认的规划扩展

[统一工程对象与装置关系架构设计](plant-relationships.md)区分装置配置、模型、资料与运行证据。装置可以关联多个模型，具体任务只装配所需计算输入。[现有工程查询](../../crates/rf-ui/src/project_query/mod.rs)以当前工作区为范围，跨版本回查和实物安装历史仍属规划。单文档工作区与现有 crate 依赖不变。

[平台总体架构](simulation-platform.md#平台总体架构)串联五项设计。未来[工程容器](project-container.md#解决方案入口与目录式工程)以 `.rfsln` 组织多份 JSON 和原生资产，用 `.rfpack` 交接选定版本，[变更与交付](change-evidence-delivery.md)追溯运行、审阅与签发。存储适配解析资产，计算层只消费已核对的输入，单文件和无 GUI 路径保持独立。

[模块化交付](../topics/platform/modular-delivery.md)以本地基础平台为起点。行业清单选择专业能力和数据包，[插件宿主](../topics/platform/plugin-system.md)负责独立执行的扩展，[远程任务](../topics/platform/remote-compute-and-deployment.md)由可选计算节点承担。现有静态目录、单包装配与控制面客户端分别复用。未新增加载器、服务器或构建依赖。

[单位系统](../topics/units-and-quantity-system.md)、[规格与建模辅助](../topics/modeling-assistance-and-specifications.md)、[设备工程](../topics/equipment-design-and-rating.md) 于 2026-09-16 纳入规划。单位和规则由可供非 UI 消费者复用的领域边界拥有，设备独立计算与流程集成共用模型；具体 crate、接口和存储在真实切片决定，本表不登记不存在的模块。未来 Agent 复用同一入口，当前不接入 AI。

[UI 功能分区重评](studio-ui-topic-plan.md) 不改变文档 / 命令 / 结果的单一来源；旧主稿不自动授权新设备页面或全界面代码重写。

## 维护性观察

Studio 已形成多层 host / driver / runtime / snapshot / window model，以便测试交互和平台状态。实际仍有大型实现与测试文件，以及同步兼容路径；桌面流程 / 设备已接 AF3 单 worker 后台，不能从层数推导性能保证。

若以后允许调整实现，应先按真实用户行为审查调用链：保留有独立状态、平台隔离或跨消费者契约的层，评估纯转发和重复投影；按领域职责组织大文件与测试，不做机械切片。AF3 已补后台、取消与过期结果隔离；复杂负载与快照成本仍需测量。

## 工程基础链路审计（2026-10-23）

2026-10-24 后续：AF2a 已将六类构造移至 `rf-unitops::catalog`，UI 创建与 solver 共用描述，保留原 kind / 参数 / 诊断；AF2b 另已迁出物性资源职责并接通共享上下文；AF3a—c 已接任务身份、后台流程 / 设备与 GUI 生命周期；AF4a / AF5a 已补工程发现与结果来源，AF4b 已接正式动作和 GUI 消费。2026-10-26 AF4c 已补 CLI v3，AF5b 已补 GUI 来源、定位和输出；2026-10-31 [AF6 审查材料](../topics/modeling/solver-strategies-and-assembly.md#af6-扩展边界复核2026-10-31)已定位实际冻结 / 发布边界，并列出有限 EO 与积存时间模型的缺项；首个有限组分衡算核心随后获准并已实现，入口见[QS0 首片](../topics/modeling/solver-strategies-and-assembly.md#qs0-首片实施2026-10-31)，有限物料后端、正式任务与 GUI / CLI 后续亦已按批准范围接通。下表保留 10 月 23 日审计基线，不作为当前缺口清单；各项状态与验收从 [AF 路线图](../radishflow-mvp-roadmap.md#基础架构优先的实施切片)进入对应专题。

基于 `9fd5650d` 的代码静态核对；本轮只修改文档，没有运行桌面窗口、性能测量或重新验收产品功能。下表的“已有”指代码中可定位的能力，自动测试位置是既有证据入口，不表示本轮重跑。原生保存症状来自 [W43 已有复现](../devlogs/2026-10/2026-W43.md#2026-10-22-原生保存定向复现与-c2-待审方案)。实施顺序和退出标准只在 [AF0—AF6](../radishflow-mvp-roadmap.md#基础架构优先的实施切片) 维护。

| 功能链路 | 代码已有基础 | 断点 / 扩展差距及影响 | 对应切片 |
| --- | --- | --- | --- |
| 编辑 → 命令 → 历史 → 修订 | [输入事务](../../crates/rf-ui/src/state/input_commands.rs) 先验证副本、再提交；无变化不增修订。[建模动作](../../apps/radishflow-studio/src/modeling_actions.rs) 检查文档身份、revision 和草稿 | 事务机制已存在；应用操作分布于 `rf-ui` 与 Studio，不能将其描述为已统一覆盖所有功能的公共应用 API。新入口应复用事务，逐项补能力发现和消费范围 | AF4 |
| 输入 → 保存 → 重开 | [生命周期](../../apps/radishflow-studio/src/document_lifecycle_driver.rs) 支持 v3 与未知设备整份只读；[保存](../../apps/radishflow-studio/src/studio_gui_shell/project_save.rs) 有取消、覆盖、格式升级和失败处理 | [原生 picker](../../apps/radishflow-studio/src/studio_gui_shell/project_picker.rs) 同步调用 `rfd`；已有取消后再次导出无面板、主窗无响应记录，根因未定。Linux 原生 picker 当前返回不可用，不等同文件 IO 不支持 Linux | AF1 |
| 组分 / 物性选择 → 可计算上下文 | [项目组分选择](../../apps/radishflow-studio/src/studio_project_component_selection.rs) 有内置身份和正式选择事务；[solver bridge](../../apps/radishflow-studio/src/solver_bridge.rs) 根据包加载 `ThermoSystem` | Studio 选择目录固定为甲烷 / 乙烷；数据包选择后仍固定构造 `PlaceholderThermoProvider` / `PlaceholderTpFlashSolver`。尚未形成由数据 / 能力驱动的组分和方法装配，包存在不表示任意所需性质已具备 | AF2 / AF4 |
| 物性资源 → 纯计算服务 | [CachedPropertyPackageProvider](../../crates/rf-thermo/src/lib.rs) 检查缓存到期、读取 manifest / payload 并转换 | `rf-thermo` 直接依赖 `rf-store` 和授权缓存类型；加载、资格检查与数值职责尚未分离。影响任务冻结和计算服务复用，但不意味着每次物性求值都访问磁盘 | AF2 |
| 单元定义 → 工程实例 → 计算实例 | [单元契约](../../crates/rf-unitops/src/lib.rs) 定义六类 kind、规范端口及 `UnitOperation::run`；[solver](../../crates/rf-solver/src/lib.rs) 负责执行 | `instantiate_operation` 在 solver 内按 kind 构造；单元 trait 返回固定 `BuiltinUnitKind`。增加模型会继续牵动调度层，尚无定义 / 工厂 / 实例版本的一致装配入口 | AF2 |
| 运行请求 → 执行 → 完成 | [WorkspaceSolveService](../../apps/radishflow-studio/src/workspace_solve_service.rs) 已区分手动 / 自动触发；[桥接](../../apps/radishflow-studio/src/solver_bridge.rs) 同步完成求解后返回 | `Started` 在同步调用完成后才返回，不能解释成后台任务已启动；`FlowsheetSolver::solve` 无任务控制参数。缺不可变输入捕获、取消协议、进度与完成回传边界；`Hold` 不是在途暂停 | AF3 |
| 计算结果 → 当前 / 过期 → 查询 | [UI 快照与会话](../../crates/rf-ui/src/run.rs) 有 snapshot ID、sequence、revision；[变量浏览器](../../crates/rf-ui/src/variable_browser/mod.rs) 过滤过期值 | 快照无显式文档身份，浏览器注释要求调用方保证同工作区；字符串 snapshot ID 不能替代跨会话资格验证。当前同步隔离可用，后台运行前必须防同 ID 重开、旧运行覆盖新运行，并冻结模型 / 参数来源 | AF3 / AF5 |
| 问题 → 定位 → 修正 / 重算 | [solver 诊断](../../crates/rf-solver/src/lib.rs) 已含结构化代码、对象及端口；Run Panel 与 A1 / A2 已提供恢复路径 | `SolveFailureContext::from_error` 仍有从消息解析身份的兼容分支；尚非统一运行事件与过程记录。后续事件需携带结构化身份，不扩张文本解析来承担跨模块契约 | AF3 / AF5 |
| 设备输入 → 计算 → 采纳 / 输出 | [EngineeringSession](../../crates/rf-ui/src/engineering/mod.rs)、[计算请求与结果](../../crates/rf-ui/src/engineering/results.rs) 已有输入冻结、请求身份、代次和结果资格；C1 与矩阵输出已接通 | 设备是独立功能链，尚未和流程结果建立物理工况关联；这部分属于 C3，不能当成本轮应直接修复的普通连线。基础阶段只复用生命周期经验、统一发现与结果来源呈现 | AF3 / AF4 / AF5；物理关联仍属 C3 |
| GUI ↔ CLI ↔ 后续自动化 | [headless](../../apps/radishflow-studio/src/headless/mod.rs) 复用应用动作与变量写入；[动作元数据](../../crates/rf-ui/src/variable_browser/actions.rs) 已描述创建、连接和运行等能力 | `inspect` 和 `run` 由 `load_legacy_project_app_state` 只读打开旧工程。设备任务用版本化查询和执行入口。浏览器对象仅 Unit / Stream，现有有序请求不等于 GUI 录制 / 回放，C ABI / PMC 也不等于完整 App 自动化 | AF4 |
| 画布 → 工程对象 → 其他视图 | Studio 承担实际绘制与交互，正式操作通过模型 / 应用状态；[`rf-canvas`](../../crates/rf-canvas/src/lib.rs) 仅占位 | 功能已在 Studio，缺的是目标职责拆分，不能报告为“没有画布”。按功能联动和复用需要迁移绘制职责，不为补齐目录先整体搬家 | AF4 按实际需要 |
| 工程图 → 执行计划 → 数学问题 | [顺序 solver](../../crates/rf-solver/src/lib.rs) 拓扑执行并拒绝回路；单元接收局部输入 / 服务 | 尚无循环块收敛、EO 残差装配、时间状态或空间离散。当前 `UnitOperation::run` / `ThermoProvider` 不是这些能力的通用接口；先检查边界，再按真实模型增加能力 | AF6；算法实施仍归 QS / P3—P6 |

### 可复用基线与审计边界

- 保留工程对象与结果分离、规范 SI、草稿 / 正式输入分离、正式事务、版本化存储、设备资格检查和 Rust / COM 隔离。参考 [变量写入回归](../../crates/rf-ui/src/tests/variable_commands.rs)、[无界面工作流回归](../../apps/radishflow-studio/tests/headless_cli/workflow.rs)、[v3 存储回归](../../crates/rf-store/src/project_v3/tests.rs)；这些基础无需为新框架重做。
- 将已观察故障（原生保存）、目标实现偏移（装载职责、固定工厂）、能力覆盖差距（v3 CLI、通用任务）和后续领域能力（EO / 动态 / C3）分别处理。后者未实施本身不是现有功能缺陷。
- 基础架构通过的证据是身份、状态、数据传递、失效、错误和恢复正确；科学计算通过的证据是所用模型的守恒、独立基准、适用域与精度。基础贯通可用现有受控模型验收，但不抹掉演示模型标识或工程门禁。
- 不从本次静态审计推导线程安全、性能、平台稳定性或物理准确性结论；未测平台、I5 和原生保存问题继续保留。没有必要新建统一大服务或一 crate 对应一功能，模块拆分必须服务已确认消费者。

维护优先级只由 [当前状态](../status/current.md) 管理。原始里程碑、Studio / CAPE-OPEN 计划演进见 [历史路线图](../radishflow-mvp-roadmap.md) 及 [周志索引](../devlogs/README.md)，不在架构入口重复维护。
