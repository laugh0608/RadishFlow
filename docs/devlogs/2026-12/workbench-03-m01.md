---
maintenance: frozen
status: closed
---

# 工作台 03 · M01 对象身份验收

2027-01-01，基于 `dev` 的 `fd34fcd5` 后工作区。供开发与验收复跑[完整建模第一批](../../architecture/studio-workbench-03-modeling.md)。本轮只接入按对象审阅、呈现与编辑。未开放从空白建图、半图落盘、任意拓扑求解或版本交付。

## 无窗口与合成验证

- [双进料与双加热器](../../../apps/radishflow-studio/src/pr76_workbench/editing/tests.rs)使用内存工程，分别核对不同负荷、单位、温压流量、组分、粘贴与撤回。跨对象凭据被拒绝。应用一台设备后，另一台的未应用草稿仍归原对象。另测断连、重连、缺组分和组分变化。
- [工作台命令](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/modeling.rs)在临时案例的内存副本中构造空图、未连接进料和第二股进料。通过序列化请求与快照核对编辑、拒绝和放弃。旧保存、建版和关闭保存均未写入，原清单字节相同。
- [前端身份与诊断](../../../experiments/radishflow-tauri/scripts/modeling.test.mjs)、[对象清单](../../../experiments/radishflow-tauri/scripts/diagramOverview.test.mjs)与[队列](../../../experiments/radishflow-tauri/scripts/connection.test.mjs)覆盖同名、同类、跨类型同 ID、换序、删失、改接、无读数、失效回执及重连。组字事件为合成测试。
- 根仓离线 `./scripts/check-repo.sh` 通过，3,309 项通过，1 项计时忽略。关闭默认特性，Studio 工作台定向复跑 158 项通过。Tauri 独立目录前端构建及 130 项测试通过。宿主全特性 18 项、格式和严格 Clippy 通过。各口径有重叠，不相加。

## macOS 调试实窗

在[独立原型](../../../experiments/radishflow-tauri/README.md)构建 `native-smoke`，用临时 HOME 运行 `node scripts/native-smoke.mjs`。沿用四组分合成示例与真实 Rust 会话。五段脚本通过。

| 场景 | 实际观察 |
| --- | --- |
| 本机案例 | F-101 整组改动后切至 E-101，负荷仍为 35 kW。由 S-01 返回原草稿。粘贴、撤回、整组应用、工程撤销、保存和重开通过。四次计算各有独立结果 |
| 旧样例副本 | 正常流程启动五次，采纳五次，保存三次。299 K 失败路径启动三次，采纳两次，保存两次。诊断能回到实际进料 |
| 求解与复核两处取消 | 回收旧任务期间多次修改，显式恢复后只计算最新 40 kW 一次 |

脚本在 WebView 合成键盘和粘贴事件，未读取系统剪贴板。本轮未验证非模板实窗、系统输入法、跨平台或物性精度，未另作 CLI 复算。架构图同步桌面候选、共享命令及功能完整性节点，未改上下游关系。
