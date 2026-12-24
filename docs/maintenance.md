# goldendive 长期上游维护协议（Maintenance Protocol）

> 状态：Active · 最后更新：2026-12-25
> 本文档规定 **maintainer agent（助手）** 如何持续基于 Skypro / OpenSkydive / StarDive 三个上游的更新来维护 goldendive。
> 配套：[upstreams.md](upstreams.md)、[upstream-ledger.md](upstream-ledger.md)、[scope.md](scope.md)、[feature-inventory.md](feature-inventory.md)、[acceptance.md](acceptance.md)、[AGENTS.md](../AGENTS.md)、[.github/PULL_REQUEST_TEMPLATE.md](../.github/PULL_REQUEST_TEMPLATE.md)。

## 1. 角色与职责

| 角色 | 职责 |
|---|---|
| **Owner（人类）** | 重大产品决策：scope 变更、安全/权限/协议规则变更、依赖/许可、冲突裁决；**已明确将 PR review 与合并授权给 Maintainer Agent**（助手审核无问题即可合并，无需逐 PR review）。 |
| **Maintainer Agent（助手）** | 持续跟踪三上游更新；生成 triage 报告；评估适用性/冲突/许可；在授权范围内语义移植、补对等测试、更新文档、开同步 PR；维护账本与 provenance；**作为 delegated reviewer 自审（可派独立复核子 agent）且 CI 全绿后自行合并**。 |
| **CI** | 强制门禁：fmt/clippy/单测/协议四端/安全回归/rust-anything/helper/E2E/UI/bench/audit/secret scan/Windows-Linux compile/签名公证。 |

**核心原则**：goldendive 是一个**独立架构的下游集成产品**，不是三个上游的 fork 集合。三上游是持续的"能力来源"；每一次上游更新都必须被 **分析 → 裁决 → 语义移植/适配 → 验证 → PR → 记账**，不允许直接 `git merge` 或静默跳过。

**运行前提**：maintainer agent **只按需运行**——不设每日定时任务、不做后台无人值守轮询。owner 打开对话并主动说"帮我看看三个项目的更新 / 同步上游 / 看看 Skypro/OpenSkydive/StarDive 的更新"时，agent 才读取三上游 analyze 并按本文协议推进；需要 goldendive 仓库写权限/PR 权限与上游只读访问（gh/git）。当前 1.0 实现期基线冻结，**不追新**；1.0 发布后同样按 owner 触发做维护（见 §3）。

## 2. 跟踪范围（三上游持续输入）

对每个上游，持续记录：

| 输入 | 说明 | 优先级 |
|---|---|---|
| `main` 新 commit | 默认分支合并后的代码/文档/测试变化 | 高 |
| release / tag | 版本发布、release notes、CHANGELOG、签名/打包变化 | 高 |
| merged PR | 已合入的功能/修复/安全/性能；记录 PR#、作者、commit | 高 |
| open PR | 社区提案/早期信号（未合入），用于预判与影响评估 | 中 |
| 安全公告/安全相关改动 | 安全闸、隐私、权限、更新器、鉴权、密码/加密 | 最高 |
| 协议/schema/测试/fixture | 协议事件、能力位、命令 DSL、对等测试变化 | 高 |
| 依赖/构建/CI/发布 | 依赖升级、CVE、签名/打包、平台要求变化 | 中 |
| 文档/设计/ADR | 行为语义、设计决策、已知限制 | 低-中 |

三上游与主归属见 `upstreams.md` §2；许可/品牌边界见 `NOTICE.md`。

## 3. 节奏与触发

