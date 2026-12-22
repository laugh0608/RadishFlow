# 固定温压求解计划的 CLI v4–v6 契约

更新时间：2026-12-19

本地脚本与适配器可用本篇核对分块回流、仿射联立与物料联立方程三种计划的请求、结果及版本保护。通用动作、项目指纹和退出码见 [CLI 总参考](headless-cli.md)，混合分区见 [CLI v7](headless-cli-v7.md)。

## QS1-C CLI v4（2026-10-31，已实现）

本节对照 `query` / `execute` 的请求版本 v3 与 v4；请求版本与工程版本独立。v4 读取已知工程 v1—v4，未知 v4 能力只给安全元数据与只读原因，不进入可编辑工作区。v3 在任何编辑 / 资源读取 / 求解前拒绝工程 v4；inspect / run v1/v2 和现有 FFI 保持原能力。v4 不增加保存、项目 JSON 导出、sidecar / 偏好或缓存写入；路径、expected_project 原始文件 SHA-256、请求局部步骤引用和退出码延续 v3。

新增严格词汇：

| 入口 | v4 增量 |
| --- | --- |
| `results` / `actions` 的 `scope: "flow_plan"` | 正式 configuration、plan_revision、计划拓扑 ready / not_ready、simulation_dirty、方法与动作；ready 不替代输入 / 物性 / 授权检查 |
| `configure_flow_plan` | 必填 expected_plan_revision 与整份 plan，原子应用；允许保存边界尚未就绪但形状合法的配置，不修改物理 revision |
| `run_flow` | 同时必填 expected_revision 和 expected_plan_revision；只运行已应用计划，实际 Run 仍要求 flow_resources |
| `create_unit` | unit_kind 新增 splitter；原六类保留 |
| `write` | Splitter 输入 field 新增 outlet_a_split_fraction，Number / SI / DimensionlessRatio / [0,1]，无缺省比例 |
| `connect_exact` | 必填 expected_revision、source / sink `{unit,port}` 和 stream 身份；允许显式闭环，不替换已占用端口；旧 connect 仍使用原无环建议规则 |

计划 DTO 独立于文件 DTO。method 是 `radishflow.acyclic-sm/1` 或 `radishflow.partitioned-sm/1`；无环计划只有 method。分块计划示例：

```json
{
  "kind": "configure_flow_plan",
  "expected_plan_revision": 0,
  "plan": {
    "method": "radishflow.partitioned-sm/1",
    "acceptance_contract_version": 1,
    "temperature_k": 300,
    "pressure_pa": 650000,
    "max_iteration_evaluations": 500,
    "tears": [{
      "stream": {"id": "s-recycle"},
      "source": {"unit": {"id": "splitter-1"}, "port": "outlet_a"},
      "sink": {"unit": {"id": "mixer-2"}, "port": "inlet_b"},
      "initialization": {"kind": "zero_component_flows"},
      "residual_scaling": {"kind": "evaluated_fresh_total"}
    }]
  }
}
```

初值也可为 `{"kind":"component_flows","values":[{"component_id":"methane","value_mol_s":0}]}`；尺度可为 `component_values`，同样使用 values。运行就绪时显式向量必须完整绑定项目组分，初值非负、尺度严格正，重复条目和非有限数拒绝。上述单条仅说明形状，不是二元工程的完整向量。撕裂流股和端点支持 v3 身份引用；plan revision 的前序引用使用 `{"step":"configure","output":"plan"}`，只接受已经成功且确实输出计划修订的步骤。预算为 1—500 整数，独立最终复核另计一次。

入口 response.project 保留实际读取的 project_schema_version / file_sha256；另有 in_memory_required_project_schema_version，表示当前内存状态需要的保存版本，不声称已写盘。结果 `execution_kind=acyclic_sm|partitioned_sm`：Current 分块载荷包含生产者 streams、按执行顺序的 blocks / members、最终真实局部 I/O、assumed / returned、逐组分残差 / 尺度 / 固定容差、独立复核与实际 costs。来源包含实际方法 / 验收契约 / 规范配置指纹和已加载包证据；运行身份继续使用请求内 step 引用。Stale / Missing / Failed 不给正式 fields；失败试算值、残差和调用数只在 diagnostic_evidence。

