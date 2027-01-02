---
maintenance: normative
---

# RadishFlow 文档编写标准与规范（轻量版）

本规范对齐 [RadishIntelligence/.github `agent-policy/v1`](https://github.com/RadishIntelligence/.github/tree/main/agent-policy/v1)，定义 `docs/` 下文档的元数据、同步分级、导航索引与生命周期约定。文档变更历史由 Git 维护，不在 Markdown 内手工维护语义版本号或文末版本表。

供文档作者与评审者确定落位和验证方式。具体开发顺序及临时门禁见[当前状态](status/current.md)。

## 1. 极简 Frontmatter 元数据

新建文档或对存量文档做实质性改写时，在文件顶部声明 YAML frontmatter；存量未触碰文档不要求批量补写，触碰时顺手补齐。

```yaml
---
maintenance: living
status: open
statusNote: 等待上游契约确认（仅 partial / blocked 时必填）
---
```

### 字段约定（正交职责，互不替代）

| 字段 | 回答的问题 | 受控取值 | 说明 |
| --- | --- | --- | --- |
| `maintenance` | 这份文档由谁负责保持现状正确？ | `frozen` / `living` / `normative` | 新建及实质改写文档必填：`frozen`=定格留档（只勘误不追更）；`living`=随代码或阶段进展同步更新；`normative`=长期约束（动相关代码前必读） |
| `status` | 这项方案或任务做完了没有？ | `open` / `partial` / `done` / `blocked` / `closed` | 计划与方案类文档使用；**只写受控词本身**，严禁混入表情、日期或叙述 |
| `statusNote` | 对当前状态的简短补充说明 | 非空单行文本 | `status` 为 `partial` 或 `blocked` 时必填；无补充则省略整行，不可留空字符串 |
| `authority` | 这份文档能否作为本仓开发依据？ | 缺省或 `reference` | 缺省即本仓权威；仅外来材料、个人笔记或外部调研标 `reference`（仅参考，不据此排期或改代码） |
| `projectLifecycle` | 整个项目当前处于什么推进状态？ | `active` / `maintenance` / `paused` / `frozen` | **仅项目状态主文档（`current.md`）使用**，与文档级 `maintenance` 正交：`active`=持续主线迭代（发正式版 ≠ 转维护）；`maintenance`=发布后观察维护（**非只读，不代表停止迭代**）；`paused`=外部阻塞暂缓（**非只读**）；`frozen`=整仓只读归档（**唯一**只读锁定态）。**AI 不得因发版或收口自行切换，须由萝卜SAMA当次明确决定** |
| `lifecycleNote` | 对项目生命周期状态的简短补充 | 非空单行文本 | `projectLifecycle` 为 `paused` 或 `frozen` 时必填；存在时须同时声明 `projectLifecycle`，不可为空字符串 |

- **权威范围**：本仓 [docs/reference/](README.md#契约与互操作) 保存第一方协议、格式和单位契约。外来材料用 `authority: reference` 或专门的第三方分区。`third-party/`、`third_party/`、`archive/`、`deprecated/` 的隔离用途优先于文件字段。外部材料不能仅删除标记即转为正式规范。
- **豁免文件**：`AGENTS.md`、`CLAUDE.md`、`README.md`、`CHANGELOG.md`、`SKILL.md`、第三方原件与自动生成产物不加上述 frontmatter。
- **机械校验**：对 `docs/` 下已有头部校验 `maintenance`、`status`、`statusNote`、`authority`、`projectLifecycle` 与 `lifecycleNote` 受控值及约束。新增非豁免 Markdown 须有 `maintenance`，默认相对 HEAD，指定 `--base-ref` 时按合并基点识别，包含非忽略的未跟踪文件。`docs/third-party/`、`docs/third_party/`、`docs/generated/` 的原件与生成物豁免新增必填检查。实质改写由评审判定，不批量迁移未触碰的旧文。

## 2. 三类文档入口与职责分离

| 入口角色 | 回答的问题 | 典型承载 |
| --- | --- | --- |
| **约束入口** | 动这块代码前不能违反什么红线与契约？ | 根 `AGENTS.md`、架构/领域 `normative` 专题 |
| **维护入口** | 当前做到哪一步、活跃阻塞与下一步是什么？ | `docs/status/current.md` |
| **接入入口** | 新增一类同类模块具体要改哪些文件与注册点？ | 复杂子系统的 Onboarding/接入清单（按需建立，不与红线混写） |

## 3. 代码与文档的 A / B / C 分级同步义务

| 分级 | 触发条件 | 必需同步动作 |
| --- | --- | --- |
| **A 级** | 架构分层、公开契约、安全与隐私、数据格式或操作方式发生变化 | 同批更新权威正文与 [current](status/current.md)，核对受影响的调用者、指南与证据 |
| **B 级** | 实施进度、阶段验收或阻塞变化 | 先更新[唯一任务状态](development/agent-collaboration.md#三级规划与进度组织)和必要证据，活跃范围、下一步或门禁变化才同步 current，不在索引另做台账 |
| **C 级** | 纯内部实现微调、局部修缺陷、不影响既有文档口径 | 仅写清晰的 Conventional Commit，不制造冗余文档改动 |

A / B 级如影响模块归属、依赖、实施阶段、验证或门禁，同批按[架构进度图同步](development/agent-collaboration.md#架构进度图同步)更新派生节点。例：MSG 场景的实际结果归[消息追踪表](topics/runtime-messages/requirements-traceability.md)，QS1-C 的执行状态归[回流工程与消费者](topics/modeling/recycle-project-and-consumers.md)。

## 4. 纯导航索引、`deprecated/` 留档与方案写法

- **导航索引**：总索引只列任务入口，子目录有索引时直接指向该页。专题索引保留职责、协同关系与状态 / 验收链接，不抄写进度、历史或篇数。设计评审包、示例和测试目录中承担实质说明的 README 保留场景、操作、版本与证据，不当成纯目录页。
- **`deprecated/` 留档区**：已评估并明确决定不再实施、但保留了有价值实测数据或排错证据的方案，归入 `docs/deprecated/`（若尚未建立则按需新建）并标注 `status: closed` 与 `maintenance: frozen`，避免留在活跃规划目录误导后续会话。
- **方案与 ADR 写法**：
  - 待执行的实施计划直接给出唯一最优方案（不并列多方案推给执行者），写清**契约、边界、数据流与可验证验收标准**，不写死易过期的源码行号与整段改前改后代码；
  - ADR（架构决策记录）保持“结论前置 + 简述被否决替代方案及取舍理由”，防止后续重复踩坑。
- **坚守证据与测试底线**：文档中的验收口径必须与真实可执行测试/运行证据挂钩，严格区分静态检查、合成测试与真实环境验证，不以“静态复核”替代必要的运行测试。

## 5. 文档落位与篇幅

- 新建及实质改写文档开头交代用途、读者和范围外事项，可合并成导语。优先修改现有权威正文。遇到代码与文档不符先判断哪一侧过期。
- 操作步骤放 `guides/`，字段、单位、版本和响应放 `reference/`，设计与分层放 `architecture/`，协作、工具链放 `development/`。按[专题归属](topics/README.md)组织能力和验收，首版边界留在 `mvp/`。
- 周志使用 `devlogs/YYYY-MM/YYYY-Www.md`，一周一篇，追加目标、关键决定、提交与用途、实际结果、未验项和后续条件。长记录须有摘要和索引。可用证据附录保存大段原始矩阵，原处保留稳定锚点与去向。阶段性完成、受控延期和历史失败均不自动归为废弃。
- 正文先去掉重复进度，再按可独立查阅的职责拆分。优先将指南控制在 15,000 字符以内、专题在 15,000–25,000、架构和边界在 25,000–30,000。下表为字符数规则。另按[单文件体量门禁](development/toolchain-and-validation.md#单文件体量门禁)核对行数、字节数与行长。历史文档的字符数提示不豁免独立的体量检查。

| 匹配范围 | 字符上限 | 处理 |
| --- | ---: | --- |
| 根 AGENTS / CLAUDE、`docs/status/current.md` | 8,000 | 强制。AGENTS 还受 300 行 / 20 KB 限制，CLAUDE 固定三行 |
| `docs/README.md` | 10,000 | 强制 |
| ADR | 12,000 | 强制 |
| guides、agent-collaboration、PME 手册 | 15,000 | 强制 |
| architecture、thermo、mvp、CAPE-OPEN boundary、总体路线图 | 35,000 | 强制 |
| devlogs、历史架构草案与启动 / CAPE-OPEN 资产清单 | 30,000 | 仅提示。现行专题名含 drafts 或 checklist 仍属普通正文 |
| 其余受检 Markdown（含 topics、reference、根 README） | 25,000 | 强制 |

[脚本](../scripts/check-doc-size.sh)及 [PowerShell 入口](../scripts/check-doc-size.ps1)默认报告，PR 使用 `--include-advisory --fail-on-exceeded`。分类回归运行 `bash scripts/test-doc-size.sh`，按[验证细则](development/toolchain-and-validation.md#验证成本与唯一归属)选择本机和 CI 的检查范围。治理检查同时校验本地 Markdown 章节与[架构图](architecture/architecture-map.html)节点、关系和依据链接。检查器覆盖仓内常用写法，特殊标题和浏览器交互另验。
