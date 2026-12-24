# AGENTS.md — goldendive Agent 工作准则

> 本文件对任何在 goldendive 仓库工作的编码 Agent 具有强制约束力。
> 项目名：**goldendive**（不要写成 goldentellus）。非商用项目。

## 0. 当前阶段（先看这里）

- 文档基线：`v1.0-scope-3`（含 Phase 0 spike 修订）。**实现已进入 Phase 0。**
- 下一步：Phase 0 的 7 个 spike / ADR-0001..0007 定稿与 Rust 骨架（见 `docs/scope.md` §6 / I-08、docs/adr/、docs/audit/phase0.md）。
- 在 Phase 0 结论出来前，不要大规模写 UI/实时/反检测实现代码；可以做接口骨架、fixture、协议类型与测试。

## 1. 开工前必读（按顺序）

1. `docs/scope.md` — 1.0 唯一范围真源（60 个条款、验收 KPI、不做清单）
2. `docs/feature-inventory.md` — 162 条功能台账（每条状态/条款/验收）
3. `docs/acceptance.md` — KPI、测试矩阵、inventory→验收映射
4. `docs/adr/0000-architecture.md` — 架构决策
5. `docs/upstreams.md` + `docs/maintenance.md` + `docs/upstream-ledger.md` — 上游基线/同步规则/长期维护协议
6. `NOTICE.md`、`LICENSE`、`LICENSES/` — 许可与来源边界
7. `.github/PULL_REQUEST_TEMPLATE.md` — PR 必填项

参考上游目录（**只读**，绝不修改）：
`../Skypro`（v0.0.6 / `155208f`）、`../OpenSkydive`（v0.1.53 / `d4d9796d`）、`../StarDive`（v0.0.22 / `4ac750f3`）。

## 2. 不可违反的红线

### 2.1 范围与"满血"
- 1.0 范围以 `docs/scope.md` 为准；**不得静默新增/删除功能**。需求若不在 scope，先改 scope + feature-inventory + ADR，经 owner 确认后再写代码。
- 任何三个上游的已知能力，都必须能在 `feature-inventory.md` 找到归属（Core / BYOK / Plugin / 1.1 / Excluded / Known limitation）。
- 状态为 `Core*` 的条目必须同时在 `acceptance.md` 有测试；未加测试视为未完成。
- 不削弱、不删除、不跳过安全测试与对等测试；不把失败测试标成 skip/xfail 来"通过"。
- 不做清单（N-01..N-15）必须保留替代/归属；不得借"不做"偷藏遗漏。

### 2.2 架构与语言
- 业务内核 **Rust**（`gd-protocol`/`gd-safety`/`gd-core`/`gd-platform`/`gd-model`/`gd-vision`/`gd-agent`/`gd-live`/`gd-stt`/`gd-mcp`/`gd-discovery`/`gd-plugin`/`gd-config`/`gd-trace`/`gd-desktop`/`gd-cli`/`gd-macos-client`；1.1 的 `gd-windows`/`gd-linux` 保留）。
- macOS 原生胶水保留 **Swift/ObjC/C**（AX/SCK/CGEvent/SkyLight/EventTap/DriverKit 交互），经稳定 JSONL helper 协议与 Rust 内核通信；**不要为了语言纯洁性重写系统私有 API**。
- 1.0 平台：**macOS 14+ Apple Silicon（arm64）**。Windows/Linux 只保留源码/协议/CI 编译单测，**不打包、不发布**；不要新增 1.0 Windows/Linux 运行时逻辑。
- 单文件目标 ≤200 行、硬上限 300；大模块拆 crate/文件。
- 单一实现原则：协议只有 `goldendive.protocol.v1`；安全只有 `gd-safety` 的 SafetyGate；MCP 工具目录 16 个；不要在别处复制一套。

### 2.3 安全与隐私（违反即拒绝合入）
- 安全闸四层顺序与 fast-path/撤回/`typed_line`/unknown 不重放/确认超时拒绝，必须保持与 `gd-safety` 测试一致；**禁止绕过或弱化**。
- 密码框永不输入；仅从 Keychain 注入 `fill_password`；不得在日志/轨迹/错误回传明文密码或正文。
- 高风险应用（密码管理器/终端/同意窗/远控等）硬拒绝；helper 与服务双层拒绝。
- SecureFieldMask fail-closed：不确定即扣帧；Private 帧永不含绘制层；Overlay/Draw/Island 默认 `sharingType=.none`，模型可见开关默认关。
- 出站 provider/decider 白名单（egress）：MCP caller 只能选用户配置或 allowed 列表；loopback 例外；CWD TOML 不可信；未授权拒绝且不回退。
- 反检测模式默认关：只接管 goldendive 自身进程输入（PID+start+签名），系统级接管需显式 opt-in；relay 前硬拒绝；启用写审计。绝不沿用"所有 f41>0 全接管"为默认。
- helper IPC 请求鉴权（token/HMAC）、socket 0600、路径/symlink 校验、跨 UID 拒绝。
- 默认无远端遥测；usage 仅本地；日志 `--redact` 只输出 shapes；离线诊断包必须显式操作并脱敏。
- 密钥/凭据只进 Keychain 或 env，不落盘、不入库、不进日志；禁止提交 secrets。

