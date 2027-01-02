---
maintenance: frozen
status: closed
---

# DS1-E · 桌面接入

2027-01-01，基于 `dev` 的 `44c0ee32`。[通用反算](../../topics/modeling/design-specifications.md#ds1-e-桌面接入)接入 egui，使用公开的双进料固定温压二元合成工程。未改工程 v4、CLI、求解算法或依赖。Tauri 和 PR76 反算不在本批范围内。

## 无窗口验收

- [来源检查](../../../apps/radishflow-studio/src/design_specifications/desktop/source/tests.rs)和[计算名额](../../../apps/radishflow-studio/src/studio_run_owner/tests/design.rs)新增 6 项。核对重新绑定、同名物性内容变更、索引更新、显式选包、后台互斥及取消回收。独立任务占用时不消费待执行的自动计算。
- [桌面会话](../../../apps/radishflow-studio/src/studio_gui_shell/design_spec/tests.rs)覆盖 QS2 正向与 QS3 正式组成计划，核对隔离、单次采纳、切回正向和新运行结果。正向读数带入后目标仍为空。取消重检保留原读数。确认期间取消、旧弹窗、工程替换、变量浏览器展开、正向取消重试及撤销后旧结果失效分别验证。
- 离屏按键和指针验证预览、确认、取消与 45 mol% 不括根后的字段回跳。[编辑器](../../../apps/radishflow-studio/src/studio_gui_shell/design_spec/editor/tests.rs)和[报告](../../../apps/radishflow-studio/src/studio_gui_shell/design_spec/report/tests.rs)核对单位切换、无效区间、显式尺度、最小浮点差异与舍入显示相同但目标超差。中英文任务栏按 300 像素内容宽度检查，未缩小原生窗口下限。

## macOS 调试实窗

使用临时入口和独立临时 HOME，打开[组成样例](../../../examples/flowsheets/fixed-tp-product-composition-binary-hydrocarbon.rfproj.json)。自动化在原生窗口内按实际控件位置注入点击和按键，验证 F5 检查和试算、Esc 取消、回收后重试、预览默认 Enter 取消、再次预览并显式采纳、切回正向和手动复算。未做真人、其他平台或辅助技术实机验收。

35 mol% 目标得到 α = 0.5000000000000682。正向复算甲烷摩尔分率 0.3500000000000153 mol/mol，总物料残差约 8.88e-16 mol/s，甲烷残差为 0 mol/s。首次脚本取到刷新前的控件，第二次退出超时。修正临时脚本后走查和拆分模块后的复验均成功并自动退出，临时入口已移除。保存重开、CLI v5 / v10 对照与独立衡算归 DS1-F。

## 回归与治理

- `cargo test --offline --locked -p radishflow-studio --lib --no-default-features design` 通过 56 项，桌面二进制定向过滤 `design_spec` 通过 12 项。已重新构建常规桌面程序。
- `CARGO_NET_OFFLINE=true ./scripts/check-repo.sh` 通过治理、文本、格式、严格 Clippy 和工作区测试。3,482 项通过，0 失败，沿用 1 项 4,096 股进料大图计时忽略设置。定向结果与工作区测试不累加。
- 后台动作、窗口事件和中央面板分拆后，临时索引检查资产、文件体量、目录和差异。文档篇幅及 Bash 分类回归通过，19 项提示来自旧周志。[架构图](../../architecture/architecture-map.html)静态复核 221 个节点及 426 条上游关系，更新计算任务与反算说明，节点标识和依赖未变。
