---
maintenance: normative
---

# CAPE-OPEN Boundary

更新时间：2026-12-27

> 本文定义接口边界并保留历史验证说明。具体迭代与验证安排见 [当前状态](../status/current.md)。native 句柄生命周期契约见 [适配层专题](../topics/capeopen-pmc-adapter.md#native-engine-生命周期)。

## 边界目标

该文档用于冻结 Rust Core 与 `.NET 10` CAPE-OPEN 适配层之间的边界，避免 COM 语义反向污染 Rust 核心。

2026-09-13 明确的变量树式 COM Automation 属于未来应用自动化适配，与本文件的 CAPE-OPEN PMC / PME 契约分开设计。它同样由 .NET 承载 COM 语义，并转发到统一领域命令与查询；本轮不更改既有 CAPE-OPEN 接口、GUID、注册或运行行为。目标见 [统一 API](../architecture/simulation-platform.md#统一-api-的目标形态)。

## 流程模拟概念与标准边界

CAPE-OPEN 定义组件互操作契约，不要求模拟器内部照搬 COM 对象布局。标准意义的 PME 是流程建模环境，PMC 是供环境使用的模型组件；内部模型可使用 Rust 数据和服务，再由适配层提供标准接口。

| 概念 | 职责与 RadishFlow 映射 |
| --- | --- |
| 流程环境与调度 | 工程拥有连接与配置，solver 编排计算；Studio 是操作入口，不是热力学计算器 |
| Unit Operation | 从端口和参数取得输入，执行局部模型并确定出口；Rust 的工程节点与计算对象分别表达配置与行为 |
| Stream / Material Object | Stream 是模拟器自身表示；Material Object 对组件提供标准状态访问及热力学服务入口，不能把画布连线、Rust 状态结构与 COM 对象视为同一个对象 |
| Property Package | 提供配置后的物性与相平衡能力；方法、数据、允许相态与计算上下文需明确 |
| Property Package Manager | 枚举和实例化物性包的目录 / 工厂；不强制拥有流程或所有物流对象，也不规定必须采用“物流对象模板”结构 |

顺序模块路径中，单元读取入口、按需进行中间物性计算并确定出口；不得改写入口 Material Object，可用副本试算。成功计算后应按所选规格使出口达到要求的平衡状态；TP、PH 等依赖实际支持能力，不是由 UI 在计算结束后补算。依据为 [Unit Operation 规范第 2.1.6—2.1.7 节](https://www.colan.org/wp-content/uploads/2016/05/CO_Unit_Operations_v6.25.pdf)。

“物流对象不实现物性算法”是职责分离，不等于不能提供物性或闪蒸调用入口。Material Object 可将请求交给热力学服务；内部仍可保持“状态数据 + 显式服务”。算法独立于流程拓扑，也不意味着配置不可变或所有任务共享一个可变全局实例。依据为 [Thermo 1.1 规范第 5 节](https://www.colan.org/wp-content/uploads/2015/05/CO_Thermo_1.1_Specification_311.pdf)；实现时同时核对 [官方勘误入口](https://www.colan.org/specifications/thermodynamics-and-physical-properties-interface-specification-v1-1/)。

将物性与单元分开也符合通用模拟架构；例如 [IDAES](https://idaes-pse.readthedocs.io/en/stable/explanations/components/property_package/index.html) 将共享物性参数和各处状态子模型分开组织。这是职责参考，不要求采用其具体类结构。

## CAPE-OPEN 规范参考原件

两套完整说明资料保存在项目所有者的本地资料仓库 `../Private/RadishFlowResearch/`。维护者可按下表核对本地 ZIP，公开读者可从固定提交查看原始目录。互操作代码用于校准 IID 和异常契约的外部示例源码已统一外置至本地 `../ThirdParty/RadishFlow/capeopen-reference/`（公开读者仍可按下方历史提交核对原件）。

| 原目录版本 | 文件数 | 本地 ZIP 的 SHA-256 | 原始目录 |
| --- | ---: | --- | --- |
| `1.0_Y17-07` | 31 | `1bf1217d084785b77210a7af91cc1b71abc1ab1de0d76db8f5249bbd40705cfc` | [固定版本原件](https://github.com/laugh0608/RadishFlow/tree/a26de5b2f1008cbbb78936653fcbd53af017dfe0/adapters/reference/CO_Documentation_set_1.0_Y17-07) |
| `1.1_Y23-12` | 581 | `3c60dba4dcb99e2ef7581d570c50578f23cf6bf1dcb9072f302e7359ea5781d8` | [固定版本原件](https://github.com/laugh0608/RadishFlow/tree/a26de5b2f1008cbbb78936653fcbd53af017dfe0/adapters/reference/CO_Documentation_set_1.1_Y23-12) |

两套 C# 示例附带的 CHM 各有三份。三份不同内容的原件已归入本地资料仓 `RFR-0035`，逐文件清单记录六条原始路径。需要离线查看时按清单取回原件。[CapeOpenMixerExample_CSharp 原始目录](https://github.com/laugh0608/RadishFlow/tree/a26de5b2f1008cbbb78936653fcbd53af017dfe0/adapters/reference/CapeOpenMixerExample_CSharp) · [MyCO-CSharp 原始目录](https://github.com/laugh0608/RadishFlow/tree/a26de5b2f1008cbbb78936653fcbd53af017dfe0/adapters/reference/MyCO-CSharp)

示例附带的 805 份说明文件按主仓相对路径归档至本地资料仓 `RFR-0040`。可按该编号的清单离线恢复，或从同一提交查看[IdealThermo 帮助](https://github.com/laugh0608/RadishFlow/tree/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/COIdealThermoExample/Doc)、[C++ 示例说明](https://github.com/laugh0608/RadishFlow/tree/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/CapeOpenMixerExample_Cpp/CPP%20Source%20Documentation)和 [C# 接口说明及导出副本](https://github.com/laugh0608/RadishFlow/tree/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/CapeOpenMixerExample_CSharp/Documentation)。公开构建和测试不依赖这些归档。

### 历史参考工程与校准源码

2026-12-24 将两个独立 C# 参考工程按原路径分别归档。公开构建和测试均不依赖这两个工程。下列固定提交与归档时的目录内容一致。

| 历史目录 | 本地资料编号 | 恢复范围 |
| --- | --- | --- |
| [CapeOpen-NeqSimExcel](https://github.com/laugh0608/RadishFlow/tree/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/MyCO-CSharp/CapeOpen-NeqSimExcel) | `RFR-0041` | 275 个文件。原快照缺少 `NeqSim.sln` 引用的五份 `.csproj`。 |
| [MyMixerTest](https://github.com/laugh0608/RadishFlow/tree/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/MyCO-CSharp/MyMixerTest) | `RFR-0042` | 70 个文件。保留自研混合器、工程内的 CapeOpen 副本、注册与安装工程。 |

两份归档均已独立解压，逐文件与源快照比对一致。NeqSim 原归档保持不变。研究仓另存同版本的三份补件（`RFR-0043`），合计可恢复该上游提交跟踪的 278 个文件。余下两份仅有跨版本参考（`RFR-0044`），未并入同版目录。未验证历史工程的构建、注册或宿主运行。

正式适配层的三份校准源码位于 `../ThirdParty/RadishFlow/capeopen-reference/`。以下历史文件与迁出前的版本一致。

- [接口标识](../../adapters/dotnet-capeopen/RadishFlow.CapeOpen.Interop/Guids/CapeOpenInterfaceIds.cs)依据 [COGuids1.cs](https://github.com/laugh0608/RadishFlow/blob/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/CapeOpenMixerExample_CSharp/CapeOpen/COGuids1.cs) 和 [ThrmIDL.cs](https://github.com/laugh0608/RadishFlow/blob/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/MyCO-CSharp/CapeOpen/CapeOpen/ThrmIDL.cs)。
- [异常码](../../adapters/dotnet-capeopen/RadishFlow.CapeOpen.Interop/Errors/CapeOpenErrorHResults.cs)依据 [errorIDL.cs](https://github.com/laugh0608/RadishFlow/blob/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/CapeOpenMixerExample_CSharp/CapeOpen/errorIDL.cs)。

## 互操作方向与符合性证据

| 方向 | 当前状态 | 证据边界 |
| --- | --- | --- |
| 外部 PME → RadishFlow Unit Operation PMC → Rust | 已有自有 PMC、注册工具与 DWSIM / COFE 样例验证 | 只覆盖记录中的宿主、接口版本与场景 |
| RadishFlow → 第三方 Unit Operation / Property Package | 未实现正式宿主加载链路 | SampleHost 是自有组件的消费样例，不是任意第三方组件宿主 |
| 外部自动化 → RadishFlow 工程命令 / 查询 | CLI 已有受控能力，通用 COM Automation 待实施 | 与 CAPE-OPEN 的单元 / 物性接口分别验收 |

Windows COM 的组件发现依赖已注册的类别与类标识，之后才是激活和接口协商，不以扫描 DLL 代替。未来宿主侧还须定义 Material Object、组分 / 相态与基准映射、Simulation Context、线程 / 引用释放和持久化职责。按 [模型装配专题 MC3](../topics/modeling/model-catalog-and-runtime.md#分阶段切片) 选定真实场景后，再建立宿主侧实施范围；当前不增加注册或加载行为。

架构职责合理、接口兼容、工程数值可信分别建立证据：源码分层不能证明标准符合性，COM 激活不能证明完整互操作，宿主计算成功不能证明物性准确或能量守恒。对外符合性说明应列明接口、版本、支持 / 不支持范围与测试场景，不使用“全面兼容任意 PME”的概括。数值证据归 [热力学模型](../thermo/mvp-model.md#验证证据与缺口)。

## PMC 单入口、单出口物料契约

2026-11-13 所有者确认：固定 `Feed / Product` 端口只封装恰好一个物料入口、一个物料出口的内部工程，允许多个内部单元。配置校验拒绝多入口、多出口、无出口、重复来源 / 去向、缺失引用和孤立流股，并报告实际边界 ID。原气液双出口闪蒸样例不再自动合并；本轮不扩展动态端口。

- `Validate()` 检查工程形状、连接、物料接口、组分身份及宿主相目录，不要求上游已经算出物料状态。`Calculate()` 每次重新读取 Feed，在本次 JSON 副本中覆盖入口并清除旧相态；读失败不消费保存进料，不改宿主 Feed 或保存的工程参数。
- 宿主与工程组分按无歧义的一一映射匹配，包含零含量组分；物性包与工程使用相同的精确 ComponentId 集合。显式别名表目前覆盖 water / ethanol / methane / ethane 及其 CAS；不推断分子式或去标点后的名称。身份元数据冲突、重复、缺失和额外组分均拒绝。
- 温度、压力为正有限数，总摩尔流量有限且非负。组成长度必须一致、各项非负且有限，`|Σz−1| ≤ 1e−10`；只修正此容差内完整组成的舍入偏差。
- 在调用前按接口选择 Thermo 1.1 或 1.0。若支持 1.1，就要求其必要伴随接口齐全；已选路径读取或计算失败，不转向另一协议、另一 basis 或默认状态重试。
- 唯一内部出口的组成、总流量和 TP 通过校验后才写 Product。Thermo 1.1 从 `ICapeThermoPhases.GetPhaseList` 读取候选相，先 `ClearAllProps` 再以 `CAPE_UNKNOWNPHASESTATUS` 提交候选相，随后写规格、`CheckEquilibriumSpec` 和闪蒸；1.0 当前接口没有该方法，重写完整规格后必须完成 `CalcEquilibrium("TP")` 及回读。任一必要调用失败均使本次计算失败，不补相态或伪造平衡标志。
- 发布成功要求整体 TP / 总流量与请求一致（相对容差 `1e−8`），组成绝对偏差不超过 `1e−10`，存在相及其组成 / 相分率有效、各相加权组成闭合；1.1 存在相还须报告 `CAPE_ATEQUILIBRIUM`。这些是接口后置条件，不是物性精度证明。
- Feed→Heater 已验证零流量保持零，仍需有效组成、TP 和平衡调用；内部模型若拒绝该工况，传播模型错误。COM 写入不原子：中途失败可能留下部分更新，报告明确说明未回滚，不发布成功结果。
- `Streams / Steps` 保留 native 求解证据；`DeliveredProduct` 保存宿主平衡后核对的状态，Product 物料视图使用它；成功报告注明 `native-rf-ffi` 与 `host-equilibrium/Thermo1.x` 来源。两套物性结果不混成一份相态或焓值。
- 配置或连接改变会使结果失效；本次失败清空当前结果并发布失败报告；恢复后必须重新计算。保留原始 HRESULT / CAPE-OPEN 错误类别及调用上下文。组件 GUID、标准接口签名、端口名称、Rust ABI 和项目 schema 不变。

验收矩阵、当前状态与证据统一归 [PMC 专题](../topics/capeopen-pmc-adapter.md#物料边界与成功语义治理)。[Unit Operation 勘误](https://www.colan.org/wp-content/uploads/2016/06/Errata_UO1.0_1.0.0015.pdf)要求出口平衡及零流量有效组成；[Thermo 勘误](https://www.colan.org/wp-content/uploads/2016/06/Errata_1.1_2.0.0009.pdf)区分平衡与额外物性求值，本轮不宣称校验了所有焓等性质。

## COM、COBIA 与 COMBIA

COBIA（CAPE-OPEN Binary Interop Architecture）是跨平台中间件方向，COMBIA 是 COBIA 与 COM 的互操作桥。官方要求支持既有 COM 组件；桥接限 Windows，不能由此把 COM PMC 直接变成跨平台组件。官方 2025-06-04 的 COBIA 1.2.1.2 公告包含 Linux / Windows 修复；这不表示 CAPE-OPEN 已弃用 COM，也不代表每个 PME 支持 COBIA。见 [官方项目说明](https://www.colan.org/experiences-projects/cape-open-binary-interop-architecture-cobia/)与[发布公告](https://www.colan.org/news/cobia-1-2-1-2-released/)。

当前继续维护 `.NET 10` COM 适配层。2026-11-13 已完成只读可行性评估，所有者确认先归档结论与分阶段计划，**暂不接入 COBIA、不安装 SDK**。实施状态统一见 [COBIA 分阶段接入计划](../topics/capeopen-pmc-adapter.md#cobia-分阶段接入计划)，开发与目标平台证据口径见 [平台分工](pme-validation.md#开发平台与验收平台)。

### 平台与工具链评估（2026-11-13）

以下为官方公开资料与 Rust 绑定源码的静态评估，未安装或运行 COBIA。设计目标、可获取产物、成功构建与真实互操作分别建立证据；未找到公开证据不等于确定不支持。

| 平台 | 本次可确认的证据 | 接入判断 |
| --- | --- | --- |
| Windows | 有公开 Runtime / SDK 和 COMBIA，最早落地的平台；具体包的 CPU 架构与宿主位数仍需核验 | 优先建立 Windows x64 互操作基线 |
| Linux x64 | 官方称 Linux 已有可工作的实现，2025 年发布修复包含 Linux；本次公开下载页未列 Linux 包，未实测架构 | 技术可行性较高，获取、构建与部署条件待落实 |
| Linux ARM64 | 未找到明确的官方发布产物与测试矩阵 | 不从 Linux 支持推导 ARM64 已支持 |
| macOS Intel / Apple Silicon | 官方列为平台方向；2024 年报告仍列目录、WindowID 和 Framework 分发待办；未找到当前公开 macOS 包或 ARM64 验收证据 | 先做独立可行性验证，暂不承诺产品支持 |
| Windows ARM64 | 未找到 COBIA 原生 ARM64 的明确发布与验收证据 | 原生 ARM64 与 x64 仿真分别记录，不能代替 Windows x64 PME 验收 |

依据：[2024 年平台与语言绑定报告，第 22—23 页](https://www.colan.org/wp-content/uploads/2024/12/Full-Deployment-COBIA-is-production-ready.pdf)、[2025 年发布说明](https://www.colan.org/news/cobia-1-2-1-2-released/)、[官方下载页](https://colan.repositoryhosting.com/trac/colan_cobia/downloads)。本次下载页列稳定版 `1.2.1.2` 和候选版 `1.2.2.1`；候选版不作为已验收生产基线。后续实施前重新核实版本、架构和上游支持范围。

[AmsterCHEM Rust 绑定](https://www.amsterchem.com/cobiarust.html)已有物性包和单元操作示例，可作为独立 Rust 适配层的候选。其 [构建脚本](https://github.com/jvbaten/rust_cobia/blob/main/cobia/build.rs)依赖 COBIA SDK、Clang / bindgen，并编译和运行生成器；存在非 Windows 分支不证明 macOS ARM64 可用，也不证明交叉编译开箱即用。2024 年官方报告仍将 .NET 绑定列为待研究方向，本次未找到足以确认其成熟交付的较新依据，暂不依赖该路线。

Rust 绑定项目采用 MIT 许可；COBIA Runtime 可免费使用和再分发，官方说明 COBIA 源码访问面向 CO-LaN 成员。绑定许可不能推导 Runtime 源码公开或任意移植 / 分发条件；获取与分发约束须在技术验证前落实。见 [绑定仓库](https://github.com/jvbaten/rust_cobia)与[官方项目说明](https://www.colan.org/experiences-projects/cape-open-binary-interop-architecture-cobia/)。

### 后续适配方向

- 保留当前 `Windows COM PME → .NET COM 适配层 → rf-ffi → Rust Core` 链路。未来候选为 `COBIA PME → 独立 COBIA 适配层 → 共享执行契约 / Rust Core`；Windows COMBIA 桥接另验，达到目标 PME 等价能力前不替换现有 COM 层。
- COBIA 接口指针、对象生命周期、注册、线程 / 回调与错误转换留在外部适配层；Rust Core 继续使用领域数据和服务，不接收 COM 或 COBIA 运行时类型。
- 共享单入口单出口、完整组分映射、输入副本和成功 / 失败契约；宿主对象读取、出口发布及协议错误转换分别适配。新增适配不复制另一套求解编排；当前 `rf-ffi` 仍走顺序模块入口，正式扩展前先明确与 Studio 共用的执行范围及版本化边界。
- 首片优先对外提供自有 Unit Operation PMC。RadishFlow 加载第三方 PMC 属于独立宿主能力，仍按 MC3 立项，不由 COBIA 接入自动获得。
- 宿主、组件及其 native 依赖都须有目标系统 / CPU 架构实现。COBIA 不把 Windows COM DLL 直接变成 macOS / Linux 组件，也不代替商业 PME 厂商的平台支持与许可证条件。

## 黑箱组件与多策略求解

2026-09-29 确认未来外部模型按实际能力参与 [多策略装配](../topics/modeling/solver-strategies-and-assembly.md)，当前尚未实现第三方宿主或相应桥接。只有 `Calculate()` 的组件首先提供局部求解；它不自动提供内部方程、导数或动态状态。

在可重复求值且状态可隔离时，可估计模块响应供联立模块使用，或封装 `y - G(x) = 0` 作为黑箱残差。每次求值仍调用组件，必须计入局部收敛、物性和导数成本；这种封装不等于取得内部方程或获得完整 EO 能力。

桥接前须明确输入材料副本、可变状态的重置 / 重建、固定规格、失败后恢复、线程 / 引用释放和误差控制。数值扰动不得修改活动工程或共享入口对象；无法保证调用隔离、重复性或所需精度时，应拒绝相应策略，不能复用旧输出伪造残差。COM apartment 约束不会因联立求解而消失，Rust 内仍不传递 COM 对象。

[CAPE-OPEN Numerical](https://www.colan.org/specifications/) 定义方程集合对象相关概念；[Unit Operation 规范附录 10](https://www.colan.org/wp-content/uploads/2016/05/CO_Unit_Operations_v6.25.pdf) 讨论 EO 扩展，并说明该分析在当时未完成原型验证。普通 Unit Operation 兼容不能据此推导组件支持方程集合接口，当前 PMC 测试也不作为未来 EO 宿主验收。

## 第一阶段原则

第一阶段 CAPE-OPEN 边界必须遵守以下原则：

- Rust 不直接处理 COM
- COM 和 CAPE-OPEN 适配全部放在 `.NET 10`
- 第一阶段只导出自有 Unit Operation PMC
- 第一阶段不支持加载第三方 CAPE-OPEN 模型
- `.NET 10` 负责把 Rust 错误映射为 CAPE-OPEN/ECape 语义

## 规范真相源

RadishFlow 的 CAPE-OPEN 适配层不以任何单个示例项目为蓝本，而以官方规范为唯一真相源，并按“行为语义”和“二进制接口形状”分层校准：

- 官方 CAPE-OPEN PDF 规格书与对应 errata / clarifications 是行为语义真相源
- 官方 IDL、Type Libraries 与 Primary Interop Assemblies 是 COM 接口形状、GUID、签名与 marshalling 真相源
- 官方安装包与已发布接口分发版本可作为本地校准和互操作验证输入，但不改变本仓库当前阶段边界
- 官方示例代码、历史参考实现与外部开源项目只作参考，不作为 RadishFlow 的设计真相源

这意味着：

- 对外暴露给 PME 的 COM / CAPE-OPEN 面，必须尽量严格对齐标准接口、生命周期、调用顺序、异常语义和注册类别
- 对内的领域模型、求解接口、FFI 输入输出和状态机，仍保持 RadishFlow 自主设计，只要不破坏标准兼容面
- 不能因为某个示例项目里“顺手带了某种写法”，就把非标准行为、额外属性或历史包袱直接带入正式接口

## 实现策略

当前阶段 CAPE-OPEN 相关实现遵守以下分层策略：

- Rust Core 只负责对象模型、物性、闪蒸、求解和稳定 ABI，不承载 COM 语义
- `rf-ffi` 只暴露句柄、基础数值、UTF-8 字符串、JSON 快照和稳定错误码
- `RadishFlow.CapeOpen.Interop` 负责沉淀标准接口骨架、GUID、HRESULT 与 ECape 语义契约
- `RadishFlow.CapeOpen.Adapter` 负责把 Rust ABI 收口为 .NET 可消费能力，并映射到 CAPE-OPEN 语义
- `RadishFlow.CapeOpen.UnitOp` 负责最小自有 Unit Operation PMC 骨架，不提前扩张到完整 Thermo PMC 或第三方模型加载

工程、程序集、托管命名空间与 IDL / TLB 文件使用 `RadishFlow.CapeOpen.UnitOp`。保留[已冻结的注册标识](../../adapters/dotnet-capeopen/RadishFlow.CapeOpen.Registration/README.md#当前冻结的组件标识)、类型库名称和 GUID。原有注册记录仍指向旧路径，重建工程不会更新注册表。历史 PME 记录保留当时的路径和标识。

对外与对内的自由度边界应明确为：

- 对外接口不乱加非标准语义
- 对内可以保留 RadishFlow 自己的状态机、配置模型、诊断结构和调用编排
- 一切内部抽象都必须隐藏在标准 CAPE-OPEN 兼容面之后，而不是反向污染 Rust 核心

## Rust 与 .NET 的运行时边界

Rust 与 `.NET 10` 之间的正式边界应保持简单稳定：

- 句柄
- 基础数值
- UTF-8 字符串
- JSON 快照
- 明确的错误码

当前第一版 `rf-ffi` 应进一步冻结为以下约束：

- 对象跨边界一律优先使用句柄式生命周期，不直接传递 Rust 结构体
- 字符串跨边界一律使用 UTF-8 编码，并明确由哪一侧负责分配与释放
- 数组跨边界只允许使用“指针 + 长度”形式，并明确只读/可写与所有权规则
- 复杂配置、求解输入输出快照和可扩展元数据优先通过 JSON 传递
- 错误先在 Rust 内部表达为稳定错误类型，再映射为错误码与可选诊断文本

截至 2026-04-14，`rf-ffi` 已开始落地第一版最小运行时边界，当前已实现并冻结以下最小 ABI：

- `engine_create`
- `engine_destroy`
- `engine_last_error_message`
- `engine_last_error_json`
- `rf_string_free`
- `flowsheet_load_json`
- `property_package_load_from_files`
- `property_package_list_json`
- `flowsheet_solve`
- `flowsheet_get_snapshot_json`
- `stream_get_snapshot_json`

当前这版 ABI 的额外口径为：

- 输入字符串使用 `pointer + length` 传入，解释为 UTF-8
- 输出字符串由 Rust 侧分配为 UTF-8 C string，并统一通过 `rf_string_free` 释放
- 最近一次错误当前同时支持文本导出和结构化 JSON 导出，后续 `.NET` 适配层不必只靠错误文本分支
- `flowsheet_load_json` 只加载工程 v1 / v2 的 `StoredProjectFile` JSON。装载成功清空快照，装载失败保留原工程与快照。
- `property_package_load_from_files` 当前允许把本地 `manifest.json + payload.rfpkg` 注册到 engine 内的 package registry
- `property_package_list_json` 当前导出 engine 内可用 package manifest 列表，供上层列包与选包
- `flowsheet_solve` 按显式 `package_id` 选包，以无回路计划调用 [共享执行入口](../topics/modeling/solver-strategies-and-assembly.md#共享稳态执行契约)。求解成功替换快照。
- `flowsheet_get_snapshot_json` 与 `stream_get_snapshot_json` 分别导出已加载工程最近成功的整份快照与单股结果。后续求解失败时，该快照仍可读取。本次求解是否成功以 `flowsheet_solve` 返回状态为准。
- 返回状态码当前分为两层：FFI 前置错误（如空指针、非法 UTF-8、未加载 flowsheet / 未生成 snapshot）与 `rf_types::ErrorCode` 映射的内核错误；结构化错误 JSON 当前会额外带出 `ffiStatus`、`code`、`diagnosticCode`、`relatedUnitIds`、`relatedStreamIds` 与 `relatedPortTargets`
- 三单元及以上回路触发通用 `solver.topological_ordering` 时，`flowsheet_solve` 返回 `RfFfiStatus::InvalidInput`（100）。`engine_last_error_json` 保留诊断码，`relatedUnitIds` 包含受阻单元，`relatedStreamIds` 和 `relatedPortTargets` 携带回路流股及入口。[Rust C ABI 回归](../devlogs/2026-12/2026-W50.md#2026-12-08-af4-af5-多单元回路诊断)
- 无回路求解的组分校验错误携带出错流股身份。求解步骤合并被消费与明确关联的流股并去重，Feed 无入口时仍在 `relatedStreamIds` 返回出错的出口流股。托管契约验证该流股、单元 ID 和诊断码经异常映射进入 `UnitOperationCalculationFailure`。 [托管回归](../../adapters/dotnet-capeopen/RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.NativeExecution.cs)
- 固定 K TP 的相分率不唯一或数值不确定均由 `flowsheet_solve` 返回 `RfFfiStatus::Flash`（105）。`engine_last_error_json` 保留对应 `diagnosticCode`、实际失败单元 `relatedUnitIds` 和相关流股 `relatedStreamIds`。按最近成功快照规则处理失败回执。此证据覆盖 Rust C ABI。[实测记录](../devlogs/2026-12/2026-W50.md#2026-12-07-p3-固定-k-tp-正式接入)
- 物性包文件加载验证 manifest / payload 的注册资格。求解所需热力学数据缺失时，`flowsheet_solve` 返回对应内核状态，例如 `RfFfiStatus::Thermo` 与 `ffiStatus=thermo`。

当前这版运行时仍是最小实现，额外明确以下暂时约束：

- engine 当前内置一份与仓库示例 flowsheet 对齐的 demo property package，用于打通 Rust Core 调用链
- engine 当前同时允许从本地 `manifest/payload` 文件注册真实 package；相同 `package_id` 会覆盖当前 registry 中已有条目
- 当前还未引入 auth cache、本地缓存目录、COM 注册流程或 CAPE-OPEN 接口编排
- 当前 `rf-ffi` 仍已导出整份 `SolveSnapshot` JSON 与单股 stream snapshot JSON，但 `UnitOp` 对外结果面已先收口为两条最小契约：成功时是 `status / summary / diagnostics`，失败时是 `error / requestedOperation / nativeStatus / summary`；不再直接把整份 snapshot JSON 或 native error JSON 作为 PMC 公开结果面
- 当前 `UnitOp` 之上又已补出统一只读查询面 `GetCalculationReport()`，把“尚无结果 / 最近成功 / 最近失败”收口到单一 report DTO，供后续最小 host / PME 只读消费面复用
- 在该统一查询面之上，当前又补出 `GetCalculationReportState()` 与 `GetCalculationReportHeadline()` 两条最小标量元数据入口，让后续最小 host / PME 可直接读取报告状态与标题，不必先消费自定义 DTO
- 在该元数据面之上，当前又补出 `GetCalculationReportDetailKeyCount()`、`GetCalculationReportDetailKey(int)` 与 `GetCalculationReportDetailValue(string)` 这一组最小 detail 键值读取入口，让后续最小 host / PME 既可枚举稳定 detail key，又可按 key 读取值，而不必再从展示文本里反解析 `status`、`highestSeverity`、`diagnosticCount`、`requestedOperation` 或 `nativeStatus`
- 当前又已把 stable detail key 清单正式冻结到公开 catalog `UnitOperationCalculationReportDetailCatalog`，用来声明 success / failure 两条路径的 canonical key 顺序，避免宿主只能靠 README 或周志文本猜测 key 名字
- 在该 report DTO 之上，当前又补出 `GetCalculationReportLines()` 与 `GetCalculationReportText()` 两条最小宿主可显示文本面，优先把 headline/detail lines 的拼接责任留在 PMC 内部，而不是继续让最小 host / PME 自己重复组织显示字符串
- 在该文本面之上，当前又补出 `GetCalculationReportLineCount()` 与 `GetCalculationReportLine(int)` 两条标量读取入口，让后续最小 host / PME 可以按“line count + line(index)”逐步读取报告文本，而不提前要求消费自定义 DTO 或整段拼接文本
- 在上述公开 report API 之上，当前又补出 `UnitOperationHostReportReader -> UnitOperationHostReportPresenter -> UnitOperationHostReportFormatter` 三级库内 helper，把最小宿主读取、展示模型与分区格式收口为稳定复用层，而不是继续给 PMC 主类追加 convenience accessor
- 在上述 report/configuration/action-plan/port-material/execution readers 之上，当前又补出 `UnitOperationHostSessionReader`，把统一宿主整体视图继续收口到库内；最小 host 现在可以一次读取 configuration、action plan、port/material、execution 与 report，并直接复用 canonical session state 与 `IsReadyForCalculate / HasBlockingActions / HasCurrentResults / RequiresCalculateRefresh / HasFailureReport / RecommendedOperations` 这类摘要，而不必在外部再协调多次读取并拼一层私有 session state
- 在这组 readers 之上，当前又补出 `UnitOperationHostViewReader`，把 configuration/action plan/port-material/execution/report/session 六块正式 host view 继续收口到单一快照，避免 action execution、validate、calculate 三条宿主路径各自重复补读和拼装
- 在 action plan 与 action execution dispatcher 之间，当前又补出 `UnitOperationHostActionExecutionRequestPlanner`，把“哪些 action 已能执行、哪些 action 仍缺 parameter value 或 port object、哪些 action 只是 lifecycle 提示或 terminal unsupported 状态”收口成正式 request plan；这层只消费宿主显式提供的输入，不替宿主选择 flowsheet JSON、package id、连接对象或生命周期调用时机
- 在 request plan 与单次 action execution 之上，当前又补出 `UnitOperationHostActionExecutionOrchestrator` 与正式 `FollowUp` 模型，把“执行 ready requests 后宿主下一眼该看什么、下一步该补输入/做 validate/做 calculate 还是只剩 lifecycle/terminated”继续收口为正式 result；这层统一返回 request plan、execution batch outcome、刷新后的 host view，以及 `LifecycleOperation / ProvideInputs / Validate / Calculate / CurrentResults / Terminated` 六类 follow-up，但仍不负责 `Initialize / Validate / Calculate / Terminate`
- 在 action execution 之外，当前又补出 `UnitOperationHostValidationRunner` 与 `UnitOperationHostCalculationRunner`，把 `Validate()` / `Calculate()` 之后的正式 `host view + follow-up` 一并收口到库内；最小 host 现在不必在调用后继续手工补读 `session/report/execution` 再判断下一步
- 在 validation/calculation outcome 之上，当前又补出 `UnitOperationHostRoundOrchestrator`、`UnitOperationHostRoundRequest`、`UnitOperationHostRoundOutcome` 与 `UnitOperationHostRoundStopKind`，把“可选 action execution -> 可选 supplemental object mutations -> 可选 validate -> 可选 calculate”这一条最常见宿主 round 主路径继续收口为正式结果；这层统一返回 initial/final host views、可选 phase outcome、最终 follow-up 与 stop kind，但仍不扩张成完整 smoke driver 或 PME 生命周期框架
- 在独立 `SampleHost` 之上，当前又补出 `PmeLikeUnitOperationHost / PmeLikeUnitOperationSession / PmeLikeUnitOperationInput` 薄宿主入口，把外部宿主最常见的“打开 unit session -> 提供 flowsheet/package/port material object -> 执行正式 host round -> 读取正式结果 -> 关闭 session”整理为更接近 PME host 的最小接线蓝本；这层只复用正式 reader / planner / round outcome，不复用 `SmokeTests` driver DSL
- `UnitOp` 内部当前又已把 `_initialized / _terminated / _disposed` 三布尔状态收口为 `UnitOperationLifecycleState`，并将 `EvaluateValidation()` 与 `Calculate()` 各自拆成显式阶段 helper；validation/calculation/report 的状态迁移也已统一进入正式 transition helper，避免宿主主线继续推进时出现隐式状态漂移

当前不允许在边界上直接传递以下内容：

- COM 接口对象
- `IDispatch`
- `VARIANT`
- `SAFEARRAY`
- 复杂对象图

## 当前仓库阶段约束

截至 2026-04-22，`.NET 10` 适配层已从“纯目录占位”推进到“薄适配 + 冒烟闭环 + 最小互操作语义骨架 + 正式 host-facing 消费面 + PME-like 薄宿主样例 + 带执行门控的 Registration 工具”，但仍未进入默认 COM 注册、PME 自动化互调或第三方 CAPE-OPEN 模型加载。

截至 2026-04-24，当前又已把 `DWSIM / COFE` 兼容性问题进一步收敛到 `TypeLib` 层：

- `ProgID / CLSID / CurVer / CapeDescription / Programmable / ThreadingModel` 等 discovery 所需注册树已基本补齐
- `CoCreateInstance` 当前已可成功，说明 COM class 激活不再是首要阻塞
- `DWSIM / COFE` 的真实阻塞点已转为晚绑定 `IDispatch` 首次调用时报 `0x80131165 Type library is not registered`
- 当前仓库已补入冻结的 `IDL` 真相源、可脚本再生成的 `TLB` 产物与 `scripts/gen-typelib.ps1`；`Registration` dry-run / execute 当前也已正式纳入真实 `UnitOp` 输出目录解析、`comhost runtime layout` 预检、`TypeLib GUID/version` 预检、`RegisterTypeLib(ForUser)` / `UnRegisterTypeLib(ForUser)` 调用，以及 `TypeLib` 树备份/回滚
- 同日真实复验又确认 `pwsh` 的 `0x800080A5` 来自宿主已预加载的 `.NET 9.0.10` 与当前 PMC 目标 `.NET 10.0.0` runtime 不兼容，因此后续 native COM 探测不应默认使用 `pwsh`
- 当前新的未完成项已从“如何完成标准 TypeLib 注册”进一步收口为“在 `Windows PowerShell 5` / PME 这类 classic late-bound 宿主下补齐剩余 typelib 兼容细节，并重新完成 `DWSIM + COFE` 人工复验”

截至 2026-04-25，`Windows PowerShell 5` 下的默认 late-bound `ICapeUtilities` 探测已继续推进：

- `Interop` / `UnitOp` 程序集当前均显式声明与冻结 TLB 一致的 assembly-level `Guid / TypeLibVersion`
- `RadishFlowCapeOpenUnitOperation`、parameter/port collection、parameter/port placeholder 当前均已补出显式 `ComDefaultInterface`
- `New-Object -ComObject`、`Initialize()`、`Parameters.Count()`、`Parameters.Item(1).Specification` 与 `Terminate()` 已通过，先前 `0x80131165` 不再复现
- `ICapeUnit` 当前通过 `QueryInterface` 返回 `S_OK`，但 `Ports / Validate / Calculate` 仍需要真实 PME 或强类型宿主路径复验
- 当前已补入最小 `ICapeUnitReport` 接口、主类实现与 IDL/TLB 描述，`ProduceReport(ref string)` 复用既有 `GetCalculationReportText()`，用于加固 PME activation 阶段可能读取 report 的调用面
- 当前新的未完成项已从“补齐剩余 typelib 兼容细节”进一步收口为“重新完成 `DWSIM + COFE` 人工复验，并按真实调用点分类记录失败”

以下为 2026-04 的历史 `DWSIM / COFE` 复验结论，不覆盖 2026-11-13 收紧后的物料契约；新单出口样例仍须复验：

- 先前的 hard crash、`0x80131165`、COFE material object release warning 与 DWSIM vtable/parameter-spec 卡点均已推进到明确修正点，并由用户侧 trace 复验确认。
- `DWSIM / COFE` 当前均已能发现、实例化、放置当前 PMC，并连接 `Feed / Product` material streams。
- `DWSIM / COFE` 当前均已能在 water/ethanol 复验样例下完成 `Validate / Calculate` 并收敛；COFE 侧已确认 Product material 写回、CAPE-OPEN 1.1 `CalcEquilibrium(TP)` 与入口 Feed material 覆盖路径共同消除了先前的 outlet not flashed 与 mass balance 警告。
- `ICapeUtilities.SimulationContext` setter 必须继续保持 raw `IntPtr`，避免 DWSIM 在进入 setter 前触发 CLR interface marshaler；`ICapeUtilities` 前序 vtable 必须继续保持 DWSIM setter-only PIA 兼容顺序：`parameters get -> simulationContext set -> Initialize -> Terminate -> Edit`。
- COFE 需要的 `SimulationContext` getter 继续作为 `Edit` 之后同 `DispId(2)` 的 late-bound 兼容面保留；该 getter 返回非空 placeholder 只是 activation 兼容面，不代表实现完整 COSE utilities。
- 对照本地 DWSIM `CapeOpenUO.GetParams()`，DWSIM 直接把 `myparms.Item(i)` 返回对象 cast 成 `ICapeIdentification`、`ICapeParameterSpec`、type-specific spec 与 `ICapeParameter`；因此 parameter placeholder 本身必须继续实现 `ICapeParameterSpec` 与 `ICapeOptionParameterSpec`，并继续保留标准 `Specification` 对象入口。
- COFE trace 中 `Validate()` 返回 "Required parameter `Flowsheet Json` is not configured." 属于 MVP 必填参数未配置时的预期 invalid 结果，不再视为 discovery、activation、placement 或 connection blocker；参数完整配置后 `Validate()` 与 `Calculate()` 已完成真实复验。
- DWSIM 日志中的 `AutomaticTranslation.AutomaticTranslator.SetMainWindow(...)` `NullReferenceException` 属于 DWSIM 主窗口 extender 初始化路径，发生在 RadishFlow UnitOp activation 前；当前只记录为宿主侧启动噪声。

历史阶段记录：2026-04-27 曾将 CAPE-OPEN / PME 主线阶段性冻结；以下记录当时的范围取舍。2026-09-12 起按 [适配层专题](../topics/capeopen-pmc-adapter.md) 恢复可靠性与接口契约迭代，第三方模型等范围扩展仍按专题评审：

- 当前以 `DWSIM / COFE` 人工验证记录、`ContractTests`、`SampleHost`、受控注册脚本和 `scripts/gen-typelib.ps1` 作为 M5 回归基线。
- 除非出现明确回归，不再主动扩张新的 PME 兼容接口、PME 自动化互调、完整 OLE 持久化、out-of-proc COM shim、完整 Thermo PMC 或第三方 CAPE-OPEN 模型加载。
- 后续 CAPE-OPEN 变更应优先是回归修复、验证脚本维护、文档校准或官方接口真相源对齐，不再把主开发节奏继续压在单个 PME 的边角行为上。
- 主线开发应回到 RadishFlow 自身的最小桌面工作台闭环：打开示例项目、展示 flowsheet / run 状态、触发求解、查看结果和诊断。

当前允许推进的内容：

- 文档
- 目录结构
- README 说明
- 依据官方规格书、errata、IDL、TLB、PIA 对最小接口骨架和异常语义做持续校准
- 最小 `.NET 10` `LibraryImport` / PInvoke 薄封装
- 最小 `.NET 10` smoke console，用于验证 `rf-ffi` 调用闭环
- `RadishFlow.CapeOpen.Interop` 中最小 `ICapeIdentification`、`ICapeUtilities`、`ICapeUnit` 接口骨架
- `ICapeUtilities` / `ICapeUnit` 的最小 `IDispatch` marshalling 形状校准
- 已确认 CAPE-OPEN interface/category GUID 常量唯一来源
- 第一版 ECape 异常基类、HRESULT 常量与语义化异常类型
- `ECapeRoot` / `ECapeUser` / `ECapeBadInvOrder` / `ECapeBadCOParameter` 等最小异常契约、IID 与 DispId 校准
- `RadishFlow.CapeOpen.UnitOp` 中不含注册的最小 PMC 类骨架、状态机与内部配置入口
- `UnitOp` 中用于 `Ports` / `Parameters` 的最小占位对象集合，以及基于对象状态的 `Validate()` 前置检查
- `UnitOp` 中经由 `RadishFlow.CapeOpen.Adapter` 调用 `rf-ffi` 的最小 `Calculate()` 求解接线，以及基于 native snapshot JSON / error JSON 材料化出的最小成功结果契约与失败摘要契约
- `UnitOp` 中基于上述结果对象继续收口出的最小只读 result/report access，以及建立在其上的标量元数据入口、可枚举 detail 键值读取入口、最小文本导出面与标量逐行读取入口，不要求外部宿主自己拼装成功结果、失败摘要或 headline/detail 文本
- `UnitOp` 中最小 `ICapeUnitReport` 兼容面，用于让 PME 能枚举默认报告、读取/设置 selected report，并通过标准 `ProduceReport(ref string)` 取得同一份 calculation report 文本
- `UnitOp` 中最小 `IPersistStreamInit` / `IPersistStorage` / `IOleObject` 兼容面，用于让 PME 在把 Unit Operation 加入 flowsheet 画布、做持久化探测或 OLE container embedding 探测时能稳定取得 CLSID、初始化新对象、读取 user type、设置 host/client site 和尺寸；当前不引入真实持久化、可视嵌入或 in-place activation，也不把 PME / OLE 语义下沉到 Rust core
- 建立在公开 report API 之上的库内宿主消费 helper，以及基于该 helper 的最小 sectioned host report 口径
- 建立在 configuration/action-plan/port-material/execution/report 正式快照之上的库内统一 host session snapshot，用于减少外部宿主在边界层重复汇总整体状态
- 建立在 action plan 之上的 action execution request planning helper，用于把宿主输入显式规划为可执行 request batch，并报告 missing inputs / lifecycle-only / unsupported action；该 helper 是库内正式边界，区别于 smoke driver 的完整生命周期编排
- 建立在 action execution / validation / calculation outcome 之上的 host round orchestration helper，用于把最常见的宿主 round 主路径收口到统一结果；该 helper 是库内正式边界，但不替代 smoke driver、PME adapter 或完整工作流框架
- 独立的 `RadishFlow.CapeOpen.UnitOp.SampleHost` console，用于演示外部 host 如何只复用正式 `host view / request planner / round outcome / session-report-execution-material readers`，而不依赖 smoke driver
- `SampleHost` 内的 PME-like 薄宿主 session，用于把上述正式消费路径整理成更接近真实 PME host 的入口形状；它仍不做 COM 注册、不驱动外部 PME、不加载第三方 CAPE-OPEN 模型，也不把完整 PME 生命周期框架提前塞进 `UnitOp`
- `UnitOp` 中的 `UnitOperationComIdentity`，用于冻结自有 MVP Unit Operation PMC 的 `CLSID / ProgID / Versioned ProgID` 与 COM-visible class 元数据
- `RadishFlow.CapeOpen.Registration` 当前已从纯 dry-run/preflight console 前推为“默认 dry-run、显式 `--execute` 才写入”的受限执行工具；它会继续输出组件注册计划、CAPE-OPEN categories、已实现接口清单，以及 `register / unregister`、`current-user / local-machine` 下的 registry key plan，但默认仍不写注册表
- registration plan 当前明确把 `.NET comhost` 路径解析列为执行前 `Verify` 步骤，不把旧 `.NET Framework` `mscoree.dll` 注册口径写成未来事实；preflight 当前会确认真实 `UnitOp` 输出目录中的 `RadishFlow.CapeOpen.UnitOp.comhost.dll` 路径、PE 机器类型、`UnitOp.runtimeconfig/deps` sidecar、当前进程位数、scope 权限口径、目标 registry key 现状和备份范围
- `Registration` 当前执行门控已冻结为：`--execute`、与 `action/scope/classid-prefix` 绑定的 confirmation token、无 `Fail` preflight、`local-machine` elevation 检查、`CLSID / ProgID / Versioned ProgID / TypeLib` 四棵树 JSON 备份、execution log，以及失败时按最新备份自动 rollback
- `Registration` 当前 execute `register` 还会在 `CLSID\{...}` 下写入 classic COM 所需的 `TypeLib` 关联值，避免只注册 `TypeLib` 树却不把 CLSID 回链到 typelib GUID
- 仓库根 `scripts/register-com.ps1` 当前已作为正式注册脚本入口，统一负责 build、环境变量重定向、confirmation token 提示和对 `Registration.exe` 的调用；真实 register / unregister 默认优先通过这条入口进入
- `docs/capeopen/pme-validation.md` 当前已冻结目标 PME 人工验证说明、执行型注册门控与安装/反安装运行手册；`examples/pme-validation/` 当前也已补出验证记录模板，用于沉淀真实 PME 记录而不是继续把验证字段只留在文档正文里
- `UnitOp` 当前已补入 `typelib/RadishFlow.CapeOpen.UnitOp.idl` 与 `typelib/RadishFlow.CapeOpen.UnitOp.tlb`，并可通过 `<ComHostTypeLibrary ...>` 挂入 `.NET comhost`；`tlb` 当前可通过 `scripts/gen-typelib.ps1` 从 IDL 重新生成，也会随 `UnitOp` 与 `Registration` 输出一并复制，供 dry-run / execute 直接消费
- `SmokeTests` 中更接近真实宿主的最小 driver 路径，用于固定 `Initialize -> 配参数 -> 连端口 -> Validate -> Calculate -> 读结果 -> Terminate` 正式调用顺序、最小必需输入与 `InvocationOrder / Validation / Native` 三类失败分类
- `RadishFlow.CapeOpen.UnitOp.ContractTests` 这种不依赖外部 NuGet 测试框架的库侧 contract baseline，用于锁定 `UnitOp` 的行为语义，而不是把这部分契约只留在 console 输出里

当前暂不推进的内容：

- COM host 注册细节
- 完整 ECape 接口/异常面与所有标准 IID 校准
- 默认 `local-machine` 安装路径、独立 restore CLI 与安装包化注册器
- 自动化 PME 验证工具
- 端口集合、参数集合、多报告菜单与 `Collection/Parameter/UnitPort` 语义的完整 CAPE-OPEN 实现
- PME 互调测试代码
- 将当前验证型 `UnitOperationSmokeHostDriver` 直接上移为 `UnitOp` 正式库 API；在它被证明不仅服务当前 smoke 验证样板之前，先继续保留在 `SmokeTests`
- 把 COBIA 作为当前主线运行时或因此提前改写既定 COM 兼容路径

当前推荐的最小外部 host 路径为：

- 宿主自行负责 `Initialize()` 与 `Terminate()`
- 通过 `UnitOperationHostViewReader.Read(...)` 或 `UnitOperationHostSessionReader.Read(...)` 读取当前只读视图
- 通过 `UnitOperationHostActionExecutionRequestPlanner.Plan(...)` 准备 parameter values / port objects 到 ready requests 的映射
- 如需写入不属于 blocking action plan 的宿主配置，通过 `UnitOperationHostRoundRequest.SupplementalMutationCommands` 注入
- 最终优先通过 `UnitOperationHostRoundOrchestrator.Execute(...)` 收口 `ready actions -> supplemental mutations -> Validate -> Calculate`
- 如果需要一个更接近 PME host、但仍不依赖真实 COM/PME 环境的入口样板，优先参考 `SampleHost` 中的 `PmeLikeUnitOperationHost` / `PmeLikeUnitOperationSession`；它已经把上述步骤包成单个薄 session，而没有引入 smoke DSL 或外部环境副作用

当前推荐的真实 PME 前置验证路径为：

- 先通过 `cargo check`、`UnitOp` build、`Registration` build、contract tests build 与 `SampleHost` build
- 再运行 `ContractTests` 与 `SampleHost`，确认正式 host-facing 消费路径仍可调用
- 再优先通过 `pwsh .\scripts\register-com.ps1` 运行 dry-run，确认 `comhost`、位数、registry key 现状与备份范围
- dry-run 当前也应确认 `ResolvedTypeLibraryPath`、`type library identity` 预检结果，以及 `RegisterTypeLibrary / UnregisterTypeLibrary` 计划步骤
- 真正做 PowerShell COM 晚绑定复验时，当前应优先使用 `Windows PowerShell 5`；`pwsh` 若已预加载其它版本的 `.NET` runtime，可能给出与注册无关的 `0x800080A5`
- 若 `DWSIM / COFE` 仍出现“能发现但添加无反应/直接崩溃”，应优先复验 PowerShell 晚绑定 COM 探测，并先排查 `TypeLib / IDispatch` 调用层，而不是再次回到发现层注册树
- 如需真实 registry 写入，只允许通过当前带门控的仓库脚本入口或等价 `Registration` execute 路径进入；必须显式传入 `--execute`、匹配的 confirmation token，且 preflight 不存在 `Fail`
- register / unregister 后对 `CLSID / ProgID / Versioned ProgID` 三棵树的存在性检查必须顺序执行，不应与执行命令并行跑
- 真实 PME 人工验证记录优先落到 `examples/pme-validation/YYYY-MM-DD-<pme>-<scope>.md`
- 真实 PME 仍采用人工打开、人工 discovery、人工实例化、人工触发 `Validate/Calculate` 和人工记录结果的路径，不在当前阶段引入 PME 自动化互调壳

## 对 Rust Core 的约束

为了给后续 `rf-ffi` 留出干净边界，Rust Core 当前应坚持以下约束：

- 领域模型不带 COM 类型
- 错误先在 Rust 内部表达为统一错误类型
- 输出结果优先落在普通 Rust 数据结构与 JSON 友好结构上
- 单元与流股对象先面向内核求解，不直接面向 CAPE-OPEN 接口建模
- 第一版 FFI 接口优先围绕 `engine` / `flowsheet` / `stream snapshot` 等稳定能力展开，不提前暴露过细的内部实现细节

## 结论

第一阶段真正要做的是“让 `.NET 10` 适配层按官方规范对外兼容 CAPE-OPEN，并稳定调用 Rust Core”，不是“复制示例代码”或“让 Rust 看起来像 COM 组件”。  
这条边界如果现在守不住，后面 FFI、PMC 和 UI 都会被一起拖复杂。