### 2.4 上游同步与许可
- 1.0 基线已冻结；实现期间**不追上游最新**。上游同步**仅在 owner 在对话中主动触发时执行**（如"帮我看看三个项目的更新"），不设每日定时/后台轮询；按 `docs/maintenance.md` 流程分析与提 PR。
- **禁止直接 `git merge` 上游**；必须语义移植 + 对等测试 + provenance，PR 带 `Source: repo@sha`、原 PR/作者、License、映射 scope/inventory ID、偏差、测试、风险。
- 长期维护协议（跟踪三上游更新、triage、授权边界、PR、账本）见 `docs/maintenance.md`；任何同步 PR 必须按其 §5 授权边界与 §9 DoD 执行。
- 保留上游版权/License/NOTICE；不要 relicense/sublicense。StarDive 新增部分为 **PolyForm Noncommercial 1.0.0**，Freefall 历史部分为 MIT；Skypro/OpenSkydive 为 MIT。
- 不搬运品牌图标、支付图标、截图/演示素材、营销文案；goldendive 用原创资产。
- 依赖新增需 owner 同意；新增依赖必须做许可/安全审计。

### 2.5 测试与验收
- 单测必须 fake/临时目录/`port 0` 隔离；live 测试走 host 级 queue；每个 executor 请求以 `reset()` 结束。
- `rust-anything` 用于纯逻辑移植：至少 `gd-safety`、`gd-protocol/DSL`、`gd-core` 子集跑通 record/diff/gate + contract digest 入 CI。
- 每个 Core 变更必须补：单元/集成/安全/协议/UI（如适用）测试，并更新 `acceptance.md` 映射（如新增条目）。
- 协议改动必须跑四端/schema 测试；安全改动必须跑安全回归全绿。
- 实机/E2E/驱动/TCC 相关测试需注明前提与样本；不能用模拟数字代替真机 KPI（95%、P50/P95）。
- 没有测试的"文档/截图/Demo"不能作为完成证据。

### 2.6 UI / Glisse
- 唯一 UI 栈：**Tauri 2 + React 19 + TypeScript + Vite + Glisse 1.0.2**；不引入 Tailwind/shadcn/MUI 等其他 UI kit。
- 遵循 Glisse 规则：优先用其组件；`data-glisse-backdrop` + 同源/CORS；border-radius 决定形状；`onValueChange/onCheckedChange/onOpenChange`；`variant="filled"` 主按钮；`destructive`/`loading`；图标传 SVG；主题用 `--lg-*` + `data-theme`；不手写 blur / dark: 覆盖。
- 行为不变量（Overlay 不抢焦点/点击穿透、确认超时拒绝、三问、六时钟、首次披露/接收方同意、权限拖拽、Onboarding 断点、Esc×2、答案卡等）必须保留，按行为验收不是像素相似。
- 三语 en/zh-Hans/zh-Hant；无障碍（VoiceOver/键盘顺序/减少动态/对比度≥4.5:1）为发布门槛。
- 不得复制三上游品牌/设计素材；交互可以参考，代码/资产原创。

### 2.7 提交、分支与 PR
- 提交信息使用英文，格式建议：`feat(scope): ...` / `fix: ...` / `docs: ...` / `test: ...`；写明验证命令与结果。
- 一个 PR 聚焦一件事；同步 PR 用 `.github/PULL_REQUEST_TEMPLATE.md` 完整填写。
- 不要提交：secrets、`.env`、模型权重、构建产物、临时文件、个人路径、上游品牌资产。
- 改变 scope/协议/安全/架构/依赖/许可的 PR 必须附对应文档更新与审查记录（自审/独立复核结论）；重大 scope/许可/产品冲突仍可升级 owner。
- 按任务开分支/PR；**PR review 与合并已由 owner 授权给助手**：主 agent 自审（可派独立复核子 agent）确认无问题且 CI 全绿即可合并，无需 owner 逐 PR review；审查证据写入 PR/audit。
- 自审必须核对：scope/inventory/acceptance、安全/隐私/许可/provenance、测试与 CI、PR 模板、无 secrets/品牌资产。

## 3. 改动对照表（改了什么 → 必须同步什么）

