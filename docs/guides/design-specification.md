---
maintenance: living
---

# 从产品组成反求分流比

更新时间：2027-01-01

要让产品 B 的甲烷摩尔分率达到 **35 mol%**，分流器 1 的 A 出口比例 α 应从 0.6 调到多少？在 [Studio](studio-quick-start.md#启动方式) 中先试算，预览差异后再决定是否采纳。最后把 α 固定下来，另做一次正向复算。这个例子的解约为 **0.5**。

本指南使用可编辑的固定温压二元合成工程。两份工程均保持 300 K、650000 Pa 和分流器 2 的 β = 0.25。只验证物料模型，不推断热负荷、相平衡或实际装置精度。

## 选择起点

| 打开工程 | 进入「运行 → 通用反算」后 | 采纳后点「切回正向」的效果 |
| --- | --- | --- |
| [QS2 双进料交叉回流](../../examples/flowsheets/fixed-tp-cross-recycle-binary-hydrocarbon.rfproj.json) | 目标为空。选 mol% 并填 35 | 结束反算草稿，沿用原联立模块计划 |
| [QS3 已配置组成目标](../../examples/flowsheets/fixed-tp-product-composition-binary-hydrocarbon.rfproj.json) | 自动带入 35 mol% 及原释放设置 | 单独修改计划，移除组成目标、α 释放及对应的显式尺度，保留正向 EO |

若想先看起点读数，在 QS2 工程的「运行 → 稳态计划」按 F5，等求解成功，再到「结果」点「从产品 B 甲烷组成新建反算任务」。此时约 37.1429 mol% 是当前正向结果，只读。请另填 35 作为目标。

## 试算和采纳

1. 核对产品引用为 `splitter-2.outlet_b` 的 `s-pb`，组分为 `methane`。35 mol% 等于 0.35 mol/mol。若在 mol% 栏填 0.35，含义会变为 0.0035 mol/mol。
2. 选择 `splitter-1` 的 α，范围取 0 到 0.95，迭代上限取 64。选择「联立方程 (EO)」。在这个正流量例子中，单独调节 β 只能改变产品 B 的流量，不能调节其组成。
3. 点「检查」，就绪后点「隔离试算」。在反算页也可以分两次按 F5。按 Esc 取消后，等后台回收，再检查并重试。
4. 点「预览采纳」，核对原值 0.6、候选约 0.5、变化约 −0.1，以及距上下限约 0.5 和 0.45。确认唯一写入项为 `splitter-1.outlet_a_split_fraction`。可展开物性依据核对版本和指纹。
5. 默认焦点在「取消」。直接按 Enter 会关闭预览，工程不变。需要采纳时再次打开预览，明确点「确认采纳」。实际改值后旧正式结果过期，原来无结果则仍为空。采纳不保存，也不自动运行。

## 切回正向并重开

点「切回正向」，按上表核对计划变化，再点「正向复算」。同时检查「正向复算已收敛」「目标达标」和「产品物料衡算通过」。试算读数不能代替这一步。

| 35 mol% 算例 | 总摩尔流量（mol/s） | 甲烷流量（mol/s） |
| --- | ---: | ---: |
| 产品 A · `s-pa` | 11/7 | 1 |
| 产品 B · `s-pb` | 24/7 | 1.2 |
| 合计 | 5 | 2.2 |

两股新鲜进料合计也是 5 mol/s，其中甲烷 2.2 mol/s。用产品 B 的甲烷流量除以总流量，得到 `1.2 ÷ (24/7) = 0.35`。核对时还要看组成偏差和目标方程残差，避免四舍五入掩盖超差。计算依据见[独立核对](../topics/modeling/design-specifications.md#独立核对)。

使用「文件 → 另存为」保存正向副本，保留源示例。重开副本后查看 α、正式计划及温压。工程 v4 不保存候选、试算目标草稿、撤销历史或上一次计算结果。重开时结果为 Missing，进入「运行 → 稳态计划」按 F5，再到结果页核对产品 B。若要重复反算，请新建任务。

## 失败和撤销

| 现象 | 恢复方法 |
| --- | --- |
| 45 mol% 通过检查，试算显示 `TargetNotBracketed` | 查看两个端点。α 在 0 到 0.95 时，产品 B 组成约为 20 至 43.2653 mol%。点「返回目标值」，改回 35，再检查和试算。失败试点不能采纳 |
| 需要撤销已经采纳的 α | 用输入撤销，α 回到 0.6。要恢复正式组成计划，另在「稳态计划」点「撤销计划」。两套历史相互独立，撤销或重做都不会恢复旧候选资格 |
| 计划或输入改动后依据过期 | 解决未决编辑，确认当前计划和选包，新建任务再试算。需要固定输入的正向结果时，先核对计划中没有释放量 |
| CLI 报 `project_conflict` 或 `cached_package_missing` | 重新查询实际副本并核对变化，或恢复匹配的本地物性索引、清单与载荷，再发起新请求 |

## 用 CLI 单独复算保存件

以下步骤限上表两种**已切回正向**的副本。QS2 用协议 v5，QS3 用 v10。两者读取的工程格式均为 v4。先按[本地 CLI 说明](../reference/headless-cli.md)准备 `radishflow-studio` 可执行文件。

在单独目录中放置下列文件。路径相对请求文件解析。

- 把正向副本命名为 `正向副本.rfproj.json`。
- 复制[离线索引](../../examples/automation/bundled-tp-flash.index.json)为 `index.json`，将[示例物性包目录](../../examples/sample-components/property-packages/binary-hydrocarbon-lite-v1)完整复制到 `cache/binary-hydrocarbon-lite-v1/`，保留 `manifest.json` 和 `payload.rfpkg`。
- 以 QS2 为例，保存以下 `query.json`。QS3 将两份请求的 `schema_version` 都改为 10。

```json
{
  "schema_version": 5,
  "project": "正向副本.rfproj.json",
  "queries": [
    {"id": "plan", "query": {"kind": "results", "scope": "flow_plan"}},
    {"id": "result", "query": {"kind": "results", "scope": "flow"}}
  ]
}
```

运行 `radishflow-studio --headless query query.json`。检查 `project.read_only` 为 false、计划的 `ready` 为 true、结果为 `missing`。把查询返回的 `project.document_id`、`project.file_sha256` 填入下方 `verify.json`。用 `project.flow_revision` 替换示例的输入修订 1，用计划查询值 `plan_revision` 核对当前计划修订 0。

```json
{
  "schema_version": 5,
  "project": "正向副本.rfproj.json",
  "expected_project": {
    "document_id": "替换为查询到的工程 ID",
    "file_sha256": "替换为查询到的文件摘要"
  },
  "flow_resources": {
    "cache_root": "cache",
    "auth_cache_index": "index.json",
    "package": {"kind": "preferred"}
  },
  "steps": [
    {"id": "verify", "action": {
      "kind": "run_flow", "expected_revision": 1, "expected_plan_revision": 0
    }}
  ],
  "queries": [
    {"id": "plan", "query": {"kind": "results", "scope": "flow_plan"}},
    {"id": "result", "query": {"kind": "results", "scope": "flow"}}
  ]
}
```

运行 `radishflow-studio --headless execute verify.json`。在 `queries` 找到 `id` 为 `result` 的记录。核对 `value.status` 为 `current`，`value.origin.execution.step` 为 `verify`。在 `value.streams` 按 `id` 找到 `s-pb`，在其 `components` 按 `component_id` 找到 `methane`，看 `mole_fraction` 和 `flow_mol_s`。不要取工程中流股模板的初值。

QS2 的 `execution_kind` 应为 `simultaneous_modular`。QS3 应为 `equation_oriented`，方程与验收契约均为 v1，`evidence.solved_parameter` 和 `evidence.verified_target` 均为 null。只有从原始组成工程完整演示正式反算时，才使用[带采纳步骤的 v10 模板](../../examples/automation/adopt-product-composition-v10.request.template.json)。CLI 不回写工程，重新查询时仍为 `missing`。
