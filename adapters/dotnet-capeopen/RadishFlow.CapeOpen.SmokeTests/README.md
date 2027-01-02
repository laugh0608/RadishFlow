# RadishFlow.CapeOpen.SmokeTests

当前目录已建立第一版最小 smoke console 项目，用于验证：

- `.NET 10` Adapter 能创建 native engine
- 可加载 flowsheet json
- 可列出 property package registry
- 可触发 solve
- direct adapter 模式可读取 flowsheet / stream snapshot json
- `--mode unitop` 通过 `UnitOperationSmokeHostDriver` 依次初始化、读取配置和动作计划、应用参数与端口输入、校验、计算、读取结果并终止。计算失败分为 `InvocationOrder / Validation / Native`。规划和报告读取复用 [UnitOp 宿主契约](../RadishFlow.CapeOpen.UnitOp/host-contract.md)。
- `UnitOperationSmokeBoundarySuite` 覆盖异常输入与失效状态。配置、端口与物料、执行、会话和报告各有独立断言。多轮场景由 `UnitOperationSmokeSession` 驱动，新场景登记在 `UnitOperationSmokeScenarioCatalog`。
- `session` 覆盖调用顺序、native 与校验失败，`recovery` 覆盖校验、Feed 连接和 native 恢复，`shutdown` 覆盖只读报告、终止与终止后的访问限制。
- `UnitOp` 模式当前还支持 `--unitop-scenario <all|session|recovery|shutdown>`，默认值为 `all`；当只想复验某一类宿主路径时，可直接按场景过滤，避免每次都跑完整套 unitop smoke

默认行为：

- 默认读取 `examples/flowsheets/capeopen-feed-heater-binary-hydrocarbon.rfproj.json`
- 默认读取 `examples/sample-components/property-packages/binary-hydrocarbon-lite-v1`
- 默认从 `target/debug` 查找 `rf_ffi.dll`

先完成 `cargo build --locked -p rf-ffi` 和 .NET 解决方案构建，再从仓库根目录分别验证两种模式。省略 `--mode` 时只执行 Adapter。

```powershell
dotnet run --project .\adapters\dotnet-capeopen\RadishFlow.CapeOpen.SmokeTests\RadishFlow.CapeOpen.SmokeTests.csproj --no-build -- --mode adapter --native-lib-dir D:\Code\RadishFlow\target\debug
dotnet run --project .\adapters\dotnet-capeopen\RadishFlow.CapeOpen.SmokeTests\RadishFlow.CapeOpen.SmokeTests.csproj --no-build -- --mode unitop --unitop-scenario all --native-lib-dir D:\Code\RadishFlow\target\debug
```

## 可选参数

- `--mode <adapter|unitop>`
- `--project <path>`
- `--unitop-scenario <all|session|recovery|shutdown>`
- `--package <id>`
- `--manifest <path>`
- `--payload <path>`
- `--stream <id>`
- `--native-lib-dir <dir>`
- `--help`

本轮正向样例为严格单入口、单出口。共享测试物料提供可记录调用、可注入失败的受控单相响应，不证明真实 PME 物性或 COM marshalling；旧双出口闪蒸工程预期拒绝。
