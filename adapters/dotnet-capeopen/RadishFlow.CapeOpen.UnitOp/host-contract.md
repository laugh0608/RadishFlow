---
maintenance: living
---

# UnitOp 宿主调用与对象契约

本文供托管宿主的实现者核对组件调用顺序、对象有效期与结果读取方式。工程名、COM 身份与验证命令见[组件入口](README.md)。物料边界以[单入口、单出口契约](../../../docs/capeopen/boundary.md#pmc-单入口单出口物料契约)为准。

## 一次宿主调用

[SampleHost](../RadishFlow.CapeOpen.UnitOp.SampleHost/README.md) 演示最小调用顺序。宿主掌握组件生命周期、工程 JSON、物性包 ID、可选包文件和端口连接对象。

1. 由 `PmeLikeUnitOperationHost` 创建组件，配置 native 库目录并打开 `PmeLikeUnitOperationSession`。对照初始化前后的 `UnitOperationHostViewReader.Read(...)`。
2. 从配置快照和动作计划读取缺项。将宿主显式提供的参数和连接对象放入 `UnitOperationHostActionExecutionInputSet`，调用 `UnitOperationHostActionExecutionRequestPlanner.Plan(...)`。
3. 使用 `UnitOperationHostRoundOrchestrator.Execute(...)` 按需执行可用动作、补充配置、校验和计算。可选包文件可作为补充配置提交。每个阶段是否执行取决于请求和前一步的结果。
4. 从 `UnitOperationHostRoundOutcome` 获取初始和最终视图、各阶段结果、`StopKind` 和 `FollowUp`。结果应按本次调用的状态读取。
5. 结束会话时调用 `Terminate()` 并释放组件。多回合验证与错误恢复示例见 [SmokeTests](../RadishFlow.CapeOpen.SmokeTests/README.md)。

## 参数、端口和生命周期

[参数目录](UnitOperation/UnitOperationParameterCatalog.cs)与[端口目录](UnitOperation/UnitOperationPortCatalog.cs)定义名称、描述、顺序、必填性、值类型、方向和公开操作。组件按 `OrderedDefinitions` 建立集合，运行时实例引用相应定义。报错的 `requestedOperation` 取自目录的 `ConfigurationOperationName` 或 `ConnectionOperationName`。

- `ICapeCollection.Item(object)` 接受名称或从 1 开始的整数索引。支持 `int/long` 和可无损转为整数的 `double/float/decimal`。空白名称、越界索引和非整数触发 `CapeInvalidArgumentException`。
- 托管调用可用 `ContainsName`、`TryGetByName`、`GetByName` 和 `GetByOneBasedIndex`。相同选择子返回同一实例。集合、参数和端口的 `ComponentName` 与 `ComponentDescription` 为只读元数据。
- 参数的内部值分为 `StructuredJsonText`、`Identifier` 和 `FilePath`。对外统一为 `CAPE_OPTION`，`Mode` 不可改，`Specification` 返回稳定的独立只读对象。即便原值已等于默认值，`Reset()` 也将 `ValStatus` 复位为 `NotValidated`。物性包 manifest 和 payload 须成对提供。
- `Feed` 对应工程物料入口，`Product` 对应唯一物料出口。`Connect` 要求连接对象实现 `ICapeIdentification` 且 `ComponentName` 非空。重复连接同一对象无副作用，更换对象须先 `Disconnect()`。计算前还须通过物料接口、组分映射和相目录检查。
- `UnitOperationLifecycleState` 统一控制 `Initialize / Validate / Calculate / Terminate / Dispose`。终止后释放端口持有的连接引用，禁止继续访问集合、参数、规格和端口，包括 `Value` 与 `IsConfigured`。

## 配置和动作

| 任务 | 入口与结果 |
| --- | --- |
| 读取定义和运行状态 | `UnitOperationHostObjectDefinitionReader` 返回参数与端口集合、对象定义和可执行能力。`UnitOperationHostObjectRuntimeReader` 提供当前值和连接状态。 |
| 提交对象操作 | `UnitOperationHostObjectMutationDispatcher` 接受 `SetParameterValue / ResetParameter / ConnectPort / DisconnectPort`。可用 `Dispatch` 提交单条命令，或用 `DispatchBatch` 按输入顺序执行并取得 `AppliedCount`、逐项结果、`InvalidatedValidation` 和 `InvalidatedCalculationReport`。失败保留 ECape 异常。 |
| 确认配置 | `UnitOperationHostConfigurationReader` 给出 `Constructed / Incomplete / Ready / Terminated` 状态、阻塞原因、下一步操作及按目录排列的参数与端口摘要。 |
| 确定动作 | `UnitOperationHostActionPlanReader` 按 `UnitOperationHostActionDefinitionCatalog` 将动作分为 `Lifecycle / Parameters / Ports / Terminal`，包括目标、原因、阻塞标记、操作名和顺序。 |
| 生成命令 | `UnitOperationHostActionMutationBridge` 区分 `LifecycleOperation / ParameterValues / PortConnection / Unsupported`。物性包文件对应按目标顺序排列的多条参数命令。生命周期动作交由宿主处理。 |
| 规划与执行请求 | `UnitOperationHostActionExecutionRequestPlanner` 标记 `RequestReady / MissingInputs / LifecycleOperationRequired / Unsupported`。`UnitOperationHostActionExecutionDispatcher` 将参数和端口动作交给对象操作入口。 |
| 刷新视图 | `UnitOperationHostActionExecutionOrchestrator` 汇总计划数、就绪数、缺项和失效状态，并刷新宿主视图。该调用不负责初始化、校验、计算和终止。 |
| 单独校验或计算 | `UnitOperationHostValidationRunner.Validate(...)` 和 `UnitOperationHostCalculationRunner.Calculate(...)` 返回各自的结果、刷新后的视图和下一步。 |

[后续操作规划](Results/UnitOperationHostFollowUpPlanner.cs)区分 `LifecycleOperation / ProvideInputs / Validate / Calculate / CurrentResults / Terminated`。宿主可由此判断应补齐哪些输入、重新校验或展示当前结果。

## 计算结果与报告

`Calculate()` 先调用 `PrepareForCalculation()` 校验配置，再构造 `CalculationInputs` 并执行 native 求解。配置或连接改变时原结果失效。失败时清空当前结果，并保留本次调用的操作、错误、native 状态和诊断。

- `LastCalculationResult` 中的 `Streams` 和 `Steps` 记录内部求解证据，`DeliveredProduct` 记录宿主平衡并回读后的出口。`LastCalculationFailure` 提供失败摘要。完整 native 快照与错误 JSON 仅用于适配层内部。
- [端口物料视图](Results/UnitOperationHostPortMaterialReader.cs)给出边界流股、连接目标、温度 K、压力 Pa、摩尔流量 mol/s 和相分率。出口用宿主核对后的交付状态。[执行视图](Results/UnitOperationHostExecutionReader.cs)给出状态、摘要、诊断和逐步执行记录。两者都区分 `None / Stale / Available / Terminated`。
- `GetCalculationReport()` 统一返回尚无结果、最近成功或最近失败的报告。`GetCalculationReportState()` 与 `GetCalculationReportHeadline()` 可单独读取状态和标题。
- `GetCalculationReportDetailKeyCount()`、`GetCalculationReportDetailKey(int)` 和 `GetCalculationReportDetailValue(string)` 按[明细目录](Results/UnitOperationCalculationReportDetailCatalog.cs)读取稳定字段。成功时 `deliveredProductSource`、`deliveredProductStream` 标识交付来源和流股，`executionSource` 标识内部求解来源。失败明细按场景包含操作名、诊断码和相关对象。
- `GetCalculationReportLines()` 和 `GetCalculationReportText()` 返回行集合或全文。也可用 `GetCalculationReportLineCount()` 和 `GetCalculationReportLine(int)` 逐行读取。
- `UnitOperationHostReportReader` 汇总报告快照。`UnitOperationHostReportPresenter` 区分稳定明细与补充诊断，提供状态标签和关注标志。`UnitOperationHostReportFormatter` 输出 `Overview / Stable Details / Supplemental` 三类展示区。
- [会话视图](Results/UnitOperationHostSessionReader.cs)聚合配置、动作、物料、执行和报告，给出就绪度、阻塞动作、结果是否有效、是否需要重新计算、失败报告和推荐操作。

## 按职责定位契约测试

[测试入口](../RadishFlow.CapeOpen.UnitOp.ContractTests/Program.cs)负责筛选并执行用例。新增用例时保留托管检查和 Windows 注册、激活检查之间的平台边界。

| 模块 | 验证范围 |
| --- | --- |
| [COM 身份](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.ComIdentity.cs) | 程序集、类型库、接口形状、默认接口和封送约定 |
| [注册](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.Registration.cs)与[PME 激活](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.PmeActivation.cs) | Windows 注册计划、确认令牌、预检、激活、持久化及 OLE 接口 |
| [对象](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.Objects.cs) | 集合检索、参数复位、元数据、对象操作与批量执行 |
| [动作](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.HostActions.cs) | 配置缺项、动作计划、命令映射、输入规划及执行 |
| [宿主回合](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.HostRounds.cs) | 校验、计算、停止原因与物料、执行和会话快照 |
| [生命周期](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.Lifecycle.cs) | 端口重连、调用顺序、成功与失败报告、配置失效及终止 |
| [物料边界](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.MaterialBoundary.cs)与[native 执行](../RadishFlow.CapeOpen.UnitOp.ContractTests/ContractTests.NativeExecution.cs) | 输入映射、协议选择、恢复与 native 诊断 |
