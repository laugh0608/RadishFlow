# 消息系统需求追踪表

更新时间：2026-12-01

## 用途与维护

用途：保存消息大专题的需求、切片、验收、未决事项及实现证据之间的关联，防止跨阶段遗漏。
读者：规划、实现、评审与测试维护者。
不包含：规则正文的副本、冻结接口或本轮产品能力交付声明。

父专题：[运行、消息与诊断](../runtime-messages-and-diagnostics.md)。本表为配套追踪，不另立功能规范；场景正文见 [验收矩阵](scenarios-and-acceptance.md)。

MSG 编号稳定且不复用；删除 / 替代要求保留去向，拆分保留来源。此处是实施 / 验证状态唯一真相，子专题维护规范，周志记录历史。新增代码或测试时关联要求与场景编号，可用测试名称 / 链接及提交证据，不要求在每个源文件散布编号。

- 设计状态分“方向已确认 / 细化待决策 / 细化已审定”；方向确认不等于接口已冻结。
- 实施状态分“未纳入切片 / 待实现 / 部分实现 / 已实现”；验证状态分“待验证 / 部分通过 / 已通过 / 失败”。三者分别记录。
- 当前所有 MSG 的设计方向已确认；带 D 依赖的完整细节仍待审定。MSG 完整范围仍未验收；A1-I1 / I2 与 A2 首批子集见下方切片记录，表内“—”不代表基础代码不存在，不能直接填整项已实现。
- 进入实施时给每项补充实施状态、验证状态、代码 / 测试路径、证据链接及日期。跨阶段逐段记录，不能用早期部分通过代表全项通过。代码行号变化应维护链接，不以周志中的旧结论替代当前状态。

## 要求与验收关联

下表“待实现 / 待验证；—”明确表示本次没有新增产品实现或验收证据；细化决策见后表。