| 你改了 | 必须同时更新 |
|---|---|
| 新增/修改功能 | `docs/scope.md` 条款 + `docs/feature-inventory.md` 行 + `docs/acceptance.md` 测试映射 |
| 协议事件/字段 | `protocol/schema`（goldendive.protocol.v1）+ 四端测试 + scope A-01/B-05 + inventory SD-01/02/X-04 |
| 安全规则/确认/权限 | `gd-safety` 测试 + scope B-* + acceptance §2.2 + inventory SD-04/05/41/45 |
| 新 crate/模块边界 | ADR-0000 D1 + scope I-01/X-05 |
| 上游同步/移植 | `.github/PULL_REQUEST_TEMPLATE.md` + provenance + `docs/upstreams.md` 账本 + 对等测试 |
| UI 组件/交互 | H-02/H-03 + acceptance §2.7 + Glisse 规则 |
| 新依赖/许可 | NOTICE/LICENSES + 依赖审计 + owner 同意 |
| 1.1/Plugin 变更 | N-01..N-15 + scope §5 + feature-inventory 状态 + 保留清单 |

## 4. 命令

- Rust 格式/静态检查/测试（CI 同口径）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --all-targets`
- CI：`.github/workflows/ci.yml`（macOS 跑 fmt/clippy/test；Ubuntu/Windows 跑 `cargo check --workspace --all-targets`）
- Frontend：`npm test`（Vitest）、UI 构建/截图回归（Tauri）— 待 `apps/desktop` 建立后补入本节
- 协议：`make test-protocol` — 待协议四端/schema 测试落地
- 对等/移植：`rust-anything record/diff/gate/contract`（≥3 crate）— 当前仅 action-result 试点（`tools/rust-anything/action-result-rs/`），≥3-crate gate/CI contract 待补
- E2E/真机：`make e2e`（Skypro 32 项）、5 组真机 KPI（至少 100 样本/组合）— 尚未建立
- 依赖审计：`cargo audit`、`cargo deny check` — 待依赖审批与 CI 门禁决策/落地

## 5. Definition of Done（PR 合并前逐项检查）

- [ ] 改动在 `docs/scope.md` 有条款（无则先更新 scope 并获 owner 同意）
- [ ] `docs/feature-inventory.md` 状态/验收已更新
- [ ] `docs/acceptance.md` 有对应测试；测试通过（贴结果）
- [ ] 安全回归/协议测试/对等测试通过（如适用）
- [ ] 未弱化安全、隐私、许可或证据链
- [ ] 未新增未授权依赖/遥测/账号计费路径
- [ ] 上游来源/许可/provenance 完整（如适用）
- [ ] 文档/README/ADR 同步；无 `goldentellus` 或旧错误口径
- [ ] PR 模板完整填写；无 secrets/临时文件/品牌资产

## 6. 子 Agent 并发派发（owner 明确授权）

- **授权**：owner 明确授权 coding/maintainer agent 在完成任务时**可以无限派发多个子 Agent**（并行、只读或实现/审计/测试/评审），无需事先逐个请示、不受数量上限限制（实际并发以运行时能力为限）。
- **适用场景**：大规模代码调研/功能盘点、三上游同步分析（按上游/子系统/PR 切分）、并行实现独立 crate/模块、文档审计/满血覆盖复核、测试与对等移植、安全/协议审查、性能基准与回归分析。
- **子 Agent 必须遵守同等红线**：
  - `docs/scope.md` 范围、安全/隐私/许可/provenance、`AGENTS.md` 全部红线对子 Agent 同样生效；不得放宽或跳过。
  - 不得修改参考上游目录（`../Skypro`、`../OpenSkydive`、`../StarDive`）；只允许修改 goldendive 仓库。
  - **子 Agent 不得自行 merge/直接推 main**；实现类子 Agent 在独立分支/工作区工作，由主 Agent 自审/复核后决定是否合并。
- **切分与整合**：按 crate/子系统/上游/文件范围做互不重叠切分，避免并发写冲突；主 Agent 负责汇总、去重、冲突裁决、集成验证与最终 PR；子 Agent 的结论必须附 `file:line`/命令/测试证据，不能只凭摘要。
- **记录**：重要审计/覆盖/同步结论写入 `docs/audit/` 或 `docs/upstream-ledger.md`；子 Agent 的发现视为待验证输入，由主 Agent 复核后落地。
- **仍需 owner 决策的事项**（见 §2 与 `docs/maintenance.md` §5）：安全/权限/协议/scope/依赖/许可/冲突裁决等不因子 Agent 数量而绕过。

## 7. 遇到不确定时

- 需求超出 scope → **停下来问 owner**，不要自行扩 scope。
- 与三上游行为/许可冲突 → 记录冲突，按 `docs/scope.md` §2.1 裁决或升级 owner。
- 发现新遗漏（上游有能力但 inventory 没有）→ 先补 inventory + scope + acceptance，再实现。
