---
maintenance: frozen
status: closed
---

# 工作台 03 · M02 空白案例与保存重开验收

2027-01-01，基于 `dev` 的 `229559cd` 后工作区。供开发与验收复跑[建模第二批](../../architecture/studio-workbench-03-modeling.md#m02-空白案例与保存重开)。本批交付本机空白案例和工作副本的保存重开。流程图放置、连线、组分配置、求解和版本交付按后续批次评审。

## 本机保存件与故障测试

- [正文](../../../apps/radishflow-studio/src/pr76_workbench/files/library/authoring/tests.rs)检查首次空白 v4、无损显示单位和半图。拒绝不支持的能力、重复字段、错误端口、悬空引用、重复端点和独立子图中的回路。
- [工作台](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/authoring.rs)通过共享 `AppState` 建四台设备和一股物流。保存、关闭和重开走工作台序列化请求，临时目录写真实 v5 清单与 v4 正文。重建宿主后逐项比较文档、计划、图和摘要。再加一台阀，保存退出期间重连，重开是第 2 代，V0 原文未变。另用已配置热负荷的半图，重开后由规格草稿将 19 kW 改为 23 kW，再保存重开得到 23 000 W。
- [混库](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/profiles.rs)从示例、建版、复刻、导入和空白入口分别生成 v1 至 v5。换软件版本后逐项打开再关闭，清单字节未变。示例保留历史与选包能力。建模案例无标量历史，不签发建版、复刻、交付或运行凭据。另验重名、重载、旧凭据、外改冲突和关闭返回。
- [清单反例](../../../apps/radishflow-studio/src/pr76_workbench/files/library/tests/profiles.rs)覆盖伪降级、混入来源或版本、身份冲突、位置数组及能力不符。异文档正文即使摘要匹配也不能打开或当作本案残留隔离。
- [中断注入](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/interruption/authoring.rs)在新建的 4 个位置、保存的 5 个位置分别注入写入失败和子进程退出，共 18 种组合。正式发布前保留旧状态，发布后读到新内容。核对恢复前后文件摘要集合、保留路径、重复扫描及失败后重试。未模拟硬件断电。

## macOS 调试实窗

在[独立原型](../../../experiments/radishflow-tauri/README.md#脚本化实窗)构建 `native-smoke`，用独立临时 HOME 运行 `node scripts/native-smoke.mjs`。七段通过，结束后重建普通调试版。

| 场景 | 观察 |
| --- | --- |
| [新建和重开](../../../experiments/radishflow-tauri/scripts/native-smoke-blank.js) | 默认示例，选空白保留名称，确认首次保存说明。空图显示待补全，无示例设备、包或结果。创建示例后两案共存，示例仍有复刻和导出入口。同进程重开切换会话 |
| [跨进程重开](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs) | 第二个进程只凭同一临时库重开，处于暂停查阅状态。两案清单与 V0 原文和摘要不变。两段均无选包、计算和重复保存 |
| 示例回归 | 完整进料、组成粘贴与撤回、整组应用和重开通过。正常路径启动五次，采纳五次，保存三次。失败路径启动三次，采纳两次，保存两次。求解与复核阶段分别取消，回收后只计算最新 40 kW 一次 |

实窗使用 WebView 脚本触发交互。半图经共享编辑接口构造，未在窗口内放置设备或连线。未另验系统输入法、其他平台、CLI 复算或物性精度。

## 验证口径

根仓离线 `./scripts/check-repo.sh` 通过 3,326 项，忽略计时 1 项，其中工作台 175 项。Tauri 独立构建，前端 134 项、宿主全特性 18 项和严格 Clippy 通过。各口径分别记录。同步[架构图](../../architecture/architecture-map.html)的桌面候选、共享命令、功能完整性和案例库节点，保留既有关系。
