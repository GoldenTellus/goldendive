# goldendive 进度记录（会话内自动推进）

> 每次会话更新；对照 `docs/feature-inventory.md` / `docs/acceptance.md`。此处只记录**代码层已落地并有测试**的增量，不把文档/计划当完成。

## 2026-12-25 本次会话已完成并合并的 PR

| PR | 提交 | 内容 | 测试 |
|---|---|---|---|
| #1 | `6e362ce` | Phase 0 文档/ADR-0001..0007/Rust 19 crate 骨架 | 5 |
| #2 | `8cf397c` | `gd-protocol` v1 schema + 35 事件/21 能力位/媒体头/WireCommand/CommandResult | 13 |
| #3 | `eb1c64a` | Tauri 2 + React 19 + Glisse PoC（构建/启动） | — |
| #4 | `a0d2863` | 初始 CI workflow（fmt/clippy/test + Linux/Windows check） | CI 绿 |
| #5 | `d6503b7` | `gd-safety` 四层安全闸初始实现 + approval/egress | 30 |
| #6 | `3d403e0` | `gd-core` 统一 Action IR/Executor 契约/四模式 Engine/Lanes/Fake | 41 |
| #7 | `446e19a` | `gd-ref` dev-only sidecar 协议 + fake + 文档加固 | 46 |
| #8 | `b97f08c` | rust-anything 试点 action-result（diff 118/118, fuzz 910/910, gate/contract passed） | — |
| #9 | `b04e338` | `gd-platform` paths/helper JSONL/Platform trait/进程身份/FakeHelper | 54 |
| #10 | `f20af22` | `gd-model` StreamGuard/FailureKind/Speed/FakeProvider + `gd-vision` grounding/TokenMeter | 65 |
| #11 | `8fa3fc5` | `gd-mcp` 16 工具目录/注册表 + `gd-discovery` 核心 ActionCatalog | 68 |
| #12 | `6573900` | `gd-stt` VAD/instant/模型注册表/STT+TTS traits | 72 |
| #13 | `18cc9e6` | `gd-agent` budget/judge/verifier/closing/playbook | 79 |
| #14 | `3232d5b` | `gd-live` 状态机/重连/四表记忆/Replay/FakeAdapter + `gd-plugin` manifest/registry | 89 |
| #15 | `2ce94c7` | `gd-desktop` 窗口 spec/HUD/Island/ConfirmTimer + `gd-macos-client` JSONL client | 101 |
| #16 | `bad2820` | `gd-config` 校验/密钥解析 + `gd-trace` 脱敏/存储 + `gd-cli` 基础命令 | 107 |
| #17 | `1ab262f` | `gd-core` 行命令 DSL 初始解析器（parse_line/LineParser/element/draw/边界与测试） | 112 |
| #18 | `3175a6c` | `gd-ref-fake` 接入 `lines.parse`/`lines.feed` + 契约/文档更新 | 112 |
| #19 | `ce9744d` | `gd-protocol` 35 事件强类型 payload + schema 示例解/重编码测试（`live.stop` 特判空 payload，见下）；修正 `elapsed_credit_ms`/`coord_space` | 116 |
| #20 | `d0995b2` | `gd-protocol` payload 模块拆分（按事件域拆文件，满足单文件上限） | 122 |
| #21 | `0ecca93` | `gd-mcp` JSON-RPC dispatcher（HTTP/stdio 共用同步分发：initialize/ping/tools.list/tools.call；传输服务端仍待补） | 122 |
| #22 | `bc06936` | `gd-safety` gate 测试移至 integration test 文件 | 122 |
| #23 | `d1d89c3` | `gd-core` line parser 模块拆分（`line/parse/*`） | 122 |
| #24 | `e508b08` | `gd-ref` 新增 `stream.feed` + ops 模块拆分 | 122 |
| #25 | `8920fd8` | `gd-model` 增量 SSE/HTTP 响应解析器（SSE/HTTP 头/chunked/framing + 测试） | 154 |
| #26 | `d649a36` | `gd-ref` 接入 `grounding.parse` | 154 |

当前 `cargo test --workspace --all-targets`：**154 passed, 0 failed**（2026-12-25 在 `d649a36` 本地复核）；CI 配置见 `.github/workflows/ci.yml`（macOS 跑 fmt/clippy/test；Ubuntu/Windows 跑 `cargo check --workspace --all-targets`）。

> 已知测试缺口：`crates/gd-protocol/tests/payload.rs` 对 `live.stop`（schema 当前无 example）做空 payload 特判，未走 schema 示例解码；其余事件按 schema example 解码/重编码。补齐 `live.stop` schema example 后应移除特判。

## 尚未完成（1.0 仍需继续）

- LineParser 需补齐与 StarDive `commands.py`/`draw.py` 的完全对等（draw 选项/按键归一化/norm1000/code fence/参数形状）并用上游 fixture 对拍；SafetyGate 对等规则/fixtures（如 `gate_cases.json` 子集）待补。
- gd-core Engine 的完整 steps 执行（目前只分派 op + 简化 until）、act_together 运行时（实现位于开放 PR #27，尚未合入本基线）、真实跨进程 desk/live queue。
- 协议四端契约测试（Rust core/协议 crate/macOS 原生客户端/未来 Windows/Linux client）与 schema Draft202012 校验待补（当前仅有 `crates/gd-protocol` 的 schema 示例解/重编码测试）。
- gd-model 的 HTTP/SSE/WS provider 实现、relay/chain、真实 provider fallback；gd-vision 真实视觉 provider。
- gd-agent 实际 planner loop、thread/projection、merge/closing 完整流程。
- gd-live 的真实 Qwen Direct/Seed Realtime/其它适配器、音频管线、Replay 落盘；gd-stt 的真实 VAD/ASR 模型与语音管线（当前为 VAD/instant/模型注册表/STT+TTS traits）。
- gd-mcp 的 HTTP/stdio 传输服务端与真实工具 handler；gd-plugin 的插件 loader 与示例插件加载；gd-discovery 的 plugin catalog 接入。
- gd-ref 剩余 ops（`safety.rules`/`action.normalize`/`exec.*`/`brain.*`/`provider.stream`）、socket、`deadline_ms` 超时、事件流、ref-recorded 后端与真实上游参考适配器。
- CLI 全量对等（A-06/SD-22）：当前仅 `gd-cli` 基础命令。
- rust-anything ≥3 crate gate/CI contract（当前仅 action-result 试点）。
- 依赖审批/许可审计与 `cargo audit`/`cargo deny` CI 门禁（详见 `docs/audit/user-actions.md`）。
- gd-desktop 的 Tauri 实际窗口/原生插件（NSPanel/level/sharing/ignoresMouse/NSVisualEffectView/CGEventTap）；`apps/desktop` 正式应用。
- macOS 原生 helper（Swift/ObjC/C）实际实现；Skypro HID/mirror 组件迁移；TCC/驱动/权限。
- 真实验收 KPI（95%/P50/P95/反检测 E2E）、打包签名/公证、发布、基准。
- 真实 BYOK/真机/权限类验证清单见 `docs/audit/user-actions.md`。

> 记录规则：未合并的不写入"已完成"；每项以 PR 合并 + CI 绿 + 测试通过为准。