[运行步骤的回执](../topics/variable-browser/stable-references.md#cli-v4-运行回执)记录当时的计划修订、结果与诊断。v4 在[同一请求内](../topics/variable-browser/stable-references.md#cli-v4-请求内结果复用)按当前资格和实际运行身份复用成功结果。每次 `results / flow` 的 `value` 都完整输出。同修订复算后，`origin.execution.step` 指向当前运行。修改计划再改回，旧回执保持原样，复算前仍返回 `stale`。求解失败后查询返回该次诊断和可用的失败证据。

v4 `execute` 在步骤与查询结束后[分段写出](../topics/variable-browser/stable-references.md#cli-v4-编码与写出)一份 UTF-8 JSON，末尾保留一个 LF。分段边界没有协议含义。序列化、写入或刷新失败时，诊断写入 stderr，退出码为 5。即使已收到部分或全部字节，也应丢弃本次输出。

设备提案沿用相同领域预览与规范摘要编码；v4 使用 `headless-v4-confirm-v1:`，覆盖原文件、前序动作、正式计划及内存能力变化，旧 v3 摘要不能代用。计划改变或改回后，既有结果 / 在途任务 / 已准备输出的资格都需要重验；计划资格不并入 QS0 或普通工程编辑身份。

可直接查询[公开回流工程](../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json)：

```sh
target/debug/radishflow-studio --headless query examples/automation/query-recycle-v4.request.json
```

[运行请求模板](../../examples/automation/run-recycle-v4.request.template.json)给出完整期望与显式资源位置；先将 flow_resources 指向已有、未到期的 binary-hydrocarbon-lite-v1 缓存 / 索引，工程内容改变后重新 query 获取入口 SHA。CLI 不创建替代物性包。公开工程按默认比例 0.6 运行，迭代 48 次、独立复核 1 次，局部调用 102 次。[固定温压回流对照记录](../devlogs/2026-12/2026-W50.md#2026-12-12-日终复核)

### 分块回流停供与恢复

[停供请求](../../examples/automation/stop-recycle-feeds-v4.request.json)与[恢复请求](../../examples/automation/restart-recycle-feed-v4.request.json)使用仓库自带的二元烃 Lite 包和索引。在仓库根目录分别执行。第一条预期退出 4，第二条预期退出 0。

```sh
target/debug/radishflow-studio --headless execute examples/automation/stop-recycle-feeds-v4.request.json
```

`both` 先以两股进料运行。将 `s-fa` 设为零后，`single` 仍可用 `s-fb` 的 3 mol/s 供料。再把 `s-fb` 设为零，`empty` 在初始化时报告 `solver.partitioned.nonpositive_fresh_flow`。此时 `plan` 查询的 `value.ready` 仍为 `true`，`results / flow` 返回 `failed`。两次成功的结果只留在各自的步骤中。

```sh
target/debug/radishflow-studio --headless execute examples/automation/restart-recycle-feed-v4.request.json
```

步骤出错后，原请求内余下的动作不会执行。工程文件仍为修订 0，直接用修订 2 恢复会得到 `record_conflict`，退出 2。恢复请求从头重放前四步，在全停状态直接把 `s-fa` 改到 4 mol/s，再以修订 3 运行 `restored`。产品 4 mol/s，回流 6 mol/s。确认 `origin.execution.step` 为 `restored` 后再读取字段。

若要对照 [Studio 撤销和重做](../topics/variable-browser/stable-references.md#分块回流失败后的撤销与重做)，可在新请求中重放停供请求的前四步，再将 `s-fb` 依次写回 3 和 0 mol/s。两次写入的 `expected_revision` 分别为 2 和 3。此时再恢复 `s-fa`，运行使用修订 5。这条路径使用 v4 的显式写入和运行步骤，不传入 Studio 的历史命令或上一请求的运行身份。对照中省去中途失败的运行，保留此前的成功步骤以核对过期来源。

要比较[同修订分支](../topics/variable-browser/stable-references.md#分块回流的同修订分支)，可在 `s-fb` 写回 3 mol/s 后分别发起三次从原件重放的请求。各自在修订 3 把 `s-fb` 写为 0、把 `s-fb` 写为 4 或把 `s-fa` 写为 4，再运行修订 4。两个成功请求的快照 ID 都可为 `example-qs1-fixed-tp-recycle-rev-4-seq-3`，结果字段分别有 59、63 个。调用方应将来源与本次响应关联，跨请求不能仅按步骤名、修订和快照 ID 合并结果。

重复查询每次都返回完整内容。v4 只在[当前分块失败证据、运行身份和报错步骤一致](../topics/variable-browser/stable-references.md#cli-v4-请求内结果复用)时复用失败回执。串联回流的后段若失败，前段已复核的报告只见于 `diagnostic_evidence.completed_blocks`。诊断中的试值不能用于正式结果。

### 计划修订与过期来源

在[同一份 r4 输入](../topics/variable-browser/stable-references.md#分块回流的计划代次)上，依次用 `configure_flow_plan` 将上限从 500 改为 48、恢复到 500、再改为 48。三步的 `plan_revision` 依次为 1、2、3。

- 再应用相同配置返回 `unchanged`，其 `outputs.plan.revision` 仍为 3，后续 `run_flow` 可引用该输出。
- 引用第一步仍解析为 1。即使配置与修订 3 相同，运行也会以 `record_conflict` 退出 2。检查 `error.details.owner = "plan"`、`expected = 1` 和 `actual = 3`。后续写入不执行，终态查询保留原来源。
- `simulation_dirty = false` 只说明计划和保存基线相同。换代后有历史成功结果时，流程查询返回 `stale` 和 `reason = "plan_changed"`。过期查询的 `origin.execution` 保留步骤和物性包信息，省略 `plan`。按 `step` 查找本响应的对应运行，在 `steps[].result.origin.execution.plan` 读取当时的配置摘要。当前 `flow_plan` 不能代替历史计划。

过期原因相对上次成功运行判断。仅正式输入失效时为 `input_changed`。计划换代后为 `plan_changed`，即使同时改过输入、最后恢复了原值，编辑先后也不影响这个判断。旧步骤仍保留当时的结果。此时 `results / flow` 不返回 `fields`。[过期原因与运行接收](solve-snapshot-results.md#无界面资格判定)

### 只读取指定运行的结果

只需要各次运行的结果和最终计划时，可在[回流](../../examples/automation/run-recycle-v4.request.template.json)或[调压](#连续调压与重算)请求副本中把 `queries` 改成下面的数组，省去最后一次结果的重复输出。

```json
[
  {"id": "plan", "query": {"kind": "results", "scope": "flow_plan"}}
]
```

按 `steps[].id` 找到对应的 `run_flow`，例如回流的 `solve` 或调压的 `restored`。确认 `reception=applied`、`terminal=succeeded` 且 `result.status=current` 后，读取该步的 `result.fields`。同修订复算也要核对 `result.origin.execution.step`。迭代超限时退出 4，读取该步诊断和 `result.diagnostic_evidence`，没有正式字段。

步骤回执只说明运行当时的状态。如需判断所有动作完成后哪些结果仍然有效，保留 `results / flow` 查询。尤其在运行后编辑输入、更改计划或再次运行时，不能凭先前的成功回执认定结果仍然有效。

### 改回进料流量与复算

在[双进料示例的测试副本](../../apps/radishflow-studio/tests/fixtures/dual-feed-r2.rfproj.json)中，A 和 B 分别为 2、3 mol/s。下表按一个 v4 `execute` 请求的步骤顺序列出结果。要观察中间状态，只发送到该步为止的步骤，再读末尾的 `queries`。计划修订始终为 0。

| 最后一步 | 内存修订 | `results / flow` | 结果来源与混合出口 |
| --- | ---: | --- | --- |
| 初次运行 `initial` | 2 | `current` | `initial`，序号 1，5 mol/s |
| 把 B 写为 7 mol/s | 3 | `stale` | `initial`，无当前值 |
| 复算 `higher` | 3 | `current` | `higher`，序号 2，9 mol/s |
| 把 B 改回 3 mol/s | 4 | `stale` | `higher`，无当前值 |
| 复算 `restored` | 4 | `current` | `restored`，序号 3，5 mol/s |

改回原值也会提交变更。复算前 `reason=input_changed`，流程查询不提供 `fields`。单独查询流股的 `fields` 时，旧结果行保留快照、修订和序号，状态为 `stale`，值为 `null`。重复写入当前值则返回 `unchanged`，修订和结果状态都不变。

`project.flow_revision` 仍是文件入口修订 2。写入后看该步的 `after_revision`，运行来源看 `result.origin` 和字段的 `variable.source`。若跳过 `higher`，改回后仍须复算，最终序号为 2。详见[请求内编辑对照](../topics/variable-browser/stable-references.md#双进料请求内编辑与复算)。

### 进料写入被拒

在上例把 B 改到 7 mol/s 后，内存修订为 3。紧接着写入或在 `higher` 之后写入，均按下表返回。修订检查先于流量校验。

| 写入的 `expected_revision` | B 流量（mol/s） | 退出码与 `status` | 步骤首错 |
| ---: | ---: | --- | --- |
| 2 | 9 或 −1 | 2 · `error` | `record_conflict`，文档修订预期 2，实际 3 |
| 3 | −1 | 3 · `blocked` | `action_rejected`，`details.reason=invalid_input` |

拒绝步骤返回 `outcome=rejected`，其 `error` 与顶层首错一致。后续运行和写入不会执行，也没有回执。`queries` 仍按顺序执行，查询不存在的流股只在该项报告 `object_missing`。先前未复算时仍为 `stale`，已复算时仍能读取 `higher` 的当前结果。新请求从磁盘工程开始。详见[双进料写入被拒](../topics/variable-browser/stable-references.md#双进料写入被拒)。

### 负流量被拒后重试

对同一磁盘副本重新调用 v4 `execute`，B 仍为 3 mol/s，工程修订仍为 2。若第一步直接以 `expected_revision=3` 写入 10 mol/s，会得到 `record_conflict`（预期 3，实际 2），退出 2。此时 `results / flow` 返回 `missing / no_result`，没有上次请求的运行来源。

要复现原来的运行顺序，从修订 2 重放首次运行、把 B 写为 7 mol/s，以及原先执行过的 `higher`。省去被拒的步骤，按需要选择后续动作。

- 保留 7 mol/s，直接以修订 3 运行 `retry`。混合出口为 9 mol/s。
- 以修订 3 把 B 写为 10 mol/s，收到 `after_revision=4` 后以修订 4 运行 `retry`。混合出口为 12 mol/s。

两条路径的 `expected_plan_revision` 均为 0。成功时退出 0，顶层 `error` 为 `null`。末尾两次流程查询都与 `retry.result` 一致，原步骤回执仍描述各自运行时的结果。见[Studio 与 CLI 恢复对照](../topics/variable-browser/stable-references.md#双进料负流量被拒后的恢复)。

### 闪蒸后混合的无回路结果

[工程 v2 示例](../../examples/flowsheets/feed-flash-mixer-binary-hydrocarbon.rfproj.json)使用默认无回路计划。[CLI v4 请求模板](../../examples/automation/run-feed-flash-mixer-v4.request.template.json)指定工程修订 2、计划修订 0。复制模板，将 `flow_resources` 指向有效的二元烃 Lite 缓存和索引。相对路径以请求文件所在目录为准。对照另存的文件时，用 `query` 获取该文件的工程身份、原始字节 SHA-256 和修订，再更新请求。

执行 `radishflow-studio --headless execute <请求文件>` 后，核对 `flow_plan` 的 `ready=true`、方法 `radishflow.acyclic-sm/1` 及 `flow` 的 `status=current`、`execution_kind=acyclic_sm`。从 `fields[].variable` 按 `target.object.stream` 和 `target.field` 读取 `molar_flow` 与 `{"mole_fraction":"methane"}` 等字段，按流股计算各组分摩尔流量。示例的液、汽两股均有正流量，产品为 5 mol/s。

响应中的 `steps` 对应请求动作。无回路结果的单元顺序与实际消费引用在 [Studio 结果表](../topics/unitops/mixer.md#闪蒸后混合)核对。另起进程查询仍为 `missing`。

### 连续调压与重算

[调压模板](../../examples/automation/sweep-feed-flash-mixer-pressure-v4.request.template.json)沿用上述工程与缓存配置。在同一请求中执行四次 `run_flow` 和九次 `write`，只修改内存里的压力。按 [Studio 操作顺序](../topics/unitops/mixer.md#切换单相并恢复两相)先降至 100000 Pa，升到 1000000 Pa，再恢复 650000 Pa。

复制模板并配好相对路径后运行 `radishflow-studio --headless execute <请求文件>`。按步骤 ID 读取各自的 `result`，末尾的 `flow` 查询只对应最后一次运行。

| 步骤 ID | 工程修订 | 运行序号 | 本例字段数 | 核对项 |
| --- | ---: | ---: | ---: | --- |
| `two_phase` | 2 | 1 | 44 | 保存两股相出口与产品的初始数值 |
| `vapor_only` | 5 | 2 | 36 | 液相出口零流量 |
| `liquid_only` | 8 | 3 | 36 | 汽相出口零流量 |
| `restored` | 11 | 4 | 44 | 与初始目标、单位和数值逐项相同 |

每个字段的 `variable.source.revision` 和 `sequence` 应属于本轮。零流量侧保留温度、压力、流量及两项总体组成，不返回该股的相分率、相焓和相组成。按流股 ID 与字段识别相状态，表中数量只适用于本例。另起进程重查原件仍为修订 2、`missing`。

### 降压失败与修正

沿用[无回路示例](#闪蒸后混合的无回路结果)和请求模板，保持 Feed 为 650000 Pa、计划修订为 0。先执行模板中的 `solve`，再用 `write` 把 `flash-1` 的 `inputs.outlet_pressure` 改为 100000 Pa。每次写入和运行都传入动作前的 `expected_revision`。以下各行从同一份修订 2 原件独立重放，均含上述两步。

| 后续动作 | 退出码 | 末尾查询 `flow` |
| --- | ---: | --- |
| 停在修订 3 | 0 | `stale`，`reason=input_changed`，旧字段不可用 |
| 在修订 3 执行 `run_flow` | 4 | `failed`，`solver.step.parameter` 定位到 `mixer-1` 的出口和两个入口，无 `fields` |
| 在修订 3 写入 Mixer 出口压力 100001 Pa | 3 | 写入被拒，`action_rejected`，结果仍为 `stale` |
| 在修订 3 写入 Mixer 出口压力 100000 Pa | 0 | 工程推进到修订 4，结果仍为 `stale` |
| 写入 100000 Pa 后在修订 4 执行 `run_flow` | 0 | `current`，本例 36 个字段，来源修订 4、序号 2 |

`flow_plan.ready=true` 只说明计划就绪。求解失败会停止后续动作，恢复时另发请求。若起点是 [Studio 保存的冲突工程](../topics/unitops/mixer.md#修正闪蒸降压后的出口压力冲突)，先按文件更新身份和摘要，直接从修订 3 写入 `mixer-1` 的 `inputs.outlet_pressure`，再运行修订 4。这次是新进程的首次成功求解，序号为 1。

### 区分工程读取、计划配置与运行失败

CLI v4 在读取工程时先从完整 JSON 探测外层版本。文件截断（即使前面已出现版本号），或 `schemaVersion` 缺失、为 `null`、重复时，`project JSON (version probe)` 后保留原因和行列。探测成功后，v3 / v4 正文缺字段分别提示 `project v3 JSON` 和 `project v4 JSON`。v1 / v2 沿用原正文诊断。

上述格式错误均在 `error.stage = project` 时返回 `invalid_project`，退出 2，步骤与查询均未执行。协议不支持的工程版本也退出 2，错误码为 `unsupported_capability`。脚本应按阶段和错误码判断，提示文字仅供定位。[11 份样本对照](../devlogs/2026-12/2026-W51.md#2026-12-14-工程版本探测诊断)

以下情形针对已知能力的工程 v4、固定温压分块计划和 CLI v4。查询 `results` 时用 `flow_plan` 查看已应用计划，用 `flow` 查看本次请求的结果资格。下表中的运行失败以资源可用且已启动求解为前提。

| 输入或操作 | 退出码 | 如何读回 |
| --- | ---: | --- |
| 工程中 `simulation.steadyStatePlan.tears` 缺失、为 `null` 或含重复 `streamId` | 2 | `error.stage = project`，`invalid_project`。未执行步骤或查询 |
| 循环块没有绑定，例如 `tears: []` | 查询 0，运行 4 | 工程可读。计划 `ready = false`，`not_ready.code` 为 `solver.partitioned.missing_tear`。运行后 `flow` 取得装配失败诊断 |
| 绑定的流股 ID 在工程中不存在 | 查询 0，运行 4 | `solver.partitioned.missing_tear_stream`。诊断的 `stream_ids` 和 `ports` 来自计划，不能用来证明实际连接。装配失败时迭代、复核和局部调用均为 0。[修复前后对照](../devlogs/2026-12/2026-W50.md#2026-12-13-失效撕裂流股改绑与复算) |
| 同一循环块绑定两股不同流股 | 运行 4 | `solver.partitioned.multiple_tears` 指向按配置顺序遇到的第二股。两个串联循环块可各绑定一股 |
| 切开所选流股后仍有环 | 运行 4 | `solver.partitioned.remaining_cycle` 的 `unit_ids` 为原块成员，`stream_ids` 标出所切流股，`ports` 为空。要核对端口须另看正式绑定和实际连接 |
| `configure_flow_plan` 提交负组分初值或非正尺度 | 3 | 步骤被拒，`error.details.code` 为 `solver.partitioned.invalid_component_value`。已应用计划及原有 Current 结果保留，后续步骤不执行 |

表中的绑定错误在装配时返回 `run_failed`。`flow` 的 `diagnostic` 提供代码和定位信息，`diagnostic_evidence.failure_kind` 为 `assembly`。未创建单元操作，局部调用与求值次数均为零。资源索引缺失导致的 `run_start_failed` 发生在求解前。两者都不能当作迭代超限。新鲜进料总量为零、正供料时全回流、迭代预算耗尽分别检查 `solver.partitioned.nonpositive_fresh_flow`、`solver.partitioned.no_finite_steady_state` 和 `solver.partitioned.iteration_limit`。最后一次迭代达标仍须另计一次独立复核。

[可执行文件回归](../../apps/radishflow-studio/tests/headless_cli/v4.rs) · [计划绑定与实际端口](../topics/modeling/recycle-project-and-consumers.md#qs1-c05gui-局部交互方案)

## QS2-C CLI v5（2026-10-31，已实现）

[D06-06](../topics/modeling/simultaneous-project-and-consumers.md)已批准。query / execute 的请求与响应 `schema_version=5`，工程外层仍为 v4；v5 支持原 Acyclic / Partitioned 和新增固定温压仿射联立计划。旧 v4 在创建可编辑工作区前按固定能力范围将 QS2 工程保护为整份只读，执行在资源读取与步骤之前拒绝；v1—v3 原边界保持。

配置请求沿 `configure_flow_plan` 的 `expected_plan_revision`，新 Plan 形状为：

```json
{
  "method": "radishflow.fixed-tp-affine-modular-lu/1",
  "acceptance_contract_version": 1,
  "response_contract_version": 1,
  "temperature_k": 300.0,
  "pressure_pa": 650000.0,
  "scaling": {"kind": "evaluated_fresh_total"}
}
```

- 显式尺度使用 `scaling={kind:"explicit_couplings",values:[...]}`，每项含 `stream`、`source`、`sink`、`component_id`、`variable_mol_s` 与 `residual_mol_s`。前两类端口 / 流股引用沿 IdentityRef / Port，支持前序 receipt；必须完整覆盖所有联立块，重复 / 缺项 / 错绑定不自动补齐。形状合法但图未就绪可配置，Run 明确拒绝。
- `run_flow` 同时检查物理与计划修订；`flow_plan` 查询输出规范配置、就绪诊断、耦合预览和内存所需能力。v5 `connect_exact` 可省略 `sink` 创建产品出口，显式 null 拒绝；旧 v4 仍要求 `sink`。
- 成功结果为 `execution_kind="simultaneous_modular"`，含真实生产者 `streams`、`blocks`、`final_units`、`coupling` / `linear` 和 `costs`，不伪造 tears 或迭代次数。失败只有 `diagnostic_evidence`（含底层 `error_code` 和可选诊断 `code`），不提供正式 fields / streams；Stale / Missing 同样不提供值。未取得数值为 null；失败证据中的 NaN / ±Infinity 为 `{non_finite:"nan"|"positive_infinity"|"negative_infinity"}`，不折叠成 null。字段明细归 D06-04。
- 有执行记录时，`origin.execution.plan` 给出冻结的方法、能力、response / acceptance 版本与配置 SHA-256，`core_method` 记录实际核心方法。若已确认在调用前因物性包到期而停止，`core_method` 为 `null`，`origin.execution.solver_implementation` 为 `not-invoked`。求解器返回失败时仍记录实际实现。同步准备失败时整个 `origin.execution` 为 `null`。 [流程结果来源](solve-snapshot-results.md#当前资格来源与动作守卫)
- Project 响应的 `project_schema_version` / `file_sha256` 继续表示入口原文件；另列 `in_memory_required_project_schema_version` / `in_memory_required_capabilities`，不暗示内存已保存。影响确认前缀为 `headless-v5-confirm-v1:`，不接受 v3 / v4 摘要；普通配置 / Run 无额外确认。

[四成员公开工程](../../examples/flowsheets/fixed-tp-cross-recycle-binary-hydrocarbon.rfproj.json)采用 α=0.6、β=0.25，内部模板刻意不是正确解。先运行[查询模板](../../examples/automation/query-cross-recycle-v5.request.json)，再填写[运行模板](../../examples/automation/run-cross-recycle-v5.request.template.json)的既有有效缓存路径；也可用[正式动作建图模板](../../examples/automation/build-cross-recycle-v5.request.template.json)从空工况创建同一模型、配置并 Run。文件改动后重新查询 SHA；CLI 不创建物性缓存、不保存工程。

```sh
target/debug/radishflow-studio --headless query examples/automation/query-cross-recycle-v5.request.json
target/debug/radishflow-studio --headless execute examples/automation/run-cross-recycle-v5.request.template.json
```

本机真实子进程已验证两个运行模板、三块 / 八未知量、10 次局部调用 / 4 份响应 / 1 次分解 / 9 次三角求解、独立分数组分基准及失败 / Stale / 重开 Missing；整个临时目录（含工程、缓存、索引、sidecar）的字节和条目保持，未创建偏好文件。历史 `8c18f223` 存储库另编译验证只读 / 拒绝覆盖；GUI、Windows / Linux、COM 与远端 CI 未验证，证据归 [W44](../devlogs/2026-10/2026-W44.md)。


## QS3 CLI v6（2026-10-31，已实现）

[QS3-D08](../topics/modeling/equation-oriented-block.md#d08cli-v6验证矩阵与连续开发)使用 `schema_version=6`，工程仍为 v4。旧 v5 固定 Simultaneous 能力，EO 工程只读，execute 在步骤和资源加载前拒绝；v1—v4 不扩词汇。

`configure_flow_plan` 新增 `radishflow.fixed-tp-material-eo/1`。配置、IdentityRef 及尺度 wire 见模板与 QS3-D08。

查询 `results` 的 `flow_plan` scope 返回规范配置、ready、equation_preview（变量 / 方程、匹配与尺度）及能力范围，不加载物性；`flow` Current 返回 `execution_kind=equation_oriented`、真实流股 / 单元与 evidence。失败仅 diagnostic_evidence，不返回正式 fields / streams；保留缺失 / 有限 / tagged 非有限三态及实际 backend 来源。

`adopt_eo_split_fraction` 必填 expected_revision、expected_plan_revision、`execution:{"step":"本请求已接收的 run_flow 步骤"}` 与精确 target（unit object、inputs、outlet_a_split_fraction）。不接受调用者数值或跨请求执行引用。回执含来源、before / after revision、原值 / 采纳值和 persisted=false；单输入事务使结果 Stale、计划保留、不自动重算，相同值 unchanged。固定比例运行需显式改正向再 Run。

确认前缀 `headless-v6-confirm-v1:`；动作只影响请求内存，已验证目录及文件字节不变。

- [EO 工程](../../examples/flowsheets/fixed-tp-material-eo-binary-hydrocarbon.rfproj.json)：产品目标 1.5 mol/s，解 alpha=10/19；非进料模板不是结果。
- [查询](../../examples/automation/query-material-eo-v6.request.json)：无需物性资源。
- [反算运行](../../examples/automation/run-material-eo-v6.request.template.json)、[建图运行](../../examples/automation/build-material-eo-v6.request.template.json)：填写已有有效缓存路径，工程改变后重新查询 SHA。
- [反算 → 采纳 → 改正向 → 重算](../../examples/automation/adopt-material-eo-v6.request.template.json)：引用前序步骤的 document / plan revision。

```sh
target/debug/radishflow-studio --headless query examples/automation/query-material-eo-v6.request.json
target/debug/radishflow-studio --headless execute examples/automation/adopt-material-eo-v6.request.template.json
```
