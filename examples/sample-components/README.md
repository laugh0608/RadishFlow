# Sample Components

该目录存放用于软件演示、装载与互操作回归的样例组件和参数集。

二元烃和水／乙醇样例的 `manifest.json` 均为 `local-bundled` 包，供 FFI、SampleHost 与 PME 回归直接装载。`download.json` 是下载响应的数据结构样例。控制面授权与租约场景由各自的专用测试构造。

`h3-pure-water-lite-v1` 通过 [manifest](property-packages/h3-pure-water-lite-v1/manifest.json) 和 [payload](property-packages/h3-pure-water-lite-v1/payload.rfpkg) 随 CLI v14 交付。资格绑定这份载荷和经评审的纯水来源，适用域为 293.15–303.15 K、50000–120000 Pa。 [H3 资格与样例范围](../../docs/topics/equipment/heat-exchanger-design-and-rating.md#h3-流程关联-cli-v14)

`binary-hydrocarbon-lite-v1` 的 methane / ethane 名称及 `water-ethanol-lite-v1` 的 PME 记录不代表真实物性准确性已验证；`official` 仅表示仓库标准示例。关联式适用范围、能量近似和独立数据证据缺口见 [热力学模型](../../docs/thermo/mvp-model.md#样例身份与适用范围)。

当前已提供首个本地物性包样例：

- `property-packages/binary-hydrocarbon-lite-v1/download.json`
- `property-packages/binary-hydrocarbon-lite-v1/manifest.json`
- `property-packages/binary-hydrocarbon-lite-v1/payload.rfpkg`

当前还提供一套面向 `COFE / DWSIM` 人工 PME 复验的常见二元体系样例：

- `property-packages/water-ethanol-lite-v1/download.json`
- `property-packages/water-ethanol-lite-v1/manifest.json`
- `property-packages/water-ethanol-lite-v1/payload.rfpkg`

PME 正向复验使用[水 / 乙醇 Feed → Heater](../flowsheets/capeopen-feed-heater-water-ethanol.rfproj.json)。宿主物性包和物料流均须对应 `water`、`ethanol` 两个组分。按实际工作区填写 UnitOp 参数，以下两个文件路径须替换成宿主可读的绝对路径。

- `Flowsheet Json` 使用 `capeopen-feed-heater-water-ethanol.rfproj.json` 的压缩 JSON 文本
- `Property Package Id` 使用 `water-ethanol-lite-v1`
- `Property Package Manifest Path` 指向 [manifest.json](property-packages/water-ethanol-lite-v1/manifest.json)
- `Property Package Payload Path` 指向 [payload.rfpkg](property-packages/water-ethanol-lite-v1/payload.rfpkg)

[原水 / 乙醇 Flash](../flowsheets/feed-heater-flash-water-ethanol.rfproj.json) 有气液两个出口，现行 PMC 应在 `Validate()` 拒绝。新正例的 Windows x64 宿主复验仍待执行，操作与记录见[人工验证手册](../../docs/capeopen/pme-validation.md#单入口单出口复验矩阵)。

用途：

- 作为 `rf-store` / `rf-thermo` 当前本地缓存包 DTO 的可装载样例
- 作为 `apps/radishflow-studio` 当前“控制面下载响应 -> 本地 payload DTO”映射的协议样例
- 作为应用私有缓存根目录 `<cache-root>/packages/<package-id>/<version>/` 的参考布局
- 作为后续下载落盘、provider 装载与样例 flowsheet 接线前的最小数据入口
