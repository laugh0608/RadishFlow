---
maintenance: normative
---

# Headless CLI v17：PR76 稳态流程

更新时间：2027-01-02

本文供本地脚本和集成测试作者查询 v17 请求、回执与兼容边界，不定义 Studio 能力或工程精度。通过 `schema_version: 17` 只读装载含 `radishflow.pr76-steady-state`（v1）能力的 v4 工程与本地 PR76 v2 物性包文件（manifest + payload），调用 `rf-solver::pr76_execution` 执行无回路（`radishflow.acyclic-pr76/1`）或单撕裂回流（`radishflow.pr76-single-tear-recycle/1`）稳态计算。通用退出码、严格 JSON 校验与项目指纹约定见 [CLI 总参考](headless-cli.md)。

## 磁盘只读与资源边界

- `project`、`property_package_manifest` 与 `property_package_payload` 均按请求文件所在目录解析。
- 不初始化 GUI、不读取或创建 Studio 偏好/布局文件、不改写原工程或物性包字节。
- `query` 与 `execute` 均严格拒绝重复键、未知字段与非有限数。

## 复跑四组分合成样例

[样例目录](../../examples/automation/pr76-v17-synthetic/)包含两份 v4 工程、共用的 [v2 载荷](../../examples/automation/pr76-v17-synthetic/full-payload.json)与[清单](../../examples/automation/pr76-v17-synthetic/full-manifest.json)，以及每个工程各一对请求。参数均为合成值，六个二元对显式假定交互参数为零。这些文件用于核对协议和守恒，不能用于真实轻烃设计。无需账户、私有资料或 Studio 窗口。

在仓库根目录运行。离线构建需要本机已有依赖缓存。Windows 下可执行文件带 `.exe` 后缀。

```sh
cargo build --locked --offline -p radishflow-studio --no-default-features --target-dir target/cli
target/cli/debug/radishflow-studio --headless query examples/automation/pr76-v17-synthetic/query-acyclic.json
target/cli/debug/radishflow-studio --headless execute examples/automation/pr76-v17-synthetic/execute-acyclic.json
target/cli/debug/radishflow-studio --headless query examples/automation/pr76-v17-synthetic/query-recycle.json
target/cli/debug/radishflow-studio --headless execute examples/automation/pr76-v17-synthetic/execute-recycle.json
```

查询结果依次给出计划、物性包和 `not_run`。两份执行请求已填入各自工程的 ID 和文件摘要。执行成功后核对 `queries[0].value.status` 为 `converged`，下表流量取自 `queries[0].value.streams` 中的 `total_molar_flow_mol_s`。

| 工程 | 可直接使用的请求 | 10 mol/s 新鲜进料对应的流量近似值 |
| --- | --- | --- |
| [加热、节流与绝热闪蒸](../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json) | [查询](../../examples/automation/pr76-v17-synthetic/query-acyclic.json) · [执行](../../examples/automation/pr76-v17-synthetic/execute-acyclic.json) | 汽相 `s-vap` 4.878，液相 `s-liq` 5.122 |
| [单撕裂回流](../../examples/automation/pr76-v17-synthetic/recycle.rfproj.json) | [查询](../../examples/automation/pr76-v17-synthetic/query-recycle.json) · [执行](../../examples/automation/pr76-v17-synthetic/execute-recycle.json) | 放空 `s-purge` 3.288，产品 `s-prod` 6.712。另有 4.932 在 `s-rec` 内循环 |

