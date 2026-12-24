# 上游基线与持续同步（Upstreams）

## 1. 基线冻结

| 上游 | 仓库 | 1.0 基线版本 | 冻结提交 | 本地参考目录 |
|---|---|---|---|---|
| Skypro | `https://github.com/tu95/Skypro` | v0.0.6 | `155208f` | `../Skypro` |
| OpenSkydive | `https://github.com/Mars-CRM-Agent/OpenSkydive` | v0.1.53 | `d4d9796d` | `../OpenSkydive` |
| StarDive | `https://github.com/starixs/StarDive` | v0.0.22 | `4ac750f3` | `../StarDive` |

1.0 实现期间不追上游最新；升基线需走 scope 变更评审。

## 2. 上游主归属

| 子系统 | 主上游 | 说明 |
|---|---|---|
| 语音 / 安全闸 / 协议 / 实时语音 / Skydive | **StarDive** | 四模式、四层安全闸、35 事件协议、Qwen Direct/Seed Realtime 等 |
| 执行引擎 / Executor / MCP / 视觉 grounding / Verifier / 后台 / Windows 执行 | **OpenSkydive** | `observe/act`、lanes/desk、native-tools、discovery、verifier/readback |
| 反检测 HID / 窗口镜像 / 驱动供应链 | **Skypro** | 5 EventTap、Karabiner v9、SkyLight 镜像、权限/更新经验 |

跨子系统改动以主上游为准；其他两家的同领域能力作为参考或可选增强，不并行维护两套。

## 3. 同步账本（Upstream Ledger）

> 长期维护职责、授权边界与完整流程见 [maintenance.md](maintenance.md)。
每次同步在 `docs/upstream-ledger.md` 追加一行：

| 字段 | 说明 |
|---|---|
| `date` | 同步日期 |
| `upstream` | skypro / openskydive / stardive |
| `from` | 上次已同步 commit/tag |
| `to` | 本次目标 commit/tag |
| `changes` | 本次涉及的 PR/commit 摘要（含 PR#/作者） |
| `triage` | 分类：security / safety / bugfix / performance / feature / docs / build |
| `decision` | port / defer / skip（skip 必须写理由） |
| `mapped` | goldendive 模块 / scope 条款 / feature-inventory ID |
| `license` | 来源许可与该改动适用边界 |
| `tests` | 对等测试 / new tests / rust-anything cases |
| `pr` | goldendive PR 链接 |
| `status` | planned / in-progress / merged / rejected |

## 4. 同步流程

1. **检测（Detect）**：按日/手动触发，拉取三个上游的新 commit、release、merged/open PR。关注 `main` 提交、release tag 与对能力/安全有影响的 PR。
2. **分类（Triage）**：安全/安全闸/核心修 bug/性能/协议 → 高优先；产品特有（账号、计费、品牌、剪映/Excel 目录）→ 默认 skip 或 Plugin/1.1；UI/copy/docs → 低优先。
3. **映射（Map）**：定位受影响 goldendive crate/模块、scope 条款、feature-inventory ID；识别与另两家主归属的冲突。
4. **评估（Evaluate）**：许可与 provenance；是否破坏统一架构/协议/安全真理源；是否需要 scope 变更（若需要 → 先改 scope/feature-inventory/ADR）。
5. **移植（Port）**：语义移植而非直接 `git merge`；纯逻辑尽量用 `rust-anything` 的 `record --from-tests` → `diff` → `gate`；必要时保留上游 fixtures。
6. **验证（Verify）**：单元/对等/协议/安全/E2E/benchmark；记录证据；更新 feature-inventory 状态。
7. **提 PR**：使用 `.github/PULL_REQUEST_TEMPLATE.md`，带 `Source: repo@sha`、原 PR/作者、License、mapped、偏差、tests、risk；由 owner 审核。
8. **记录（Record）**：更新上游账本 + provenance 清单；关闭该次同步。

## 5. 触发方式（按需 / owner 主动发起）

- **不设每日定时任务、不做后台自动轮询。** 唯一入口：owner 在对话中主动说"帮我看看三个项目的更新 / 同步上游 / 看看某上游的 PR/版本"。
- 收到触发后：agent 只读拉取三上游自上次账本基线以来的 `main` commit、release/tag、merged/open PR → 生成变更清单/分类/影响映射/建议 → 汇报给 owner；owner 决定后按 §4 流程实现并提 PR。
- 1.0 阶段基线冻结：只有 owner 明确要求或高危安全修复（仍需 owner 同意）才处理新上游变更。
- 任何 `accept`/强制豁免、直接修改上游跟踪源、或可能弱化安全的行为必须 `owner_decision_required`。
- 每次触发运行的记录写入 `docs/upstream-ledger.md`（triage/decision）与 `docs/audit/`；不运行时不产生任何动作。

## 6. Provenance 规则

- 每个来自上游的文件/crate 维护：`Source`（repo + commit + 原路径）、`Author`（原作者/上游 PR）、`License`（MIT / PolyForm / Freefall-MIT）、`Modifications`（goldendive 修改摘要）。
- 不从上游复制：品牌图标、支付图标、截图/演示素材、营销文案、账号计费代码。
- 保留上游 LICENSE/NOTICE 文本（见 `LICENSES/`）；同步 PR 不得移除来源声明。
- 上游测试/fixtures 如需移植，注明来源与许可，并在对等测试中保留原名/原语义。

## 7. 基线变更

修改 1.0 基线（升到更新上游）必须同时更新：本文件基线表、README、scope §1.1、feature-inventory 对应项、CHANGELOG/ADR（如涉及架构）。
