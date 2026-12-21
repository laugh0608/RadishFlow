# Flowsheets

该目录存放示例流程。

当前示例包含以下类型：

- official hydrocarbon 示例：`feed-heater-flash-binary-hydrocarbon.rfproj.json`、`feed-cooler-flash-binary-hydrocarbon.rfproj.json`、`feed-valve-flash-binary-hydrocarbon.rfproj.json`、`feed-mixer-flash-binary-hydrocarbon.rfproj.json`
- synthetic demo 示例：`feed-heater-flash-synthetic-demo.rfproj.json`、`feed-cooler-flash-synthetic-demo.rfproj.json`、`feed-valve-flash-synthetic-demo.rfproj.json`、`feed-mixer-flash-synthetic-demo.rfproj.json`、`feed-mixer-heater-flash-synthetic-demo.rfproj.json`
- [QS1 Q8 闪蒸后混合](feed-flash-mixer-binary-hydrocarbon.rfproj.json)使用工程 v2 和无回路计划。液、汽两股分别接到同一 Mixer 的两个入口。用 [CLI v4 运行模板](../automation/run-feed-flash-mixer-v4.request.template.json)核对组分收支，用[连续调压模板](../automation/sweep-feed-flash-mixer-pressure-v4.request.template.json)或 [Studio](../../docs/topics/unitops/mixer.md#切换单相并恢复两相)核对全汽、全液和恢复两相时的四股物流。
- [QS1 固定温压回流](fixed-tp-recycle-binary-hydrocarbon.rfproj.json)使用工程 v4，回流分流份额为 0.6，显式绑定撕裂流股并独立复核。非进料模板故意偏离解，结果只来自真实局部求值。[CLI v4 查询](../automation/query-recycle-v4.request.json)无需物性缓存。用仓库自带的包分别执行[停供](../automation/stop-recycle-feeds-v4.request.json)与[恢复](../automation/restart-recycle-feed-v4.request.json)请求，预期分别退出 4 和 0。详见[运行说明](../../docs/reference/headless-cli-v4-v6.md#分块回流停供与恢复)。
- QS4 首个混合 DAG：[`fixed-tp-mixed-material-binary-hydrocarbon.rfproj.json`](fixed-tp-mixed-material-binary-hydrocarbon.rfproj.json)，Local Feed → 四单元正向 EO → Local Heater；4 块 / 3 条真实边界，EO 为 24×24，最终产品总量 5 mol/s。工程 v4 新能力；[CLI v7 查询](../automation/query-mixed-material-v7.request.json)、[运行](../automation/run-mixed-material-v7.request.template.json)与[建图运行](../automation/build-mixed-material-v7.request.template.json)。
- [QS4 M3 串联回流区的整图对照](fixed-tp-serial-recycle-eo-reference.rfproj.json)使用现有 v4 正向物料 EO，含两个单向串联的回流区、13 股物流和 46×46 方程。独立分数基准和 CLI v6 重放见 [M3 算例](../../docs/topics/modeling/mixed-serial-recycle.md#独立基准与现有边界)。Studio 或 CLI v15 可直接打开[两区串联回流工程](fixed-tp-mixed-serial-recycle.rfproj.json)，重放方式见 [保存产物与验收表](../../docs/topics/modeling/mixed-serial-recycle.md#实际保存产物与验收表)。
- QS3 固定温压物料 EO：[`fixed-tp-material-eo-binary-hydrocarbon.rfproj.json`](fixed-tp-material-eo-binary-hydrocarbon.rfproj.json)，两股新鲜进料 / 交叉回流、释放一个分流比例、产品目标 1.5 mol/s。工程 v4 新能力；[CLI v6 查询](../automation/query-material-eo-v6.request.json)与[采纳后改正向重算](../automation/adopt-material-eo-v6.request.template.json)复用正式动作，运行方式见 CLI 参考。
- [QS3 终端产品组成反算](fixed-tp-product-composition-binary-hydrocarbon.rfproj.json) 是上述双进料交叉回流工程另存的 v4 工况。目标为产品 B 中甲烷 0.35 mol/mol，A 侧已保存的分流比例为 0.6。使用支持 EO 能力版本 2 的工程读取入口重开，结果为 Missing。
- [单相显热双进料](two-feed-single-vapor-sensible.rfproj.json) 使用 v4 和工程自带的合成气相热容。绝热混合后加热到 380 K，带符号热负荷为 +7800 W。可用 Studio 或 CLI v11 运行并审阅能量残差。
- [双进料显热回流](two-feed-single-vapor-recycle.rfproj.json)的 [Q2 工程表示例](two-feed-single-vapor-recycle-q2.csv)并列 60% 和 50% 回流时的流股、端口、物料与显热收支及撕裂残差。[字段来源与失败工况](../../docs/topics/results-review-diagnostics.md#回流混配轻量工程表候选)
- H3 同心套管算例在各自 v4 工程中保存冷热侧纯水流股关联。冷侧 [40 mol/s](h3-linked-water-40.rfproj.json) 三项通过，[50 mol/s](h3-linked-water-50.rfproj.json) 仅环隙压降超限。两档均可用 CLI v14 或 Studio 复核。 [请求与基准](../../docs/topics/equipment/heat-exchanger-design-and-rating.md#h3-流程关联-cli-v14)
- [真实 PME 正向复验](capeopen-feed-heater-water-ethanol.rfproj.json)使用单入口、单出口的水 / 乙醇 Feed → Heater，Windows x64 宿主待验。本地 contract、smoke 和 SampleHost 默认使用[二元烃 Feed → Heater](capeopen-feed-heater-binary-hydrocarbon.rfproj.json)。
- [水 / 乙醇 Flash](feed-heater-flash-water-ethanol.rfproj.json) 和[二元烃 Flash](feed-heater-flash-binary-hydrocarbon.rfproj.json) 在 PMC 中均为双出口反例，预期 `Validate()` 无效。参见[单入口单出口复验矩阵](../../docs/capeopen/pme-validation.md#单入口单出口复验矩阵)。

其中，official hydrocarbon 示例使用 methane / ethane，并在项目文件的 `flowsheet.thermo.property_package_id` 中持久化 `binary-hydrocarbon-lite-v1`。Studio 的 Home、独立物性页、左侧项目输入和运行路径读取同一物性包状态；界面主展示会把该稳定 id 映射为可读 label `二元烃 Lite`，项目文件和命令边界仍保留稳定 id。

synthetic demo 族继续使用 `component-a/component-b` 与 `binary-hydrocarbon-synthetic-demo-v1` 语义，主要服务 solver / integration / interop 回归，不再与 official methane/ethane 示例共用泛化命名。

`binary-hydrocarbon-basis.rfproj.json` 仅含 methane / ethane 与物性包选择，不含设备和流股，供 [B3-5 建模请求](../automation/build-feed-heater-flash.request.json) 创建流程。使用方式及实际缓存配置见 [CLI 参考](../../docs/reference/headless-cli.md)。这些示例验证软件行为，不构成独立工程准确性证明。

同时，`failures/` 子目录当前开始承载仓库级负向回归夹具：

- `failures/valve-execution-failure.rfproj.json`: 覆盖 `solver.step.execution`
- `failures/unsupported-unit-kind.rfproj.json`: 覆盖 `solver.connection_validation`
- `failures/self-loop-cycle.rfproj.json`: 覆盖 `solver.topological_ordering`
- `failures/multi-unit-cycle.rfproj.json`: 覆盖多单元循环的 `solver.topological_ordering`
- `failures/missing-upstream-source.rfproj.json`: 覆盖缺失上游 source 的 `solver.connection_validation`
- `failures/missing-stream-reference.rfproj.json`: 覆盖缺失 stream 引用的 `solver.connection_validation`
- `failures/invalid-port-signature.rfproj.json`: 覆盖 canonical port signature 不匹配的 `solver.connection_validation`
- `failures/duplicate-downstream-sink.rfproj.json`: 覆盖重复下游 sink 的 `solver.connection_validation`
- `failures/orphan-stream.rfproj.json`: 覆盖孤立 stream 的 `solver.connection_validation`
- `failures/unbound-inlet-port.rfproj.json`: 覆盖未绑定 stream 的 inlet port `solver.connection_validation`
- `failures/unbound-outlet-port.rfproj.json`: 覆盖未绑定 stream 的 outlet port `solver.connection_validation`
