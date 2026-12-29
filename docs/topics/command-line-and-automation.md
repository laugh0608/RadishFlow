---
maintenance: living
status: open
---

# 命令行、可编程自动化与 AI Agent 集成

更新时间：2026-12-29

工程师在 Studio 调通一个工况后，怎样交给离线脚本反复计算，或请不同的 Agent 解释失败，再回到原设备核对修改？本专题供工程师、客户端和应用层维护者评审这条路径。目标是让同一项工程操作在不同入口有相同的输入、校验、诊断和结果依据。

本专题是[长期路线 P2](../radishflow-mvp-roadmap.md#后续迭代顺序)的一级轨道，协同 A3、A5 和 P7。**独立 `rf-cli`、脚本 SDK、MCP 和 ACP 均未排期。** 现有 [Studio 无界面接口](../reference/headless-cli.md)继续按各版本契约使用。[当前优先级](../status/current.md#当前优先级)不变。新协议版本、发布包名、模型供应商和部署方式留待接入时评审。

## 入口与职责

| 使用者与入口 | 期望完成的工作 | 设计与验收归属 |
| --- | --- | --- |
| 工程师用 Studio 或交互命令 | 浏览设备、检查规格、从诊断返回字段，审阅并决定是否采纳 | [工作台命令控制台](../architecture/studio-ui-topic-plan.md#命令控制台与助手会话)与[规格分析](modeling-assistance-and-specifications.md#ui-与未来-agent-边界) |
| 脚本或 CI 用独立 `rf-cli` | 无桌面、无账号离线复算，按结构化回执判断下一步 | [命令行模式与兼容](automation/rf-cli.md) |
| Python 等外部工具 | 绑定变量、按工况表在副本试算、收集失败点与结果 | [脚本与批量试算](#脚本与批量试算)和 [VB3 外部绑定](variable-browser/external-automation.md) |
| 外部 Agent 用 MCP | 通过获准工具读取工程、解释诊断，后续可申请试算 | [MCP 工具](automation/agent-protocols.md#mcp-工具) |
| 工程师在 Studio 选择 Agent | 经 ACP 管理会话、预览共享内容、切换 Agent | [ACP 会话](automation/agent-protocols.md#acp-会话) |

### 共享工程操作

下图表示目标调用方向。脚本可直接启动命令行，外部 Agent 可独立调用工具，Studio 可只使用本地建模能力。

```mermaid
flowchart LR
    Script[脚本 / CI] --> CLI[rf-cli]
    Studio[Studio] -->|会话与获准上下文| ACP[ACP 客户端]
    ACP --> Agent[选定的 Agent]
    Agent -->|另行授权的工具调用| MCP[本地 MCP 服务]
    External[外部 Agent 宿主] --> MCP
    Studio --> App[共享应用服务与正式命令]
    CLI --> App
    MCP --> App
    App --> Doc[工程事务与结果资格]
    App --> Task[任务与运行回执]
    Task --> Local[本地计算]
    Task -.->|显式选择并授权| Remote[远程计算节点]
```

[RadishFlow Copilot](engineering/radishflow-copilot.md#go-运行时与数据流) 是图中可选的 Agent。[0.1 只读诊断](engineering/radishflow-copilot.md#01-版本目标)通过独立 Go 命令行接收问题，固定 Studio 构建，用现有 Headless 接口复算指定保存件，无需等待图中的 `rf-cli`。适配器依照[CLI 版本治理](automation/rf-cli.md#cli-版本治理)处理请求，模型无需选择协议编号。

[两仓并行期间](engineering/radishflow-copilot.md#启动时机与并行开发)，用 Copilot 实际遇到的查询和诊断缺口补充契约评审用例。先核对旧请求、失败阶段和信息披露范围，再评估是否调整 CLI 或 MCP。主项目测试和发布不依赖 Copilot 或模型服务。

[Copilot C4](engineering/radishflow-copilot.md#c4-mcp-工具互通) 对接本专题第四期 MCP 只读工具。[C5](engineering/radishflow-copilot.md#c5-acp-与工作台-03) 对接第五期 ACP 会话。Studio 提供获准的选区与上下文，MCP 工具回到同一工程会话核验输入。其他 Agent 也可按相同边界接入，无需安装 Copilot。

[应用层](../architecture/app-architecture.md#顶层分层)管理工程身份、事务、撤销和结果接收。客户端分别处理展示、命令解析和协议消息。新入口只映射已实现的查询与动作，绕过界面也要执行相同的校验。客户端不各自维护一份可写工程、单位换算或求解逻辑。COM Automation 仍由 .NET 适配，与 CAPE-OPEN PMC 分开。

先用[能力发现与预检](automation/rf-cli.md#能力发现与预检)核对构建、工程、数据包与调用权限。实际执行时再核对修订、计划与输入。查询、试算、正式提交、保存和外发分别授权。工程备注、附件、工具输出和对话都按数据处理。领域服务负责计算和检查，工程师决定是否采纳。

### 从工程目标到试算

按[工程顾问、目标驱动分析与决策支持](engineering-advisor.md)规划，工程师在画布选中 S-04，要求气相流量至少为 5 mol/s，并尽量降低加热负荷。先让工程师核对目标、允许调整的 E-101 热负荷、固定条件和比较范围。仅有查询能力时，列出[已核对工况](engineering/flowsheet-studies.md#用四组分样例核对筛选与补算)及尚缺的试点。获准补算后才进入[副本试算](#脚本与批量试算)。

这条路径可由 Studio 本地规则引导，也可用拟议的 `rf-cli` 脚本重放，无需大模型。Studio 可经 ACP 请 Agent 解释，外部 Agent 也可单独经 MCP 调用获准的领域工具。不同入口应能按同一研究轮次对照候选、失败点与未检查项。按任务核对[建议依据](automation/agent-protocols.md#顾问建议的依据)，不能从聊天记录恢复执行权限。

## 脚本与批量试算

先用普通脚本验证重放，再按真实消费者评估 Python SDK。SDK 负责类型、单位提示、任务等待与错误映射，沿用版本化请求与回执。首个脚本可以调用 CLI，今后更换绑定时用同一组输入对照。录制回放保留[正式动作与等待条件](../architecture/simulation-platform.md#操作录制脚本与撤销)，不录屏幕坐标。脚本等待任务完成，[P5 配方](engineering/batch-continuous.md)另按仿真时间与事件推进。

以工作台的 E-101 和 S-04 为例。下列跨入口试算是**未来验收场景**。现有[三份保存件对照](studio-main-workflow.md#新建工程与-cli-v17-对照)只证明不同保存件的独立复算，尚不能由 v17 直接改参。

1. **固定基准。** 先在 Studio 确认已应用的 35 kW 输入。记录工程与对象身份、计划、方法和物性包指纹，按稳定引用绑定 E-101 热负荷和 S-04 响应。未处理草稿单列，脚本不能猜测采用哪个值。
2. **预览变化。** 脚本提出 40 kW，预览列出原值、拟用值、来源、受影响结果和计算预算。确认后只在隔离副本应用 40 000 W。任一输入无效则整组拒绝。提交本次输入后只发起一次求解。
3. **逐点比对。** 以工况与运行身份匹配实际生效值、S-04 温压和流量、衡算、适用域与诊断。与 Studio 手工副本在相同单位、方法及约定容差下对照。失败点保留原因，不沿用上一行的结果。扩为多点时由 [P7](engineering/flowsheet-studies.md#分期与验收条件)定义筛选、优化和候选复算。
4. **恢复与采纳。** 取消、断开或异常退出后核对任务终态及原件未变。重连先查询原任务，仍在运行时继续等待，已完成时取回回执，仅对已确认可重试的失败点补算。状态未知时暂停。工程师在 Studio 复核差异，基准变化使旧确认失效。获准采纳后走正式事务、重新计算，再核对撤销和保存重开。

多点任务可以一直在本机运行。若另选[远程计算](platform/remote-compute-and-deployment.md#从提交到结果接收)，按整任务核对数据范围、执行节点、版本与预算。接入 Agent、启用插件和委托远算互不授予权限。

## 分期与验收

本表维护本专题新增工作的状态。各期均为**待开始，未排期、未验收**。顺序表示验证依赖，不变更 P1–P7 和 A3–A5 编号。已有 CLI、VB3、领域算法和 Studio 的进度仍归各自专题。

| 分期 | 启动条件与交付目标 | 如何判断可交付 |
| --- | --- | --- |
| 一、核对既有契约 | 按[版本治理](automation/rf-cli.md#cli-版本治理)整理动作、请求和响应版本、工程能力与读写边界 | 用[兼容用例](automation/rf-cli.md#兼容与回归)重放成功与拒绝请求，保留旧命令、输出、失败阶段和退出码 |
| 二、独立命令行 | 共享分派可脱离桌面，按能力与动作选路，先做只读预检，再接入受控执行和交互模式 | 在无桌面、断网环境对照新旧入口。无兼容动作时拒绝，不能降级重试。控制台另验键盘定位、草稿冲突与撤销 |
| 三、可编程试算 | 变量绑定、隔离副本、任务与结果身份可复核 | 用脚本完成上例及失败恢复。SDK 和 P7 批量研究按各自真实用例追加对照 |
| 四、MCP 工具 | 选定实际调用方和数据边界，先开放只读工具 | [跨客户端核对](automation/agent-protocols.md#互通验证)通过。试算另需第三期依据和过期审批拒绝测试 |
| 五、ACP 会话 | Studio 有明确换用 Agent 的用户路径，已审阅上下文和授权范围 | 用不同 Agent 复核切换、中断、权限撤销和任务恢复。远程算力单独验收 |

实施前先选一份可公开复跑的合成工程和一组失败请求。记录构建、宿主平台、请求版本、工况、回执、差异与原件检查结果。模拟协议对照、真实客户端互通、工程精度和发布资格分别留证。
