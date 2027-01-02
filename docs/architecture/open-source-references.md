---
maintenance: living
---

# Open-Source References

更新时间：2027-01-02

## 文档目的

用途：维护 `RadishFlow` 可参考的开源流程模拟、热力学与工程计算项目及引入边界。本地扩展的公开数据库、工程标准、全厂基准与学术文献采集计划清单另见 `../Private/RadishFlowResearch/catalog/open-resources-acquisition-plan.md`（公开构建不依赖该本地目录）。
读者：选择外部参考、设计领域接口或评估第三方实现的维护者。
不包含：商业产品能力对标、已批准依赖清单和未来功能排期。

本文区分：

- 哪些项目可在许可证允许范围内借鉴实现代码
- 哪些项目只适合作为架构、行为或测试样例参考
- 哪些项目与当前功能切片或后续数值研究相关

本文档不是法律意见，但作为当前仓库的工程执行口径：

- 默认优先参考 `MIT`、`BSD-3-Clause`、`Apache-2.0` 项目
- `GPL` / `LGPL` 项目默认不直接迁移实现代码
- 公式、关联式与公开算法优先回到论文、标准或项目文档后自行重实现

## 当前引入规则

软件实现、附带数据库、示例参数和实验数据分别审阅。公开下载链接和文件摘要只用于定位和复核。按[资料使用审阅](../development/private-research-resources.md#公开渠道资料的使用审阅)明确版本、字段和具体用途后，才可将获准内容纳入公开参数包或测试夹具。

### 允许优先考虑直接借鉴实现的许可证

- `MIT`
- `BSD-3-Clause`
- `Apache-2.0`

当前建议：

- 若直接借鉴实现代码，必须在落地前逐项核对原项目 LICENSE
- 保留必要的版权和许可证文本
- 在提交说明或代码注释中记录来源仓库、文件和用途

### 默认只借鉴思路、不直接迁移实现的许可证

- `GPL-3.0`
- `GPL-2.0`
- `LGPL`
- 其他 copyleft 或许可边界不清晰的项目

当前建议：

- 只吸收架构、模块拆分、测试组织和公开算法思路
- 不复制源码、不做改写式移植
- 若后续确需引入，必须单独评估许可证兼容性

## 当前优先级判断

外部参考顺序服从 [当前状态](../status/current.md) 与 [开发路线图](../radishflow-mvp-roadmap.md)。2026-09-13 起先完善基础功能与使用闭环；计算内核参考价值高，不代表所有功能必须先等待数值研究。

1. 基础功能切片优先吸收组分组织、工程文档、流程图编辑、命令、运行诊断、报告与自动化边界的经验。
2. 数值切片再按具体模型选择 thermo / flash / unitops / solver 参考，同时建立独立验证来源。
3. 长期稳态、动态、瞬态及多求解方式的领域边界见 [模拟平台规划](simulation-platform.md)；不因参考项目庞大而提前引入无消费者的框架或整套实现。

下列项目条目中的 `M3/M4` 价值判断保留为原 MVP 选型背景，不作为现行优先级。许可证描述也不代替引入具体版本前的重新核验；收录参考项目不代表批准引入第三方依赖或数据，也不改变现有排期。

## 长期重点跟踪的开源项目

### KG4DT

2027-01-01 将 [KG4DT](https://github.com/sustainable-processes/KG4DT) 列为数字孪生与模型装配的**长期重点研究对象**。从[《面向化工过程数字孪生的知识图谱框架》](https://mp.weixin.qq.com/s/otXJmIV6PLyurNBD4pAshw)追溯到 Shuyuan Zhang、Jiyizhe Zhang 和 Alexei A. Lapkin 的[论文原文](https://doi.org/10.1038/s44286-026-00392-1)及仓库说明。仅静态审阅，未部署或复现实验。

论文用 OntoModel 描述现象、公式、变量与单位，用 OntoProcess 描述过程条件和适用规则。已知机理时，从守恒关系出发逐层组装方程。关联式尚不确定时，先按工况筛选，再用实验数据校准并比较候选。项目说明还展示了添加定律与变量、查看推理规则的路径。

[论文图 3](https://www.nature.com/articles/s44286-026-00392-1#Fig3)比较了同一台带肋 Taylor–Couette 反应器的出口产物浓度。下列平均绝对百分比误差仅限该案例，不作为本项目验收阈值。

| 工况 | 论文结果 | 复核重点 |
| --- | --- | --- |
| 乙腈，转子旋转 | Moore 与 Cooney 关联式的误差低至 2.8% | 记录基准工况及校准依据 |
| 转子停转 | 两条旋转关联式超出适用范围，模型退化为理想活塞流，误差 34.2%。常数分散系数模型为 7.2% | 检查原式依赖的物理条件是否仍成立 |
| 与旋转基准同转速，乙腈换为甲苯 | 原模型高估浓度，重新校准后仍选中 Moore 与 Cooney 关联式，误差为 3.7% | 公式相同也要重审参数能否沿用 |

后续评审[模型候选与工况](../topics/modeling/model-catalog-and-runtime.md#按工况复核模型候选)时，跟踪上游如何记录关联式出处、解释入选与排除、区分更换公式和重新标定。用[独立工况对照](../topics/engineering/flowsheet-studies.md#不同模型如何比较同一组工况)检验本项目设计。研究不改变开发顺序，不引入图数据库、本体运行时或自动生成代码。复用实现、公式库或数据前分别审阅版本与使用权限。

### ReShiki

2026-12-23 根据[问药之旅的介绍](https://mp.weixin.qq.com/s/WS-dcKEupHvMG53osS3W4A)，对照 [ReShiki 官网](https://reshiki.com/)与[上游仓库](https://github.com/Ameyanagi/ReShiki)的 0.18.0 说明。重点跟踪分子结构编辑、跨格式交换和计算结果的来源标注，服务于[组分创建与物性估算](../topics/property/component-authoring.md)。本次仅审阅公开说明，未安装、集成或验证计算精度。

| 跟踪范围 | 复核重点 |
| --- | --- |
| [浏览器编辑器](https://reshiki.com/developer/npm-package/) | 关注 WASM 嵌入、名称与结构互转、二维编辑和三维预览。未来可在 Tauri 2 中评估离线使用、取消和错误恢复，现有桌面对照不依赖它 |
| [无界面转换库](https://reshiki.com/developer/npm-headless/) | 比较 SMILES、MOL、InChI 的读写和结构保真度。上游示例中 `C~C` 的任意键会画成单键，单独调用转换函数拿不到警告。评估时须核对 `read` 返回的警告及原输入 |
| [桌面分子计算](https://reshiki.com/guide/calculation-frequencies/) | 分开记录 xTB 与 OrbMol 等模型实际贡献的结果、版本和限制。考察其对目标性质预测的价值，保留独立验证要求 |

在上游有相关版本变化或准备评审对应功能时，对照[发布记录](https://github.com/Ameyanagi/ReShiki/releases)更新本节，注明版本、行为差异、已核证据及对本项目的影响。上游原作声明 MIT 或 Apache-2.0 双许可。具体版本的 LICENSE、NOTICE、第三方代码、附带数据、模型权重及分发条件须分别复核。跟踪不引入依赖，也不授权移植、打包或自动上传用户结构。

## 可直接借鉴代码的参考项目

### `FeOs`

- 项目：[`feos-org/feos`](https://github.com/feos-org/feos)
- 许可证：`Apache-2.0` / `MIT`
- 技术栈：Rust
- 当前最值得借鉴的点：
  - EOS 与状态对象抽象
  - 参数结构、模型组织和 trait 风格接口
  - Rust 原生热力学库的 crate 组织方式
- 对 RadishFlow 的当前价值：
  - 对 `rf-thermo` 后续从 Antoine / ideal K-value 向更强 EOS 扩展最有帮助
  - 适合借鉴长期的热力学内核结构，而不是直接照搬其完整研究型范围

### `thermo`

- 项目：[`CalebBell/thermo`](https://github.com/CalebBell/thermo)
- 许可证：`MIT`
- 技术栈：Python
- 当前最值得借鉴的点：
  - phase equilibrium / flash 接口设计
  - mixture property package 组织方式
  - 广泛的工程测试和边界情况处理
- 对 RadishFlow 的当前价值：
  - 适合作为 `rf-thermo` / `rf-flash` 的实现参考与黄金样例来源
  - 适合提取接口思想和测试样例，不建议把 Python 风格对象模型原样照搬到 Rust

### `chemicals`

- 项目：[`CalebBell/chemicals`](https://github.com/CalebBell/chemicals)
- 许可证：GitHub 仓库标记为 `MIT`
- 技术栈：Python
- 当前最值得借鉴的点：
  - Antoine 等常见关联式
  - 纯组分数据与工程常数组织方式
  - 可用于热力学与 flash 基线验证的公开计算函数
- 对 RadishFlow 的当前价值：
  - 适合补 `rf-thermo` 的关联式、参数样例和黄金测试
  - 适合做公开算法和数据组织的参考来源

### `fluids`

- 项目：[`CalebBell/fluids`](https://github.com/CalebBell/fluids)
- 许可证：`MIT`
- 技术栈：Python
- 当前最值得借鉴的点：
  - 阀门、压降、管道与工程经验公式
  - 较轻量的工程计算函数组织方式
- 对 RadishFlow 的当前价值：
  - 对后续 `Valve`、部分 `Heater/Cooler` 配套工程公式实现很有帮助
  - 当前不是 M3 第一优先级，但应尽早纳入后续单元模块参考池

### `CoolProp`

- 项目：[`CoolProp/CoolProp`](https://github.com/CoolProp/CoolProp)
- 许可证：`MIT`
- 技术栈：C++
- 当前最值得借鉴的点：
  - 热物性核心的库化接口设计
  - 跨语言 wrapper 组织方式
  - 状态查询 API 与多语言绑定经验
- 对 RadishFlow 的当前价值：
  - 对 `rf-thermo` 长期库化、`rf-ffi` 边界与外部调用接口设计有帮助
  - 当前更偏长期参考，不是 `M3` 的最短路径

### `ThermoPack`

- 项目：[`thermotools/thermopack`](https://github.com/thermotools/thermopack)
- 许可证：`Apache-2.0`
- 技术栈：Fortran，带 C/C++ / Python 接口
- 当前最值得借鉴的点：
  - 更成熟的 EOS / phase equilibrium 能力组织
  - 多语言绑定与数值内核分层方式
- 对 RadishFlow 的当前价值：
  - 对未来从 MVP 理想体系扩展到更真实 EOS 很有帮助
  - 但语言栈距离较远，当前以架构和算法组织参考为主，直接借鉴实现成本较高

## 只借鉴架构与行为的参考项目

### Plexus 装置工程与数字化交付

2026-12-31 将 [Plexus](https://processengineer.io/plexus) 列为**长期重点研究参考**，关注统一工程对象、跨视图关联和装置全生命周期数字化交付。只研究公开可见的工作方式。该项不列入开源实现候选，不引入第三方代码、图纸、模型、界面素材或数据。

- **演示观察。** 在[乙酸乙酯演示装置](https://processengineer.io/plexus/plant/)的同一设备卡上，可找到物流、图纸、布置、三维和未决事项入口。切换到三维后仍能查到该设备及涉及另一设备的问题。未核实其内部数据结构、跨版本行为或交付件的一致性。
- **官方说明。** Plexus 介绍了从同一份装置记录生成、核对多专业交付件的做法。演示采用假想装置、模拟读数与简化故障。[Luma](https://processengineer.io/luma) 介绍的是只读运行分析。上述资料不足以证明通用动态求解、现场闭环优化或全生命周期能力已经过验证。
- **持续研究。** 后续按公开版本复查从设备到文档、从变更回到受影响对象、从交付件回到计算依据的路径。用[自主设计的换罐场景](../topics/engineering/plant-lifecycle-delivery.md#分期与验收场景)及 [Copilot 查证](../topics/engineering/radishflow-copilot.md#跨视图查证与交接复核)分别验证我方方案。参考优先级不改变开发顺序。

### 物性与流程模拟案例

2026-12-27 阅读以下四篇文章，提取可复查的设计场景。以下材料仅供参考。未复现外部算例，未引入外部代码、数据或视频素材。

| 参考与核对范围 | 对项目的启发 |
| --- | --- |
| [状态方程、活度系数模型和交互参数](https://mp.weixin.qq.com/s/C2g_CnSj_Bl3J87fb-Q4bQ) · [NIST 的 NRTL 参数说明](https://trc.nist.gov/TDE/Help/TDE103b/Model_Fitting_Control_Center/Activity_Coefficient_Model_Fitting/Activity_Coeff_Models_%28Binaries%29/NRTL-AC-Model.htm) | [方法选择页](../topics/property/methods-and-evidence.md#先看本次工程用了什么)按物系、相态、任务和参数依据解释覆盖。文中的压力分界、典型参数范围和缺参经验不作为自动选模或补值规则 |
| [Aspen Plus 复杂精馏怎么搭（一）](https://mp.weixin.qq.com/s/wG96bti7KUdxg75vCU7miw) | [复杂精馏](../topics/equipment-design-and-rating.md#复杂精馏的连接与规格)用双冷凝器、塔顶分相和塔釜零采出分别检查级号映射、规格冲突与零流语义。级号约定限该例 |
| [多相反应器的神经算子与颗粒流体耦合](https://mp.weixin.qq.com/s/xulq9XpA_QJoHWYUUdaBLw) · [NeuralDEM 原文](https://arxiv.org/html/2411.09678v1)第 4、5 节 | [反应器模型](../topics/modeling/model-catalog-and-runtime.md#多相反应器的模型层次与局部闭合)分开验证流动、混合、传热和反应。论文的流化床对照限流场和颗粒输运，传热与反应为后续方向 |
| [分层 Agent 与可溯源热化学查询](https://mp.weixin.qq.com/s/U9JoEjNnUobYF1wC3FeKDg) · [预印本摘要](https://doi.org/10.26434/chemrxiv.15009028/v1) · [正式题录](https://doi.org/10.1039/D6DD00753H) | 文章末尾 DOI 为占位符，按论文题名核对。借鉴[测点查询与数值核对](../topics/engineering-advisor.md#物性问题的数值核对)。未核实期刊全文的基准统计，不采用转述的比例设定验收目标 |

**组分与物性设置演示。** 对项目所有者提供的《国产化工流程模拟软件开发：组分与物性设置》作离线画面抽查。约 02:28 可对照名称、结构和 CAS 号，03:19 与 04:23 可见文献、统计和用户输入记录，06:19 可并看公式、各段系数、曲线及出处，08:38 与 10:46 分别展示等温和等压相平衡表。将这些观察转成[从单元格查依据](../topics/property/methods-and-evidence.md#从单元格追到公式和出处)的交互要求。画面无法证明数据质量或计算实现。

### Agent-Native 模拟器接口

Zheng 等的 [Agent-Native Simulator Interfaces and Stateful Multi-Agent Coordination for Autonomous Construction of Industrial Process Flowsheets](https://doi.org/10.26434/chemrxiv.15015142/v1) 是 2026-12-29 发布的 ChemRxiv 预印本，未经同行评审。SimTech 的模拟器和 Agent 软件未开源。仅参考论文描述的工作流，未复现实验。

第 2.2 节和图 5 展示了流程外闪蒸、隔离扫描和未收敛诊断的用途。第 4.4 节中，交接漏掉同时修改的规格和设备，导致错误归因。另有设备通过求解却偏离原定绝热要求。由此设计[跨入口核对](../topics/command-line-and-automation.md#agent-native-长期设计目标)、[工程意图检查](../topics/engineering/calculation-evidence.md#核对设计意图与实际规格)和 [Copilot 交接评测](../topics/engineering/radishflow-copilot.md#agent-native-评测场景)。

八个无反应器稳态案例均可见参考衡算表，每例只运行一次，缺少单 Agent 对照。论文的复建偏差、筛选容差与角色数量均不作为本项目的验收标准或实现要求。

### `DWSIM`

- 项目：[`DanWBR/dwsim`](https://github.com/DanWBR/dwsim)
- 许可证：`GPL-3.0`
- 当前最值得借鉴的点：
  - `Interfaces / FlowsheetBase / FlowsheetSolver / UnitOperations` 的模块拆分
  - 自动化 API、测试入口和示例流程组织方式
  - 图形对象与求解对象分离、由连接关系驱动求解顺序的整体思路
- 当前边界：
  - 只吸收架构和行为经验
  - 不直接复制实现代码
  - 不把其大而全的范围提前压入当前 MVP

#### DWSIM AI Assistant

将 DWSIM AI Assistant 列为工程顾问与 RadishFlowCopilot 的重点产品参考。2027-01-01 对照 AI4ChemE 的[《DWSIM AI Assistant：DWSIM 的智能化尝试》](https://mp.weixin.qq.com/s/HUW22YoVZxr23AEt9psVHQ)和文末两篇官方手册核对功能说明。文中精馏调参仅作示例，未实测助手或验证跨工艺自动建模的可靠性。

- [AI-Powered Flowsheet Analysis](https://dwsim.org/help/main/16-ai-powered-flowsheet-analysis.html) 介绍从工具栏发起全流程分析或排错，以及右键单元调用 Get Insights 或 Troubleshoot。流股可单独请求分析。借鉴[从设备或流股提问](../topics/engineering-advisor.md#从设备或流股提问)的交互，调查范围与允许共享的字段分别确认。
- [AI Assistant](https://dwsim.org/help/main/17-ai-assistant.html) 说明助手可读写当前流程并调用求解器。设计模式需要 Premium Supporter 授权，提供搭图、连接、迭代求解和费用估算工具。手册另列本机模型、云端服务与仅限本机模式。参考其[工具分工](../topics/engineering/radishflow-copilot.md#从自然语言建模到方案比较)与[模型部署选择](../topics/engineering/radishflow-copilot.md#模型部署与共享范围)，我方保留副本试算、人工采纳及独立的工程适用性复核。

### `ChemE-as-Code`

代尔夫特理工大学的 [ChemE-as-Code](https://github.com/ChemE-as-Code) 用机器可读文件关联工艺、设备与设计依据，由独立于语言模型的工具执行计算和检查。2026-12-17 阅读[化设之友的介绍](https://mp.weixin.qq.com/s/pkrP7moK8CohjCM4CRJjUw)并静态核对四个工程仓库。对当前工作最有用的是 `core` 的变更追踪和 `plant-formats` 的输入校验样例。

| 仓库 | 上游做法与证据 | RadishFlow 可借鉴之处 |
| --- | --- | --- |
| [`core`](https://github.com/ChemE-as-Code/core) | [影响查询](https://github.com/ChemE-as-Code/core/blob/0ba1775ebd9c719a157ad099b34537db4995afc2/src/chemeascode/project/impact.py)只读比较来源修订和输入指纹，列出待复核项。[成熟度检查](https://github.com/ChemE-as-Code/core/blob/0ba1775ebd9c719a157ad099b34537db4995afc2/src/chemeascode/project/maturity.py)分开报告计算成熟度、交付物完整性和审阅状态。 | [无界面求解会话](app-session-ownership.md#求解会话迁移的对照场景)可让 Studio 和 CLI 共同解释旧结果为何失效。例如参数来源变化后，即使数值相同，也应按依赖提示复核，查询本身不触发重算。 |
| [`plant-formats`](https://github.com/ChemE-as-Code/plant-formats) | [模拟基础草案](https://github.com/ChemE-as-Code/plant-formats/blob/6707d23ab413acd8ba4774f6a320c95d666517a6/spec/simulation-basis.md)按流程对象 ID 关联物性方法、工况、规格与撕裂流股。[正反例](https://github.com/ChemE-as-Code/plant-formats/blob/6707d23ab413acd8ba4774f6a320c95d666517a6/conformance/files/simulation-basis/expected.yaml)逐文件列出预期规则和位置。 | 用[重复组分对](../thermo/mvp-model.md#pr76-参数校验样例规划)与[携带初值的块外绑定](../topics/modeling/recycle-project-and-consumers.md#撕裂初值与绑定的对照样例规划)核对报错阶段、对象与字段。引用目标和物理适用性另验。 |
| [`project-template`](https://github.com/ChemE-as-Code/project-template) | [审阅记录](https://github.com/ChemE-as-Code/project-template/blob/fde348a47bcba3f49ce0fb3802588d83fc90028e/reviews/README.md)绑定版本、范围和审阅者类型。[设计审阅规则](https://github.com/ChemE-as-Code/project-template/blob/fde348a47bcba3f49ce0fb3802588d83fc90028e/checks/checks.yaml)接受人工或独立 Agent 审阅。 | [按范围复核](../topics/engineering-basis-and-cases.md#按范围复核g3-规划)时，仅更新实际覆盖的结论。保留审阅者身份，不能从门禁通过推断已有工程师签字。 |
| [`process-library`](https://github.com/ChemE-as-Code/process-library) | [合成氨清单](https://github.com/ChemE-as-Code/process-library/blob/147b2e556f090af3690f60ad8bde6ba5cdd536af/processes/ammonia-1/process.yaml)分别标明概念阶段和未经审阅。[醋酸乙烯案例](https://github.com/ChemE-as-Code/process-library/blob/147b2e556f090af3690f60ad8bde6ba5cdd536af/processes/vinyl-acetate-1/process.yaml)列明 DWSIM 仅交叉核对 21 步中的 8 步，未回填流程值。 | 为[分层检查与工程差异](../topics/results-review-diagnostics.md#工程检查与交付规划尚未实现)选取局部覆盖、数值冲突和待核项并存的场景。案例可启发测试设计，物性参数与验收期望值另找独立依据。 |

**许可按内容区分。** [核心工具](https://github.com/ChemE-as-Code/core/blob/0ba1775ebd9c719a157ad099b34537db4995afc2/NOTICE)、[模板附带的技能与脚本](https://github.com/ChemE-as-Code/project-template/blob/fde348a47bcba3f49ce0fb3802588d83fc90028e/.claude/skills/NOTICE.md)以及[案例库代码](https://github.com/ChemE-as-Code/process-library/blob/147b2e556f090af3690f60ad8bde6ba5cdd536af/NOTICE)采用 `AGPL-3.0-or-later`，案例库的 LCI 安装器单列为 MIT。工艺数据与设计默认 CC BY 4.0，逐案例核对例外。[格式仓](https://github.com/ChemE-as-Code/plant-formats/blob/6707d23ab413acd8ba4774f6a320c95d666517a6/NOTICE)的代码、生成的 JSON Schema 和 `overlays/` 采用 Apache-2.0，规范、符合性测试资料与示例采用 CC BY 4.0。第三方资料另核。

本条仅借鉴架构、行为和测试组织，不复制源码、改写移植或导入数据。沿用现有 JSON、稳定身份、正式事务与结果资格，基础功能不依赖 Git、DEXPI、多文件容器或外部 Agent。[论文 v1](https://arxiv.org/html/2611.07947v1) 的工程验证限制见 [W46 初审](../devlogs/2026-11/2026-W46.md#2026-11-14两篇文章复核与工程变更规划吸收)与 [W51 复核](../devlogs/2026-12/2026-W51.md#2026-12-17-cheme-as-code-参考复核)。

刘臻的笔记本在[《让流程模拟走出个人电脑》](https://mp.weixin.qq.com/s/3Cjj2tpgYuew2ttD-wUhYg)（2026-11-25）中用虚构的氨合成回路说明，沿用旧工况的指定转化率和放空比例，可能掩盖工程师想研究的变化。文中另述的扩产与再生成实验来自论文。这里取其审阅问题，用本仓四组分回流设计[计算成熟度、假设复核与跨机复现](../topics/engineering/calculation-evidence.md)场景。未复验论文实验，也不沿用其参数、误差限或装置结论。

### CAAF

2026-12-22 从 [AI4ChemE 的解读](https://mp.weixin.qq.com/s/M6uMlKUXa8-69pADVn-_nQ)追溯到 Trinh 等人的[预印本 arXiv:2611.27725v1](https://arxiv.org/abs/2611.27725v1)。微信文末编号指向另一篇论文，以下以题名匹配的原文为准。

在固定拓扑的醋酸甲酯流程中，工程师收紧操作范围，选取 16 个候选交由 COCO 复算。论文报告的碳收率平均绝对误差 0.0085 仅描述这些点上代理预测与 COCO 的差异。表 2 前两点碳收率只差 0.1 个百分点，第二点再沸器负荷低 33.3 kW。比较时应同时展示产量、能耗和约束余量，便于工程师权衡。[原文第 20–22 页](https://arxiv.org/pdf/2611.27725#page=20)

借鉴[失败隔离](https://arxiv.org/pdf/2611.27725#page=7)与[人工调整约束](https://arxiv.org/pdf/2611.27725#page=24)的工作方式，转入[流程工况研究规划](../topics/engineering/flowsheet-studies.md)。不将论文数值用作本仓误差限或工业精度依据。未复现论文、引入其框架或导入数据，代码、模型和数据的复用条件另审。

### SE-BO

2026-12-25 对照[化工研学社的中文解读](https://mp.weixin.qq.com/s/P7TnOOSJ7oMc1rnirDPDQA)与 Cui、Yang、Zhu、Wang 的论文 [Hybrid smart enumeration and Bayesian optimization for efficient optimization of single distillation column system designs](https://www.sciencedirect.com/science/article/pii/S009813542600428X)（[DOI 10.1016/j.compchemeng.2026.109976](https://doi.org/10.1016/j.compchemeng.2026.109976)）。本次核对范围为解读正文、论文摘要及公开章节片段。

论文以单精馏塔系统的总年度费用为目标，把智能枚举的下界筛选和贝叶斯优化引导的动态筛选结合起来。四个案例采用 Aspen Plus 的 RadFrac 和 NRTL。作者报告，混合方法在所报独立运行中均达到智能枚举的参考最优值，严格评价次数和平均总耗时分别为智能枚举的 3.2%–13.1% 和 28.2%–44.5%。

按中文解读，原方法在搜索后期删除一批期望改进量（EI）最低的候选。把启动阈值提高到 25% 时，案例 1、4 的参考最优达成率降到 80%。低 EI 无法证明该候选一定更差。RadishFlow 的 [P7 搜索对照](../topics/engineering/flowsheet-studies.md#搜索方法的对照试验)拟保留这些点供后续补算，另以[单塔联合设计](../topics/equipment-design-and-rating.md#单塔联合设计与年度费用)研究塔板与换热设备的相互影响。

上述结果限论文算例。未复现原研究，未引入程序、数据或依赖。论文的参数、命中率和耗时比例不作为本仓默认值、验收线或 PR76 精度依据。后续如需复用材料，按来源逐项审查。

### 生成式流程合成与技术经济分析

2027-01-02 对照吕红的[《AI设计化工流程，为什么还要算清经济账？》](https://mp.weixin.qq.com/s/wPkP2w6CIVDiQPtkV41x9g)、Son 等的 [AIChE Journal 论文摘要](https://doi.org/10.1002/aic.70758)与[作者团队说明](https://epel.snu.ac.kr/bbs/board.php?bo_table=sub3_1&wr_id=414)。未取得论文全文，未复现实验。

生成模型提出流程拓扑，内层结合 Aspen Plus 方程导向初始化与信赖域贝叶斯优化（TuRBO），按模拟结果、设备选型和公用工程选择核算经济指标。外层粒子群优化（PSO）据此继续搜索。相对随机采样中的最佳设计，作者报告环己烷年化利润提高 12.2%，乙二醇年化亏损减少 30.6%。后者仍亏损，两项均不能推算本项目的收益。

微信解读第 4 节提到，部分蒸汽费用经修正后未重跑搜索，公开摘要未说明这一细节。由此设计[重计费用与重新搜索的对照](../topics/engineering/flowsheet-studies.md#改价后怎样比较设计)。借鉴经济反馈和证据核对方法，保留固定拓扑的起点，不引入生成模型、模拟器依赖或论文参数。

### 元求解器、并行搜索与异构计算

2026-12-27 将三篇文章中的方法归入[求解策略协同与性能评估](../topics/modeling/solver-evaluation.md)。下列结果由原团队报告。本仓未复现实验，未引入代码、模型、算例或依赖。公开说明不代表取得复用许可，后续按具体版本和材料另审。

**Yuan-Solver 怎样组织不同方法？** [软件所联合晞德求索研发 AI 元求解器](https://mp.weixin.qq.com/s/zT4CHXwy8HvWGe6Tc2-pug)、[中科院软件所报道](https://is.cas.cn/xwdt/kyjz/202612/t20261225_8330390.html)和[项目说明](https://github.com/shaowei-cai-group/Yuan-Solver)介绍了按问题结构选择和改进算法、复用已有方法与求解记录的做法。以最小化实例 `supportcase22` 为例，混合整数规划（MIP）找到可行解，给出上界，再借助布尔可满足性（SAT）求解排除更低目标值。两步需要不同证据。

流程模拟可借鉴[先核对能力、再比较策略](../topics/modeling/solver-evaluation.md#先解释可用性再比较策略)的思路。测试集上的求解记录不能证明流程模型正确或任意反算可解。

**Local-MIP 怎样分配搜索预算？** [软件所在混合整数规划求解方面取得进展](https://mp.weixin.qq.com/s/mtd7c9YLwZwDkIYXJ9ryqg)与[软件所报道](https://is.cas.cn/xwdt/kyjz/202612/t20261214_8325033.html)区分围绕已有解改进和在其他区域探索的工作，按进展调整方向。报道中 128 线程的 20.77 倍中位加速，比较的是达到单线程 300 秒内最佳解质量所需的时间。

限时内找到较好可行解与证明最优需要分别计量。前者启发 [P7 搜索对照](../topics/engineering/flowsheet-studies.md#并行搜索与进度调整)，AutoLocalMIP 的模块化算法开发另归[离线研发](../topics/modeling/solver-evaluation.md#离线改进求解算法)。

**GPU 适合哪段计算？** [为什么传统求解器很难用好 GPU？](https://mp.weixin.qq.com/s/AXOH6JFqJC6n0gYi--_Esw)涉及两个层次。[NVIDIA AI Planner 案例](https://www.nvidia.com/en-us/case-studies/nvidia-ai-planner-supply-chain/)所述 144 倍改善覆盖从数据到情景分析的整套流程，不能单独归因于 GPU。

[cuOpt 线性规划说明](https://docs.nvidia.com/cuopt/user-guide/latest/lp-features.html)列出以稀疏矩阵向量乘为主的 PDLP、GPU 障碍法与 CPU 对偶单纯形法等路径。应按数学结构和[实测开销](../topics/modeling/solver-evaluation.md#从-cpu-基准判断是否需要-gpu)评估。供应链案例还启发了[如何用工程对象和单位明确试算条件](../topics/engineering-advisor.md#把条件变化写成可审阅的试算)的方式。

### `Flowstead`

- 项目：[`HazemMancy/Flowstead`](https://github.com/HazemMancy/Flowstead)
- 许可证：`GPL-3.0-or-later`，见上游 [LICENSE](https://github.com/HazemMancy/Flowstead/blob/main/LICENSE) 与 [NOTICE](https://github.com/HazemMancy/Flowstead/blob/main/NOTICE.md)；其 DWSIM 引擎及第三方组件另有相应许可。
- 参考定位：工程工作台、交互、诊断与交付体验的专项参考；不是 RadishFlow 的核心架构模板或已批准依赖。
- 审阅范围：2026-11-01 对上游 `main` 文档和代表源码做静态抽查，未构建或运行 Android 应用。以下为当时观察，不构成其完整能力或工程精度验收。
- 技术路线：Kotlin / Jetpack Compose 前端、`.NET 10` 引擎层与 DWSIM 10.2.12；支持手机内嵌引擎及自托管服务。稳态流程与热物性主要复用 DWSIM，另有自建工程与动态模型，见 [项目说明](https://github.com/HazemMancy/Flowstead/blob/main/README.md)。

值得借鉴的点：

| 方向 | 参考内容与来源 | 对 RadishFlow 的价值 |
| --- | --- | --- |
| 画布可读性 | [端口朝向、正交连线、回流绕行与命中区域](https://github.com/HazemMancy/Flowstead/blob/main/android/app/src/main/kotlin/app/flowstead/ui/flowsheet/CanvasGeometry.kt) | 完善流程图表达与交互；二维符号的立体视觉不代表真实设备几何或三维模拟 |
| 对象状态与结果资格 | [缺项及依赖等待传播](https://github.com/HazemMancy/Flowstead/blob/main/android/core/src/main/kotlin/app/flowstead/core/model/Readiness.kt)、[结果过期与缺值表达](https://github.com/HazemMancy/Flowstead/blob/main/android/core/src/main/kotlin/app/flowstead/core/model/Results.kt) | 让诊断定位到对象；布局变化与求解输入变化分开。部分流程求解需按我们的任务与结果契约另行设计 |
| 设备工程检查 | [求解后设备检查](https://github.com/HazemMancy/Flowstead/blob/main/engine/src/Flowstead.Engine.Worker/UnitChecks.cs)：泵入口汽相、压机入口液相、压力方向、换热温度交叉等 | 分别表达数值收敛、工程适用性与指定校核结果；检查必须依赖已验证的物性及单元模型 |
| 工程交付 | [设备数据表](https://github.com/HazemMancy/Flowstead/blob/main/android/core/src/main/kotlin/app/flowstead/core/export/DataSheets.kt)、[热量与物料衡算表](https://github.com/HazemMancy/Flowstead/blob/main/android/core/src/main/kotlin/app/flowstead/core/export/HeatMaterialBalance.kt)，以及 PFD、PDF / Excel 输出的组织方式 | 作为结果审阅和计算记录的产品样板；沿用我们的单位、来源、结果资格与显式采纳边界 |
| 验证组织 | [基准说明](https://github.com/HazemMancy/Flowstead/blob/main/benchmarks/README.md)区分自生成回归值与独立参考；[重算测试](https://github.com/HazemMancy/Flowstead/blob/main/engine/tests/Flowstead.Engine.Tests/RecalculationTests.cs)比较增量与全量求解 | 学习算例组织和对照方法，不把上游自生成预期值直接当作物理准确性基准 |
| 动态场景 | [自建动态模型](https://github.com/HazemMancy/Flowstead/blob/main/engine/src/Flowstead.Engine.Worker/DynamicsSim.cs)以分离器积存、阀门、PIC / LIC、扰动与趋势组成闭环，调用 DWSIM 闪蒸和物性 | 可供未来首个动态场景选题；其显式积分和有限设备覆盖不替代我们的动态模型与数值方法验收 |

许可与采用边界：

- 按本文 GPL 参考规则，只吸收行为、分层、交互和测试组织思路；不复制源码，不做逐段翻译或改写式移植。图标、素材和数据也不得因源码公开而默认复制，使用前须核对具体来源与许可；确需引入时另行评估兼容性。
- 公式、关联式和工程准则回到有来源的论文、标准或教材后自行实现并验证。[分离器计算](https://github.com/HazemMancy/Flowstead/blob/main/android/core/src/main/kotlin/app/flowstead/core/model/SeparatorSizing.kt)中的 K 值、持液时间等默认值不直接成为我们的工程准则，继续遵守[设备工程](../topics/equipment-design-and-rating.md)的数据来源、适用域与采纳契约。
- 上游 `engine-provisional` 只证明回归可重复；抽查的[两相闪蒸案例](https://github.com/HazemMancy/Flowstead/blob/main/benchmarks/03-two-phase-flash/expected.json)尚无独立 `reference`。算例、截图和功能清单均不能替代独立物理验证。
- 本次仅收录参考，不修改代码、依赖、验证基线或现有排期；不据此启动移动端、DWSIM 引擎接入、完整动态或安全泄放功能。Rust Core 与 `.NET` CAPE-OPEN / COM 的既有边界保持。

### `IDAES`

- 项目：[`IDAES/idaes-pse`](https://github.com/IDAES/idaes-pse)
- 许可证：GitHub 仓库提供 `LICENSE.md`，当前文档仅将其视为框架设计参考
- 技术栈：Python
- 当前最值得借鉴的点：
  - process modeling framework 组织方式
  - unit model / property package / solver 的职责分层
  - 规模化流程建模与求解流程设计
- 当前边界：
  - 主要借鉴建模和框架思想
  - 不作为当前 `M3` 的直接实现来源

### `Cantera`

- 项目：[`Cantera/cantera`](https://github.com/Cantera/cantera)
- 许可证：公开资料显示为 `BSD-3-Clause`
- 技术栈：C++
- 当前最值得借鉴的点：
  - phase object 与 thermo / transport 分层
  - 稳定跨语言 API 的组织方式
- 当前边界：
  - 更适合作为相对象、状态对象和库边界设计参考
  - 其主线偏反应与传输，不是当前流程模拟 MVP 的直接主参考

## 原 MVP 数值参考顺序

本节保留当时对数值内核参考的排序，供对应领域研究使用；不构成当前基础功能主线的排序。

### 第一优先级

- `FeOs`
- `thermo`
- `chemicals`

原因：

- 最直接服务 `rf-thermo`、`rf-flash`
- 其中 `FeOs` 与 Rust 技术栈最接近
- `thermo` / `chemicals` 适合转化为算法来源和黄金样例来源

### 第二优先级

- `fluids`
- `DWSIM`

原因：

- `fluids` 对后续阀门与工程经验公式很实用
- `DWSIM` 对 `rf-solver`、自动化入口和整体模块拆分非常有启发

### 第三优先级

- `CoolProp`
- `ThermoPack`
- `Cantera`
- `IDAES`

原因：

- 这些项目更适合作为中长期能力扩展和接口设计参考
- 对当前 `M3` 最小闭环不是最短路径

## 对当前仓库的具体落地建议

### `rf-thermo`

- 优先参考 `FeOs` 的 Rust 抽象方式
- 优先参考 `chemicals` / `thermo` 的关联式、参数组织和测试样例
- 后续若扩 EOS，再看 `ThermoPack` 和 `CoolProp`

### `rf-flash`

- 优先参考 `thermo` / `chemicals` 的 flash 与相平衡计算组织
- 当前仍应坚持“小范围、强回归”的黄金样例策略

### `rf-unitops`

- 后续 `Valve`、部分工程经验公式优先参考 `fluids`
- 单元接口边界继续保持“标准流股输入输出 + 必要服务注入”

### `rf-flowsheet` / `rf-solver`

- 优先参考 `DWSIM` 的 flowsheet / solver 分层思想
- 借鉴其自动化和测试入口思路，但不引入其 GPL 实现代码

## 参考来源

- [FeOs GitHub 仓库](https://github.com/feos-org/feos)
- [thermo GitHub 仓库](https://github.com/CalebBell/thermo)
- [chemicals GitHub 仓库](https://github.com/CalebBell/chemicals)
- [fluids GitHub 仓库](https://github.com/CalebBell/fluids)
- [CoolProp GitHub 仓库](https://github.com/CoolProp/CoolProp)
- [ThermoPack GitHub 仓库](https://github.com/thermotools/thermopack)
- [DWSIM GitHub 仓库](https://github.com/DanWBR/dwsim)
- [ChemE-as-Code GitHub 组织](https://github.com/ChemE-as-Code) 与 [Process Atlas](https://atlas.cheme-as-code.org/)
- [Flowstead GitHub 仓库](https://github.com/HazemMancy/Flowstead)
- [IDAES GitHub 仓库](https://github.com/IDAES/idaes-pse)
- [Cantera GitHub 仓库](https://github.com/Cantera/cantera)

补充说明：

- 上述许可证口径以各项目官方仓库当前公开信息为准
- 若未来确实要直接引入第三方实现代码，落地前仍应再次复核目标仓库的 LICENSE、NOTICE 与归属要求
