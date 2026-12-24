# X-32 上游工具 / 测试映射（A-04 / I-02）

- 日期：2026-12-25
- 状态：映射表已完成；上游测试对等子集仅**目标范围**，尚未移植（除已记录的首个 rust-anything 试点外）。
- 真源：[feature-inventory.md](../feature-inventory.md) §5、[scope.md](../scope.md) A-04 / I-02、[upstreams.md](../upstreams.md)、[acceptance.md](../acceptance.md) §2.1/§2.8。
- 上游基线：Skypro v0.0.6（`155208f`）、OpenSkydive v0.1.53（`d4d9796d`）、StarDive v0.0.22（`4ac750f3`）。

## 1. 统一 MCP 工具映射（16 个）

计数：OpenSkydive 6 + StarDive 11 = 17；去重 `observe`、`act` 两个 → 15；加 `act_together`（上游仅 channel/delegate 暴露，直连 MCP 为 goldendive 新写）→ **16 个统一工具**。

| 上游来源 | 上游名称 | 统一工具 |
|---|---|---|
| OpenSkydive | observe | observe |
| StarDive | freefall_observe | observe（去重） |
| OpenSkydive | act | act |
| StarDive | freefall_act | act（去重） |
| OpenSkydive（agent/channel） | act_together | act_together（新增直连 MCP） |
| StarDive | freefall_run_task | run_task |
| StarDive | freefall_task_status | task_status |
| StarDive | freefall_wait_task | wait_task |
| StarDive | freefall_tasks | tasks |
| StarDive | freefall_status | status |
| StarDive | freefall_point | point |
| StarDive | freefall_decide | decide |
| StarDive | freefall_stop | stop |
| StarDive | freefall_set_mode | set_mode |
| OpenSkydive | list_apps | list_apps |
| OpenSkydive | search_actions | search_actions |
| OpenSkydive | get_action_guide | get_action_guide |
| OpenSkydive | execute_action | execute_action |

### 分组（scope A-04）

- 执行：`observe`、`act`、`act_together`、`point`
- 任务：`run_task`、`task_status`、`wait_task`、`tasks`、`stop`、`set_mode`
- 状态/决策：`status`、`decide`
- 发现：`list_apps`、`search_actions`、`get_action_guide`、`execute_action`

契约要求（目标）：HTTP Streamable MCP `/mcp` + stdio 代理；统一 `structuredContent` + 人类可读文本、`compact`、错误 `isError`；与审批/任务/读写权限一致。

## 2. 当前实现状态（基线 `d649a36`）

- `crates/gd-mcp` 已有 16 工具目录（`TOOL_NAMES`/`ToolSpec`）、注册表与分发（#11）。
- JSON-RPC dispatcher（#21）：JSON-RPC 2.0 校验与 `initialize`/`ping`/`tools/list`/`tools/call`，供 HTTP 与 stdio 共用；**传输服务端与真实工具 handler 尚未实现**。
- `crates/gd-discovery` 仅核心 ActionCatalog（#11）；插件 catalog 接入待后续。
- 本映射表仅记录工具与测试范围，不代表 16 工具已实现完整执行/审批/传输对等。

## 3. 上游测试对等目标（仅文档记录的目标范围）

| 上游 | 文档记录的测试基线（目标对等范围） | goldendive 对等要求 | 当前进展 |
|---|---|---|---|
| OpenSkydive | **207 个 `*.test.js` 文件**、**10 个 e2e 文件**（feature-inventory OS-38；scope I-02） | 对等子集 + 方法学（OS-38；acceptance §2.8） | 仅首个 rust-anything 试点 `action-result.js` 通过（diff 118/118、fuzz 910/910、gate passed、contract check passed，见 [rust-anything-pilot.md](rust-anything-pilot.md)）；其余待补 |
| StarDive | **441 文件 / 4,166 用例基线**（feature-inventory SD-32；按 suite 记录当前值，不写死） | 对等子集（acceptance §2.8） | `gd-safety` 四层安全闸与 `gd-core` 行 DSL 解析器仅有初始实现；上游 fixture 对拍待补 |
| Skypro | `make test` 全套 / `test-ui` / pointer-check（scope I-02） | Skypro E2E 32 项、真机指针检查（acceptance §1/§2.3） | 待真机/驱动与 owner 步骤（见 [user-actions.md](user-actions.md)）；E2E 尚未建立 |

> 上述 207 文件 / 10 e2e / 4,166 用例均为 `docs/scope.md` 与 `docs/feature-inventory.md`（OS-38、SD-32、X-32）记录的**上游基线与目标对等范围**，不是 goldendive 已移植/已实现用例数。goldendive 当前测试基线以实际运行为准：`cargo test --workspace --all-targets` 在 `d649a36` 为 **154 passed, 0 failed**（2026-12-25 本地复核）；见 [progress.md](progress.md)。

## 4. Provenance 与后续

- 当前未复制上游测试文件或大 fixture；后续对等子集须按 ADR-0003/ADR-0006 与 AGENTS 记录 `Source: repo@sha`、原作者、License、生成脚本/映射并维护许可清单。
- 纯逻辑优先走 `rust-anything record/diff/gate`（目标 ≥3 crate：`gd-safety`、`gd-protocol/DSL`、`gd-core` 子集，contract digest 入 CI）；状态机/async 类用手写 Rust + 上游 fixtures 对拍。
- 每批对等子集落地后同步更新 `docs/audit/progress.md`、`docs/feature-inventory.md` 状态与 `docs/acceptance.md` 映射；不在本文虚构未完成的用例数。
