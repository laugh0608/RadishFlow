# RadishFlow 文档

<a id="radishflow-docs"></a>
<a id="先读什么"></a><a id="development-topics"></a><a id="本轮规划导航"></a><a id="status-scope-logs"></a>

## 当前工作与总体规划

- [当前状态、优先级与暂缓项](status/current.md) · [实施顺序与阶段出口](radishflow-mvp-roadmap.md) · [平台总体架构与长期演进规划](architecture/simulation-platform.md)
- [专题归属、设计与验收入口](topics/README.md) · [架构与进度图](architecture/architecture-map.html)
- [工程顾问、目标驱动分析与决策支持](topics/engineering-advisor.md) · [RadishFlow Copilot 与工作台 03](topics/engineering/radishflow-copilot.md) · [约束与瓶颈识别](topics/engineering/flowsheet-studies.md#约束与瓶颈识别)
- [命令行、可编程自动化与 AI Agent 集成规划](topics/command-line-and-automation.md) · [CLI 版本治理](topics/automation/rf-cli.md#cli-版本治理)
- [项目介绍与快速开始](../README.md) · [首版回归范围](mvp/scope.md)

<a id="guides"></a>

## 使用指南

- [启动 Studio](guides/studio-quick-start.md) → [首次求解与重开](guides/run-first-flowsheet.md) → [审阅结果](guides/review-solve-results.md)
- [自行搭建小流程](guides/author-small-cases.md) · [从产品组成反求分流比](guides/design-specification.md) · [示例工程](../examples/flowsheets/README.md) · [示例物性包](../examples/sample-components/README.md)

<a id="reference"></a>

## 契约与互操作

- [本地 CLI 与版本选择](reference/headless-cli.md) · [v4–v6](reference/headless-cli-v4-v6.md) · [v7](reference/headless-cli-v7.md) · [v17 PR76](reference/headless-cli-v17.md)
- [工程格式与能力矩阵](topics/project-lifecycle-storage.md#工程版本与能力兼容矩阵) · [v3 字段和样本](reference/project-v3-engineering.md) · [本机建模清单与布局](reference/local-case-modeling.md) · [单版本离线交付格式 v1](reference/case-delivery-v1.md)
- [单位与字段约定](reference/units-and-conventions.md) · [结果快照](reference/solve-snapshot-results.md) · [设备计算表](reference/equipment-calculation-tables.md)
- [热力学模型与证据要求](thermo/mvp-model.md) · [PR76 轻烃数据复核](thermo/pr76-evidence.md)
- [CAPE-OPEN 边界](capeopen/boundary.md) · [PME 验证手册](capeopen/pme-validation.md) · [宿主验证记录](../examples/pme-validation/README.md)

<a id="architecture-and-boundaries"></a><a id="外部参考"></a>

## 架构与交互设计

- [模块分层](architecture/overview.md) · [App 架构](architecture/app-architecture.md) · [会话与状态所有权](architecture/app-session-ownership.md)
- [统一工程对象与装置关系架构设计](architecture/plant-relationships.md) · [装置全生命周期数字化交付](topics/engineering/plant-lifecycle-delivery.md)
- [工程容器、案例库与版本管理架构设计](architecture/project-container.md) · [`.rfsln` 目录工程](architecture/project-container.md#解决方案入口与目录式工程) · [`.rfpack` 导出与导入](architecture/project-container.md#工程包的导出与导入)
- [工程变更、计算证据与数字化交付架构设计](architecture/change-evidence-delivery.md)
- [RadishFlowCopilot 工程上下文与跨视图交互架构设计](architecture/copilot-context.md)
- [RadishFlow Studio 多专业工作区与跨视图交互架构设计](architecture/studio-workspace.md)
- [公私仓分工](architecture/commercial-boundary.md) · [身份、授权与许可](architecture/auth-entitlement-architecture.md) · [开源参考与许可边界](architecture/open-source-references.md)
- [Studio UI 计划](architecture/studio-ui-topic-plan.md) · [交互规范](architecture/studio-ui-design-guidelines.md) · [画布契约](architecture/canvas-interaction-contract.md)
- [视觉系统](architecture/studio-visual-system.md) · [设计输入与旧稿](architecture/designs/studio-client-main-brief.md) · [灵感参考](architecture/ui-inspiration-reference.md)

<a id="development-and-collaboration"></a><a id="governance"></a><a id="文档分层约定"></a><a id="文档体量约束"></a><a id="维护约定"></a>

## 开发与治理

- [协作入口](../AGENTS.md) · [执行与验证规则](development/agent-collaboration.md) · [代码风格](development/code-style.md) · [私有资料管理](development/private-research-resources.md)
- [编写规范、篇幅与同步](STANDARDS.md) · [专题模板](topics/topic-template.md) · [工具链与检查](development/toolchain-and-validation.md)
- [分支与 PR 决策](adr/0001-branch-and-pr-governance.md) · [主线保护模板](../.github/rulesets/master-protection.json) · [版本与发布轨道](architecture/versioning.md)
- [贡献指南](../CONTRIBUTING.md) · [行为规范](../CODE_OF_CONDUCT.md) · [安全报告](../SECURITY.md)

<a id="历史草案与迁移材料"></a>

## 历史与验收证据

- [周志和专项附录](devlogs/README.md) · [MVP α](mvp/alpha-acceptance-checklist.md) · [MVP β](mvp/beta-acceptance-checklist.md) · [历史里程碑](radishflow-mvp-roadmap.md#历史规划与详细入口)
- [历史 staging 记录](releases/v26.5.1-dev.md)
- 已停用的旧稿　[架构草案](deprecated/radishflow-architecture-draft.md) · [建仓清单](deprecated/radishflow-startup-checklist.md) · [CAPE-OPEN 资产提取清单](deprecated/radishflow-capeopen-asset-checklist.md)
