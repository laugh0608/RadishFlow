---
maintenance: frozen
status: closed
---

# DS1-B · 隔离副本试算与候选资格

2027-01-01，基于 `dev` 的 `b87b3ceb`。限 [DS1-B 共享层](../../topics/modeling/design-specifications.md#ds1-b-隔离副本试算与候选资格)与公开二元合成样例。

## 无窗口验收

`cargo test --offline --locked -p radishflow-studio --lib --no-default-features design_specifications` 通过 27 项，含 DS1-A 的 12 项及 DS1-B 的 15 项。

- [试算与数值](../../../apps/radishflow-studio/src/design_specifications/trial/tests.rs)用 QS2 正向、QS3 正向和正式组成计划运行。核对原工作区逐阶段相等，已有正式结果或 Missing 均不变。35 mol% 反求 α ≈ 0.5，原值 0.6。产品 A、B 总量分别为 11/7、24/7 mol/s，甲烷为 1、1.2 mol/s。两端点根均接收，45 mol% 保留两个同号端点并返回未括根。另验二分预算、显式尺度及内层线性失败。
- β = 1 的零流组成在预检阻止。β = 1 − 1e−12、α 下限 0.6 时，首点流量残差小于 1e−10 mol/s，组成偏差仍大于 0.02 mol/mol，未产生候选。
- [生命周期](../../../apps/radishflow-studio/src/design_specifications/trial/tests/lifecycle.rs)用线程同步在二分期间取消。加载、求解、接收前复核各阶段还验已排队回执、派发失败与撤权。旧阶段、其他会话、关闭后作业、工作线程异常不能恢复旧结果。
- [资格与证据](../../../apps/radishflow-studio/src/design_specifications/trial/tests/qualification.rs)覆盖两次实际加载时的缺包、同版本换内容、重绑、输入撤销、计划改回、同路径重开、正式结果变化、租约到期及显式撤权。内部故障注入破坏后端、版本、装配、释放、向量、生产者、组成、流量、尺度或全局衡算，均只产生诊断。

本批没有工程写入、采纳、正向恢复或客户端接线。未做实窗、跨平台或真实物性精度验收。工程 v4、CLI、PR76 工作台及 Tauri 独立构建未改动。

## 仓库复核

`CARGO_NET_OFFLINE=true ./scripts/check-repo.sh` 通过治理、文本、格式、严格 Clippy 与工作区测试。共 3,441 项通过，0 失败，沿用 1 项 4,096 股进料的大图计时忽略设置。

临时索引核对资产、体量、目录及差异。文档篇幅检查通过，旧周志有提示。[架构图](../../architecture/architecture-map.html)同步计算任务与反算节点，静态核对 221 个节点、426 条上游关系及来源文件，保留原标识与依赖。
