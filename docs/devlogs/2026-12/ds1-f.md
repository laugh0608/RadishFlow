---
maintenance: frozen
status: closed
---

# DS1-F · 对照验收

2027-01-01，基于 `dev` 的 `a0c3bd7e`。本批为[通用反算 DS1](../../topics/modeling/design-specifications.md#ds1-f-对照验收)补充回归和[操作指南](../../guides/design-specification.md)。使用公开固定温压二元样例。没有改动正式运行逻辑、求解器、工程 v4、CLI 协议或依赖。

## 交叉核对

[桌面动作](../../../apps/radishflow-studio/tests/headless_cli/design_spec/studio.rs)从可编辑工程建立反算会话，按真实后台路径试算、预览、采纳、恢复正向和复算。在内存中注册逻辑窗口，按文档命令另存到独立目录。源文件逐字节保持不变。

[CLI 进程测试](../../../apps/radishflow-studio/tests/headless_cli/design_spec.rs)从磁盘读取保存件，先查询、执行一次正向计算，再另起进程查询。状态依次为 Missing、Current、Missing。检查文档 ID、文件实际 SHA-256、输入修订、计划修订与配置摘要、运行步骤、物性包标识、版本和载荷指纹。每次 CLI 调用前后检查临时目录项及文件内容。

- QS2 v5 先验 α = 0.6 的原联立模块计划，产品 B 甲烷摩尔分率为 13/35。采纳后按保存件重新计算，核对仿射联立后端和两产品实际输出。
- QS3 v10 从原工程完整运行正式反算 v2、请求内采纳、切换计划、正向 EO v1，另与桌面隔离候选和正向结果核对。从桌面保存件执行时只做正向，验证 α 和 β 均固定、方程无参数变量、没有求出的比例或目标。
- 独立计算只用两股新鲜进料及固定 β。按[解析式](../../topics/modeling/design-specifications.md#独立核对)反解 α，再分别计算两产品总量、甲烷和乙烷流量。按流股及组分标识核对，检查组成偏差、物料残差及按 5 mol/s 缩放的残差，绝对误差限为各自单位下的 1e-10。

| 目标 | α 解析值 | 验收结果 |
| --- | ---: | --- |
| 35 mol% | 0.5 | 两条路径均通过。A、B 总量为 11/7、24/7 mol/s，甲烷为 1、1.2 mol/s |
| 40 mol% | 0.75 | 两种起点均通过。原工程配置的 35 mol% 没有替代本次试算目标 |
| 45 mol% | 区间内无根 | 桌面试算与 CLI v10 正式求解均报告未括根，未采纳。回到 35 mol% 后可恢复 |

## 撤销与失败恢复

[桌面壳回归](../../../apps/radishflow-studio/src/studio_gui_shell/design_spec/tests/reopen.rs)验证计划撤销与输入撤销相互独立，重做后旧资格仍失效。打开损坏文件失败时保留原会话。在同一路径重开正向副本后，保留比例、计划与修订，清空撤销栈和结果，旧预览请求被拒绝。手动复算产生新运行，重新核对生产者读数、执行方法与物性证据。

两种保存件都拒绝旧文件摘要，未执行计算步骤。把随附二元包放入独立临时目录但移除索引记录时，两种协议均报告缺包，无可发布结果。恢复[公开索引](../../../examples/automation/bundled-tp-flash.index.json)后复算通过。

## 验证范围

```sh
cargo test --offline --locked -p radishflow-studio --bin radishflow-studio design_spec::tests::reopen
cargo test --offline --locked -p radishflow-studio --no-default-features --test headless_cli design_spec::
CARGO_NET_OFFLINE=true ./scripts/check-repo.sh
```

桌面壳 2 项、CLI 进程 5 项通过。根仓治理、文本、格式、严格 Clippy 和工作区测试通过，共 3,489 项通过，0 失败，沿用 1 项 4,096 股进料大图计时忽略设置。定向结果不重复累计。

本批未启动原生窗口，实窗范围见 [DS1-E](ds1-e.md)。合成物料模型的对照不代表工业精度、跨平台验收或 PR76 反算能力。Tauri、M07 / M08 及 CLI v17 沿用原边界。
