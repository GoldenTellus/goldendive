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
| #27 | `636cefe` | `gd-core` `act_together` PlanGroup 运行时（2–5 光标、per-app 共享/独占 lane、draw 拒绝、失败/超时隔离） | — |
| #28 | `c34d3b6` | CI：Linux/Windows 也运行 workspace 单测（fmt/clippy 仍 macOS） | CI 绿 |
| #29 | `483a318` | `gd-plugin` 安全 manifest loader/目录扫描 + `gd-discovery` 注册插件动作（不覆盖 core id） | — |
| #30 | `8062395` | 文件行数整改：`grounding`/`config`/`event` 测试移入 integration test | — |
| #31 | `5de5219` | 文档审计修订：进度/映射（X-32 映射表）/owner actions/AGENTS 命令/ADR-0006 状态 | — |
| #32 | `5e9d421` | `gd-cli doctor`：配置/provider/key 配置状态/helper/state 诊断（不打印密钥） | — |
| #33 | `e450865` | `gd-platform` HMAC-SHA256/常数时间比较/owner_proof 校验（RFC 4231 向量） | — |
| #34 | `b38fd9e` | `gd-trace` 脱敏轮转文件 sink（0700/0600、大小上限、符号链接拒绝） | — |
| #35 | `245ac04` | `live.stop` 测试改为走 schema example（35 事件全示例覆盖） | — |
| #36 | `b07bbd3` | `gd-live` 本地 opt-in ReplayStore（未加密警示/index.html/100k/256MiB/0700） | — |
| #37 | `df8c3f7` | `gd-mcp` JSONL stdio transport（1MiB 行上限、非 UTF-8/超长错误、通知忽略） | — |
| #38 | `91f122a` | `gd-stt` PCM16/WAV 编解码、分帧、RMS、归一化 | — |
| #39 | `47f8d10` | `gd-core` until 条件传递与 Matched/TimedOut/Aborted 测试 | — |
| #40 | `6bd0d03` | `gd-core` line parser 与 StarDive commands/draw 对等（80 例 fixture；gd-ref lines ops；norm1000/围栏/元素/按键/链接） | 193 |
| #42 | `12f3300` | `gd-core` StarDive line → ActionPlan/Step 适配器（ADR-0005） | 209 |
| #43 | `38b1dbd` | `gd-cli traces`（--dir/--limit/--json，重新脱敏） + gd-trace 读取 | 209 |
| #44 | `903877b` | `gd-ref` 剩余诊断 ops：safety.rules/exec.\*/brain.turn/provider.stream（内存 fake，无 OS 调用） | 209 |
| #45 | `e3abaf5` | `gd-agent` fake-first Session loop（Planner→LineParser→IR→Engine、预算/反馈/错误停止） | 209 |
| #41 | `c215f03` | `gd-safety` 规则对等扩展（110 例 StarDive fixture；POSIX/Windows/agent/combos/fast/floor/typed_line/Unicode；独立复核 PASS） | 223 |
| #47 | `ba9cc2f` | `gd-protocol` WireCommand private-click/single-window 校验 + 修正 after_click/open_folder 类型 | 231 |
| #48 | `03c8681` | `gd-core` ActionResult 规范化移植 + `gd-ref action.normalize` | 231 |
| #50 | `c2c39bd` | `plugins/sample-minimal` 示例插件包 + `gd-plugin` PluginHost/Executor + catalog version | 234 |
| #51 | `f66cd2f` | `gd-config` ProcessEnv SecretEnv 适配器（doctor 使用） | 235 |
| #52 | `d2346aa` | `gd-mcp` Streamable HTTP 请求/响应纯映射（POST /mcp、限流/错误码、stdio 一致） | 239 |
| #53 | `c1306a2` | `native/macos-helper` Swift JSONL helper 协议骨架（ping/health/reset/shutdown；37 Swift 测试+smoke） | 239 |
| #54 | `279d38d` | CI 增加 macOS native helper swift test + release build job | CI 绿 |
| #56 | `18db6e2` | `gd-agent` thread/projection、SteerInbox、RunControl（abort/continue/空回复 nudge） | 250 |
| #57 | `2495ea7` | `gd-macos-client` UnixTransport 安全加固（owner-only 权限/非符号链接/超时/1MiB 行上限） | 250 |
| #58 | `41bfb4d` | `gd-mcp` loopback Streamable HTTP server（严格 HTTP 解析/边界/超时/关闭，接 handle_http_request） | 250 |
| #60 | `bfc5d09` | `gd-config` Config::from_file（256KiB 上限/UTF-8/校验；doctor 使用） | 251 |
| #59 | `ca44b80` | `native/macos-helper` 只读 AX 树查询（安全门先读 role/subrole/identifier、fail-closed、永不读 AXValue/secure 子树、truncation 传播；独立隐私复核 PASS） | 251 |
| #62 | `5c8f8de` | `gd-core` Receipt → protocol CommandResult 映射 | 253 |
| #64 | `106e7a4` | P0 批准最小网络栈（reqwest rustls/tokio-tungstenite/thiserror/futures-util）+ `gd-model::transport` HTTP SSE/WS + `deny.toml` + CI `cargo audit`/`cargo deny` | 256 |
| #65 | `bf977e1` | Spike 2 PoC 真机部分运行记录 + PoC 错误显示/深色背景 | 256 |
| #66 | `ae2c26b` | P0 免费 ad-hoc 本地打包 `scripts/package-local.sh` + AppKit P0 harness + 嵌套 helper bundle | 256 |
| #67 | `784b06f` | P0 harness 权限请求按钮/麦克风 UsageDescription + TCC 验证记录 + 短期终端启动/后续单二进制 `--helper` 决策 | 256 |
| #68 | `9549271` | 进度台账更新（#64–#67、256 Rust / 78 Swift） | 256 |
| #69 | `f2cb06d` | P0 Spike 1：`native/vhid-bridge` + `scripts/{install,uninstall,build,vhid_status}_vhid.sh` + 请求级 token 鉴权/审计 + CI `native-vhid-bridge` | 256 |
| #70 | `2d69149` | 审计文档：记录 VHID 合并与 owner P0 步骤 | 256 |
| #71 | `c0600c6` | VHID 实装修复：`vhid_status` 通过 launchd label 识别 UUID 命名 bridge，endpoint 路径只去 CR/LF（保留空格） | 256 |
| #72 | `d17b47b` | `gd-macos-client` app-side VHID bridge client（manifest/endpoint/token 校验、AUTH 首帧、status/pointing/keyboard/reset）+ doctor 测试注入 candidates 去宿主依赖 | 272 |
| #73 | `ba40029` | 审计文档：真机 P1–P3 安装/TCC 记录、VHID README 更新 | 272 |
| #74 | `b240899` | 单二进制主 App + `--helper` 模式打包（去掉 nested GoldendiveNative.app，统一 TCC 身份） | 272 |
| #75 | `ab2c176` | `native/macos-input-relay`：event tap/relay 纯策略核心 + `macos-input-probe` T1–T8 可见性探针 + CI `native-input-relay` | 272 |
| #76 | `bd4dba9` | `native/macos-helper` 剩余 C-01 ops（frame/screenshot/region/displays/query/hash/windows/act/click/drag/scroll/type/typetarget/key/pid/quit/mirror_status；118 Swift tests） | 272 |
| #77 | `f5331bf` | P6 修复：驱动扩展 activation 20s 上限（reboot-needed 不挂死）+ 卸载清空 org.pqrs 空目录 | 272 |
| #78 | `f1d8e69` | 审计文档：P4/P6 真机演练、TCC 单行统一、helper/relay 合并记录 | 272 |
| #79 | `2b34204` | `gd-model` 真实 BYOK provider 传输/客户端（OpenAI-compatible/Qwen DashScope/Anthropic/Gemini 流式+非流式，egress/HTTPS/secret/retry/cancel 加固） | 349 |
| #80 | `e34137d` | `gd-mcp` Streamable HTTP session/SSE GET/DELETE、chunked/keep-alive、Bearer/Origin/限流/health、CoreToolHandler+HelperBackend 路由 | 349 |
| #81 | `7d2eeaa` | `native/macos-input-relay` active 5-tap relay worker（VHID sink、cursor 收敛/看门狗/force-lock/dev-id/SafetyGate 接口/0600 audit/control socket/dry-run CLI） | 349 |
| #82 | `ec66b17` | 审计文档：post-reboot VHID 激活、live T1/T2/T3/T5 矩阵、VHID 注入与 T1–T8 探针结果 | 349 |
| #83 | `d830b6e` | 单二进制 App 内嵌 active relay worker（`Goldendive --relay-worker` + `--whitelist-self` + harness Check relay worker）；package-local 内嵌/签名/smoke；VHID test host-independent 修复 | 349 |
| #84 | `78f015f` | 审计文档 + `gd-macos-client` fake PlistBuddy 测试 Linux ETXTBSY 修复 | 349 |
| #85 | `5738c6c` | live relay UI opt-in（NSAlert 确认/TCC+bridge 预检/停止）、高风险确认控制面（high-risk/confirm 3s TTL）、锁屏/睡眠/TCC 撤销自动 disarm | 349 |
| #86 | `702f707` | `native/macos-helper` AF_UNIX socket 服务端（0600/0700/同 UID/flock 单实例/严格 stale+symlink 校验/信号清理）+ Rust UnixTransport 测试 | 349 |
| #87 | `61a40b2` | 正式 `apps/desktop` 壳（Tauri 2 + React 19 + TS + Vite + Glisse）：HUD/任务板/历史/设置/7 步 Onboarding/Point/About + 99 Vitest/Rust 测试 | 349 |
| #88 | `72ed60d` | `gd-core` 多步 Engine 执行、`act_together`、持久化 Desk/Live queue、OpenSkydive DSL→IR 适配与 5 态回执（92 gd-core tests） | 398 |
| #89 | `c8ab05b` | 审计文档更新（#84–#88） | 398 |
| #90 | `42cc0af` | `apps/desktop` 真实 helper/relay Unix socket 只读探测（health/control status、结构化 unavailable/error），后端/前端 102 tests | 398 |
| #91 | `6defa7f` | `gd-mcp` live runtime：SocketHelperCall/HelperExecutor/LiveRuntimeBackend/SafetyGate+consent、`/agent/task`+approve+/providers+/guides、未实现路由 501（84 gd-mcp tests） | 427 |
| #92 | `7c7208f` | 实时语音垂直切片：gd-live Qwen/OpenAI/Seed WS 适配/重连/barge-in/tool 事件；gd-stt 流式 VAD/segment/ASR/TTS/gating/registry/agent bridge（76 voice tests） | 456 |
| #93 | `2a68162` | 审计文档更新（#89–#92） | 456 |
| #94 | `e1d8de6` | apps/desktop 真实 Tauri 二级窗口（HUD/Draw/Point/TaskBoard/Output）+ open/close/hide/click-through/panel_state 命令与面板页（119 Vitest + 39 Rust） | 456 |
| #95 | `25d0048` | gd-agent 真实 ModelPlanner（gd-model 流式/非流式）、thread/projection/steer/abort/continue、Engine/SafetyGate/approval/5 态反馈（40 gd-agent tests） | 456 |
| #96 | `78ee0a3` | gd-cli 1.0 命令面（logs/models/queue/serve/mcp/run/stop/update）+ MCP live/serve 控制面 + gd-mcp /agent/task/stop /shutdown（53 gd-cli tests） | 534 |
| #97 | `0ef559a` | 审计文档更新（#94–#96） | 534 |
| #98 | `5d6ab05` | 协议 Draft202012 校验器（无新依赖）+ kind4/media 编解码/连续性/SHA-256 + 35 事件/模式/能力/契约黄金 fixture 与 core/helper/mcp/macos-client 契约测试 | 593 |
| #99 | `7fb7b63` | macos-helper AVFoundation 音频采集/播放 + AVSpeechSynthesizer 系统 TTS + audio/tts helper ops（183 Swift tests） | 593 |
| #100 | `9ee2b4c` | apps/desktop 真实会话垂直切片：Tauri in-process session ↔ gd-mcp ControlPlane/LiveRuntimeBackend/HelperExecutor/SocketHelperCall，submit/approve/stop/status/history + Session/Run UI（134 Vitest + 65 Tauri Rust） | 593 |
| #101 | `7a20447` | 审计文档更新（#97–#100） | 593 |
| #102 | `2b25dad` | 垂直插件：`plugins/jianying`（安全 JSON draft 子集 create/import/inspect/text/transition/audio/export）、`plugins/excel`（CSV/TSV 读写 + xlsx 显式 unsupported）、SafeRoot/SafeFs、PluginRuntime；gd-discovery catalog v2/guide 搜索；gd-mcp 插件 discovery/execute 路由 | 631 |
| #103 | `20d5807` | Rust 语音↔helper audio/tts ops：`HelperAudioCapture`/`HelperTts`/`HelperSpeechBridge`/`HelperAudioPlayback` + `gd-live::VoiceRunner`（124 voice/helper tests） | 631 |
| #104 | `7903caa` | apps/desktop helper 生命周期（start/stop/status、内存 token、外部 helper 检测/不重复、退出清理）与 BYOK provider config UI（仅 api_key_env；160 Vitest + 97 Tauri Rust） | 631 |
| #105 | `2d8f0cc` | 审计文档更新（#101–#104） | 631 |
| #106 | `def906f` | Excel 真实 `.xlsx` 读写（owner 批准 calamine 0.41 + rust_xlsxwriter 0.107；ZIP/加密/路径/大小/公式字面/dry-run+confirm；MSRV 1.89；gd-stt as_chunks lint 修复） | 636 |
| #107 | `dd14665` | 审计文档更新（#105/#106、calamine/rust_xlsxwriter 依赖审计、MSRV 1.89、xlsx 残余边界） | 636 |
| #108 | `8d1bc53` | CI 新增 `desktop-tauri` job（macOS：`apps/desktop/src-tauri` fmt/clippy/test，覆盖 97 个 Tauri Rust 测试；同步 lockfile） | 636 |
| #109 | `1409404` | desktop 会话流式事件：`DesktopTaskRuntime` 挂 `EventSink`，引擎执行期间发 `session://step`（plan/step/wait/retry/cancel/finish，仅 id/op/effect/route/error_code，无 args/文本）；3 集成 + 2 单测 | 636 |
| #110 | `2352312` | gd-core 单步 `timeout_ms`（1..=600000，OpenSkydive 映射/校验/precedence）：dispatch 与取消竞态，超时返回 `unverifiable` + `error_code=step_timeout` 且不重试；wait 执行拆至 `engine/waits.rs`；9 新测试；顺带修复桌面 stop 测试 40ms 固定等待 flake | 680 |
| #111 | `ac88329` | `gd-agent::task_store`：SQLite 三表 tasks/notes/history 移植自 StarDive（owner 批准 rusqlite 0.44 bundled；权限/符号链接/路径保护、`history`/`max_task_id` 读取扩展）；18 集成测试 | 680 |
| #112 | `fbb1ee4` | `open` 命令纵向链路：Swift helper `open` op（app 运行/非运行定位、bundle id/.app 路径/Applications 名称搜索、文件夹/文件、http/https/mailto、拒绝其他 scheme、网页有界回读、macOS 14 mailto 兼容）；gd-mcp `app.open` 映射；desktop 执行模式放行；Swift 197 tests | 680 |
| #113 | `ed13033` | desktop UI 消费 `session://step`：`SessionStepEvent`/bridge 订阅/mock no-op、`useSession` 有界 64 条 liveSteps（提交清空/卸载退订）、`SessionLiveSteps` 组件（可访问 live 事件列表）；Vitest 24 files/166 tests | 680 |
| #114 | `a29819a` | `gd_stt::OpenAiCompatibleStt` 真实云端 STT（OpenAI/Groq/DeepSeek/Bailian/Ark 兼容 `/audio/transcriptions`，multipart WAV、HTTPS/loopback 校验、Bearer 脱敏、60s 超时/2MiB/120s 上限、env key 解析；本地 port-0 测试）；acceptance §2.5 更新 | 680 |
| #115 | `ee7b51f` | desktop 会话持久化：环境打开 SQLite TaskStore（state_dir/tasks.sqlite，session desktop）；任务快照写 task 行、终态写 redacted `session_task` history JSON；`task_history` 跨重启回填；`ControlPlane::with_task_seq` 由 `max_task_id+1` seeded；`queue.persisted` 真实反映；3 桌面持久化测试 + 2 TaskStore history 测试 | 680 |
| #116 | `1c7be54` | desktop 语音后端垂直切片：VoiceService/VoiceEngine 适配 `VoiceRunner`（helper AVFoundation 采集 + AVSpeech TTS/播放 + `OpenAiCompatibleStt`/`BatchSttAsr`/`VoicePipeline`）、BYOK config+env key 解析、结构化 400/409/503 错误与脱敏、Tauri 命令 `voice_status/start/poll/stop/cancel/ptt/speak` + `voice://event`（无自动启动）；`voice_flow`/`voice_production` 13 测试（desktop Tauri 118 tests） | 703 |
| #117 | `8084603` | `gd-vision` 真实 D-04 provider：`OpenAiCompatibleVision`/`AnthropicVision`（同步 ask、60s 超时、4MiB 响应上限、PNG/JPEG base64 data URL、文本解析、HTTPS/loopback 校验/凭据拒绝/重定向禁用/大小边界/错误脱敏）、`FallbackVision` 链；内部 base64（无新依赖）；12 provider 集成测试 + 单测（workspace 703） | 703 |
| #118 | `8972730` | 审计文档更新：记录 #108–#117、README 状态从 Phase 0 更新为实现阶段、`docs/audit/README.md` 基线 | 703 |
| #119 | `b5832dc` | Tauri 面板原生增强：macOS `WindowEffectsConfig` vibrancy（HUD/Output/TaskBoard；macOS 26+ Liquid Glass / 14-15 material；Draw/Point 保持透明；`visual_effect_view` truthful）、多屏 `panel_monitors` 命令 + `PanelPlacement`/`MonitorGeometry`/`select_monitor`（Draw/Point 填所选屏、HUD/Output/TaskBoard 居中；`open_panel` 可选 monitor 向后兼容；`multi_display`）；22 panel 单测（desktop Tauri 129 tests） | 720 |
| #120 | `d55be6e` | desktop 语音前端：voice DTO/bridge（`voice_status/start/poll/stop/cancel/ptt/speak` + `voice://event`，web preview 不伪造成功）、`useVoice`/`voiceStore`（仅 running 150ms 轮询/防重叠卸载/64 事件有界/回显去重/结构化错误）、Settings›Voice 运行时面板（状态/helper/STT/TTS、Start/Stop/Cancel、PTT、speak、transcripts/events/errors/limitations）；Vitest 27 files/191 tests | 720 |
| #121 | `0ae57e3` | Swift helper 帧级 SecureFieldMask（B-04/SD-27）：`SecureMaskProbe`/`SystemSecureMaskProbe`（`IsSecureEventInputEnabled` + `AXIsProcessTrusted` + 有界聚焦子树，绝不读 AXValue；AX/无权限/边界缺失/预算溢出/web-iframe 不确定性 fail-closed），probe 前置于捕获；像素黑填充先于 encode/hash/OCR，覆盖 frame/hash/screenshot/fullscreen/display_frame/region；扣帧返回 `denied: secure_frame_withheld`；Swift 197→211 tests | 720 |
| #122 | `c29dd3f` | `gd-live::SqliteMemoryStore` 四表 fastbrain SQLite：tasks/files/history_items/history_blobs 精确 schema+迁移、WAL/busy_timeout/符号链接拒绝/0700-0600、任务/文件/历史/blob（8MiB）/purge_scope/clear/gc(7d TTL+256MiB 配额)/stats/checkpoint、启发式密钥脱敏 + `MemoryCipher` envelope/NoopCipher；保留原内存 `MemoryStore`；17 新集成测试（gd-live 62 tests，workspace 720） | 720 |
| #124 | `391705f` | per-client bearer token/allowlist + trust：`gd-mcp::client_tokens`（state_dir/tokens.json & trust.json，原子写/0700-0600/拒符号链接，OS RNG `gd_tok_` 一次性明文、仅存 SHA-256 常量时间校验、热加载、损坏 fail-closed、高风险 denylist、grant/revoke 幂等、`TrustAllowlist` AppAllowlist）；HTTP/MCP `/mcp` 客户端 token 或 master、`token_scope_denied` 403/401、owner `token:<id>:<client>`、非 MCP 控制路由 403、serve 接线；CLI `token create|list|grant|revoke-app|revoke` + `trust allow|revoke|list`（secret 仅 create 打印一次，--json 不含 hash/secret）；gd-mcp/gd-cli 测试（workspace 736） | 736 |
| #125 | `0893f20` | 桌面三语 i18n + 浅色主题 + 无障碍基线：`Locale = en/zhHans/zhHant`（系统语言检测/持久化/Settings 选择器/`document.lang`/字典完整性测试）、`ThemeMode = system/dark/light`（matchMedia/data-theme/colorScheme/Settings 选择器/浅色 token 覆盖/对比度≥4.5:1）、skip link/focus-visible/prefers-reduced-motion/aria labels、主要界面翻译（导航/Home/Settings/Onboarding/Session/Voice/History/TaskBoard/Output/Point/Panel/About）；Vitest 30 files/210 tests；残余见 docs/audit/i18n-theme-a11y.md | 736 |
| #127 | `01a4862` | 语音→会话桥接：`voice_take_turns`（16 条有界/脱敏/归档）+ `voice_dispatch_turns(mode?, apps?, turnIds?)`（默认 dry-run，仅 dry-run/background，拒绝 drive `400 drive_not_supported`，无 turn 409，空/超长 400，每次≤4 条；经 SessionService/ControlPlane/SafetyGate 提交，逐 turn 返回 task/错误，成功移除失败保留重试，不记录 transcript 日志）；Settings›Voice turn 列表/逐条发送/模式选择（无 Drive）/结果与错误提示，en/zh-Hans/zh-Hant 文案；6 新 Tauri 测试 + Vitest 30 files/217 tests（desktop Tauri 135） | 736 |
| #129 | `bd65c1f` | 浏览器控制基础（G-01）：`gd-mcp::browser` 策略（state_dir/browsers.json 0600/0700 原子/拒符号链接、按浏览器开关热加载、损坏全关、App-only 写、mcpBrowserControl 授权/撤销、高风险 denylist、`browser_off`/`mcp_browser_off`）、loopback-only CDP 发现（/json/version + /json/list、拒重定向/超时/1MiB 上限/仅 http(s) page 目标/校验 loopback ws）、最小 JSON-RPC/固定动作 click_text/type/navigate（密码字段拒绝/长度边界/凭据拒绝）、30s lease（单 owner/续期/释放/过期重取）、web-route native fallback、`/browsers` GET+App-only POST、MCP execute_action browser.*、catalog 条目、CLI `goldendive browsers [list|enable|disable|ack|grant-mcp|revoke-mcp-grant]`；6 个新测试套件 | 824 |
| #130 | `fcfab6d` | AX directory/controls（C-02/B-05/SD-19）：helper ops `ax.directory`/`ax.directory.local`/`ax.directory.window`（≤80 行 Finder 行 + `dir_<UUID>`/`dir_local-<UUID>` token 绑定目录指纹/capture、45s TTL、变更 fail-closed）、`open_folder`（token/gesture/route 重验+消费无重放、本地 AX 菜单不激活、Drive 前台复核、未知结果 observe-only）、`ax.query`/`ax.controls`/`ax.controls.table`（≤3 候选/350ms/45s/重查、表格元数据、secure 排除、不读 AXValue）；单次授权卡 registry（麦克风证据+句末+最终转写+意图/目标匹配，仅可信 host 注册，重用/过期/不匹配 fail-closed）；gd-macos-client ops + gd-mcp HelperExecutor/只读 allowlist/契约 fixture；Swift 211→235 tests | 824 |
| #131 | `1708789` | `core.*` 10 工具真实执行（F-04）：`core_tools` 模块（appearance/files list/rename/read_pdf/reminders/shortcuts/numbers/pages/textedit/quicktime/keynote/hand_to_user；`sh`/`sign`/`rename_all`/`find_color` 不暴露）、静态 argv（无 shell、15s/30s 超时、512KiB 输出上限、超限 kill）、路径守卫（Desktop/Documents 相对+home 内绝对、拒 `..`/符号链接逃逸/敏感目录段、64MiB PDF 上限）、每动作 readback、LiveRuntimeBackend execute_action 路由 core.*（插件行为不变）、catalog 元数据；11 新测试文件 | 824 |
| #132 | `48590fa` | Channel/Delegate 基础（G-02/F-02）：`goldendive.channel.v1` 版本化协议 `/channel/attach`（POST/GET SSE + Last-Event-ID 重放/清理）、`/channel/tools`（16 统一工具+reply）、`/channel/call`（校验/handle/超时/有界 202 队列）；内置 claude-code/antigravity（其余按外部 MCP，拒为 channel）；owner/master/local 认证保持、客户端 token 403、Origin 403、非 JSON 415、畸形/版本 fail-closed；状态机（idle 180s/standby 150s/resident `{shift}`15min/stdio 15min/有界队列、可注入时钟）；`ChannelBackend`+`StdioJsonlBackend`（静态 argv 无 shell、超时 kill）、`DelegateRun`/`DelegateDecider`；CLI `goldendive channel claude|antigravity`；8 个 gd-mcp 测试 + gd-cli 测试 | 824 |
| #134 | `cee83f6` | P4 benchmark/KPI harness：`goldendive bench`（`--json/--reps/--warmup/--socket/--token-env/--timeout-ms/--helper-only/--offline/--out`）真实 helper ping/health/ax/frame 延迟（Instant 往返、预热剔除、count/min/median/P50/P95/max+samples；缺失/不安全 socket/鉴权/超时结构化 skipped/unavailable，无测量 exit 3，token 不打印/脱敏）；显式 offline FakeExecutor 模式不混用；`bench kpi --dry-run` 输出 §1 7 组合×≥100 样本/六段延迟/32 E2E/pointer-check 的 pending_owner_device 清单（不伪造数据）；schema `goldendive.bench.v1`；docs/benchmarks 方法学+模板+scripts/bench/run-helper.sh；测试 bench/bench_helper | 856 |
| #135 | `c2fa0f1` | P4 签名更新器 apply/rollback：`manifest_version:1` 严格校验+URL 规则；Ed25519 签名验证（ring 0.17.14 原为传递依赖；`GOLDENDIVE_UPDATE_PUBLIC_KEYS`/state-dir keys.json；可注入 verifier；fail-closed）；6 路并发 Range 下载+单流回退/重试/同源重定向白名单/大小上限/长度+SHA-256 校验；0700/0600 私有 staging + ustar 安全解包（拒符号/硬链接/穿越/绝对路径/重复）；`update apply`（--yes 必需、--dry-run 零写、单调版本/--force、生命周期/交换 hooks 可注入、备份+原子交换+失败恢复+0600 state；真实 bundle codesign/spctl/stapler 静态 argv 静态校验）；`update rollback [--yes]` 恢复上一版本；status/check/plan 保持；测试 RFC8032/篡改/未知 key/Range 并发与回退/重定向/超限/SHA 失败/权限/交换失败恢复/apply→rollback/重放冲突；docs acceptance/inventory/dependencies/NOTICE/user-actions 更新；cargo deny 通过 | 856 |
| #137 | `8bd055c` | 真实 Tauri 桌面 App 本地打包 + 原生 helper sidecar：`scripts/package-desktop.sh`（前端构建 + Tauri `.app` + `Contents/MacOS/goldendive-helper` + Info.plist 麦克风/Apple Events 说明 + ad-hoc 签名 + helper stdio/AF_UNIX smoke）；helper manager 自动解析同目录 sidecar（env/override 优先，单二进制 fallback）；修复 stale Tauri `Cargo.lock`；Tauri Rust 139 tests（新增 3 sidecar resolve 测试），本地构建 56.7 MiB `.app` + 2.3 MiB helper 并启动/签名/socket smoke 通过 | 139 Tauri / 217 Vitest |
| #138 | `7e4a80e` | helper AF_UNIX socket 模式 fail-closed 鉴权：`HelperEntry` 入口在缺失/空 `GOLDENDIVE_HELPER_TOKEN` 时 exit 2 且不 bind；`HelperSocketServer::run()` 直接构造也拒绝并返回 1；stdio 本地开发无 token 模式保留；新增/更新 socket auth/stale/lock/concurrent 测试与 `smoke.py --socket-only` 无 token 拒绝场景；Swift 235 tests；本地 release helper smoke 通过；docs acceptance/README 同步 | 235 Swift tests |
| #139 | `5073514` | 桌面后端持久化首次披露 consent gate：`consent.json`（`StatePaths.state_dir`，schema 1、required disclosureVersion=1、DNS 接收方规范化/通配符与弱主机名拒绝、0600/0700 原子写、symlink/宽松权限/未知字段/过期版本 fail-closed）+ Tauri `consent_status/record/revoke`；`SessionService::submit_task` 与 `voice_start` 未记录/无效/过期返回 403 `consent_required`；`ConsentStep` 挂载读取后端状态、本地有效但后端缺失提供重新记录、本地接收方变更触发后端 revoke、web preview 明确显示 mock notice；7 backend tests（含 voice gate）+ 3 consentBridge tests + mismatch helper；146 Tauri Rust / 220 Vitest | 146 Tauri / 220 Vitest |
| #140 | `3826c42` | CI 工程加固：workflow 级 `concurrency`（同 workflow/ref 自动取消旧 run）+ 各 job `timeout-minutes`（15–30min）；workspace/Tauri cargo 命令 `--locked` + Tauri lockfile `cargo metadata --locked` 校验；`security-supply-chain` 钉住 `cargo-audit@0.23.0`/`cargo-deny@0.22.3`，新增 Tauri lockfile（474 crates）`cargo audit --file` 与 `cargo deny --manifest-path`；frontend `npm audit --omit=dev --audit-level=high` + npm cache；修复 updater 测试服务器 accept 轮询导致的 CI flake（改为阻塞 accept + stop wake）；本地 `cargo test --workspace --all-targets --locked`、update_apply 10x、Tauri clippy/test locked 通过 | workspace 856 / Tauri 146 / Vitest 220 |
| #141 | `100b49a` | 多屏面板选择 UI：`panelWindows.ts` 新增 `PanelMonitor`/`PanelPoint`/`panelMonitorLabel`（name/primary/geometry/scale 展示）；bridge 新增 `panel_monitors` 命令 + `openPanel(kind, monitor?)` 参数映射；`NativePanelsPanel` 在 Tauri 运行时加载消毒后的显示器列表、提供主屏/自动+每屏选项并透传 monitor；web preview 明确 unavailable；i18n en/zh-Hans/zh-Hant；新增 bridge/panelWindows 2 测试；Vitest 222 tests | 222 Vitest / 146 Tauri |
| #142 | `a0683ef` | 二级面板 live 内容：新增 `PanelLiveBody`；HUD 面板显示实时 `SessionTaskDetail` + `SessionApprovalCard` + `SessionLiveSteps`；TaskBoard 面板显示 `LiveTaskBoardPanel` + live steps；Output 面板显示 `OutputCardLive` + 持久化 output 设置；Draw/Point 保持明确占位与既有 limitations；新增 SSR panel live 测试；Vitest 223 tests | 223 Vitest / 146 Tauri |
| #143 | `f301e30` | Tauri WebView 安全 CSP：`tauri.conf.json` 生产 CSP（`default-src 'self'`、`script-src 'self'`、`object-src/frame-src/base-uri/form-action 'none'`、`connect-src ipc: http://ipc.localhost`、img 仅 self/asset/data/blob；无 remote/unsafe-eval）+ devCsp 仅回环 Vite/WS；`index.html` 内联脚本移除，error handler 移入 `main.tsx`；新增 `tauriSecurity.test.ts`（CSP 与无 inline script 回归）；本地 Tauri build + package-desktop debug 构建/helper smoke 通过；Vitest 32 files / 225 tests | 225 Vitest / 146 Tauri |
| #144 | `709056d` | 桌面 Browser 控制设置面板：Tauri 新增 `browser_settings` 服务/命令（get/set/ack/mcp_grant）复用共享 `gd-mcp::browser::BrowserPolicy`（`state_dir/browsers.json`，App 源写入，corrupt/fail-closed 视图，invalid_browser/browser_config_corrupt 映射）；前端 `BrowserSettingsPanel` 接 Settings 第 12 段：6 浏览器开关、first-use advisory ack、`mcpBrowserControl` grant/revoke、fail-closed/结构化错误/竞态防护/unmount guard，web preview 明确 mock；bridge 保留结构化错误码；Vitest 33 files / 228 tests；Tauri Rust 150 tests（新增 4 browser_settings 测试）；审阅子 agent 发现的 ack 禁用/错误码/初始 mock 态/文档矛盾均修复 | 228 Vitest / 150 Tauri |
| #145 | `313404d` | 桌面 Memory 设置面板：Tauri 新增 `memory_settings` 服务/命令（get/gc/clear）接 `gd_live::SqliteMemoryStore`（`state_dir/fastbrain-memory.sqlite`，四表 stats/TTL+256MiB 配额、显式 GC、`confirm=true` 清空、缺失 DB 只读不创建、symlink fail-closed、结构化错误）；前端 `MemorySettingsPanel` 接 Settings 第 13 段（统计表/GC/二次确认清空/竞态+unmount guard，web preview mock）；新增 4 Tauri + 3 Vitest 测试；合并 #144 冲突时同时保留 browser+memory 面板/命令；Vitest 231 / Tauri 154 | 231 Vitest / 154 Tauri |
| #146 | `0a1c494` | 桌面 History/Traces 设置面板：Tauri 新增 `traces_settings_get`（只读 `state_dir/traces/traces*.jsonl`，文件大小/active 尾部 ≤256KiB、≤100 条经 gd-trace 脱敏事件，symlink dir/file fail-closed，不导出/不清空；新增 gd-trace path dependency）；前端 `TraceSettingsPanel` 接 Settings 第 14 段（文件大小/事件列表/limit 20-50-100/刷新/竞态+unmount guard，web preview mock）；新增 4 Tauri + 2 Vitest 测试；Vitest 233 / Tauri 158 | 233 Vitest / 158 Tauri |
| #147 | `42b3990` | 桌面 Service/Support 设置面板：新增 `ServiceSupportPanels.tsx`；`ServicePanel` 渲染真实 Tauri 后端快照（version/build、helper/relay/session/permissions 探测、已注册 Tauri 命令数、显式刷新），`SupportPanel` 展示同一快照 + consent/session 门槛 + 仅本地复制脱敏诊断摘要（不含 keys/tokens/transcripts/prompts，无上传/遥测/文件导出）；Settings 接入 service/support 段与 en/zh-Hans/zh-Hant i18n；新增 2 个 SSR Vitest 测试；README/acceptance 更新；合并 #146 trace 面板；Vitest 36 files / 235 tests、Tauri 158 tests | 235 Vitest / 158 Tauri |
| #148 | `a804eb4` | 桌面 Connected Agents 设置面板：Tauri 新增只读 `connected_agents_get`（冻结上游 OpenSkydive 12 客户端预设：id/顺序/别名/配置路径/命令/复制 prompt 与 snippet，服务器标签与 `?client=<id>` 回环 URL 指向 goldendive，`verifiedUpstream` 仅上游指南溯源，Cursor 不在冻结 12 中；固定回环 `127.0.0.1:18790/health` 探测 750ms/64KiB 上限，structured ok/unreachable/timeout/malformed/http_error/unauthorized，不读发凭据；不编辑客户端配置/桌面不托管 `/mcp`/客户端使用日志未接故不显示 Connected）；前端 `ConnectedAgentsPanel` 接 Settings（预设筛选、复制端点/prompt/snippet、上游验证 provenance、服务探测刷新、显式未跟踪活动、竞态+unmount guard、web preview 明确 mock）；新增 7 Tauri + 3 Vitest 测试；Vitest 37 files / 238 tests、Tauri 165 tests | 238 Vitest / 165 Tauri |
| #149 | `d79a197` | 桌面 Skills 设置面板：Tauri 新增只读 `skills_settings_get/read`（`config_dir/playbooks` 本地+`synced` Markdown 解析 frontmatter name/description/triggers、8000 字符截断、synced 被本地同名覆盖标记 overridden、符号链接/超大/非 UTF-8/格式错误显式列出；`config_dir/plugins` 经 gd-plugin 安全扫描返回有效 manifest 与无效条目错误码；gd-discovery 目录摘要；缺失目录只读不创建、不 sync/import/edit、不执行插件、不伪造内置技能；新增 gd-discovery/gd-plugin desktop path deps）；前端 `SkillsSettingsPanel` 接 Settings（技能列表/覆盖标记/触发词/按需读取正文/插件 manifest 与错误/目录摘要/竞态+unmount guard，web preview 明确 mock）；新增 8 Tauri + 3 Vitest 测试；Vitest 37 files / 238 tests、Tauri 166 tests | 238 Vitest / 166 Tauri |
| #150 | `056b8f3` | 控制面 Providers 路由：共享 `gd-config::provider_service::ProviderConfigService`（从 desktop provider_config 抽取，保留 desktop 包装/测试；校验/拒密/原子 0600/symlink-safe/显式 config path）；`ControlPlane` 新增可变 provider snapshot（Arc<Mutex>，GET `/providers` 增 selected_provider/writable/state/error/config_path，仍不返回 api_key_env 名或 key 值）与 `POST /providers/set|use|remove|test`：写路由按 config 路径持久化+刷新，损坏配置 fail-closed `config_invalid`，严格 JSON/大小/未知字段校验，移除默认清空；`/providers/test` 真实 `gd-model::ProviderClient`（max_tokens=1、10s/5s 超时、egress provider/host + 测试 loopback flag），缺 key/provider 503，上游/egress 502 且 redact secret；CLI serve 接入 config path；新增 gd-mcp 4 例 + gd-cli loopback 1 例；workspace 861 tests | 861 workspace |
| #151 | `a51ee66` | 控制面 Memory 路由：共享 `gd-live::memory::MemorySettingsService`（从 desktop memory_settings 抽取；desktop 保持薄封装/4 tests）；`GET /agent/memory`（view stats/path/TTL/quota，缺失 DB 只读不创建）+ `POST /agent/memory/gc`（`{}` GC 报告）/`clear`（`{"confirm":true}`，缺确认 400 `confirmation_required`，symlink DB 400 `insecure_memory_db`，未知字段/类型 400）；未接线 503 `memory_service_unavailable`，错方法 405；CLI serve 接入 `state_dir/fastbrain-memory.sqlite`；gd-mcp 3 例 + gd-cli loopback 1 例；Tauri lock 更新 | 865 workspace |