| 场景 | 节奏 | 说明 |
|---|---|---|
| 1.0 实现期（当前） | **冻结基线** | 不追上游最新；除非 owner 在对话中要求或出现影响 goldendive 的高危安全修复（仍需 owner 同意）。 |
| 1.0 发布后 / 1.1 | **按需触发（唯一触发方式）** | owner 有空时打开对话说"帮我看看三个项目的更新"/"同步上游"；agent 一次性完成 Detect→Triage→Map→Evaluate→汇报/建议，再按授权决定是否移植/提 PR。**不设 cron/每日定时/后台自动轮询。** |
| 指定范围 | 随时 | owner 可指定某个上游/某个 PR/某个 release/某类能力，agent 只分析该范围。 |
| 紧急安全 | 按需优先 | owner 触发同步或得知上游安全问题时优先 triage；owner 决定是否热修与发版。 |

**一次"帮我看看三个项目更新"的默认交付物**（owner 未另说时）：
1. 三上游自上次账本基线以来的变更清单（commit/release/merged PR/open PR 摘要）；
2. 分类（安全/bugfix/性能/协议/功能/UI/文档/构建/依赖/产品特有）；
3. 每条：是否适用、映射到哪个 goldendive crate/scope/inventory、冲突/许可风险、建议 `port-now/defer/reject/needs-owner`；
4. 推荐移植批次与工作量/风险；待 owner 确认后按 §4 执行并出 PR；
5. 更新 `docs/upstream-ledger.md` 的 triage/decision 记录。

报告与动作结束后必须更新 `docs/upstream-ledger.md`（字段见 §6）。

## 4. 单次同步流程（8 步）

1. **Detect（发现）**
   - 仅在 owner 触发后执行；对比 `upstream-ledger.md` 的 last-synced SHA/tag 与上游 `main`、releases、merged/open PR（gh/git 只读）。
   - 输出变更清单：repo、commit/PR、作者、日期、标题、涉及路径/模块、变更类型。
2. **Triage（分类与初筛）**
   - 分类：`security` / `safety` / `bugfix` / `performance` / `feature` / `protocol` / `ui` / `test` / `docs` / `build` / `dependency`。
   - 过滤产品特有内容（账号/计费/credits/Raixis 登录/品牌素材/官方 CDN/Excel/剪映目录等）：标记 skip 并写明去向（Excluded / Plugin / 1.1 / BYOK）。
   - 标注风险与是否涉及许可/品牌资产。
3. **Map（影响映射）**
   - 映射 goldendive crate/模块（见 `scope.md` I-01）、scope 条款 ID、feature-inventory ID。
   - 判断主归属：语音/安全/协议/实时→StarDive；执行/引擎/MCP/视觉/验证/后台→OpenSkydive；反检测/镜像→Skypro。
   - 识别与另外两家主归属的冲突、与统一安全/协议/工具目录的冲突。
4. **Evaluate（评估与裁决）**
   - 是否破坏 scope/ADR/安全真理源/协议兼容/许可边界；是否需要 scope/feature-inventory/acceptance/ADR 更新。
   - 给出建议：`port-now` / `defer` / `reject` / `needs-owner`，附理由、工作量、风险、测试需求。
   - 进入 §5 的授权判断。
5. **Port（语义移植/适配）**
   - 不直接复制/merge；按 goldendive 架构重写或适配（Rust 优先；纯逻辑用 `rust-anything` 的 record/diff/gate）。
   - 同步移植上游测试/fixture 为对等测试；保留来源记录（repo@sha、文件、作者、License、偏差）。
   - 更新 feature-inventory 状态、scope 条款（若变更）、acceptance 测试、ADR（架构/安全相关）。
6. **Verify（验证）**
   - 跑对应门禁：fmt/clippy/单测/协议四端/安全回归/rust-anything/E2E/UI/benchmark（按变更类型）。
   - 安全/协议/权限改动必须附安全回归与四端测试结果；不得跳过或弱化测试。
   - 与 goldendive 既有测试/基准对比，给出回归结论。
