# Control Plane 后端服务专题

更新时间：2026-12-14

> 本文定义该专题的能力、开发范围与验收要求；具体迭代切片和优先级以 [当前状态](../../status/current.md) 为准。

## 用途

用途：定义 RadishFlow 远端控制面后端服务的目标职责、边界和进入实现前的准备口径。
读者：负责身份、授权、物性资产分发、离线租约、控制面 API 和部署边界的开发者、用户、AI / Agent。
不包含：当前桌面求解热路径、完整在线求解服务、Radish.Auth 本体实现、后端运营 UI 和安装包发布。

## 专题层级

- 层级：大专题（一级轨道）；上位为[模拟平台规划](../../architecture/simulation-platform.md)。
- 协同专题：[物性基础](../property-basis-and-components.md)、[项目生命周期](../project-lifecycle-storage.md)；授权设计归[认证授权架构](../../architecture/auth-entitlement-architecture.md)。
- 本文维护后端服务设计和实施切片。子专题分别维护管理页面、账户与公共 API。后端语言和仓库已选定，真实服务、身份联调和部署尚未启动。
- 子专题：[Web 管理台](control-plane-web-ui.md)，承接管理页面、数据消费与交互验收。
- 子专题：[账户、登录与 Radish 联合身份](account-and-federated-login.md)，承接未来账户映射、准入、认证与业务授权衔接的评估；当前为未排期草案，不替换现行统一身份方案。
- 子专题：[公共 API 与访问控制](public-api-and-access-control.md)，承接未来凭据、服务账号 / API key、资源权限、撤销与配额；规划方向已确认，协议与部署未冻结。本地工程接口仍由应用宿主提供，控制面不承担主求解循环。

## 专题目标

