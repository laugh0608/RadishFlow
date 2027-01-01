---
maintenance: frozen
status: closed
---

# DS1-D · 正向恢复与目标核对

2027-01-01，基于 `dev` 的 `2c1e6abc`（DS1-C 差异预览与单次采纳）。[DS1-D 共享层](../../topics/modeling/design-specifications.md#ds1-d-正向恢复与目标核对)以公开二元合成流程验证正式正向求解和独立核对。

## 无窗口验收

`cargo test --offline --locked -p radishflow-studio --lib --no-default-features design_specifications` 通过 50 项，新增 11 项。

- [两种起点](../../../apps/radishflow-studio/src/design_specifications/trial/tests/adoption/forward.rs)覆盖 QS2 联立模块、QS3 正向 EO 及正式组成反算 EO。正向计划全部保留。正式反算单独撤销和重做计划切换，输入历史独立。显式尺度仅移除 α 列和组成行，保留温压和其余尺度。已应用 35 mol% 目标时改用 40 mol% 试算，正式复算按 40 mol% 核对。
- 产品 B 甲烷 35 mol% 的基准中，核对新运行身份、双残差及原行尺度。两路产品总流量分别为 11/7、24/7 mol/s，甲烷分别为 1、1.2 mol/s，与解析值之差均小于 1e-10 mol/s。
- [运行与恢复](../../../apps/radishflow-studio/src/design_specifications/trial/tests/adoption/forward/lifecycle.rs)覆盖同值采纳仍有 Current、取消排队成功、非本次运行、缺包、同版本改包和线程启动失败。取消后保留旧读数，但本次无目标判定。手动重试得到新身份。撤销再重做、草稿、撤权和同内容重绑阻止旧回执发布。
- [资格与结果核对](../../../apps/radishflow-studio/src/design_specifications/trial/tests/adoption/forward/checks.rs)覆盖未决编辑、只读、任务改回、重开、正式结果替换和组成计划同值采纳。内部故障注入检查流股缺失或重复、执行后端和固定参数证据不符。改动产品读数后核对收敛、目标超差与物料不守恒的区别。

未接入 egui 或 Tauri，未做实窗与跨平台验收。未改工程 v4、CLI 或求解算法。保存重开与跨入口复算对照留至 DS1-F。

## 规则与验证范围

`69ae578a` 明确[固定离线检查白名单](../../../AGENTS.md#可直接执行)与风险分层。规则和 DS1-C 提交复用既有功能验收，另查文档、治理、文本和提交钩子。DS1-D 涉及计划、正式计算和结果读取，执行跨模块离线回归。

`CARGO_NET_OFFLINE=true ./scripts/check-repo.sh` 通过治理、文本、格式、严格 Clippy 和工作区测试。3,464 项通过，0 失败，沿用 1 项 4,096 股进料的大图计时忽略设置。

临时索引核对资产、体量、目录和差异。文档篇幅和 Bash 分类回归通过，19 项提示均来自旧周志。[架构图](../../architecture/architecture-map.html)更新计算任务和反算节点，静态检查 221 个节点、426 条上游关系及来源，原标识和依赖保持不变。