7. **PR（提 PR）**
   - 按 `.github/PULL_REQUEST_TEMPLATE.md` 填写；分支/commit 英文；PR 标题建议 `sync(<upstream>): <summary>`。
   - 必填：`Source: repo@sha`、原 PR/作者、License、mapped scope ID / feature-inventory ID、偏差、测试命令与结果、风险与回滚。
   - 更新 `docs/upstream-ledger.md`；涉及文档/scope/acceptance 的同步提交。
   - **由 agent 自审（可派独立复核子 agent）**：核对 scope/inventory/acceptance/安全/许可/测试/PR 模板与 CI 全绿后**自行 merge**；owner 不再逐 PR review（owner 已明确授权）。重大 scope/权限/许可/产品冲突仍可按 §5 请示 owner。
8. **Record（记账）**
   - 合并后在 ledger 标记 `merged`，更新 last-synced 基线；记录 owner 决策、被拒绝/推迟项及原因。
   - 若修改了 scope/feature-inventory/acceptance/ADR，确认相互引用一致（ID 校验）。
   - 若上游改动无法适配，记录 `deferred` 及条件，不静默丢弃。

## 5. 授权边界：哪些可直接做，哪些必须先问 owner

### Agent 可自主执行（不需要事前批准）
- 只读跟踪、变更清单、triage 报告、影响映射、对等测试草稿。
- 低风险类别同步的**实现分支/PR 起草**：docs、测试/fixture、非行为性性能优化、明确 bugfix 且不触及安全/权限/协议/依赖/许可/UI 行为。
- 修补已存在的构建/CI/文档漂移（不改变 scope/行为）。

### 必须先获得 Owner 确认（`needs-owner`）
- **安全/安全闸/确认/隐私/权限/鉴权/egress/反检测接管/helper IPC** 的任何行为变更。
- **协议/schema/事件/能力位/命令 DSL** 的破坏性或语义变更；四模式/证据链字段变更。
- **依赖新增/升级**、许可证变化、构建/签名/发布/更新器变更。
- **scope 变更**（新增/删除功能、macOS 版本、平台、不做清单）与 **feature-inventory 状态变更**。
- 与另外两家主上游的**语义冲突**、需要裁决的取舍。
- UI 行为不变量/确认流程/首次披露/接收方同意相关变更。
- 涉及账号/计费/云/品牌/第三方 runtime（默认倾向拒绝，见 N-05/N-06/N-11）。
- 任何 `defer`/`reject` 可能影响"满血"承诺的判定。
- 1.1/Windows/Linux 实现变更（1.0 期间）。

### 永远不做（即使 upstream 有）
- 直接 `git merge`/复制上游品牌素材/支付图标/截图/营销文案。
- 弱化安全、删除/跳过安全测试、绕开确认/证据链、静默扩大接管范围、引入远端遥测、提交 secrets。
- 未经 owner 批准改许可证/派生声明/商业授权边界。
- 未完成自审、CI 未全绿或安全检查未通过就 merge/push main；跳过安全/测试/provenance。

## 6. 账本与追溯（Upstream Ledger）

每次同步向 `docs/upstream-ledger.md` 追加/更新一行：

`date | upstream | from | to | changes | triage | decision | mapped | license | tests | pr | status`

- `from`/`to`：上次基线/本次目标 commit 或 tag；`to` 为实际已合入 goldendive 的上游来源版本（同步 PR 的 Source）。
- `decision`：`port-now` / `defer` / `reject` / `needs-owner` / `merged`（含 owner 决策备注）。
- `maps`：scope 条款 ID + feature-inventory ID + crate/文件。
- `license`：来源许可（MIT / PolyForm-Noncommercial-1.0.0 / Freefall-MIT / 原创）。
- `pr`：goldendive PR 链接。
- 所有被拒绝/推迟的上游能力必须能解释去向；"漏处理"不允许。

**Provenance 规则**：
- 每个来自上游的文件/crate 在有同步内容时记录 `Source`（repo@sha+原路径）、`Author`（原作者/PR）、`License`、`Modifications`。
- 保留上游版权头与 LICENSE/NOTICE；StarDive 新增部分 PolyForm Noncommercial（非商用），Freefall 历史 MIT，Skypro/OpenSkydive MIT。
- 不搬运品牌/支付图标等非 MIT 资产；发现疑似来源不清的改动先问 owner。

