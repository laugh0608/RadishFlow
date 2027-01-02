---
maintenance: frozen
status: closed
---

# DS1-L 加热器保存件复算与 D3 证据核查

2027-01-02，在主仓 `dev` 的 `f8d787c7` 和 [DS1-K 工作区改动](ds1-k.md)上验收[保存与跨入口对照](../../topics/modeling/design-specifications.md#ds1-l-保存与跨入口验收)。使用四组分合成工程，沿用工作台协议 v1、建模清单 v7、工程 v4、包 v2 和 CLI v17。没有改变计算或保存语义。

## 反算值怎样进入新版本

[进程测试](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history/heater.rs)从空白案例经过 [M08 的 V1 至 V6](workbench-03-m08.md)建模，使用两个进料、两台加热器、阀和绝热闪蒸罐。七股流按实际 ID 关联。回到已复核的 V4，显式重绑、恢复自动计算。主加热器为 35 kW，另一台保持 25 kW。

1. 从当前结果的实际出口建立任务，目标初始为空。填入 357 K 和 0 至 50 kW。预览时旧结果和正式计划不变。采纳后只修改主加热器，按未舍入的候选 W 值显式复算。新结果出口温差绝对值不超过 `1e-4 K`。
2. 一次撤销恢复 V4 输入，重做恢复采纳值。两次均不自动求解。普通保存后工作副本仍基于 V4。关闭案例并销毁宿主，新宿主冷重开时没有旧任务、运行绑定、结果或撤销历史。旧采纳请求被拒。重绑后手动恢复，完整读数与采纳后正式复算一致。
3. 建为 V7，摘要与普通保存一致。与手动 40 kW 的 V5 同属 V4 的子版本。逐字段比较 V4 与 V7 的工程正文，只有指定设备的 `heatDutiesW` 值不同。历史比较也仅列出该设备的一项计划差异。
4. 再次销毁宿主并冷重开。未重绑时拒绝运行，重绑后仍须显式恢复。依次核对 V7、V5、V4、V7，旧确认仍被拒绝，V7 正文字节不变。

## 独立 CLI v17

沿用[历史版本资格检查](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history.rs)。四轮各一次只读查询、一次旧摘要拒绝和一次正式执行，共 12 次独立进程调用。CLI 不解释案例库清单。调用前后检查临时目录全部文件。

- 查询核对文档 ID、原始文件摘要、修订、设备与流股 ID、方法、完整负荷计划、包版本及指纹。另一版本摘要均在工程阶段退出 2，步骤和查询为空。
- [收支复核](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history/compare.rs)按 ID 核对七股温压、摩尔流量、组成、相态与焓。逐单元和全流程独立复算组分与焓流收支。组分残差上限 `1e-10 mol/s`，能量残差上限 `1e-6 W`，单元缩放残差上限 `1e-10`。
- 在独立进程中另核对反算分支的实际出口温度。目标由测试保留。工程中没有反算任务，CLI 没有新增反算命令。工作台与 CLI 共用求解内核，不能据此确认真实物性精度。

## 验证范围

根仓离线 `./scripts/check-repo.sh` 通过治理、文本、格式、严格 Clippy 和 3,544 项测试，按配置忽略大图计时 1 项。CLI 套件 170 项通过。独立无桌面特性复跑 `cargo test --offline --locked -p radishflow-studio --no-default-features --test headless_cli -- v17` 通过 26 项。

Tauri 原型单独通过前端 195 项、类型检查、构建、宿主全特性 18 项、格式和严格 Clippy。[两窗定向脚本](../../../experiments/radishflow-tauri/scripts/native-smoke-heater-history.mjs)已静态检查，未运行。上述冷重开为销毁并重新创建 Rust 宿主。上轮 macOS 重连与本轮跨进程实窗重启分别记录。

## D3 本地核查

[四个纯组分及六对](../../thermo/pr76-source-review.md)核对了来源分层、舍入、低温段热容正值、样品对应关系和跨来源覆盖。未发现可为全包确定 EOS 温压声明或批准数据分发的充分依据。原 221 点和另列的三个固定温度候选保持原分组，未新增拟合或评分。
