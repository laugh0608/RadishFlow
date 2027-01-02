---
maintenance: living
---

# 开发专题索引

更新时间：2026-12-31

<a id="用途"></a><a id="总进度关系"></a>

[当前重点](../status/current.md) · [平台能力](../architecture/simulation-platform.md) · [阶段与依赖](../radishflow-mvp-roadmap.md) · [首版范围](../mvp/scope.md) · [周志](../devlogs/README.md)

<a id="组织原则"></a><a id="专题状态定义"></a><a id="状态来源与验收归属"></a><a id="新增专题规则"></a>

[三级规划、状态定义与验收归属](../development/agent-collaboration.md#三级规划与进度组织) · [新增专题模板](topic-template.md) · [文档标准](../STANDARDS.md)

## 一级轨道专题

每项二级功能仅一个牵头专题。执行状态取下列追踪表或所属切片，协同方只引用。

| 大专题 / 正式入口 | 能力边界 | 子专题或执行入口 |
| --- | --- | --- |
| [Studio 主工作台](studio-main-workflow.md) | 空白项目建模、运行、审阅、保存重开的用户路径 | 本文内基础功能切片 · [无回路 PR76 可编辑工程](studio-main-workflow.md#可编辑工程实施与验收) · [变量与对象浏览器](variable-and-object-browser.md) |
| [物性系统](property-basis-and-components.md) | 工程组分、数据与方法、相平衡、运行上下文和验证资格 | [二级职责与实施条件](property-basis-and-components.md#子专题关系)；模型装配、工程基础和设备工程协同 |
| [流程图建模与求解](flowsheet-modeling-and-solve.md) | 建模、连接、运行资格与求解 | 单元、物流股、模型装配、多策略求解 |
| [结果审阅与恢复](results-review-diagnostics.md) | 结果有效性、诊断恢复、检查覆盖与工程差异 | 本文内切片及 Q1—Q3；与工程基础、运行诊断及物流股协同 |
| [运行、消息与诊断](runtime-messages-and-diagnostics.md) | N0—N5 的运行控制、消息与诊断边界 | 下列七项职责子专题 |
| [项目生命周期与存储](project-lifecycle-storage.md) | 打开、保存、最近项目、脏改确认与工程容器 | [本机案例库](case-library.md) · [目录式工程](../architecture/project-container.md#解决方案入口与目录式工程) · [工程包往返验收](../architecture/project-container.md#工程包往返验收) |
| [CAPE-OPEN PMC](capeopen-pmc-adapter.md) | .NET / COM PMC 生命周期、物料边界与未来 COBIA 适配 | [物料治理](capeopen-pmc-adapter.md#物料边界与成功语义治理)、[COBIA 计划](capeopen-pmc-adapter.md#cobia-分阶段接入计划)及 PME 验收入口 |
| [工程基础与工况](engineering-basis-and-cases.md) | 条件、来源、工况及变更影响 / 证据复核 | 本文内 G0—G3；分离器关联见 C2／C3，换热器关联见 H3，与设备工程和 Q1—Q3 协同 |
| [单位系统](units-and-quantity-system.md) | 量目录、单位集、输入输出一致性 | 下列四项职责子专题与 UNIT / UA 追踪 |
| [颜色与状态](color-and-state-system.md) | 语义、组合、消费者映射与迁移 | 下列四项职责子专题与 VIS / VA 追踪 |
| [规格与建模辅助](modeling-assistance-and-specifications.md) | 规格检查、可解释辅助与固定工作流 | 本文内 A1 / A2 等切片 |
| [工程顾问、目标驱动分析与决策支持](engineering-advisor.md) | 远期从工程目标选择任务、解释取舍、回查证据并由人工审阅 | [分期与验证](engineering-advisor.md#分期与验证) · [画布联动](../architecture/studio-ui-topic-plan.md#工程顾问与画布联动) · [顾问建议的依据](automation/agent-protocols.md#顾问建议的依据) |
| [命令行、可编程自动化与 AI Agent 集成](command-line-and-automation.md) | P2 跨入口调用、脚本试算与 A5 工具和会话边界 | [脚本与批量试算](command-line-and-automation.md#脚本与批量试算) · [分期与验收](command-line-and-automation.md#分期与验收) |
| [设备设计与校核](equipment-design-and-rating.md) | 独立设备设计、校核与工程关联 | 分离器、换热器 · [P7 单塔联合设计](equipment-design-and-rating.md#单塔联合设计与年度费用) |
| [Control Plane 后端服务](platform/control-plane-service.md) | 身份消费、授权、租约与资产分发 | Web 管理台、账户、公共 API；尚未进入近期实施 |

跨专题 UI 见 [Studio 计划](../architecture/studio-ui-topic-plan.md)、[工作台 03 功能映射与首批交互](../architecture/studio-workbench-03-audit.md#第一批交互决策)、[多专业工作区与跨视图交互](../architecture/studio-workspace.md)和[客户端同工程对照](../architecture/studio-workbench-03-comparison.md)，控制面与物性、存储协同。

## 二级功能专题

### Studio 与自动化

| 子专题 | 主要父专题 | 协同关系 / 状态来源 |
| --- | --- | --- |
| [本机案例库与版本分支](case-library.md) | 项目生命周期与存储 | Studio、物性、工程基础协同。[分期验收](case-library.md#实施顺序与验收)、[单版本离线交付](case-library.md#单版本离线交付验收矩阵)与[完整案例规划](case-library.md#完整案例导出规划) |
| [变量与对象浏览器](variable-and-object-browser.md) | Studio 主工作台 | AF4 / AF5a / VB 实施、[稳定身份与引用](variable-browser/stable-references.md)、读写和工程关注 |
| [RadishFlowCopilot 独立立项与工作台 03 集成](engineering/radishflow-copilot.md) | 工程顾问、目标驱动分析与决策支持 | Studio、P2 与 A5 协同。[建仓与并行开发](engineering/radishflow-copilot.md#启动时机与并行开发) · [0.1 目标](engineering/radishflow-copilot.md#01-版本目标) · [技术栈](engineering/radishflow-copilot.md#技术栈与取舍) · [Go 运行时](engineering/radishflow-copilot.md#go-运行时与数据流) · [工程会话](engineering/radishflow-copilot.md#从保存件过渡到当前工程) · [工程上下文与跨视图交互](../architecture/copilot-context.md) · [C0–C5 验收](engineering/radishflow-copilot.md#分期与验收) |
| [rf-cli 与可编程命令行](automation/rf-cli.md) | 命令行、可编程自动化与 AI Agent 集成 | [现行 Headless 接口](../reference/headless-cli.md) · [CLI 版本治理](automation/rf-cli.md#cli-版本治理) · [能力发现与预检](automation/rf-cli.md#能力发现与预检) · [兼容与回归](automation/rf-cli.md#兼容与回归) |
| [MCP 工具与 ACP 会话](automation/agent-protocols.md) | 命令行、可编程自动化与 AI Agent 集成 | A5 与 Studio 协同。[授权与审计](automation/agent-protocols.md#授权与审计) · [互通验证](automation/agent-protocols.md#互通验证) |

### 物性系统

[闪蒸加速与连续计算工作区](property/flash-acceleration.md)维护跨次复用、拒步回滚和[验证与采用条件](property/flash-acceleration.md#验证与采用条件)，协同[求解性能评估](modeling/solver-evaluation.md#从-cpu-基准判断是否需要-gpu)。

[D3 首包证据与待核条件](../thermo/pr76-evidence.md#d3-公开轻烃包准备)由物性系统牵头，协同[计划执行](modeling/solver-strategies-and-assembly.md#共享稳态执行契约)、[存储](project-lifecycle-storage.md#工程版本与能力兼容矩阵)与 [CLI v17](../reference/headless-cli-v17.md)。

[物性工作区：方法选择、公式与数据来源](property/methods-and-evidence.md)维护方法概览、公式与系数查阅、相图和测点对照的[分期与验收条件](property/methods-and-evidence.md#分期与验收条件)，协同[工程顾问的数值核对](engineering-advisor.md#物性问题的数值核对)。

[组分目录与工程选择](property/component-catalog-and-selection.md)维护 Studio 查询、工程输入和引用保护的验收。[自定义组分、虚拟组分与物性估算](property/component-authoring.md)维护用户库、分子结构、馏分表征与参数审阅的分期和验收条件。数据、热力学、闪蒸、运行装配与物理验证分别路由到[父专题的职责表](property-basis-and-components.md#子专题关系)。[数据包的按需交付与复算](property-basis-and-components.md#数据包的按需交付与复算)衔接行业模块与工程恢复。

### 运行、消息与诊断

主要父专题为[运行、消息与诊断](runtime-messages-and-diagnostics.md)；下表规定设计归属，MSG 要求、S 场景、D 决策和执行 / 验证状态唯一维护在[追踪表](runtime-messages/requirements-traceability.md)。父专题给出 N0—N5 顺序与依赖。

| 子专题 | 范围 |
| --- | --- |
| [消息模型](runtime-messages/message-model-and-lifecycle.md) | 分类、身份、重检 / 恢复、状态维度 |
| [执行追踪](runtime-messages/execution-trace-and-convergence.md) | 真实步骤、循环、观察与采集 |
| [运行控制](runtime-messages/run-control-and-watch-conditions.md) | 暂停、单步、取消与条件求值 |
| [诊断工作台](runtime-messages/diagnostic-workbench-and-navigation.md) | 双区、定位、草稿、焦点与可访问性 |
| [记录与消费者](runtime-messages/records-storage-and-consumers.md) | 证据、规则、偏好及协议兼容 |
| [开发者诊断](runtime-messages/developer-diagnostics-and-model-validation.md) | 算法 / 模块 / 物性证据与诊断包 |
| [场景与验收](runtime-messages/scenarios-and-acceptance.md) | 可观察预期与分阶段标准；结果仍归追踪表 |

### 单位与颜色状态

| 主要父专题 | 子专题设计入口 | 唯一逐项状态与证据 |
| --- | --- | --- |
| [单位系统](units-and-quantity-system.md) | [目录](units/catalog-and-conversion.md)、[单位集](units/unit-sets-and-persistence.md)、[输入](units/input-drafts-and-interactions.md)、[输出](units/output-and-consumer-consistency.md) | [UNIT / UA / UD 追踪](units/requirements-traceability.md) |
| [颜色与状态](color-and-state-system.md) | [语义](color-state/semantics-and-composition.md)、[控件映射](color-state/control-and-canvas-mapping.md)、[主题](color-state/theme-and-accessibility.md)、[迁移](color-state/migration-and-acceptance.md) | [VIS / VA / VD 追踪](color-state/requirements-traceability.md) |

### 单元模块

| 子专题 | 主要父专题 | 状态与验收来源 |
| --- | --- | --- |
| [Feed](unitops/feed-source.md) | 流程图建模与求解 | 子专题的实现快照、切片与验收 |
| [Heater / Cooler](unitops/heater-cooler.md) | 流程图建模与求解 | 同上 |
| [Flash Drum](unitops/flash-drum.md) | 流程图建模与求解 | 同上 |
| [Mixer](unitops/mixer.md) | 流程图建模与求解 | 同上 |
| [Valve](unitops/valve.md) | 流程图建模与求解 | 同上 |
| [Splitter](modeling/model-catalog-and-runtime.md#qs1-分流模型扩展2026-10-31核心已实现) | 流程图建模与求解 | [分流与回流核心](modeling/recycle-and-block-execution.md) · [保存与验收](modeling/recycle-project-and-consumers.md) |

### 设备工程

| 子专题 | 主要父专题 | 协同关系 / 状态来源 |
| --- | --- | --- |
| [分离器尺寸与校核](equipment/separator-sizing-and-rating.md) | 设备设计与性能校核 | 工程基础、物性、单位；S / C 交付范围、待验项与证据在该专题 |
| [换热器设计与校核](equipment/heat-exchanger-design-and-rating.md) | 设备设计与性能校核 | 工程基础、物性、单位；范围、前置条件与验收在该专题 |

### 建模对象

| 子专题 | 主要父专题 | 协同关系 / 状态来源 |
| --- | --- | --- |
| [Material Stream 物流股](modeling/material-stream.md) | 流程图建模与求解 | [物流与单元模块的关系](modeling/material-stream.md#物流与单元模块的关系) · 结果审阅、物性基础及工作台交互 |
| [模型目录与运行实例](modeling/model-catalog-and-runtime.md) | 流程图建模与求解 | 物性基础；AF2 / MC 范围与证据在该专题 |
| [通用反算与设计规格](modeling/design-specifications.md) | 流程图建模与求解 | [计算任务与求解策略](flowsheet-modeling-and-solve.md#计算任务与求解策略)分开规划，DS 操作与验收归独立专题 |
| [多策略求解与装配](modeling/solver-strategies-and-assembly.md) | 流程图建模与求解 | 模型目录、物性、结果；QS 依赖和范围由本篇统筹 |

多策略求解内部的以下文档承载实施切片，不新增专题层级；其“父专题”指所属二级功能。切片逐项状态归各自文档，多策略总纲和路线图只引用有来源的摘要。

| 既有切片 | 设计、执行状态与验收来源 |
| --- | --- |
| QS0 | [多策略求解内的有限物料切片](modeling/solver-strategies-and-assembly.md) |
| QS1-A/B | [分块与回流核心](modeling/recycle-and-block-execution.md) |
| QS1-C | [回流工程与正式消费者](modeling/recycle-project-and-consumers.md) |
| QS2-A/B | [联立模块核心](modeling/simultaneous-modular-block.md) |
| QS2-C | [联立模块工程与正式消费者](modeling/simultaneous-project-and-consumers.md) |
| QS3 | [联立方程与规格反算](modeling/equation-oriented-block.md) |
| QS4 | [混合分区执行方案](modeling/mixed-partition-execution.md)，含 M1 DAG 首片 A—D、M2 单撕裂及 [M3 两区串联回流](modeling/mixed-serial-recycle.md)的算例、工程格式和正式消费者 |

### 平台与服务

| 子专题 | 主要父专题 | 协同关系 / 状态来源 |
| --- | --- | --- |
| [Web 管理台](platform/control-plane-web-ui.md) | Control Plane 后端服务 | UI、授权架构；范围、前置条件与验收在该专题 |

### 未来规划（未激活）

| 子专题 | 主要父专题 | 启动边界与状态来源 |
| --- | --- | --- |
| [行业模块与按需交付](platform/modular-delivery.md) | 模拟平台 | 基础交付、行业组合、专业能力、[按需安装与加载](platform/modular-delivery.md#按需安装与加载)和[交付体量与验收](platform/modular-delivery.md#交付体量与验收) |
| [插件系统与工程恢复](platform/plugin-system.md) | 模拟平台 | 扩展点、插件宿主和[缺失依赖恢复](platform/plugin-system.md#缺失依赖与工程恢复)。外部模型衔接 MC3。[分期与验证](platform/plugin-system.md#分期与验证) |
| [远程计算与企业部署](platform/remote-compute-and-deployment.md) | 模拟平台 | 整任务执行、离线介质和企业内网。控制面和计算节点分别评审。[分阶段验证](platform/remote-compute-and-deployment.md#分阶段验证) |
| [外部自动化的变量绑定与试算](variable-browser/external-automation.md) | 变量与对象浏览器 | VB3 / P2 的外部调用场景，协同应用层、任务与结果审阅。[接口边界与分期验收](variable-browser/external-automation.md#接口边界与分期验收) |
| [间歇与连续混合流程](engineering/batch-continuous.md) | 工程基础与工况 | P5 工序、批次、库存与占用，协同单位、设备及[工作台](../architecture/studio-ui-topic-plan.md#混合流程的联动审阅)。[分期与验证](engineering/batch-continuous.md#从估算到动态验证) |
| [求解策略协同与性能评估](modeling/solver-evaluation.md) | 流程图建模与求解 | P4 复核策略可用性，协同 P7 对照搜索预算。CPU / GPU 与离线算法实验各有[启动条件和验收依据](modeling/solver-evaluation.md#分期与验收条件) |
| [计算成熟度与工程复现](engineering/calculation-evidence.md) | 结果审阅与恢复 | Q1 按用途核对[物性依据与模型假设](engineering/calculation-evidence.md#复核物性依据与模型假设)，G3 追踪[变更与交付证据](../architecture/change-evidence-delivery.md)，Q3 验收[跨机复现](engineering/calculation-evidence.md#由非原作者跨机复现) |
| [流程工况研究与优化](engineering/flowsheet-studies.md) | 工程基础与工况 | P7 从固定拓扑稳态研究起步，与 A3、流程求解、设备校核和结果审阅协同。[灵敏度分析](engineering/flowsheet-studies.md#灵敏度分析的变量与方程) · [约束与瓶颈识别](engineering/flowsheet-studies.md#约束与瓶颈识别) · [探索与验证](engineering/flowsheet-studies.md#快速探索与严格验证) · [混合流程比较](engineering/flowsheet-studies.md#混合流程的产能与方案比较) · [分期与验收条件](engineering/flowsheet-studies.md#分期与验收条件) |
| [统一工程对象与装置全生命周期数字化交付](engineering/plant-lifecycle-delivery.md) | 工程基础与工况 | [对象与装置关系架构](../architecture/plant-relationships.md)定义身份、拓扑和查询边界。DT0 跨视图定位与 G3 / Q3 交接复核协同[V-101 长期验收](engineering/plant-lifecycle-delivery.md#分期与验收场景)和 [Copilot 查证](engineering/radishflow-copilot.md#跨视图查证与交接复核) |
| [工程图纸数字化与模拟模型辅助构建](engineering/drawing-to-model.md) | 工程基础与工况 | DT0 可选扩展，先核对局部装置与工况。与流程建模、生命周期和 G3 / Q3 协同，[分期与验收](engineering/drawing-to-model.md#分期与验收条件)归该专题 |
| [账户与联合登录](platform/account-and-federated-login.md) | Control Plane 后端服务 | 未排期，架构决策及验收在该专题 |
| [公共 API 与访问控制](platform/public-api-and-access-control.md) | Control Plane 后端服务 | 方向已确认但未排期，协议 / 部署决策及验收在该专题 |

长期递归分块、动态 / 瞬态、COM 自动化、录制 / 回放和装置数字孪生继续由整体规划承载。专题拆分不改变[当前优先级](../status/current.md#当前优先级)。
