---
maintenance: frozen
status: closed
---

# DS1-A · 通用反算任务模型与能力预检

2027-01-01，基于 `dev` 的 M08 提交 `26d24b59`，并行治理提交 `470f992f` 后复核。范围见[反算专题](../../topics/modeling/design-specifications.md#ds1-a-任务模型与能力预检)。

## 无窗口验证

`cargo test --locked --offline -p radishflow-studio --lib --no-default-features design_specifications` 通过 12 项。

- [两种起点与单位](../../../apps/radishflow-studio/src/design_specifications/tests.rs)用工程 v4 双进料样例和正式输入动作组装的 EO 工程。正向重开无结果，运行后只读带入 13/35 mol/mol。已有反算计划保留原配置。35 mol% 与 0.35 mol/mol 等价，45 mol% 通过配置检查。验证四种策略、目标留空、错误单位、重复运行拒旧及预检前后工作区相等。
- [模型与尺度](../../../apps/radishflow-studio/src/design_specifications/tests/network.rs)覆盖同名对象、换出口、改回流、释放 β、零产品、稀疏进料与空组成、无效区间、预算、显式尺度补齐和原计划保护。双进料新鲜进料总量为 5 mol/s，临时装配 29 个未知量和 29 行方程，方程与验收契约均为 v2。
- [资格与物性](../../../apps/radishflow-studio/src/design_specifications/tests/eligibility.rs)覆盖重开、输入撤销、计划改回、未决编辑、后台占用、只读、物性同内容重绑、来源版本变更、包过期、授权清单与离线时效。PR76 工程不能使用本任务。

本轮未实现副本执行、候选接收、采纳、计划恢复或桌面入口。正向与正式组成运行仅用于建立及校验原有结果。未验 GUI、真实物性精度、跨平台或新增 CLI 行为。

## 仓库复核

`CARGO_NET_OFFLINE=true ./scripts/check-repo.sh` 通过，含治理、文本、格式、严格 Clippy 与工作区测试。共 3,426 项通过，0 失败，按既有设置忽略 1 项 4,096 股进料的大图计时。Tauri 独立构建，本轮未改动或复验。

临时索引复核资产、体量和目录。文档篇幅检查通过，旧周志仍有提示。[架构图](../../architecture/architecture-map.html)更新计算任务与反算节点，静态核对 221 个节点、426 条上游关系与来源文件，标识和依赖关系不变。
