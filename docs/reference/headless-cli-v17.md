# Headless CLI v17：PR76 稳态流程

更新时间：2026-12-20

本地脚本与无界面集成测试通过 `schema_version: 17` 只读装载含 `radishflow.pr76-steady-state`（v1）能力的 v4 工程与本地 PR76 v2 物性包文件（manifest + payload），调用 `rf-solver::pr76_execution` 执行无回路（`radishflow.acyclic-pr76/1`）或单撕裂回流（`radishflow.pr76-single-tear-recycle/1`）稳态计算。通用退出码、严格 JSON 校验与项目指纹约定见 [CLI 总参考](headless-cli.md)。

## 磁盘只读与资源边界

- `project`、`property_package_manifest` 与 `property_package_payload` 均按请求文件所在目录解析。
- 不初始化 GUI、不读取或创建 Studio 偏好/布局文件、不改写原工程或物性包字节。
- `query` 与 `execute` 均严格拒绝重复键、未知字段与非有限数。

## `query` 请求

```json
{
  "schema_version": 17,
  "project": "acyclic.rfproj.json",
  "property_package_manifest": "pr76-manifest.json",
  "property_package_payload": "pr76-payload.json",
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
- 独立 `query` 中 `results`（`scope: "flow"`）始终返回 `{"status":"not_run"}`，不缓存历史运行结果。

## `execute` 请求与结果

```json
{
  "schema_version": 17,
  "project": "recycle.rfproj.json",
  "expected_project": {
    "document_id": "<from query>",
    "file_sha256": "<from query>"
  },
  "property_package_manifest": "pr76-manifest.json",
  "property_package_payload": "pr76-payload.json",
  "steps": [{"id": "s-run", "action": {"kind": "run_pr76_flow"}}],
  "queries": [{"id": "q-flow", "query": {"kind": "results", "scope": "flow"}}]
}
```

- **收敛（退出码 `0`）**：步骤回执与 `results` 查询返回相同结果对象，含 `status: "converged"`、`method`、`property_package` 摘要、`streams`（温压流量、总组成、总摩尔焓与平衡相态）、`steps`（按拓扑顺序，含非进料单元的 `energy_balance`），回流计划另含 `recycle`（`tear_stream_id`、`iterations`、`acceleration_steps_applied`、`overall_energy_balance` 与 `verification` 残差）。
- **失败与保护**：
  - 纯 TP 物性包（缺少理想气体 Cp）返回退出码 `4`（`code: "run_start_failed"`，`diagnostic.code: "property_package.pr76.missing_enthalpy_model"`），绝不虚构默认 Cp。
  - 物性包载荷哈希或字节长度篡改返回退出码 `4`（`failure_kind: "integrity_mismatch"`）。
  - 工程文件指纹不符返回退出码 `2`（`code: "project_conflict"`）；未知更高能力导致只读返回退出码 `3`（`code: "read_only_project"`）。
  - 旧版 CLI（含 v16）查询含 `radishflow.pr76-steady-state` 的 v4 工程时标记 `read_only: true`（`unsupported_capability`），原文件保持不变。
