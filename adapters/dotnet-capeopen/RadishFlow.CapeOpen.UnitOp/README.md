# RadishFlow.CapeOpen.UnitOp

该项目将 Rust 求解器封装为 .NET 10 CAPE-OPEN Unit Operation PMC。宿主通过 `RadishFlowCapeOpenUnitOperation` 配置流程、连接物料端口并调用计算，`RadishFlow.CapeOpen.Adapter` 负责转发到 `rf-ffi`。Rust 与 .NET 之间只传递句柄、UTF-8、JSON 和状态码。

2026-11-13 起采用严格单入口 / 单出口：宿主 Feed 必须真实读取，Product 必须完成宿主平衡和回读，取消隐式合并与失败兜底。本机验证通过、Windows / PME 待验；契约与状态见 [PMC 专题](../../../docs/topics/capeopen-pmc-adapter.md#物料边界与成功语义治理)。

## 工程名与 COM 身份

工程、程序集、命名空间和构建产物使用 `RadishFlow.CapeOpen.UnitOp`。宿主发现与激活仍使用[冻结的组件标识](../RadishFlow.CapeOpen.Registration/README.md#当前冻结的组件标识)。文件名更新后，IDL 与随附的 TLB 保留原有库符号、类型库 GUID、版本和接口。现有注册表记录不会随文件改名自动更新。

- [IDL](typelib/RadishFlow.CapeOpen.UnitOp.idl) 是类型库源码。用 Windows SDK MIDL 和 Visual Studio C++ 运行 `scripts/gen-typelib.ps1` 可重新生成随仓库提供的 `typelib/RadishFlow.CapeOpen.UnitOp.tlb`。
- Windows 构建启用 `EnableComHosting`，生成 `RadishFlow.CapeOpen.UnitOp.comhost.dll` 并嵌入类型库。构建也会复制独立 TLB，供注册工具预检。组件本身不写注册表。
- [宿主调用与对象契约](host-contract.md)介绍配置、诊断和结果读取。外部宿主示例见 [SampleHost](../RadishFlow.CapeOpen.UnitOp.SampleHost/README.md)。[SmokeTests](../RadishFlow.CapeOpen.SmokeTests/README.md) 中的场景驱动仅用于测试。

## 组件公开面

- `UnitOperationPortPlaceholder` / `UnitOperationParameterPlaceholder`
- `UnitOperationParameterCollection`
- `UnitOperationPortCollection`
- `Initialize / Validate / Calculate / Terminate / Edit` 的第一版状态骨架
- 内部 `LoadFlowsheetJson(...)`、`LoadPropertyPackageFiles(...)`、`SelectPropertyPackage(...)` 配置入口
- `SetPortConnected(...)` 这一类最小端口状态入口
- `ConfigureNativeLibraryDirectory(...)`、`LastCalculationResult`、`LastCalculationFailure`、`GetCalculationReport()`、`GetCalculationReportState()`、`GetCalculationReportHeadline()`、`GetCalculationReportDetailKeyCount()`、`GetCalculationReportDetailKey(int)`、`GetCalculationReportDetailValue(string)`、`GetCalculationReportLineCount()`、`GetCalculationReportLine(int)`、`GetCalculationReportLines()`、`GetCalculationReportText()`，以及公开 stable key catalog `UnitOperationCalculationReportDetailCatalog`
- 最小标准 `ICapeUnitReport` 实现：`reports`、`selectedReport` 与 `ProduceReport(ref string)`
- 最小标准 `ICapeUtilities.SimulationContext` 兼容面：IDL/TLB 仍保持 CAPE-OPEN 标准 `IDispatch*` 形状，managed setter 当前只记录 PME 是否提供 context，不保存或释放宿主指针；`ICapeUtilities` vtable 前序保持 DWSIM setter-only PIA 兼容顺序，getter 则保留为 `Edit` 之后的同 `DispId(2)` late-bound getter，并在尚无可消费 PME context 时返回非空 placeholder，避免 COFE native 侧对 null `IDispatch*` 做解引用
- 最小标准 `ICapeOptionParameterSpec` 实现：当前所有 MVP 参数仍是字符串形态的 `CAPE_OPTION` 参数，parameter placeholder 本身和独立 `Specification` placeholder 都实现 `ICapeParameterSpec / ICapeOptionParameterSpec`；`DefaultValue` 返回非空 BSTR，`OptionList` 返回空字符串数组，`RestrictedToList` 返回 `false`，`Validate` 接受任意字符串候选值
- 最小标准 `IPersistStreamInit` 实现：`GetClassID` 返回当前 Unit Operation CLSID，`IsDirty` 返回 `S_FALSE`，`InitNew / Load / Save / GetSizeMax` 以无状态 no-op 返回 `S_OK`；`Load / Save` 在 managed 签名中接收 raw `IntPtr` stream，以避免当前不消费 stream 时仍触发 CLR COM interface marshaler
- 最小标准 `IPersistStorage` 实现：复用同一个 `GetClassID / IsDirty` 口径，`InitNew / Load / Save / SaveCompleted / HandsOffStorage` 以无状态 no-op 返回 `S_OK`
- 最小标准 `IOleObject` 实现：覆盖 `SetClientSite / GetClientSite / SetHostNames / DoVerb / GetUserClassID / GetUserType / SetExtent / GetExtent / GetMiscStatus / Close` 等 OLE container 探测入口；当前不实现真实 inplace activation、verb 枚举、clipboard data 或 advise sink
- `Calculate()` 对未满足前置条件的最小 ECape 语义抛错，以及经由 `rf-ffi` 的最小真实求解接线
- `ICapeCollection` / `ICapeParameter` / `ICapeUnitPort` 的第一版最小对象运行时
- placeholder 对象对 unit owner 生命周期的最小访问守卫，以及 `Terminate()` 时的端口连接释放

## 验证

Windows 完整入口为 `scripts/check-dotnet-capeopen.ps1`。分开复跑时先在仓库根目录运行 `cargo build --locked -p rf-ffi`，将下列示例中的 native 路径替换为本机目录。

### 契约测试

```powershell
dotnet build .\adapters\dotnet-capeopen\RadishFlow.CapeOpen.UnitOp.ContractTests\RadishFlow.CapeOpen.UnitOp.ContractTests.csproj -v minimal
.\adapters\dotnet-capeopen\RadishFlow.CapeOpen.UnitOp.ContractTests\bin\Debug\net10.0-windows7.0\RadishFlow.CapeOpen.UnitOp.ContractTests.exe --native-lib-dir D:\Code\RadishFlow\target\debug
```

### 外部宿主样例

```powershell
dotnet run --project .\adapters\dotnet-capeopen\RadishFlow.CapeOpen.UnitOp.SampleHost\RadishFlow.CapeOpen.UnitOp.SampleHost.csproj -- --native-lib-dir D:\Code\RadishFlow\target\debug
```

macOS 可在构建解决方案时设置 `-p:EnableComHosting=false`，再运行 `ContractTests` 的 `--test managed` 子集。注册、COM 激活及真实 PME 互操作需在 Windows [单独验证](../../../docs/capeopen/pme-validation.md#单入口单出口复验矩阵)。

## 2026 年 4 月宿主兼容记录

以下保留当时的调试结论。历史结果不覆盖单出口物料契约和改名后的 Windows 构建。

- `DWSIM / COFE` 已能发现当前 PMC；先前 Windows PowerShell 5 晚绑定 `IDispatch` 探测中的 `0x80131165 Type library is not registered` 当前已不再复现
- `DWSIM / COFE` 当前均已能正常放置 unit，并连接 `Feed / Product` material streams；COFE 关闭 case 时的 material object release warning 已消失，water/ethanol 复验样例下已能完成 `Validate / Calculate` 并收敛
- 当时通过入口物料覆盖与出口平衡处理了 COFE mass balance 警告；该实现已被本轮严格物料契约替代，旧样例需按单出口 runbook 复验。
- DWSIM 当前真实消费顺序已收敛为 `InitNew -> Initialize -> SimulationContext set -> identification set -> Ports -> Parameters`；因此 `ICapeUtilities` vtable 前序必须保持 `Parameters get -> SimulationContext set -> Initialize -> Terminate -> Edit`，并把 COFE 需要的 `SimulationContext` getter 保留为 `Edit` 之后的同 `DispId(2)` late-bound getter
- 对照本地 DWSIM `CapeOpenUO.GetParams()` 后，当前已确认 DWSIM 会把 `myparms.Item(i)` 返回的参数对象本身直接 cast 成 `ICapeParameterSpec`、type-specific spec 与 `ICapeParameter`；因此 parameter placeholder 本身也实现 `ICapeParameterSpec` 与 `ICapeOptionParameterSpec`，同时继续保留标准 `Specification` 对象入口
- 当前 `Validate()` 在未配置 `Flowsheet Json` 等 MVP 必填参数时返回 invalid 是预期行为，不再归类为 discovery、activation、placement 或 port connection 失败
- DWSIM 日志中的 `AutomaticTranslation.AutomaticTranslator.SetMainWindow(...)` `NullReferenceException` 发生在 DWSIM 主窗口 extender 初始化阶段，时间上早于 RadishFlow UnitOp activation；当前仅作为宿主侧启动噪声记录，不作为 RadishFlow CAPE-OPEN blocker
- 当前又补入最小 `ICapeUnitReport` activation 兼容面；主类可枚举一个默认报告，并把 `ProduceReport(ref string)` 转发到既有 canonical calculation report 文本
- 先前为定位 PME 添加组件 hard crash 而补入的 COM trace 当前已改为显式诊断开关：默认不写文件，只有设置 `RADISHFLOW_CAPEOPEN_TRACE_DIR` 后才写入 trace，`RADISHFLOW_CAPEOPEN_TRACE_FILE` 可覆盖默认文件名
- `IPersistStreamInit`、`IPersistStorage` 与 `IOleObject` 当前仍是 PME canvas / OLE 探测所需的最小 no-op 兼容面，不代表实现真实工程文件持久化、OLE 可视嵌入或 in-place activation
- 主要 CAPE-OPEN automation 接口当前已对齐为 IDL/TLB 中声明的 `dual` 形状；`ICapeUtilities.SimulationContext` setter 继续使用 raw `IntPtr`，避免 PME context 对象在进入方法体前触发 CLR interface marshaler
- 当前仓库并不内置 `MIDL` / Visual Studio C++ 工具链；`scripts/gen-typelib.ps1` 会优先自动发现本机 Windows Kits / VS C++ 环境，也允许显式传入 `-MidlPath` 与 `-VcVarsPath`
- 截至 2026-04-26，`Registration` dry-run 已能自动解析真实 `UnitOp` 输出目录中的 comhost / TLB、校验 `TypeLib GUID/version`，并在 execute 模式下规划 `RegisterTypeLib(ForUser)` / `UnRegisterTypeLib(ForUser)`；真实 Windows PowerShell 5 复验已确认默认 `ICapeUtilities`、`Parameters.Count()` 和 parameter specification 可晚绑定调用，用户侧真实 `DWSIM / COFE` 复验也已确认 discovery、placement、port connection 与最小 calculate 主路径通过
- 同日真实探测又确认：`pwsh` 下的 `0x800080A5` 来自宿主进程已预加载 `.NET 9.0.10`，与当前 PMC 目标运行时 `.NET 10.0.0` 不兼容；因此后续 native / classic COM 探测应优先使用 `Windows PowerShell 5` 或其他非预加载 .NET 宿主
- 当前也确认：`ICapeUnit` 可通过 `QueryInterface` 返回 `S_OK`，但 PowerShell 默认 late binding 只代表默认 `ICapeUtilities` 面；`Ports / Validate / Calculate` 仍应以真实 PME 或强类型宿主路径复验为准

### SimulationContext 探测过程

- COFE 复验显示它会在 `SimulationContext get` 返回后继续 native 消费该对象；当前 placeholder 又补出最小 `ICapeSimulationContext` marker、`ICapeCOSEUtilities` named values 与 `ICapeDiagnostic` no-op logging 面，并已同步 IDL/TLB 真相源，用于覆盖 COFE 对 simulation context 的早期 QI / IDispatch 探测
- 后续复验显示 COFE 仍停在 `SimulationContext get-exit` 后且未进入 COSE/diagnostic 方法；当前 placeholder 又补出最小 `ICapeMaterialTemplateSystem`，并提升为公开 COM-visible coclass 写入 IDL/TLB，用于覆盖 COFE 只做早期 QI / typeinfo 探测的路径
- 再次复验后 COFE 仍停在 `SimulationContext get-exit` 后且未进入任何 placeholder 方法；当前 `ICapeUtilities.SimulationContext` 仍在 managed 侧使用 raw `IntPtr`，但 getter/setter 已显式标注 `IDispatch` marshalling，使 native COM 侧签名保持与 IDL 的 `IDispatch** / IDispatch*` 一致
- 用户侧随后确认 COFE 已可放置 unit 并连接 material streams；当前 setter 又撤回显式 `IDispatch` marshalling，仅 getter 保持 `IDispatch` 返回，以兼顾 COFE getter 返回点和 DWSIM setter 侧 raw pointer 路径。端口连接会保留 connected object 的 identification 快照与 live object 引用，后者只用于连接期间的 material 读写，并在 Disconnect / Terminate 时释放本 UnitOp 持有的 COM RCW
