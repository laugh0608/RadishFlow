---
maintenance: frozen
status: closed
---

# 工作台 03 · M04 拓扑事务验收

2027-01-01，基于 `dev` 的 `44735594` 后工作区。供开发和验收复跑[建模第四批](../../architecture/studio-workbench-03-modeling.md#m04-拓扑事务)。范围限本机建模清单 v5、工程 v4、布局 v1 和四类设备的无回路物料连接。

## 工程与会话

- [共享事务](../../../crates/rf-ui/src/state/actions/binding/tests.rs)核查端口替换、保留规格、重复或冲突操作及成环拒绝。每次成功只推进一个工程历史位置。预览不落盘，不占用 ID，不截断重做。
- [序列化工作流](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/topology.rs)从半图重开，验证补接、外送、单端改接、断开和显式删除。预览期间拒绝叠加编辑、保存与历史回放。取消、旧凭据、错方向、占用、隐式断开、双端替换与回路均不能改图。未应用草稿阻止改图，仍可移动。旧示例无拓扑授权。
- 删除带 19 kW 热负荷的加热器，保留两股物流及对端。撤销恢复负荷、绑定与原位，其他设备及视口保留最新位置。另在预览后仅改计划至 28 kW，工程修订不变，原确认失效，单独撤销负荷仍有效。工程和布局分别核对保存状态。纯布局保存保留重做，新工程编辑截断旧分支。
- [前端协议](../../../experiments/radishflow-tauri/scripts/topologyProtocol.test.mjs)和[端口候选](../../../experiments/radishflow-tauri/scripts/topologyChoices.test.mjs)以合成输入核对授权、端口、流股身份与候选。前端筛选不替代 Rust 确认时复核。

## macOS 调试实窗

[独立原型](../../../experiments/radishflow-tauri/README.md#脚本化实窗)使用 `native-smoke` 调试构建，独立临时 HOME 下运行 `node scripts/native-smoke.mjs`。12 段通过。结束后已重建普通调试版。WebView 脚本触发控件与合成事件，未用系统鼠标、触控板或输入法复跑。

| 场景 | 观察 |
| --- | --- |
| [原有九段](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs) | 进料与粘贴、选包与计算、失败恢复、求解与复核时取消、混库、空白建案、放置和布局重开通过 |
| [接线](../../../experiments/radishflow-tauri/scripts/native-smoke-topology.js) | 复用五台设备。取消预览不改图。建立三股物流，断开第三股两端后保存 |
| 跨进程续建 | 重新打开，按原流股 ID 恢复第三股绑定，增加闪蒸气液两路外送。保存五股物流 |
| 再次打开 | 改接进料来源、断开与补接，检查占用及回路候选。删除外送和加热器，核对撤销重做、绑定和原位。放弃改动后已保存文件不变 |

三段均按落盘正文核对连接和布局，检查 V0 和旧示例不变，建模期间没有启动计算。

## 验证口径

根仓离线 `./scripts/check-repo.sh` 通过 3,353 项，含工作台 198 项，计时忽略 1 项。独立 Tauri 前端构建、164 项测试、宿主全特性 18 项、格式和严格 Clippy 通过。[架构图](../../architecture/architecture-map.html)同步桌面候选、命令、完整性与案例库节点，保留原关系。未验证其他平台、建模案例求解、物性精度或交付兼容性。
