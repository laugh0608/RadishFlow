---
maintenance: normative
---

# RadishFlow 文档编写标准与规范（轻量版）

本规范对齐 [RadishIntelligence/.github `agent-policy/v1`](https://github.com/RadishIntelligence/.github/tree/main/agent-policy/v1)，定义 `docs/` 下文档的元数据、同步分级、导航索引与生命周期约定。文档变更历史由 Git 维护，不在 Markdown 内手工维护语义版本号或文末版本表。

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

- **判定顺序**：目录级参考/归档分区（如 `reference/`、`third-party/`、`archive/`、`deprecated/`）优先于单文件字段。外来参考材料如需升级为正式规范，必须按本规范完成内容改造后再移出，禁止只删 `authority` 的“假提级”。
- **豁免文件**：`AGENTS.md`、`CLAUDE.md`、`README.md`、`CHANGELOG.md`、`SKILL.md`、第三方原件与自动生成产物不加上述 frontmatter。
- **机械校验**：仓库检查脚本对所有包含 frontmatter 的文档校验受控枚举值与 `statusNote` 约束，确保机器与人工口径一致。

## 2. 三类文档入口与职责分离

| 入口角色 | 回答的问题 | 典型承载 |
| --- | --- | --- |
| **约束入口** | 动这块代码前不能违反什么红线与契约？ | 根 `AGENTS.md`、架构/领域 `normative` 专题 |
| **维护入口** | 当前做到哪一步、活跃阻塞与下一步是什么？ | `docs/status/current.md` |
| **接入入口** | 新增一类同类模块具体要改哪些文件与注册点？ | 复杂子系统的 Onboarding/接入清单（按需建立，不与红线混写） |

## 3. 代码与文档的 A / B / C 分级同步义务

| 分级 | 触发条件 | 必需同步动作 |
| --- | --- | --- |
| **A 级** | 改变架构分层、公开契约、安全/隐私边界、数据格式或他人按文档做事的方式 | 同批更新对应专题正文与 `docs/status/current.md` |
| **B 级** | 推进既有计划进度、完成阶段验收或切换活跃阻塞 | 仅更新 `docs/status/current.md`（必要时补周志或记录） |
| **C 级** | 纯内部实现微调、局部修缺陷、不影响既有文档口径 | 仅写清晰的 Conventional Commit，不制造冗余文档改动 |

## 4. 纯导航索引、`deprecated/` 留档与方案写法

- **纯导航 `README.md`**：`docs/README.md` 及各子目录 `README.md` 仅承担导航职责（链接 + 简短标题），不在索引内堆叠长摘要、历史流水或易漂移的文档篇数；子目录已有独立 `README.md` 时，上级索引收敛为一行指针。
- **`deprecated/` 留档区**：已评估并明确决定不再实施、但保留了有价值实测数据或排错证据的方案，归入 `docs/deprecated/`（若尚未建立则按需新建）并标注 `status: closed` 与 `maintenance: frozen`，避免留在活跃规划目录误导后续会话。
- **方案与 ADR 写法**：
  - 待执行的实施计划直接给出唯一最优方案（不并列多方案推给执行者），写清**契约、边界、数据流与可验证验收标准**，不写死易过期的源码行号与整段改前改后代码；
  - ADR（架构决策记录）保持“结论前置 + 简述被否决替代方案及取舍理由”，防止后续重复踩坑。
- **坚守证据与测试底线**：文档中的验收口径必须与真实可执行测试/运行证据挂钩，严格区分静态检查、合成测试与真实环境验证，不以“静态复核”替代必要的运行测试。