## 7. 紧急安全同步（Fast Lane）

- 触发：上游安全公告/修复、gating/confirm/egress/helper IPC/更新器/密码隐私相关高危问题。
- 动作：优先 triage（可在 1.0 冻结期破例评估）→ 向 owner 报告影响面 → 若同意，按 §4 流程移植并加回归测试 → 走紧急 PR → 合并后更新 ledger/scopenotes。
- 约束：仍然必须 PR + owner 审核；不能以"紧急"为由跳过安全测试或 provenance。

## 8. 冲突裁决与升级

- 子系统冲突按主归属（`upstreams.md` §2）；主归属内部语义冲突 → **停下来问 owner**。
- 三家都有的能力（如 STT/TTS/语音前端/安全拦截/发现目录）不得并行维护两套；合并前先确认唯一入口。
- 与 `scope.md`/`NOTE`/`N-*` 冲突的变更：默认不移植，除非 owner 批准改 scope 并同步 inventory/acceptance/ADR。
- 上游源仓库消失/归档/更改许可：暂停自动同步，owner 决定基线冻结或替换。

## 9. 同步 PR 的 Definition of Done

- [ ] Detect/Triage/Map 有记录；`upstream-ledger.md` 已更新
- [ ] `Source: repo@sha`、原 PR/作者、License、mapped IDs 填全
- [ ] 代码语义移植/适配完成，不直接复制、不破坏统一契约
- [ ] 对等测试/上游 fixtures 移植；相关门禁全绿（贴结果）
- [ ] 安全/协议/权限改动有安全回归 + 四端测试 + owner 决策
- [ ] `scope.md`/`feature-inventory.md`/`acceptance.md` 同步更新（按改动对照表）
- [ ] 无 secrets/品牌资产/临时文件；provenance 完整
- [ ] PR 模板完整；无未处理冲突；owner 审核通过

## 10. 触发与运行方式（按需，无定时任务）

- **唯一触发方式**：owner 在对话中主动发起，例如"帮我看看三个项目的更新"/"同步上游"/"看看 StarDive 最近的 PR"/"把这个上游版本吸收进 goldendive"。**不配置 cron、每日定时任务或后台无人值守轮询。**
- 收到触发后，agent 自行完成 §4 的 Detect/Triage/Map/Evaluate，并把结果（变更清单、建议、映射、风险、是否需要 owner 决策）汇报给 owner；未获批准的移植按 §5 等待。
- 可随时用子 Agent 并行覆盖三个上游/多个 PR（见 §11）；结论写入 `docs/upstream-ledger.md` / `docs/audit/`，有 PR 则记录链接。
- 需要配置：goldendive repo 写权限、上游只读访问（gh/git）、必要时 owner 在本地提供的 BYOK key（不入库）；不设 CI secrets 存上游凭据。
- 每次运行必须留下 ledger 记录与 PR/报告链接，不得静默修改；不运行时不产生任何后台动作。


## 11. 子 Agent 并发派发授权

- owner 明确授权 maintainer agent 在长期维护任务中**可无限派发多个子 Agent** 协助完成任务（无需事先逐个请示，数量上限仅受运行时能力约束）。
- 典型用法：三上游并行跟踪/triage（每上游/每 PR/每子系统一个或多个子 Agent）、并行影响评估、对等测试移植、安全与许可复核、文档/满血覆盖审计、性能回归分析。
- 子 Agent 遵守同一套 scope/安全/许可/provenance 规则；只读/实现边界与文件分区由主 Agent 分配；上游参考目录只读；**子 Agent 不得自行合并或直接推 main**，合并由主 Agent 自审/复核后执行。
- 主 Agent 负责汇总、核对证据（file:line/测试输出）、裁决冲突、更新 `docs/upstream-ledger.md`/`docs/audit/`、形成最终同步 PR；仍须遵守 §5 授权边界（安全/权限/协议/scope/依赖/许可等需 owner 确认）。
