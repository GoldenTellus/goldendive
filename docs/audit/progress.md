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
| #19 | (本 PR) | `gd-protocol` 35 事件强类型 payload + schema 示例解/重编码测试；修正 `elapsed_credit_ms`/`coord_space` | 116 |

当前 `cargo test --workspace --all-targets`：**116 passed, 0 failed**；CI macOS/Ubuntu/Windows 全绿。

## 尚未完成（1.0 仍需继续）

- LineParser 需补齐与 StarDive `commands.py`/`draw.py` 的完全对等（draw 选项/按键归一化/norm1000/code fence/参数形状）并用上游 fixture 对拍。
- gd-core Engine 的完整 steps 执行（目前只分派 op + 简化 until）、act_together 运行时、真实跨进程 desk/live queue。
- gd-model 的 HTTP/SSE/WS provider 实现、relay/chain、真实 provider fallback；gd-vision 真实视觉 provider。
- gd-agent 实际 planner loop、thread/projection、merge/closing 完整流程。
- gd-live 的真实 Qwen Direct/Seed Realtime/其它适配器、音频管线、VAD/ASR 实际模型、Replay 落盘。
- gd-mcp 的 HTTP/stdio 服务端、工具 handler；gd-discovery plugin 加载。
- gd-desktop 的 Tauri 实际窗口/原生插件（NSPanel/level/sharing/ignoresMouse/NSVisualEffectView/CGEventTap）；`apps/desktop` 正式应用。
- macOS 原生 helper（Swift/ObjC/C）实际实现；Skypro HID/mirror 组件迁移；TCC/驱动/权限。
- 真实验收 KPI（95%/P50/P95/反检测 E2E）、打包签名/公证、发布、基准。
- 真实 BYOK/真机/权限类验证清单见 `docs/audit/user-actions.md`。

> 记录规则：未合并的不写入"已完成"；每项以 PR 合并 + CI 绿 + 测试通过为准。