- Control Plane 只承担身份消费、授权、租约、资产清单、派生包分发和审计，不吞掉本地求解器。
- 2026-12-14 正式确认后端改用 **Go** 实现，落位于本地私有仓 `RadishFlowCommercial/`（主仓不引入 Go 代码或依赖），复用 `Radish.Auth` 作为 OIDC 身份源；`.NET 10` 专职保留在主仓 CAPE-OPEN / COM 适配层。
- 服务端架构参考本地 `Radish` 的 **仓储（Repository）→ 服务（Service）→ API（Handler / Router）** 分层模式（进入实现前核对其目录与命名约定），确保数据访问、业务授权规则与 HTTP 协议解耦。
- 允许提前核对 Rust 客户端和设计跨语言样本。按[路线图](../../radishflow-mvp-roadmap.md#宽底座实施顺序)，公开流程离线跑通、Tauri 2 原型完成评估后再开始服务端 M1。

## 当前实现快照

已完成 / 已有边界：

- 已确定 `Radish.Auth` 和 OIDC Authorization Code + PKCE 方向。[Rust 客户端](../../../apps/radishflow-studio/src/control_plane_client.rs)已有四条请求路径、DTO 和状态映射。服务端的兼容范围、错误码和跨语言样本仍待双方对照确认。
- 客户端侧已有控制面 DTO、HTTP client、下载校验与离线缓存同步编排（后续随 `crates/rf-app` 抽离收口）。
- `RadishFlowCommercial/` 已具备独立本地 Git 仓、隔离检查与首个合成参数包契约验收基线。

已知缺口（尚未开工）：

- `RadishFlowCommercial/` 下的 Go Control Plane 服务代码尚未初始化。
- 仓储层存储选型（候选为开发态 SQLite / 生产态 PostgreSQL）、下载网关及审计落库仍待评审。管理台另行排期。

## 安全与交付证据边界

现有 HTTP 与缓存测试验证协议和文件处理，不代表真实 OIDC、安全凭据存储、服务端授权或部署已联调。`rf-store` 的 payload 完整性目前包含自实现 SHA-256；未在本次审阅中发现算法错误，也未完成专项安全审计。若以后获准调整实现，可评估采用经过广泛使用的库，并单独确认依赖与协议兼容范围，不把摘要校验当作完整授权证明。

## 范围

本专题纳入：

- 当前用户授权查询。
- RadishFlow 专属 entitlement。
- 物性资产 manifest。
- 派生 package 下载票据或签名 URL。
- 离线租约刷新。
- 审计日志。

未来公共访问控制扩展包括 API key 管理、服务身份、资源授权和限流审计，按子专题独立切片进入实现，不自动加入下述 M1–M3 资产服务批次。软件许可、产品权益、操作权限与资源配额的分工见 [授权架构](../../architecture/auth-entitlement-architecture.md#软件许可产品授权与操作权限)；本专题不签发未经确认的新软件许可权利。

本专题不纳入：

- 主求解循环在线化。
- 全量 TP Flash 在线 RPC。
- Radish.Auth 本体重写。
- 后端 Web 管理台实现。
- 第三方 Property Package 加载。

## 设计边界

### 数据与状态

- 服务端保存授权、租约、资产清单和审计。
- 桌面端只保存必要 auth cache、派生包缓存和离线租约摘要。
- 高价值原始物性资产默认不完整下发到客户端。

### 命令与接口

- 身份协议使用 OIDC / OAuth 2.0。
- Control Plane API 只消费已认证主体和 claims。
- 派生包下载优先走对象存储 / CDN / 下载网关短时票据。

### 双端接口矩阵

路径前缀为 `/api/radishflow`。下表用于设计合成样本，服务端契约和真实联调尚待验收。

| Rust 请求 | 双端需对照的结果与拒绝路径 |
| --- | --- |
| `GET entitlements/current` | 主体、租户、功能、包范围、签发与过期时刻。区分未认证、无权限和快照失效 |
| `GET property-packages/manifest` | 版本化容器、包 ID、版本、组分次序、来源、摘要和长度。区分可下载派生包与仅远端资产 |
| `POST property-packages/{packageId}/lease` | 路径段编码、请求版本及可选字段。短期票据仅供下载，过期或摘要不符不能替换有效缓存 |
| `POST offline-leases/refresh` | 另行核对离线可用期、断网、到期与重连撤销。刷新失败不延长权益，公共工程可独立运行 |

下载 DTO 先映射为 `StoredPropertyPackagePayload`。[Rust 完整性实现](../../../crates/rf-store/src/integrity.rs)以 `property_package_payload_to_pretty_json` 输出的 UTF-8 字节计算 `sha256:` 摘要和 `sizeBytes`。商业制包可由固定版本 Rust 预计算，或以同一组期望字节逐项比对。原始 HTTP 正文和 Go 默认 JSON 输出均不可直接替代。样本覆盖 `camelCase`、版本、可选字段缺省、浮点数（含 `1.0`）、字段顺序和换行。

### UI 与交互

- Studio 只展示用户可判断的授权 / 资产状态摘要。
- 后端管理 UI 另见 `control-plane-web-ui.md`。

## 分阶段切片

| 阶段 | 目标 | 退出标准 |
| --- | --- | --- |
| M1 | Go 骨架与双端契约 | 对照 Rust 基线确认四条接口的字段、错误与权限规则。在商业仓初始化独立 `go.mod` 和三层目录，双方用同一组合成样本验证 |
| M2 | 最小前后端闭环实现 | 跑通 OIDC 校验（及本地测试签发）、授权快照、B 级商业物性包短时下载票据与离线租约刷新，严守本地求解热路径 |
| M3 | `crates/rf-app` 与桌面端联调 | 客户端可离线运行公开基础物性包，登录后按租约拉取并验证商业增强包，覆盖断网可用、租约过期拒绝与摘要校验 |

## 验收标准

- 不把求解热路径变成远端硬依赖。
- 桌面端断网且租约有效时仍可使用已授权本地派生资产。
- 过期租约不能继续加载受控资产。
- 原始高价值物性资产不默认完整下发。

## 验证计划

- 先固定样本所用的公共提交、协议版本和期望字节，覆盖缺字段、未知版本、时间边界、拒绝授权、错误摘要与长度。
- 桌面联调需要 focused test 覆盖 entitlement / manifest / lease 状态映射。
- 涉及网络或部署时需单独说明真实环境验证。

## 状态记录

- 当前状态：Active（规划已确认，尚未开工）
- 2026-12-14 确认采用私有 Go 服务。当前只做契约准备，不初始化服务。
- 下一步按接口矩阵准备合成样本和待决项。到达 M1 前再核对 `Radish` 仓储、服务、API 目录约定和存储选型。
