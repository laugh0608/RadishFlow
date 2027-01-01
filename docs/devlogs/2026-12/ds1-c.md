---
maintenance: frozen
status: closed
---

# DS1-C · 差异预览与单次采纳

2027-01-01，基于 `dev` 的 `0430b00a`（DS1-B 隔离试算与候选资格）。限 [DS1-C 共享层](../../topics/modeling/design-specifications.md#ds1-c-差异预览与单次采纳)与公开二元合成工程。

## 无窗口验收

`cargo test --offline --locked -p radishflow-studio --lib --no-default-features design_specifications` 通过 39 项，DS1-C 新增 12 项。

- [写入与撤销](../../../apps/radishflow-studio/src/design_specifications/trial/tests/adoption.rs)覆盖 QS2 正向、QS3 正向和已应用组成反算的起点。35 mol% 目标下 α 从 0.6 到约 0.5，距下限约 0.5、距上限约 0.45。逐字段核对只写 α，原计划和历史快照不变。正式结果由 Current 转为 Stale，原为 Missing 仍为 Missing。核对撤销、重做和暂停后无自动计算请求。
- 同值采纳保留 Current、修订和重做记录，消费候选并暂停。另用与 0.6 相邻的下一个可表示数作下界，确认一位浮点差异仍按求解器原值写入。
- [预览身份与取消](../../../apps/radishflow-studio/src/design_specifications/trial/tests/adoption/guards.rs)覆盖关闭重开、相同结果的新试算、失败诊断、差异不符及其他会话回执。确认线程已结束、成功回执尚未处理时关闭对应预览，阻止写入并保留占用直到回收。
- [资格复核](../../../apps/radishflow-studio/src/design_specifications/trial/tests/adoption/eligibility.rs)覆盖两次重读的缺包与同版本换内容、同内容重绑、任务改回、输入撤销、重开、计划切回、正式结果变化和未决编辑。分别检查租约到期与撤权，取消和线程异常时也要识别撤权。

未实现 DS1-D 正向恢复和目标核对，未接桌面或做实窗验收。工程 v4、CLI、PR76 工作台和 Tauri 独立构建未改动。

## 仓库复核

`CARGO_NET_OFFLINE=true ./scripts/check-repo.sh` 通过治理、文本、格式、严格 Clippy 和工作区测试。3,453 项通过，0 失败，沿用 1 项 4,096 股进料的大图计时忽略设置。

临时索引核对资产、体量、目录及差异。文档篇幅检查通过，19 项提示均来自旧周志。[架构图](../../architecture/architecture-map.html)更新计算任务与反算节点。静态核对 221 个节点、426 条上游关系及来源，标识与依赖不变。