当前 `cargo test --workspace --all-targets`：**865 passed, 0 failed**（2026-12-26 复核；另有 native/macos-helper Swift **235 tests**、`apps/desktop` Vitest **241 tests** + Tauri Rust **173 tests**、`native/macos-input-relay` C/CLI/mock-bridge/active worker 测试、VHID `scripts/tests/test_vhid.py` 与 `test_vhid_bridge.py` 本地通过）；CI 含 macOS-intel/Ubuntu/Windows、Swift helper + package-local smoke、native-vhid-bridge、native-input-relay、desktop-shell、desktop-tauri（Tauri Rust fmt/clippy/tests）与 security-supply-chain job。CI 配置见 `.github/workflows/ci.yml`（三平台均跑 `cargo test --workspace --all-targets`；macOS 额外 fmt/clippy；desktop-tauri 跑 `apps/desktop/src-tauri`）。

## 尚未完成（1.0 仍需继续）

- SafetyGate 已合入 110 例 StarDive 对等 fixture 并通过独立复核；残余：上游 exotic 引号/heredoc/glob、部分 Windows 启动/prose 边界、完整 NFKC/`_RISKY_WORDS` 词形、fixture 生成脚本未入库。
- P3 已落：core.* 10 工具执行（#131）、AX directory/controls/auth-card（#130）、browser policy/CDP/lease/CLI（#129）、Channel/Delegate 基础（#132）；残余：真实 Apple Events/TCC/Finder/Chrome/CDP/Claude-Antigravity 进程实机验证、UI 面板、更多动作与自动发现、channel serve 后端接线与完整 delegate loop/verdict、X-13 无障碍真机审计、KPI/benchmark/32 项 E2E、macOS 14/15/26 矩阵、签名/公证/更新器与发布门禁。
- LineParser 已按 StarDive@4ac750f3 80 例 fixture 对拍，但仍非全部上游正则/边界（见 PR #40 偏差记录）；ActionResult 已移植并与 rust-anything 试点并行保留。
- gd-core Engine：多步执行/typed targets/坐标转换/capture 新鲜度/until+wait/retry/timeout/cancel/drive consent/SafetyGate/secret/egress/事件、PlanGroup `act_together`、持久化 Desk/Live queue、OpenSkydive DSL→IR/5 态回执与结构错误、单步 `timeout_ms` dispatch 竞态与 `step_timeout` 回执已落（#88/#110）；残余：stale capture fail-closed 不自动刷新、部分 OpenSkydive 高级步骤显式拒绝、真实 Keychain/OS AX 查询与 queue 跨进程 HostProbe 回收待接。
- 协议契约：#98 已落无依赖 Draft202012 校验器（未知关键字显式失败）、kind4/media 编码/连续性/SHA-256、35 事件/模式/能力/边界 fixture，以及 gd-protocol/gd-core/gd-mcp/gd-platform/gd-macos-client 共享契约测试；残余：Swift helper/desktop Tauri 桥为 fixture 形状覆盖而非进程级 E2E，未来 Windows/Linux client 契约与真实跨端 E2E 待补。
- gd-model：真实 BYOK HTTP/SSE provider 客户端已落（OpenAI-compatible/Qwen DashScope/Anthropic/Gemini 流式+非流式；egress/HTTPS/secret/超时/取消/重试/SSE 有界；82 tests）；gd-vision 真实视觉 provider（OpenAI-compatible/Anthropic + fallback 链，非流式）已落（#117）；残余：实时 WebSocket 协议（Qwen Direct/Seed/Gemini Live/OpenAI Realtime 真实连接/字段验证）、多模态内容、thinking/reasoning 全映射、fallback chain/relay、视觉 SSE 流式早停/批量多目标编排、真实 key 冒烟（X-27）待 owner。
- gd-agent：真实 ModelPlanner（gd-model 流式/非流式）、thread/projection/merge/steer/abort/continue、planner 超时/重试、gd-core Engine/SafetyGate/approval/consent/5 态回执与 stale-capture feedback 已落（#95，40 tests）；残余：无真实 BYOK 冒烟/模型质量评估、structured tools 仅核心集（draw/element-index/hold-release/task/secret-fill 走 line DSL）、conversation events 含对话内容需上层脱敏、merge_thread 显式非自动。
- 实时语音：gd-live WS JSON 适配/重连/barge-in/tool + gd-stt 流式 VAD/segment/ASR/TTS/gating/registry/VoiceBridge（#92）；macOS AVFoundation 采集/播放 + AVSpeechSynthesizer + audio/tts ops（#99）；Rust `HelperAudioCapture`/`HelperTts`/`HelperSpeechBridge`/`HelperAudioPlayback` + `VoiceRunner` 接 helper（#103）；`gd_stt::OpenAiCompatibleStt` 真实云端 STT（#114）；desktop 语音后端垂直切片（#116）+ 前端 Settings›Voice 运行时面板（#120）；残余：真实麦克风/扬声器硬件/TCC/AVFoundation 真机验证、AEC/回声消除/设备选择/异步事件流、真实 provider 字段/Seed binary fixture/真实 key 冒烟、本地 ASR/TTS 模型推理（SenseVoice/Qwen3-ASR/Whisper/SFSpeech）、多模态 video/ROI/TileDiff、ToolCall→executor、真实 wake-word 模型、agent turn 派发/CLI 接线、实时/Skydive 运行时接线。
- gd-mcp：JSON-RPC/stdio/Streamable HTTP/SSE/session/DELETE/CoreToolHandler 已落（#80）；live runtime（#91）：`SocketHelperCall` 真实 AF_UNIX JSONL 传输、`HelperExecutor` 映射 frame/hash/ax/click/drag/scroll/type/key/act/quit/reset 并拒绝禁用 op、`LiveRuntimeBackend` 接 gd-core Engine/SafetyGate/approval/consent、A-05 `/agent/task`+approve+`/providers`+`/guides`、未实现路由显式 501（84 gd-mcp tests）；残余：内置自然语言 TaskPlanner 未接（需调用方注入）、approval_seconds 超时由 runtime 执行、`point`/`decide`/`execute_action`/`stop`/`/agent/task/stop` 未接、TLS 不支持、POST SSE/compact/cancel notification、gd-cli mcp/serve 未接线。
- 插件/发现：`plugins/jianying` 真实安全 JSON draft 子集操作 + `plugins/excel` 真实 CSV/TSV + **真实 `.xlsx` 读写（#106：calamine 0.41/rust_xlsxwriter 0.107、ZIP 容器预检、bounds、公式字面不执行、dry-run+confirm；MSRV 1.89）**；SafeRoot/SafeFs/PluginRuntime/CompositeExecutor；gd-discovery catalog v2/guide 搜索；gd-mcp 插件 discovery/guide/execute 路由与错误映射；残余：公式计算/写入 API、样式/合并/图片/图表/透视表/宏/日期写入/加密/legacy xls/xlsb/ods/ZIP64、gd-cli 自动加载插件目录/绑定 project root、剪映专有 draft 兼容/二进制资产、插件沙箱边界。
- gd-ref 剩余 socket/`--socket`、`deadline_ms` 超时执行、协议事件流、ref/recorded 后端与真实上游参考适配器。
- CLI：status/doctor/traces/logs/models/queue/serve/mcp/run/stop/update/help/version + 稳定退出码已落（#96，53 tests）；serve 接 loopback McpHttpServer/ControlPlane/session/SSE/helper runtime；gd-mcp 增 `/agent/task/stop` `/shutdown`；残余：自然语言 run 503 planner_unavailable（未接 LLM planner）、update apply 不可用、queue abort 跨进程不通知 CancelToken、logs 无 --follow、未实现 replay/bench/speech-model/notes/restart/trust/token/channel、部分控制面 501。
- rust-anything ≥3 crate gate/CI contract（当前仅 action-result 试点）。
- 依赖审批/许可审计与 `cargo audit`/`cargo deny` CI 门禁（详见 `docs/audit/user-actions.md`）。
- gd-desktop / `apps/desktop`：正式 Tauri 2+React 19+Glisse 壳（#87）+真实 helper/relay 探测（#90）+真实二级窗口（#94）+真实会话垂直切片（#100）+helper 生命周期/BYOK provider 设置 UI（#104）+会话流式事件/UI（#109/#113）+SQLite TaskStore 持久化（#115）+云端 STT（#114）+语音后端/前端垂直切片（#116/#120）+macOS 面板 vibrancy/多屏选择（#119）；残余：Tauri App 本地打包已由 `scripts/package-desktop.sh` 内嵌 `goldendive-helper` sidecar（#137，独立 ad-hoc sidecar 的 TCC 归属仍需真机验证；`GOLDENDIVE_HELPER_BIN` 保留为 dev/override）、Keychain 录入、agent turn 派发/本地 ASR/实时语音、stop 不中断 helper sleep、后台审批过期定时器、prose ModelPlanner 一次性未真实网络、approve=acts 仅记录、helper start/stop/relay arm/frame 未接；NSPanel nonactivating、screenSaver/screenSaverMinusOne 精确 level、fullScreenAuxiliary/stationary、所有屏幕同时 overlay 窗、sharingType runtime probe、CGEventTap、pill/card hit rect、live HUD/ink/point/任务流、i18n/light theme/图标/签名。
- native/macos-helper：C-01 ops 全部实现 + `open` op（#112）+ SecureFieldMask 帧级 fail-closed 遮罩（#121）+ AF_UNIX socket 服务端（`--socket/--serve-socket`，0600/0700、同 UID `getpeereid`、flock 单实例、严格 stale/symlink 校验、信号清理、默认 `~/.local/state/goldendive/native.sock`；`Goldendive --helper --socket` 透传；211 Swift tests+smoke；Rust UnixTransport 往返测试）；残余：`frame.stream` unsupported、`route:"skylight"` unsupported、AXSheet focus guard、AX directory/controls、共享 token 无独立 HMAC、大 capture 回复受 Rust 1MiB 行上限、无自动重连、SecureFieldMask 背景窗口 best-effort/旋转镜像坐标边界。
- P0 真机 Spike 1：P1–P4/P6 真机完成（见 #78 记录）；**2026-12-25 17:12 重启后验证通过**：扩展 `[activated enabled]`，`driver_activated=1 driver_connected=1 kbd_ready=1 pointing_ready=1`，bridge/helper TCC `accessibility:true screenRecording:true`；live matrix（`--execute --spawn-target --activate-target --allow-global --allow-skylight`）：T1 HID/Session/Annotated 可见、T2 前台/后台 PostToPid 键鼠可见、T3 SkyLight 键鼠/scroll 可见、T5 SystemDefined HID/Session/Annotated/PostToPid 可见、SLPS `degraded.slps`；VHID 注入实测：keyboard/tap 三处可见 `f41=0,f87=vhid_kbd_dev_id,f45=1`，pointing 三处可见（Annotated 观察 f51/f91/f92=125，需核对 shape 分类器对鼠标字段解释）。`native/macos-input-relay` probe（#75）+ active worker（#81）已合入；残余：active worker 已内嵌为 `Goldendive --relay-worker`（#83），但 live relay 仍默认关闭/无 app UI opt-in、未接高风险确认与锁屏/TCC 撤销 hook；`/Applications/Goldendive.app` 重建后已重新授权四项 TCC 并验证 helper `true/true` 与 relay worker `bridge_ready=true listen/post/screen/ax=1`；worker live control `status/disarm/resume/reset/quit` 实测通过；P5 物理基线仍未完成：12s 采集到的 1727 个事件来自 `UURemoteServer`（f41=714,f87=0），均为 non-whitelisted passthrough（验证了非白名单远端合成不被接管），不是本地物理 HID 基线；需本地物理键鼠/媒体键/200Hz 采样与 T8 独立 Karabiner 保留场景。
- 打包：单二进制主 App + `--helper` 模式已落（#74）；P4 已验证重授权后四项 TCC 仅 Goldendive 一行、LaunchServices 启动 helper true/true；发布签名/公证（Developer ID）待决定；Tauri App 本地 ad-hoc 打包已内嵌 `goldendive-helper` sidecar（#137），sidecar 与主 App 为同 bundle 内独立签名身份，真机 TCC 重授权/归属仍待验证。
- P4 无 owner 基础设施已落：benchmark/KPI harness（#134，真实 helper 延迟实测 + offline 模式 + KPI dry-run 清单）、签名更新器 apply/rollback（#135，Ed25519 校验/并发 Range/原子交换/回滚）；残余（owner 支持）：真实 BYOK key 冒烟、Developer ID 证书/公证、更新源域名/托管/Ed25519 发布密钥/信任公钥分发、macOS 14/15/26 真机 KPI 采样与 pointer-check/32 项反检测 E2E、分支保护、自动检查 UI/Finder 回退与可选 helper/service 停启默认非 no-op hook。
- 安全/鉴权：per-client token/trust 已落（#124），SecureFieldMask 已落（#121）；残余：trust 未默认作为执行闸、无 token/trust 设置 UI、stdio per-client token、AX directory/controls、chatguard/自动暂停、Keychain 适配。
- 真实验收 KPI（95%/P50/P95/反检测 E2E）、发布、基准。
- 真实 BYOK/真机/权限类验证清单见 `docs/audit/user-actions.md`。

> 记录规则：未合并的不写入"已完成"；每项以 PR 合并 + CI 绿 + 测试通过为准。