| 编号 | 要求 / 规范归属 | 切片 | 场景 | 实施 / 验证；代码与证据 |
| --- | --- | --- | --- | --- |
| MSG-01 | [消息分类与来源](message-model-and-lifecycle.md) | N0 / N1 | S-01 | 部分实现 / 部分通过；A1 规格问题与运行诊断来源分开，见下方 A1 证据 |
| MSG-02 | [身份、关联与本地化](message-model-and-lifecycle.md) | N1 / N2 | S-02 | 部分实现 / 部分通过，A1 类型化问题键与双语呈现，N2 事件按运行身份和步序归属。[N2 证据](#n2-评审进展2026-11-25) |
| MSG-03 | [失效、重检与生命周期](message-model-and-lifecycle.md) | N1 | S-03 | 部分实现 / 部分通过；A1 会话失效与重检，见下方 A1 证据 |
| MSG-04 | [恢复与终止错误](message-model-and-lifecycle.md) | N1 / N2 | S-04 | 部分实现 / 部分通过，无回路终止保留出错步的原诊断并标出后续未执行单元，修复重跑有独立身份。[N2 证据](#n2-评审进展2026-11-25) |
| MSG-05 | [过滤与连锁聚合](message-model-and-lifecycle.md) | N1 | S-05 | 部分实现 / 部分通过；A1 共享报告去重，过滤 / 因果聚合待续，见下方 A1 证据 |
| MSG-06 | [状态维度与结果资格](message-model-and-lifecycle.md) | N0 / N1 / N3 | S-06 | 部分实现 / 部分通过；局部检查与结果资格独立，见下方 A1 证据 |
| MSG-07 | [真实步骤与失败证据](execution-trace-and-convergence.md) | N2 | S-07 | 部分实现 / 部分通过，记录真实开始、完成及失败位置，按运行查看步骤。[N2 证据](#n2-评审进展2026-11-25) |
| MSG-08 | [层级、顺序与能力](execution-trace-and-convergence.md) | N2 / N4 | S-08 | 部分实现 / 部分通过，无回路顺序与缺段可见。D-03 已核对固定温压单层回流的迭代与复核坐标，嵌套循环待续。[N2 证据](#n2-评审进展2026-11-25) |
| MSG-09 | [残差与观察值解释](execution-trace-and-convergence.md) | N4 | S-09 | 部分实现 / 部分通过。单出口温度与固定温压单撕裂的[双判据、末次组分及轨迹](scenarios-and-acceptance.md#s-09-固定温压单撕裂回流)已做 macOS 验收。[Q7 串联双块](execution-trace-and-convergence.md#q7-串联双回流块的结果归属)两种终态的整图归属、逐块复核和流股往返已通过 [macOS 实窗验收](../../devlogs/2026-11/2026-W48.md#2026-11-26-q7-串联回流-studio-实窗验收)。内外层残差待续。[回流验收记录](../../devlogs/2026-11/2026-W48.md#2026-11-26-s-09-studio-回流残差实窗验收)。[温度验收](scenarios-and-acceptance.md#n4-出口温度监视首批验收) |
| MSG-10 | [采集、容量与性能](execution-trace-and-convergence.md) | N2 | S-10 | 部分实现 / 部分通过，无回路记录设有计划行、明细和载荷上限，已测 4,096 步的采集开销与截断。[N2 证据](#n2-评审进展2026-11-25) |
| MSG-11 | [安全暂停与能力](run-control-and-watch-conditions.md) | N3 | S-11 | 部分实现 / 部分通过，见[无回路稳态首批验收](scenarios-and-acceptance.md#n3-无回路稳态首批验收) |
| MSG-12 | [单步、继续与取消](run-control-and-watch-conditions.md) | N3 | S-12 | 部分实现 / 部分通过，见[无回路稳态首批验收](scenarios-and-acceptance.md#n3-无回路稳态首批验收) |
| MSG-13 | [编辑、退出与迟到隔离](run-control-and-watch-conditions.md) | N3 | S-13 | 部分实现 / 部分通过，见[无回路稳态首批验收](scenarios-and-acceptance.md#n3-无回路稳态首批验收) |
| MSG-14 | [条件量与单位](run-control-and-watch-conditions.md) | N4 | S-14 | 部分实现 / 部分通过，见[无回路单出口温度验收](scenarios-and-acceptance.md#n4-出口温度监视首批验收) |
| MSG-15 | [无效条件与缺值](run-control-and-watch-conditions.md) | N4 | S-15 | 部分实现 / 部分通过，见[无回路单出口温度验收](scenarios-and-acceptance.md#n4-出口温度监视首批验收) |
| MSG-16 | [求值、重新武装与采样](run-control-and-watch-conditions.md) | N4 | S-16 | 部分实现 / 部分通过，见[无回路单出口温度验收](scenarios-and-acceptance.md#n4-出口温度监视首批验收) |
| MSG-17 | [动态、回放与检查点](run-control-and-watch-conditions.md) | N5 | S-17 | 待实现 / 待验证；— |
| MSG-18 | [双区与多处联动](diagnostic-workbench-and-navigation.md) | N0 / N1 / N2 | S-18 | 部分实现 / 部分通过，计算过程可从失败步定位进料组成并返回原步骤，完整双区工作台待续。[N2 证据](#n2-评审进展2026-11-25) |
| MSG-19 | [定位、修复与草稿](diagnostic-workbench-and-navigation.md) | N1 | S-19 | 部分实现 / 部分通过；字段 / 端口定位与草稿返回，见下方 A1 证据；A2-I1—I3 首批动作、预览 / 草稿保护与共享入口已接通，自动 / macOS 代表验收通过，完整 N1 与 I5 未核销 |
| MSG-20 | [滚动、焦点与密集更新](diagnostic-workbench-and-navigation.md) | N1 / N2 | S-20 | 部分实现 / 部分通过，停点保留未提交的输入草稿，键盘单步后焦点回到状态控件。密集事件的跟随与滚动待验。[N3 验收](scenarios-and-acceptance.md#n3-无回路稳态首批验收) |
| MSG-21 | [可访问性与分层信息](diagnostic-workbench-and-navigation.md) | N0 / N1 | S-21 | 部分实现 / 部分通过；双语、键盘代表路径与组件大字体，见下方 A1 证据；I5 未验项保留 |
| MSG-22 | [空状态与上下文](diagnostic-workbench-and-navigation.md) | N0 / N1 / N2 | S-22 | 部分实现 / 部分通过，A1 保留未检查、异常与部分覆盖状态。计算过程区分无历史、未采集、记录缺失与未执行。[N2 证据](#n2-评审进展2026-11-25) |
| MSG-23 | [记录、规则与偏好所有权](records-storage-and-consumers.md) | N2 / N3 / N4 | S-23 | 部分实现 / 部分通过，步骤与求值记录随会话内历史回收，已受理运行保留冻结规则，跨会话保存待 D-08。[N4 验收](scenarios-and-acceptance.md#n4-出口温度监视首批验收) |
| MSG-24 | [旧工程与未知规则](records-storage-and-consumers.md) | N3 / N4 | S-24 | 待实现 / 待验证；— |
| MSG-25 | [重开、保留与损坏记录](records-storage-and-consumers.md) | N2 / N3 | S-25 | 待实现 / 待验证；— |
| MSG-26 | [CLI 与跨端语义](records-storage-and-consumers.md) | N1 / N2 / 后续协议 | S-26 | 部分实现 / 部分通过；A1 GUI / CLI 既有运行契约一致，见下方 A1 证据；无完整问题 DTO |
| MSG-27 | [导出范围与复现依据](records-storage-and-consumers.md) | N2 / 后续导出 | S-27 | 待实现 / 待验证；— |
| MSG-28 | [消费者深度与工程影响](developer-diagnostics-and-model-validation.md) | N0 / N1 | S-28 | 待实现 / 待验证；— |
| MSG-29 | [调用身份与模型契约](developer-diagnostics-and-model-validation.md) | N1 / N2 | S-29 | 待实现 / 待验证；— |
| MSG-30 | [数值探针与按需载荷](developer-diagnostics-and-model-validation.md) | N2 / N4 | S-30 | 待实现 / 待验证；— |
| MSG-31 | [物性方法与参数上下文](developer-diagnostics-and-model-validation.md) | N2 / N4 | S-31 | 待实现 / 待验证；— |
| MSG-32 | [可比实验与独立验证](developer-diagnostics-and-model-validation.md) | N4 / 模型能力 | S-32 | 待实现 / 待验证；— |
| MSG-33 | [开发诊断包与复现限制](developer-diagnostics-and-model-validation.md) | N2 / 后续导出 | S-33 | 待实现 / 待验证；— |

## 待决策清单

2026-10-11 A1 证据：[I1 共享检查](../modeling-assistance-and-specifications.md#a1-i1-实现与验收状态2026-10-11)及 [I2 接线验收](../modeling-assistance-and-specifications.md#a1-i2-实现与验收状态2026-10-11)列出代码、自动测试和 macOS 代表路径。D-01 必要子集已接通；D-07 局部设计先通过 Pencil 静态门禁；D-10 的平台与载荷按批准范围完成。完整 MSG、运行事件关联、恢复错误策略及后续过滤 / 工作台仍待续，D-09 不新增协议，不核销完整 N1。

表内按各切片记录决定和剩余范围。A1 与无回路稳态已经审定的子集见对应专题，循环观察、持久化及新协议分别评审。

| 编号 | 决策 / 规范归属 | 受影响要求 | 最迟进入时机 / 负责方 |
| --- | --- | --- | --- |
| D-01 | [问题键、失效、重检与阻断](message-model-and-lifecycle.md#切片待决策与最小验证) | MSG-01—06 | N1 前 / 检查与应用状态 |
| D-02 | [事件协议、顺序、采集及容量](execution-trace-and-convergence.md#切片待决策与最小验证) | MSG-07—10 | 无回路 N2 已接线 / 求解执行与运行记录 |
| D-03 | [残差及收敛观察判据](execution-trace-and-convergence.md#d-03-固定温压回流残差) | MSG-08—09、16 | 固定温压单撕裂报告及字段评审已完成，S-09 固定温压首批已接线并验收 / 数值求解与 Studio |
| D-04 | [无回路稳态运行控制提案](run-control-and-watch-conditions.md#d-04-无回路稳态运行控制提案) | MSG-11—13 | N3 无回路稳态已接入 Studio / 应用任务与执行者；[首批验收](scenarios-and-acceptance.md#n3-无回路稳态首批验收) |
| D-05 | [无回路稳态出口温度监视提案](run-control-and-watch-conditions.md#d-05-无回路稳态出口温度监视提案) | MSG-14—16 | 无回路 N4 单出口温度已接入 Studio / 运行控制与单位 |
| D-06 | [时间、回放和检查点](run-control-and-watch-conditions.md#切片待决策与最小验证) | MSG-17 | N5 前 / 动态与运行恢复 |
| D-07 | [布局、空状态和操作路径](diagnostic-workbench-and-navigation.md#切片待决策与最小验证) | MSG-18—22 | N2 计算过程局部交互已接线，双区整合待评审 / Studio 设计 |
| D-08 | [记录持久化与规则兼容](records-storage-and-consumers.md#切片待决策与最小验证) | MSG-23—25、27 | N2 持久化前，N3 / N4 规则保存前 / 存储与运行记录 |
| D-09 | [外部协议与能力版本](records-storage-and-consumers.md#切片待决策与最小验证) | MSG-26—27 | 新协议实施前 / API 与适配层 |
| D-10 | [验证载荷、指标与平台](scenarios-and-acceptance.md#切片评审与退出) | 全部，尤其 MSG-10、20—21 | 各切片实施前 / 实现与验证 |
| D-11 | [开发诊断上下文、能力与采集策略](developer-diagnostics-and-model-validation.md#分期待决策与验收) | MSG-28—31 | N1 新契约诊断 / N2 首批探针前 / 模型、数值与运行记录 |
| D-12 | [对照指标、独立预期与诊断包](developer-diagnostics-and-model-validation.md#分期待决策与验收) | MSG-32—33 | 首个比较 / 诊断包实现前 / 模型验证、物性与存储；衔接 D-03 / D-08 / D-09 |

## AF3 细化状态（2026-10-24）

[AF3 提案](run-control-and-watch-conditions.md#af3-任务身份取消与完成接收方案)已确认，AF3a—c 已实施身份、冻结输入、后台取消、一次性接收及 GUI／设备／生命周期接线。分阶段代码与测试见 [AF3-V01—14](scenarios-and-acceptance.md#af3-专项验收边界)。后续无回路暂停、单步与继续的范围见 [N3 首批验收](scenarios-and-acceptance.md#n3-无回路稳态首批验收)。

| 决策 | 本轮细化范围 | 保留边界 |
| --- | --- | --- |
| D-01 / D-04 | 文档会话、输入 checkpoint、RunId、完成接收、取消竞争、编辑 / 关闭、设备资格 | 暂停 / 单步 / 恢复、并行控制和条件规则未纳入 |
| D-02 | 最新进度、单终态通道、单 worker 与有界摘要 | 完整事件 trace、循环层级与持久化另定 |
| D-07 / D-10 | 新取消 / Busy / 收尾状态、局部 UI 门禁，竞争载荷与响应性建议目标；AF3c 局部画板已认可、接线及 macOS 代表实窗完成 | 20 轮响应性、各方法逐项原生交互、I5 与未验平台仍保留，证据见验收矩阵 |
| D-08 / D-09 | 内存任务不写项目；同步 CLI / FFI 保持原最终协议 | 任务恢复、实时订阅和对外取消协议不在本批 |

2026-11-04 又以真实回流、线程采样、取消历史及再次运行补齐共享 owner 的 macOS 在途取消 / join 代表证据；不扩张为 EO / Mixed 每个数值安全点或运行中关闭 / 切换均已实窗通过。具体范围仍以 [AF3c 验收记录](scenarios-and-acceptance.md#af3c-实施覆盖2026-10-24) 为准。

### macOS 代表验收增量（2026-11-30）

- AF3-V03／V10 覆盖暂停时原生打开取消、坏文件与有效重试、只读覆盖期间旧任务回收，以及保存并关闭失败后保存重试并继续原运行。 [打开与重试](../../devlogs/2026-11/2026-W49.md#2026-11-30-af3-v10-原生打开失败与重试) · [保存失败](../../devlogs/2026-11/2026-W49.md#2026-11-30-af3-v10-暂停时保存并关闭失败)
- AF3-V07／V08／V11 覆盖流程和设备双向占用反馈、暂停时切换项目显示单位，以及独立分离器在途校核、尺寸候选和矩阵导出资格。各场景的原版或受控回执证据见[验收矩阵](scenarios-and-acceptance.md#af3c-实施覆盖2026-10-24)与 [W49 日终复核](../../devlogs/2026-11/2026-W49.md#2026-11-30-日终复核)。

### 接下来的事项

- [x] AF3-V01／V08 已补验 macOS 原版 Mixer–Flash 的正式输入撤销与旧任务拒收。提交后旧停点失格，撤销回相同 SI 输入后仍须显式重跑；运行日志与流股导出均已核对。 [验收记录](scenarios-and-acceptance.md#af3c-实施覆盖2026-10-24)
- [x] Studio Shell 先解析定位命令，F5 等非定位命令跳过额外窗口模型。画布锚点、仅检查器定位与旧任务拒收回归通过。
- [x] 同一 128 块工程两版各复测 20 轮。提交 p50 从 331.4 ms 降至 312.7 ms，提交与取消 p95 分别为 338.5 ms 和 265.3 ms。两版均保留原 Current、回收取消任务并接收显式重跑结果。 [实窗对照](../../devlogs/2026-11/2026-W49.md#2026-12-02-af3-f5-分派与回执复测)
- [x] 同步分派复用同一工作区快照，在处理定时器请求后一次投影窗口。已验定时器失败回执、异步批次、正式命令与 Current 资格。改动版 20 轮提交 p95 为 262.8 ms。 [投影复测](../../devlogs/2026-11/2026-W49.md#2026-12-02-af3-同步分派投影复用)
- [x] F5／Shift+F5 在同次分派内复用匹配命令和执行资格的建模检查。新工作区重新检查，正式入口仍阻止未应用的计划草稿。 [后台测量](../../devlogs/2026-11/2026-W49.md#2026-12-02-af3-f5-运行前检查与后台验证)
- [ ] 原生回执最近一次提交 p95 为 262.8 ms。运行前检查改动已完成离屏对照，原生时延继续按 250 ms 建议目标验收。
- [x] 后台离屏验证覆盖工作线程阻塞至少 2 秒时继续重绘、编辑和提交。取消等待期保留任务占用，回收后显式重跑接收修改后的结果。 [验证记录](../../devlogs/2026-11/2026-W49.md#2026-12-02-af3-长任务期间编辑与重绘)
- [x] 后台工作线程已验 EO 11 个、Mixed M1—M3 共 13 个选定安全点的取消、拒收和重跑。 [取消矩阵](../../devlogs/2026-11/2026-W49.md#2026-12-02-af3-eo-与-mixed-安全点取消)
- [x] macOS 后台测量覆盖 EO 与 Mixed M1—M3 各 40 轮。取消标志到方法安全点的 p95 为 37.5–120.3 µs，到任务所有者完成回收的 p95 为 162.2–320.0 µs。证据限代表工况及主动轮询。 [后台计时](../../devlogs/2026-11/2026-W49.md#2026-12-02-af3-后台取消返回计时)
- [ ] 各方法的原生取消交互和未验平台按 [AF3 退出证据](scenarios-and-acceptance.md#测试层次与退出证据)跟踪。

## N2 评审进展（2026-11-25）

D-02 和 D-07 的无回路稳态局部范围已获认可并接线。MSG-02、04、07、08、10、18、20、22 的适用部分覆盖真实步骤、会话内历史、容量标识及按运行归属的定位和结果入口。D-03 的残差、D-08 的持久化、D-09 的外部协议，以及 D-11 / D-12 的探针和诊断包按对应切片推进。 [D-02](execution-trace-and-convergence.md#d-02-审阅提案稳态运行记录2026-11-25) · [D-07](diagnostic-workbench-and-navigation.md#d-07-局部评审n2-计算过程2026-11-25) · [D-10 场景](scenarios-and-acceptance.md#n2-执行过程验收提案)

本范围通过序贯求解与运行所有者定向回归、4,096 步有界负载，以及 macOS 中文实窗的成功、第二步失败、定位、草稿、修复重算与历史结果归属。取消分别由检查点回归和受控结果接收路径验证。原型的中英与 400 px 等组合验证归局部评审。 [W48 N2 记录](../../devlogs/2026-11/2026-W48.md#2026-11-25-n2-计算过程与诊断审阅)

## 覆盖维护与检查

- 每项 MSG 必须有一个规范归属、实施切片和至少一个 S 场景；新失败模式先补场景，再决定是否需要新增要求。
- 每个待决策 D 都应有负责领域、受影响要求和最迟进入时机；结论形成后保留编号与出处，不删去决定过程的索引。
- 提交前核对编号唯一、场景双向对应、规范及证据链接有效，并检查父专题和路线图的阶段一致性。
- 当前 N0 对应的语义与设计场景为 S-01、S-06、S-18、S-21、S-22、S-28；这些仅做设计评审，产品行为仍在所属阶段验证。
