# ADR-0006: Rust Workspace、异步/错误模型与 Phase 0 实施顺序

- 状态：Accepted（Phase 0 实施中）
- 日期：2026-12-25
- 关联：scope I-01、I-02、feature-inventory X-05、AGENTS.md

## 决策

### crate 与依赖顺序（Phase 0 最小实现）
按依赖顺序建立（详见 `docs/audit/phase0.md` 摘要；最终以 `Cargo.toml` 为准）：
1. `gd-protocol`（协议类型/事件/媒体帧/DSL 子集/错误）
2. `gd-config`、`gd-trace`
3. `gd-safety`（SafetyGate/Verdict/RiskDecider/Approval/Egress/TypedLine/fast-path）
4. `gd-platform`（Capture/Accessibility/Input/Process traits、路径/helper 发现、JSONL client、Fake）
5. `gd-core`（Executor/FrameSource/CommandSink/QuerySource、Engine、Lanes、Desk、Action IR、FakeExecutor）
6. `gd-model`（Provider/Delta/StreamGuard/Decider/FakeProvider）、`gd-vision`（grounding/TokenMeter）
7. `gd-stt`（STT/VAD/TTS/instant/模型管理接口）、`gd-discovery`（ActionCatalog）
8. `gd-agent`（Planner/Verifier/Judge/Closing/Observer traits + fake）
9. `gd-mcp`（16 工具 ToolSpec/registry）
10. `gd-live`（实时/Skydive/Replay 类型与接口）、`gd-plugin`（Manifest/Loader）
11. `gd-macos-client`（helper JSONL 客户端/鉴权/超时重连/fake）、`gd-windows`/`gd-linux`（1.1 compile-only）；dev-only：`crates/gd-ref`（gd-ref.v1 参考 sidecar，`publish = false`，不发布）
12. `gd-cli`、`gd-desktop`（Tauri 宿主 command 占位）+ `apps/desktop` 空壳（计划；尚未创建）

依赖 DAG：`gd-protocol` 零业务依赖；`gd-safety` 只依赖 `gd-protocol`；`gd-core` 依赖 `gd-protocol + gd-safety + gd-platform`；`gd-model` 实现 `gd-safety::RiskDecider`；上层聚合。**不得循环依赖**；不新增 `gd-common`（错误类型膨胀再走 ADR）。

### 异步与并发
- 使用 `tokio`（多线程运行时 + time/net/process/sync/io-util/signal）与对象安全 async trait。
- 每 app 一个 lane、全局 exclusive `Desk`；只取消请求级 token，不 race 已发出的动作；确认倒计时 `select!`；`reset()` 用 RAII/drop guard 保证 finally；事件总线有界 channel；禁止跨 `await` 持锁、async 中阻塞（Keychain/文件走 `spawn_blocking`）。
- 动作不自动重试；读重试一次；每 executor 请求结束 `reset()`。

### 错误模型
- `GdResult<T> = Result<T, GdError>`；`GdError::{Protocol,Safety,Exec,Approval,Provider,Mcp,Config,Io}` 带 `code/retryable`；wire/helper 错误码统一映射；`SecretString` 不实现 Debug/Display；日志/轨迹不落密码正文。

### 模块归属裁定
- DSL 解析/IR 在 `gd-protocol`/`gd-core`（`gd-core` 提供 ActionPlan/Step/Receipt）；`gd-core` 不依赖 `gd-live`。
- Egress 规则在 `gd-safety`，`gd-model` 调用前检查；`gd-live` 通过 `gd-model` 使用 provider。
- native helper 保留 Swift/ObjC/C；`gd-macos-client` 只做 JSONL 协议/鉴权/重连。

### Phase 0 分支与 PR 顺序
分支：`spike/phase0`（不直接推 main）。
1. `chore(workspace): bootstrap Rust workspace and Phase 0 crate skeleton`
2. `feat(protocol): add goldendive.protocol.v1 types, schema and IR roundtrip`
3. `feat(safety): add SafetyGate rules, approval and egress contracts with fakes`
4. `feat(core): add executor/frame/command contracts, fake executor and lanes`
5. `test(sidecar): add gd-ref.v1 JSONL contract and fake sidecar`
6. `test(rust-anything): record action-result pilot and contract gate`
7. `chore(ci): add Phase 0 CI jobs and desktop shell build smoke`

### rust-anything 试点与目录
- 开发期产物放 `tools/rust-anything/<unit>`；gate 通过后把 `port.rs` 以 provenance 迁入目标 `gd-*` crate，**不把 PyO3/napi/wasm 绑定带入发布二进制**。
- 首试点：`OpenSkydive/src/action-result.js` → `gd-core::ActionResult`（零依赖、MIT、5 态）。
- 次试点：`StarDive/src/freefall/safety/gate.py` 规则子集；`commands.py::parse_line`；状态机/async 类（SafetyGate/LineParser/StreamGuard/Lanes）手写 Rust + 上游 fixtures 对等。
- 大 fixture（`gate_cases.json`/`lines_cases.json`）不盲拷，先做子集 + 生成脚本 + 来源/许可清单。

### 文件与测试
- 单文件 ≤200 行目标、硬上限 300；新模块按 crate 拆分。
- Phase 0 测试：协议/IR roundtrip、SafetyGate 六组、fake executor observe/act/until、四模式、确认/审批、MCP 16 工具 schema、rust-anything 试点、`gd-ref` sidecar 帧、helper JSONL fake、UI 空壳构建。
- CI 必需：fmt/clippy/test/协议 schema/安全回归/rust-anything contract/MCP schema/gd-ref/fake helper/desktop build/cargo audit+deny（依赖落地后）/Windows-Linux cargo check。

## 实施状态（2026-12-25）

- Phase 0 已按上表顺序落地 19 个 `crates/gd-*` 骨架；`native/macos-helper` 已落地 Swift JSONL 协议骨架 + 只读 `ax` 查询；`scripts/package-local.sh` + `native/macos-app-harness` 提供免费 ad-hoc P0 打包 harness（bundle id `com.goldendive.app` + `com.goldendive.helper`，见 `docs/audit/p0-local-packaging.md`）；正式 `apps/desktop` 与 `scripts/install_vhid.sh` 尚未创建（`gd-desktop` 目前仅纯逻辑与占位）。Phase 0 摘要见 `docs/audit/phase0.md`。
- 异步依赖现状（2026-12-25 更新）：workspace `tokio` 启用 `sync` + `time`；`gd-core`/`gd-agent` 作为正常依赖使用（`gd-core` dev 额外启用 `macros` + `rt`，`gd-agent` dev 同）；多线程运行时、net/process/io-util/signal 仍未启用，为目标设计。直接外部依赖为 `serde`、`serde_json`、`sha2`、`async-trait`、`tokio`；owner 许可/安全审批状态见 `docs/audit/user-actions.md`（仓库内尚未记录明确批准）。
- 已落集成事实（2026-12-25）：`gd-core` 提供 LineParser→Action IR 适配器、act_together PlanGroup 运行时、until 条件测试；CI 三平台运行 workspace 单测（macOS 额外 fmt/clippy）。

## 后果
- 正向：清晰的 DAG 与 Phase 0 交付；避免把绑定依赖带入发布；可无真机/无 key 测试。
- 风险：多 crate 协调与编译时间；async trait 对象安全；需要严格保持文件行数/依赖边界。