可将八个文件一起复制到空目录。工程文件按原始字节计算摘要，改动换行也要重新查询。[物性包指纹](#四组分包的核对与失败阶段)按规范化载荷计算。[进程回归](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/examples.rs)直接执行随附请求，以完整精度复算物料和能量收支。

## `query` 请求

下例使用无回路工程。使用自己的文件时，两份请求放在同一目录，并替换为同一份工程、清单和载荷路径。先执行 `radishflow-studio --headless query query-v17.json`。

```json
{
  "schema_version": 17,
  "project": "acyclic.rfproj.json",
  "property_package_manifest": "full-manifest.json",
  "property_package_payload": "full-payload.json",
  "queries": [
    {"id": "q-plan", "query": {"kind": "plan"}},
    {"id": "q-pkg", "query": {"kind": "property_package"}},
    {"id": "q-flow", "query": {"kind": "results", "scope": "flow"}}
  ]
}
```

- `property_package_manifest` 与 `property_package_payload` 在 `query` 中须成对提供或同时省略；仅在提供时可回答 `property_package` 查询。
- `plan` 返回工程保存的方法 ID/版本、`required_capabilities`、组分/单元/流股 ID 及计划明细（热负荷覆盖、撕裂流股、加速策略与迭代预算）。
- `property_package` 返回方程变体（`PR76`）、混合规则（`classic_van_der_waals`）、逐组分 Cp 覆盖与温区、`implemented_capabilities`、`applicability_notices` 及规范 SHA-256 `payload_fingerprint` 与实现版本。
- `ideal_gas_temperature_domain_k` 只表示 Cp 温区。请单独核对载荷中纯组分和二元对的 `validityDomain`。[执行时](../thermo/pr76-domain-review.md)对装配模型全部声明按轴取交集，含端点。查询成功不保证工况可用。未声明的轴不额外限制计算。
- 独立 `query` 中 `results`（`scope: "flow"`）始终返回 `{"status":"not_run"}`，不缓存历史运行结果。

## `execute` 请求与结果

查询成功且 `project.read_only` 为 `false` 时，将响应的 `project.document_id` 和 `project.file_sha256` 分别填入以下 `expected_project`，执行 `radishflow-studio --headless execute execute-v17.json`。只允许一个 `run_pr76_flow` 步骤。换为回流工程或修改工程文件后，先对新文件重新查询。

```json
{
  "schema_version": 17,
  "project": "acyclic.rfproj.json",
  "expected_project": {
    "document_id": "<from query>",
    "file_sha256": "<from query>"
  },
  "property_package_manifest": "full-manifest.json",
  "property_package_payload": "full-payload.json",
  "steps": [{"id": "s-run", "action": {"kind": "run_pr76_flow"}}],
  "queries": [{"id": "q-flow", "query": {"kind": "results", "scope": "flow"}}]
}
```

- **收敛（退出码 `0`）**：步骤回执与 `results` 查询返回相同结果对象，含 `status: "converged"`、`method`、`property_package` 摘要、`streams`（温压流量、总组成、总摩尔焓与平衡相态）、`steps`（按拓扑顺序，含非进料单元的 `energy_balance`），回流计划另含 `recycle`（`tear_stream_id`、`iterations`、`acceleration_steps_applied`、`overall_energy_balance` 与 `verification` 残差）。
- **失败与保护**：
  - 纯 TP 物性包（缺少理想气体 Cp）返回退出码 `4`（`code: "run_start_failed"`，`diagnostic.code: "property_package.pr76.missing_enthalpy_model"`），绝不虚构默认 Cp。
  - 物性包载荷哈希或字节长度篡改返回退出码 `4`（`failure_kind: "integrity_mismatch"`）。
  - 文档 ID 不同（`different_document`）或同 ID 文件指纹不符（`project_conflict`）时退出码为 `2`。身份与指纹匹配后，若工程因未知能力只读，执行返回退出码 `3`（`read_only_project`）。

### 工程身份的复核

二元和[四组分合成包](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary.rs)均覆盖无回路和单撕裂回流。测试在临时目录内准备 v4 工程和 v2 包，逐次比对进程运行前后的目录项和文件字节。

[进程测试](../../apps/radishflow-studio/tests/headless_cli/v17.rs)直接使用查询回执中的两项字段。将同一请求改指另一工程时，即使两项都不同，也先报 `different_document`。同一工程只改标题，流程修订不变，原文件摘要仍会失效并报 `project_conflict`。两次均在工程检查阶段退出，`steps` 和 `queries` 为空。核对目标后重新查询，用新回执执行。此保护不授予磁盘写权限，也不覆盖物性包本身的完整性校验。

[Studio 新建工程复算](../topics/studio-main-workflow.md#新建工程与-cli-v17-对照)还覆盖只改加热器热负荷的情形。热负荷写在计划中，文档 ID 和 `flow_revision` 可以相同。每次保存或另存后均应查询实际要执行的文件。35 kW 改为 40 kW 后提交旧摘要、撤销后提交 40 kW 的摘要，均返回 `project_conflict`，退出码为 2。

#[反算分支回归](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history/heater.rs)先在工作台核对版本、待复核流股及物性依赖，再对实际保存件执行。CLI 只读定负荷计划，不读取本机案例清单或恢复反算任务。核对原目标时，以设备 ID 找到该次运行的出口流股，比对温度、完整精度负荷和收支。包指纹须另核对。

## 四组分包的核对与失败阶段

`expected_project` 只绑定工程。需要确认执行使用了查询时的物性包时，另比对包查询中的 `provenance.payload_fingerprint` 与流程结果中的 `property_package.payload_fingerprint`。四组分测试打乱载荷中的组分顺序，按 ID 复算各组分流量，用各流股的摩尔流量乘总摩尔焓，核对加热器、阀、绝热闪蒸罐和全流程的能量收支。

| 输入变化 | 退出码与错误 | 流程查询 |
| --- | --- | --- |
| 保留清单，等长修改载荷中的临界温度 | `4`，`run_start_failed`，`integrity_mismatch` | `not_run`，步骤无结果 |
| 六个显式零对中任缺一对，按新载荷重算清单 | `4`，`run_start_failed`，`invalid_data`，消息标出两个组分 | `not_run`，步骤无结果 |
| 纯组分或二元对的温度或压力下限大于或等于上限 | 查询包退出 `2`，执行退出 `4`，均报 `run_start_failed` | 查询无结果，执行回执中为 `not_run` |
| [一个组分缺理想气体焓模型](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/examples.rs)，包通过完整性校验 | 查询退出 `0`，能力不含 `pr76_enthalpy_and_ph`。执行退出 `4`，`run_start_failed`，`property_package.pr76.missing_enthalpy_model` | `failed`，保留包指纹和诊断，无流股结果 |
| 仅组分 D 的 Cp 下限为 300 K，进料 299 K | `4`，`run_failed`，`thermo.pr76.temperature_outside_cp_domain` | `failed`，保留包指纹和诊断，无流股结果 |
| 生效进料、指定 TP 或出口压力超出 EOS 声明 | `4`，`run_failed`，`thermo.pr76.invalid_state` | `failed`，保留包指纹和诊断，无部分结果 |
| PH 温区交集无正宽度，或域内未包围目标焓 | `4`，`run_failed`，分别为 `flash.pr76.ph_search_domain_empty`、`flash.pr76.ph_target_outside_domain` | `failed`，不推测出口温度 |
| 非零回流工况从零初值直接代入，仅给一次迭代预算 | `4`，`run_failed`，`solver.pr76_recycle.iteration_limit` | `failed`，无流股、单元结果或回流复验摘要 |

这些测试与[内存装配回归](../../crates/rf-property-package/tests/pr76_package.rs)均使用合成参数。真实样例的交付条件见 [D3 清单](../thermo/pr76-evidence.md#d3-公开轻烃包准备)。

### 单撕裂回流的初值与复验

[四组分回流测试](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/recycle.rs)从已收敛的 `s-rec` 流股读出总摩尔流量、各组分摩尔分数、总摩尔焓与压力。测试程序将各组分摩尔流量（mol/s）、焓流（W）和压力（Pa）保存为另一份 v4 工程的[撕裂初值](../../crates/rf-store/src/project_v4/pr76.rs)，重新查询该文件后执行。CLI 只读工程，不自动保存或复用上一次结果。

在此工况下，给定上述初值时一次直接代入即满足判据。[求解器](../../crates/rf-solver/src/pr76_recycle.rs)再用返回流股单独复验一次。`recycle.iterations` 统计这两次求值，因此可以比 `max_iteration_evaluations` 多一。外部衡算只计新鲜进料、放空气和节流后的产品，回流只在混合与分流时计入。无论执行成功或预算耗尽，另起进程查询磁盘工程时 `results` 仍为 `not_run`。

## 旧协议查询

同一份含 PR76 能力的 v4 工程，读者支持的外层版本与具体能力分别决定行为。

- [v3](../../apps/radishflow-studio/src/headless/project/mod.rs) 在工程版本检查阶段拒绝 v4（`unsupported_capability`）。
- v16 能识别 v4。上述合成测试用 `queries: []` 核对到退出码 `0`、`project.read_only: true` 和 `project.read_only_reason: "unsupported_capability"`。该结果仅说明可以查询只读元数据，不授予执行或保存能力。
