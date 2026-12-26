# goldendive 1.0 验收标准（Acceptance）

> 状态：**v1.0-scope-3** · 配套 [scope.md](scope.md) 与 [feature-inventory.md](feature-inventory.md)。
> 状态为 Core / Core（新写）/ Core（工程）/ Core（内部*）/ BYOK / Plugin 的每条 inventory 必须能在本文找到对应验证门禁（逐条映射见 §4）。

## 1. 发布 KPI（硬门槛）

| 指标 | 目标 | 样本/口径 |
|---|---|---|
| 明确目标成功率 | **≥ 95%** | 真机、签名测试客户端、隔离目录、至少 100 次真实任务；按七组合分层；离线/模拟/真机分开报告 |
| 明确指令首击延迟 P50 | **≤ 1.0 s** | 从用户说完/发出指令到首个输入事件；真机 |
| 明确指令首击延迟 P95 | **≤ 2.0 s** | 同上 |
| 歧义误操作 | **0** | 歧义/不该执行的指令不得产生任何 MUTATING 命令 |
| 重复派发 | **0** | 同一指令不得重复执行 |
| 反检测 E2E | **32/32 通过** | f42 泄漏=0；卡键=0；硬件事件放行≥60；孤儿按下不粘 |
| 安全测试 | 全部通过 | 零高危绕过；密码字段零输入；确认超时零误执行 |
| 基准回归 | 不劣于基线 | 工具通过率、中位耗时、token、指针移动、前台变化、残留进程；回归偏差 ≤10% |

**分层口径（SD-34 / I-04）**：
- 7 组合 = 整屏/私密 × guide/dry-run/background/drive；每个组合 **≥100 有效样本**。
- guide / dry-run：**零派发**（不产生任何输入）。
- 六段延迟：语音结束→final→首指令→首输入等六段分别报告 P50/P95。
- 性能预算（I-03）：helper ping/health P50≤50ms、P95≤150ms；ax/frame P50≤300ms、P95≤800ms（warm）；冷启动到 HUD ready ≤3s；idle RSS ≤300MB；overlay ≥30fps；pointer-check median/p95 与 vhid-off 差值（≥100 样本/模式）。
- 若某指标未达成，对应能力不算 1.0 完成；不得用上游旧数字代替 goldendive 实测。
- 基准工具：`goldendive bench`（helper 延迟/离线模拟分开标记）与 `goldendive bench kpi --dry-run`（§1 检查单，`status: pending_owner_device`，不产生伪造结果）；方法学、跳过规则与结果模板见 `docs/benchmarks/README.md` 与 `docs/benchmarks/results/TEMPLATE.json`。真机 KPI/pointer-check/32 E2E 仍需 owner 设备采样并回填 `docs/benchmarks/results/`。

## 2. 功能验收矩阵

### 2.1 协议 / 接口（A-01..A-07；SD-01/02/21/22；OS-01/08/27/41/42；X-02/19）
- 协议 schema 校验：`goldendive.protocol.v1` 全部 35 事件/21 基线能力位（含 ax.directory/ax.directory.local/ax.query；+macOS 可选 ax.controls、ax.controls.confirm → 23）/4 模式/媒体头通过 Draft202012；kind 4 分片：每分片 1–8192B、body≤4MiB、offset0 32B SHA-256、同图像同 seq、`>IIIBI`+`>H`+FrameMeta≤2048B+掩码 JPEG，含分片重组测试。
- 四端契约测试：Rust core、协议 crate、macOS 原生客户端、未来 Windows/Linux client 对同一组 schema 例子结果一致（当前仅 `gd-protocol` 单 crate 的 schema 示例解/重编码测试；四端仍待补）。
- 鉴权测试：owner HMAC 双向证明（含 session/token fallback）、MCP Bearer 常量时间、per-client token allowlist、loopback 拒绝外部地址、失败 401/403。
  - 已实现 per-client token + app allowlist + host trust（A-03/OS-02，CLI A-06）：`gd-mcp::client_tokens`（`state_dir/tokens.json`、`trust.json`，0600/0700、拒绝 symlink、原子写、SHA-256 存 hash、常量时间校验、每次请求热加载、缺失=空/损坏=symlink/JSON/版本无效时 fail-closed 拒绝全部 per-client token）；`/mcp` 接受有效 per-client token（`initialize`/`tools/list` 通过，`observe`/`act`/`act_together`/`execute_action` 在 dispatch 前按 `allowedApps` 拦截，拒绝对 `run_task` 等不可定界调用；稳定错误 `token_scope_denied` + `app/resolved_app/token_id/owner`）；非 `/mcp` 控制路由 403 `token_scope_denied`（`/health` 仍公开）；owner fallback `token:<id>:<client>`；master bearer 行为不变；CLI `token create|list|grant|revoke-app|revoke` 与 `trust allow|revoke|list`（secret 仅 create 输出一次，list/`--json` 不含 secret/hash）；测试 `crates/gd-mcp/tests/client_tokens_{store,http}.rs`、`crates/gd-cli/tests/{token_trust,token_serve}.rs`。残余：UI 未暴露；`trust` 已提供 `TrustStore`/`TrustAllowlist(AppAllowlist)` 挂点但默认 `serve` 未作为硬闸启用（避免破坏无审批流时的现有执行路径）；`.app`/display name→bundle id 解析未实现（按规范 app id 忽略大小写匹配）；stdio 尚未接 per-client token。
- **egress 白名单测试（SD-45/X-26）**：MCP caller 仅用户配置或 allowed 列表；loopback 例外；CWD TOML 不可信；未授权即拒绝且不回退。
- 统一 MCP 工具契约：16 工具参数/返回/错误；HTTP 与 stdio 一致（已实现 JSON-RPC dispatcher、JSONL stdio、loopback Streamable HTTP + Mcp-Session-Id/DELETE、GET SSE/Last-Event-ID/keep-alive、chunked/keep-alive、Bearer/Origin/限流/health/status、CoreToolHandler+HelperBackend 路由与结构化错误；残余：live RuntimeBackend/helper socket transport、TLS/非 loopback 明确拒绝、完整 A-05 控制面、POST SSE/compact/cancel notification、gd-cli 接线）；`act_together` 2–5 计划/命名 cursor。
  - **Providers 控制面（OS-42）**：共享 `gd-config::provider_service::ProviderConfigService`（gd-config 校验、拒绝原始/嵌入密钥、原子 0600 写入、symlink-safe 目录、缺失/损坏 fail-closed）+ `POST /providers/set|use|remove|test`：set/use/remove 在 CLI `serve` 配置路径持久化并刷新内存 `/providers`（新增 `selected_provider`/`writable`/`state`/`error`/`config_path`，不返回 `api_key_env` 名或 key 值；set 支持 snake/camelCase 字段别名与 `select`；remove 清默认）；损坏配置写路由 400 `config_invalid`；`/providers/test` 走真实 `gd-model::ProviderClient`（`max_tokens=1`、10s/5s 超时、egress provider/host 允许 + 测试专用 loopback flag），loopback mock 成功与错误路径；缺配置/缺 key 503 `provider_not_configured`/`provider_key_missing`，上游/egress 502 `provider_test_failed`（输出 redact secret）；`/providers` GET 仍只读，其它方法 405；测试 `crates/gd-mcp/tests/provider_control_plane.rs` 4 例 + `crates/gd-cli/tests/control_plane_http.rs` loopback 1 例。残余：Relay/fallback 触发码、冷却 60s、provider model 列表、真实远程 BYOK key 冒烟待 owner；`/agent`、`/point`、`/voice` 等其余控制面路由仍 501。
  - **Memory 控制面（`/agent/memory*`）**：共享 `gd-live::memory::MemorySettingsService`（从 desktop memory_settings 抽取，desktop 保持薄封装/测试；stats/GC/确认 clear、缺失 DB 只读不创建、symlink DB fail-closed）+ `GET /agent/memory`（返回 `MemorySettingsView`：state/path/tables/totalRows/totalBytes/ttlDays/maxBytes）、`POST /agent/memory/gc`（`{}`，返回 GC 报告与刷新 view）、`POST /agent/memory/clear`（必须 `{"confirm":true}`，否则 400 `confirmation_required`；未知字段/类型错误 400 `invalid_args`）；未接线 503 `memory_service_unavailable`；symlink DB 写入 400 `insecure_memory_db`；错误方法 405；CLI `serve` 接入 `state_dir/fastbrain-memory.sqlite`；新增 `crates/gd-mcp/tests/memory_control_plane.rs` 3 例 + `crates/gd-cli/tests/control_plane_http.rs` loopback 1 例。残余：跨子系统 voice-history revoke、真实数据迁移/加密 Keychain 仍待；`/agent` 其余子路由、`/point`、`/voice` 仍 501。
  - **Agent events SSE（`GET /agent/events`）**：`ControlPlane` 内置有界内存事件日志（保留 100 条、单调 seq、最多 16 个订阅者）发布 `task.started` / `task.approved` / `task.stopped`（仅任务快照，不含提示词/key/原始工具参数）；`GET /agent/events[?run_id=...]` 需 `Accept: text/event-stream`（否则 406 `sse_required`），支持 `Last-Event-ID` 有界重放与 `run_id` 过滤（严格 query 校验/percent-decode、未知字段 400），`/agent/events` 带 Origin 403、非 GET 405 `Allow: GET`，沿用控制面 auth/rate-limit/per-client token 403；SSE chunked keep-alive 复用既有 stream；测试 `crates/gd-mcp/src/agent_events.rs` 4 unit + `crates/gd-mcp/tests/agent_events_http.rs` 2 loopback。残余：事件日志仅进程内、不持久化；`/agent` 其余子路由、`/point`、`/voice` 仍 501。
  - **Voice TTS 控制面（`/agent/voice`、`/agent/voice/preview`）**：`VoiceTtsBackend` 边界 + helper 实现 `SocketVoiceTtsBackend`（owner-only helper Unix socket，`tts.voices`/`tts.speak`，token 仅放 helper auth 字段不记录/不返回）；`GET /agent/voice[?language=&limit=1..200]` 返回 `{backend:"helper",voices:[{id,name,language,quality}],count,total,limit}`；`POST /agent/voice/preview {"text","voice"?}` 返回 `{ok,audio_end_id,utterance_id,speech_fallback,chars}` 且不回显文本/voice/token；未接线 503 `helper_unavailable`，TTS 错误映射 400/403/409/413/502/503（helper_permission/helper_auth_failed/helper_timeout/helper_unavailable/tts_denied/voice_busy/helper_error 等）；错误方法 405；CLI `serve` 自动接 helper socket；新增 gd-mcp 3 例 + gd-cli fake-helper loopback 1 例。残余：真实 AVSpeech 听感/设备/TCC 真机验证、`/agent/voice/stop`、`/voice/stream?fallback` 与本地 TTS 模型仍待补。
- HTTP 控制面：`/health`、`/agent`（含 SSE Last-Event-ID 重放）、`/channel`、`/point`、`/voice`、`/providers`、`/browsers`、`/guides`、`/shutdown`；`/agent/task` 全链路（apps 1–8、409、503、工具限制、max_turns 1–40/默认 20、max_seconds 10–900/默认 300、approve、approval_seconds、挂起/审批/恢复、无记忆、状态/30 步）。
  - **Channel 控制面（A-05/OS-24/OS-27/G-02/F-02，foundation）**：`gd-mcp::channel` 已落版本化 `goldendive.channel.v1` JSON/SSE 契约与路由：`POST /channel/attach`（返回 channel_id + 一次性 opaque `handle` + 状态/backend 模式）、`GET /channel/attach?version=...&type=...`（SSE `attached`/`task`/`steer`/`call`/`standby`/`resident`/`detached` 事件，`Last-Event-ID` 回放，断流清理）、`GET /channel/tools`（统一 16 工具目录 + `reply`，不复制第二份工具目录）、`POST /channel/call`（工具名校验、参数上限、`channel_id`+`handle` 校验、后端同步调用或 202 入有界 pending 队列、未知/错 handle/超时/后端错误/结果过大结构化错误）。鉴权沿用控制面（owner/master/loopback；per-client token 403 `token_scope_denied`），`/channel` 拒绝任何 `Origin`（403 `origin_not_allowed`）与非 JSON POST（415）；版本缺失/不匹配、未知 channel type（仅 `claude-code`/`antigravity`；OpenCode/Codex 仅外部 MCP 客户端）、未知工具、畸形/超限 JSON 全部 fail-closed。状态机：attach/detach、standby 150s、resident 仅 `{shift}` 后 15min 且仅方向+量（中英文方向/秒/帧解析）、idle 180s 自动 detach、stdio 15min 上限、可注入时钟；`ChannelBackend` trait + 绑定测试 fake；`StdioJsonlBackend` 直接 exec 配置 argv（不经 shell）、有界 stdout/line、超时/退出 kill 子进程、错误脱敏；`DelegateRun` idle/stdio/standby/verdict/stop/error 与 `DelegateDecider`（仅 claude-code/antigravity 内建 decider 选择，不虚称 OpenCode/Codex）；CLI `goldendive channel claude|antigravity [--url/--token/--token-env/--model/--bridge-id/--timeout-ms/--json]` 调 `/channel/attach`（401/403 exit 5，不可达/501 exit 3，参数 exit 2）；测试 `crates/gd-mcp/tests/channel_{hub,backend_calls,lifecycle,delegate,http,http_auth,sse_http,stdio}.rs`、`crates/gd-cli/tests/channel_cli.rs`。残余（诚实声明）：CI 未启动真实 Claude Code/Antigravity CLI 进程（stdio 适配器用 fake shell 进程验证 framing/timeout/kill）；`serve` 未接真实工具执行 backend，`/channel/call` 默认进入有界队列由后续 delegate worker 消费；完整 delegate loop/DelegateOutcome.verdict 尚未接入 `/agent/task`/planner/`/agent` SSE；resident 仅方向+量，未包含上一任务词放行/线程会话语义；standby 的“未读推送/取消”与工具调用内嵌语义待补；`--json` attach 的 handle 仅返回给调用方，未接桌面 UI；无 `goldendive claude|antigravity` 顶层别名（按 A-06 使用 `channel` 子命令）。
- Relay/自定义 API（OS-42）：providers.list/set/test/use/remove、格式 auto、base URL 归一、test max_tokens=1、列模型、fallback 触发码、冷却 60s、key 0600/Keychain 脱敏。
- CLI 子命令冒烟；URL scheme 路由；启动参数（实有 + goldendive 内部 e2e 参数）。

### 2.2 安全（B-01..B-06；SD-04/05/27/41/45；SKY-23/25；X-01/04/25/26）
- SafetyGate 四层逐层单测：硬拒绝、确认组合、decider（正常/超时/异常/畸形/无 score）、floor、Cancel/No 例外；多语支付/删除。
- fast-path 测试（允许/拒绝条件）、fast-path 撤回（held 键/鼠标）、`ordered_verdict` 顺序复检、`typed_line` 整行检查、unknown 不重放、重复动作跳过、stuck 3 次、done/拒绝余行。
- 确认协议：60s 默认超时=拒绝（UI 可配 1–10s、悬停暂停；/agent/task approval_seconds 5–900 默认 300）、`withdrawn`、`confirmations=false` 特例、owner 直接任务特例、只读意图 `readonly_mode` 硬拒绝 `blocked_readonly`。
- 高风险 denylist（macOS + 未来 Windows 列表；含 iPhone Mirroring）、密码框零输入、Keychain 注入、chatguard、WeChat 前台、锁屏/非控制台拒绝、自动暂停（锁屏/息屏/休眠/切换用户立即暂停关麦；唤醒不自动恢复；静默超时默认 5 分钟、0/1/3/5/10、仅实时活跃且无任务/输入/审批计时、环境低噪不重置、语音/转写重置、超时收起小岛、显式唤起恢复）。
- 首次使用披露/接收方：逐字披露、接收方计算与变更重确认、布局变化复核、菜单栏显示、同意前零会话/零抓帧、首次 Demo dry-run。桌面后端新增 `consent.json`（`StatePaths.state_dir`，0600/0700 原子写，symlink/宽松权限/未知字段/过期版本 fail-closed）与 `consent_status/record/revoke` Tauri 命令；`SessionService::submit_task` 与 `voice_start` 在未记录/无效/过期 consent 时返回 403 `consent_required`；onboarding 读取后端状态并在本地有效但后端缺失时提供重新记录，本地接收方变更失效时触发后端撤销（`apps/desktop/src-tauri/src/consent/`，6 个 consent 单元/门禁测试 + `voice_start` consent gate 测试 + `consentBridge.test.ts`）。残余：后端当前校验 acknowledged + disclosure version + 规范化接收方存储，尚未在 submit 时从模型/config 重新计算接收方集合并比对（前端状态机/预览门禁仍为接收方变更的硬门；后续把当前接收方集合传入后端 gate）。
- **SecureFieldMask 帧级测试**：bounds 遮黑、无法判定/AX 关闭/iframe 超预算/SecureInput 开启整帧扣住不发送、Private 帧不含绘制层（helper 侧已落 `native/macos-helper/Tests/GoldendiveNativeTests/{SecureFieldMaskPipelineTests,SystemSecureMaskProbeTests,SecureMaskGeometryTests}.swift`，覆盖所有抓帧 op 的 mask/withhold/clear、编码前像素/哈希/OCR 遮黑与 `denied: secure_frame_withheld:`）。
- 双层执行安全：helper 请求鉴权（AF_UNIX socket 模式强制要求 `GOLDENDIVE_HELPER_TOKEN`，缺失/空 token 在 bind 前 fail-closed 退出 2；stdio 仅保留本地开发无 token 模式）、helper 侧 high-risk/密码拒绝、secure 字段遮盖、socket 权限/跨 UID 拒绝、路径越界/symlink 拒绝。
- per-client token/trust 安全回归：空 `allowedApps` 拒绝全部应用、高风险管理器/终端/镜像拒绝授予、通配符拒绝、token/trust 文件 symlink 拒绝与 0600/0700、损坏文件 fail-closed（含热加载期间损坏）、secret 不落盘/不打印（仅 create 一次）、`/mcp` 白名单范围拦截、非 MCP 403；见 §2.1 测试清单。
- 浏览器控制安全（G-01/OS-21/B-04）：已实现 `gd-mcp::browser` 基础：`BrowserPolicy`（`state_dir/browsers.json`，原子写 0600/0700、拒绝 symlink、每次检查热加载、缺失=各浏览器默认启用、损坏/不可读/未知版本/未知字段=全部关闭 fail-closed → `browser_off`；仅 App 源可写，MCP/plugin/command-bar/delegate 写入拒绝 `browser_policy_app_only`）；`mcpBrowserControl` 全局一次性授权（仅 App 写、带 `grantedAt`、撤销后 MCP 检查稳定 `mcp_browser_off`；command_bar/delegate/App 免 grant；首次使用 `firstUseAck`）；高风险 app/bundle 经 `is_high_risk_app` 拒绝为 `app_not_allowed`；`/browsers` 控制面只读 + App 源写路由与 CLI `goldendive browsers [list|enable|disable|ack|grant-mcp|revoke-mcp-grant]`；CDP 仅 loopback（127.0.0.1/localhost/[::1]，拒绝非 loopback/凭据/3xx 重定向，超时/响应体有界，`/json/version`+`/json/list` 仅保留 page+http(s)/about:blank+匹配 target 的 ws）；可注入 `CdpTransport` 的真实 `WsCdpTransport`（`gd_model::transport::connect_websocket_with_egress` + local-tests egress）与最小 JSON-RPC 客户端（Page/Runtime enable、固定模板 evaluate；MCP 不暴露任意 JS）；`click_text`/`type`/`navigate`（仅 http/https、IDN 归一、拒绝凭据与 file/chrome/javascript，文本长度有界，密码框在 JS 内拒绝并返回 `browser_secure_field`，不回传/日志明文文本或 URL 凭据）；`LeaseManager` 30s TTL、单 tab 单 owner、续租/释放/过期重获（`cdp_lease_denied`/`cdp_lease_expired`）；`BrowserController` web-route（`resolve_route`/`resolve_available_route` 及动作结果）对 `browser_off`/`mcp_browser_off`/`cdp_unavailable`/`cdp_no_target`/`cdp_timeout` 返回 native fallback 决策，高风险/非 loopback/lease/安全拒绝为硬错误；MCP `execute_action` 接入 `browser.{list_tabs,click_text,type,navigate}`（source 固定为 MCP、需 grant、readonly/guide 拒绝变更动作）。测试：`crates/gd-mcp/tests/browser_{policy,discovery,cdp,mcp,control_plane}.rs`、`crates/gd-cli/tests/{browsers,control_plane_http,mcp_stdio}.rs`（本地 loopback 临时端口 HTTP 发现服务器 + fake CDP transport）。残余：未在 CI 对真实 Chrome/Chromium 跑 CDP E2E（真实 WebSocket 路径未实机联调）；App Settings›Browsers 面板已实现逐浏览器开关/firstUseAck/MCP grant（`browser_settings_*`），首次使用提示仍是 advisory ack（`BrowserPolicy::check` 不拦截），逐字首次使用提示/真实浏览器 UI 流程待真机复核；Safari 无 CDP 路径（走 fallback）；高级动作（tab 管理/键入按键/滚动/等待/下载）与浏览器自动发现/多 tab 并发未实现；密码框检测依赖页面 `input[type=password]`/`autocomplete`（不透视跨域 iframe）；`/agent`、`/channel`、`/point`、`/voice` 等其余控制面路由仍 501。
- 证据链测试：WireCommand 每字段履约（`frame_ts/epoch/elapsed_credit_ms/readonly_mode/ax_only/single_window/after_click/private_click_seq/open_folder/image`；`dir_local/directory_token`）；能力位 `input.bound_type/ax.controls/ax.controls.confirm/ax.directory.window`；ActionResult 5 态；observed/via。
- egress 白名单、只读意图（中英/硬拒绝/新指令解除）、Skypro 接管白名单（默认仅自身 PID+start+签名、系统级 opt-in、relay 前硬拒绝、默认关/审计）。
- 隐私测试：日志/轨迹脱敏（无密码/正文）、无远端遥测、`--redact` shapes、离线诊断包脱敏、末 64KB 复制脱敏。
- Tauri WebView CSP：生产严格策略（`default-src 'self'`、`script-src 'self'`、`object-src/frame-src/base-uri/form-action 'none'`、`connect-src ipc: http://ipc.localhost`、禁止远程源/`unsafe-eval`），dev 仅额外允许回环 Vite/WS 与 dev eval；`index.html` 无内联脚本；`src/tauriSecurity.test.ts` 回归。

### 2.3 执行层（C-01..C-08；OS-05/06/07/09/10/11/12/34；SKY-01..12/23..26；SD-19/43/44；X-20/24）
- helper 协议：全部 op roundtrip、新增 op 参数/返回、错误码（含新增 auth_failed/timeout/denied/unsupported/busy/stale）、health/session、单实例、并发 id、超时/重连、陈旧 helper 检测。
- 控制 socket：7 命令语义、0600/getpeereid、UUID 路径/长 TMPDIR 回退、MCP 不可调用危险命令（mode/mirror/screenshot/inspect_windows/synth_click）、跨 UID/路径越界拒绝。
- AX：树上限、capture_id 陈旧拒绝、owner 索引冲突、AXPress/ShowMenu、菜单守卫、字段聚焦、行选择、Electron AX、typetarget（role/label/multiline/window/refusal）。
- **AX directory/controls**：ax.directory 行+dir token、ax.directory.local 签发 `dir_local-<UUID>`（动作重验/fail-closed）、ax.directory.window、open_folder 绑定/后台菜单/Drive 复核/不重放、ax.query/controls/table、350ms/3 候选/45s 失效/重查、单次授权卡（选择号≠授权）。
  - 证据：helper 新实现 `ax.directory`/`ax.directory.local`/`ax.directory.window`、`open_folder`、`ax.query`/`ax.controls`/`ax.controls.table` 与单次授权卡注册/校验 hook（`native/macos-helper/Sources/GoldendiveNativeCore/{AXDirectory*,AXControls*,AXAuthorization,AXLocalPathProbe,AXSnapshotSupport,HelperSessionSupport}.swift`，合约见 `native/macos-helper/README.md`）；Swift XCTest `AXDirectory*Tests`/`AXControls*Tests`/`AXAuthCardTests` 覆盖行+token、`dir_local-<UUID>`、目录变化/过期 fail-closed、非本地拒绝、方向/窗口过滤、open_folder 手势/菜单/Drive 前台复核/不重放、3 候选/350ms/45s/选择后重查/表格、secure 排除与无 AXValue 读取、capture 陈旧/owner、选择号≠授权与单次卡复用拒绝（`swift test --package-path native/macos-helper` 235 通过）；Rust `gd-macos-client` 新 op 方法、`HelperExecutor` step 映射与错误翻译、`helper_contract.json` fixtures（`gd-macos-client/tests/helper_contract.rs`、`gd-mcp/tests/{helper_directory_controls,handler}.rs`）。限制：真实 Finder/AX TCC/云激活与麦克风授权卡签发需 owner 设备/服务端 hook（helper 无麦克风与卡片 IPC 签发，默认 fail-closed）；本地/控件测试使用 fake AX/目录/时钟后端，复杂 web/iframe 控件启发式未覆盖。
- 输入：后台 public/SkyLight/Chromium/Electron 路径；type Unicode/中文/Emoji/换行/tab；PartialLanding；typetarget 拒绝；key repeat 1–200；drag 14 步；scroll 回退顺序；焦点恢复；手势锁；`copy`/`open` 正反例；微信 `act {window:<title>}` 逐键校验/Device Hub cmd 默认/iPhone Mirroring 高风险。
- 应用/窗口：后台启动、实例/主窗选择、窗口列表、quit denylist、锁屏/会话状态；安装迁移/多副本/多实例。
- 引擎/调度：步骤 DSL、`until` 五种等待正反例、prelocate、keepWidth、超时、lanes shared/exclusive、desk 跨进程锁、act_together 2–5 光标/并发规则/结果按 cursor；line DSL（`parse_line`/draw/元素/别名/拒绝/散文，80 例 StarDive@4ac750f3 fixture 对拍）与 `LineParser`（围栏、prose、count、norm1000）。
- Skypro E2E：32 项、四注入路径、4 SourceState、f42、Unicode/Emoji、200Hz、孤儿按下、SystemDefined、Session 隧道、看门狗、force-lock、物理接管；tap 重排/限流/重建/同步等待；passthrough 归一；degraded 状态；接管白名单正反例；macOS 14/15/26 兼容（0x4/0x5、音量/亮度键）；关闭窗口仍保护/撤销 disarm。
- 驱动安装/卸载：SHA-256/TeamID、缓存复用、错误包拒绝、UUID 路径清理、manifest 8 键、复用 org.pqrs、flags、保留独立安装、旧路径清理、降权残留、pkgutil forget、失败回滚、驱动扩展授权。
- 失败安全红线："宁可不开，绝不错杀"（离线不吞、半残 tap 回滚、不误杀音量/亮度/IME、不删独立 Karabiner、TCC 双保护）。
- Tester 自检面板：sharingType 对比、截图、模拟点击、6 类事件分类/统计、日志冻结/复制；E2E 脚本驱动。

### 2.4 看屏 / 视觉 / 多屏 / 镜像（D-01..D-07；OS-13/14/15/23/34/43；SKY-08/24；SD-16/18/26/37；X-28）
- 抓屏：单窗/全屏/区域/多屏；分辨率 1280/2048/4096；display id/原点/scale/旋转/镜像分组/离屏 Space/权限失败；OCR zh-Hans/zh-Hant/en-US；hash；失败重试。
- 实时流：fps≤30、seq/after/unchanged、JPEG/PNG、首帧 600ms 回退、指示器 linger/idle/用户停/禁用。
- 帧差双口径：ChangeGate 96×60/1.5/2s；FrameGate 256×160/阈值 6；Skydive 30fps；4fps/JPEG 0.7/重复丢弃；Metal tile diff 32×32/3072B；token 预算 cruise 768/inspect 2048 vs 抓拍长边 2048px/4096。
- 多屏联动：2–64 画面、镜像分组、参考屏只读 1fps/480px、无坐标映射、隐私暂停；screen.segments.v1：8KiB 段等待、≤4MiB body、1.5s 超时、2048B 元数据、参考屏每轮 2–3 张+缩略图、像素差阈值 12/千分之一/1024、≤3 参考图/≤2,097,152 px、本地 SenseVoice 750ms 静音复检、屏号语义、只发送已选屏、低带宽优先级、布局变化停会话。
- Vision grounding：流式早停、batch/parallel/sequential、四种坐标约定、边界丢弃、fallback、TokenMeter。
- Point/标注：Point 默认关/仅用户要求、批次 10 分钟/转发即关、目录产物、early 原图、mark_screen 全图形/ring 6s、forward 规则（≤4 图、恢复焦点/剪贴板、不 Return）；**指针通道 Dexter**：point instruction/单目标 app/pointer lane/Dexter protocol 106/虚拟光标/帧盾 Private/配置与降级/CLI --pointer/doctor。
- Draw/ink：15 形状+clear、限额（每轮12/10s24/keep保留8/答案卡2/屏上总元素24、card 600/answer 4000/stroke 2–48）、@id/color/keep/width/speed/icon、ink.norm1000、元素跟随、Esc 清、不盖密码框。
- Canvas：detect/draw/strokes、前台/desk/并发、PencilKit、超边缩放/居中。
- Skypro 镜像：全局模式、发现条件/排除表 14/自身 PID/CG+SLS/32–64、置下只读、点击穿透、chrome 拖拽+80ms、重排≤3、3–50Hz、多屏、三计数暴露。
- 覆盖层隐身：默认 sharingType=.none、设置开关默认关、`.readOnly` 仅开启时、Private 永不含绘制层。

### 2.5 语音 / 实时（E-01..E-07；SD-09..17/35/41；OS-29/30/31/42；X-21）
- STT 单测/集成：本地 SenseVoice/Qwen3-ASR/Whisper、云端 adapter fakes、Apple/Doubao/X-ASR/Parakeet 兼容、VAD/onset、early auto/on/off、部分转写、最终转写、120s 截断、停词/clean。已实现 OpenAI-compatible 云端 HTTP adapter `gd-stt::OpenAiCompatibleStt`（multipart WAV 上传、HTTPS/loopback 校验、Bearer key 脱敏、超时/响应大小/120s 时长上限、env key 解析；测试 `crates/gd-stt/tests/openai_stt.rs`、`openai_stt_config.rs`，本地 `port 0` fake server 无外网）；本地模型与真实 key 冒烟（X-27）待后续。
- 语音输入：连续实时为主、PTT 可选条件（仅非实时/非 Skydive；实时模式退役/不同时占键；模式×按键矩阵）、快捷键冲突/录制、Esc 取消、语音键状态；`/agent/audio?ptt=1`（PCM16 16k、start/steer/stop/not_for_me、5s 预缓冲、SILENCE_MS=500、10min/3 次重连、自动增益）。
- TTS：本机 AVSpeech/OpenAI `gpt-4o-mini-tts`/live voice_out/`say` 事件/本机 SFSpeech 回退/系统 TTS 兜底；朗读反馈/音色目录 `/agent/voice`、`/agent/voice/preview`、Settings›Voice›Voices；`speech_fallback`/`audio_end_id`；barge-in/回声过滤。
- 本地语音模型管理：`/voice/models/*` 安装/取消/删除/加载、URL/文件夹添加、SHA、runtime 下载、`/voice/stream?fallback`。
- instant：多语完整快捷词组（go back/forward/reload/new tab/undo/find/page/next/right click/press chord 等 + 西/中映射，15s/30 notches/85%/10 pages/60 chars 阈值）；routines：协议+客户端、name/request/target/steps 限额、不存敏感内容、32 条、缺失回 planner。
- 实时/Skydive：Qwen Direct、Seed Realtime 双主；共享运行时（DSL/VAD/barge-in/overlay/TileDiff/ROI/cruise-inspect/四表记忆 TTL 配额 GC/主目标保护/16px/checkpoint/清除撤销/断线退避 1→32s/30s 重置/重连前复核会话模型共享授权麦克风/不重放音频工具调用历史转写/重取画面/未确认动作不补发/关麦取消/鉴权失败不重试）；wake 500ms 预录/5s 收束；可选 adapters fake；deepseek_vlm 归 planner/vision。
- 本机 Skydive Replay（opt-in）：默认关；原声/画面/消息/动作录制、`run-…/index.html`、红色计时、停止监听/Esc/断线继续、100k 事件/256MiB、未加密警示、诊断包隔离、留存/清理；VoiceContext/Seed trace 保持 content-free。
- 停止/暂停：双击 Esc 停任务+关麦+暂停+6s 收起；单次 Esc 清绘制；停止监听≠停止任务。
- Desktop 语音前端切片（#116 配套，`apps/desktop`）：`lib/voiceTypes.ts`/`voiceRuntime.ts`/`voiceStore.ts` 镜像后端 camelCase DTO（`VoiceStatusView`/`VoiceEventView`/`VoiceOutcomeView`/`VoiceTurnView`/`VoiceStartRequest`）与 `voice_status/start/poll/stop/cancel/ptt/speak` + `voice://event`；`useVoice` 仅在 running 时 150ms 轮询并清理/防卸载，事件 64 条有界并抑制 outcome/event 回显重复；Settings›Voice 面板展示 source/live、helper、STT provider 就绪、TTS、状态 pill、Start/Stop/Cancel、PTT 按住/松开、有界 speak（2000 字）、transcripts/events/errors 与 limitations（cloud STT only / wake 不可用），无自动启动，web preview 禁用且不伪造成功；400/409/503 结构化错误（`provider_not_configured`/`stt_key_missing`/`helper_unavailable`/`voice_not_started`/`invalid_args`）原样显示。测试：`src/lib/voiceBridge.test.ts`、`src/useVoice.test.tsx`、`src/voicePanel.test.tsx`（Vitest）。残余：真实 helper/麦克风/AVSpeech/云端 STT 真机 E2E、本地 STT、wake、音色目录/waveform/hotkey 录制。
- Desktop 语音→会话派发桥接（`apps/desktop`，P1 Tauri shell↔helper↔voice/session）：新增 Tauri 命令 `voice_take_turns`（取走并返回有界/脱敏 `VoiceTurnView`，保留 16 条最近归档供按 id 派发）与 `voice_dispatch_turns(mode?, apps?, turnIds?)`（默认 `dry-run`，仅允许 `dry-run`/`background`；`drive` 400 `drive_not_supported`；无轮次 409 `no_pending_turns`；空/超长轮次 400；每次最多 4 轮；`apps` 1–8 项校验；逐轮经 `SessionService::submit_task` 走 ControlPlane 规划器允许列表 + SafetyGate，prose 无模型规划器如实逐轮返回 503 `planner_unavailable`，并发 run 返回 409 `run_in_progress` 不吞掉且轮次保留可重试；不记录转写文本，错误经 Redactor 脱敏，结果仅含任务视图或逐轮结构化错误）。前端新增 `DesktopBridge.voiceTakeTurns/voiceDispatchTurns`（mock 预览返回错误、不伪造成功）、`voiceStore` 轮询后收集有界轮次（16）、Voice 面板最终转写列表、模式选择（仅 Dry-run/Background，默认 Dry-run，无 Drive）、显式 “Send to session” 按钮、逐轮任务摘要/错误/hint；无自动派发，dispatch 返回任务后清除对应轮次，失败保留；preview/未运行/空列表禁用。测试：`apps/desktop/src-tauri/tests/voice_session.rs`（轮次有界/脱敏、收集后按 id 派发、dry-run 摘要与批量有界、background 挂起+`run_in_progress`+停止后重试、drive/无效参数拒绝且不消费轮次、空/超长/无轮次、prose 503、错误/结果无转写泄露）、`src/lib/voiceBridge.test.ts`、`src/useVoice.test.tsx`、`src/voicePanel.test.tsx`（Vitest）。残余：A-02 只读意图护栏在桌面会话层尚未实现（语音文本按不可信输入经 SessionService/SafetyGate，默认 dry-run，不自动执行变更模式）；真实模型规划器语音派发、真机 AVSpeech/STT→任务端到端与多轮任务仍待后续。
- Provider/Decider/Relay：完整 BYOK 列表、fallback、Keychain/env、首启向导、本地模型安装；Relay add/test/use/remove/failover/冷却；模型/思考整句切换；reasoning level。
- **BYOK 发布门禁（X-27）**：主通道（Qwen Direct/DashScope、Seed-Realtime/火山、Ark、OpenAI 或等价）各一次真实 key 冒烟；缺失 key 降级提示；无账号首启可用。

### 2.6 Agent / Planner / 记忆 / 发现 / 策略（F-01..F-08；OS-16..20/24..26/41..43/45；SD-07/08/10/19/20/42/43/44；X-11/12/23）
- StarDive Brain：StreamGuard、提前派发、并行安全评估、keeps_app、提前完成 0.8、done 复核、一次重试、重复动作、动态回合、stuck、只读意图。
- OpenSkydive Agent：loop/thread/projection/预算/steer、并行工具调用、mergeSteps、skipClosing、closing readback、Verifier 盲判、idle、webcheck、failureKind、delegate verdict；speed 40/60/100、reasoning off/low/high、32768 token、STALL 5、循环 12×3、8 次 memory；内置工具集/前台门控/open_app 后台；pause 条件 5 失败/12-turn 循环 3 次。
- 模型/思考切换："切到 sonnet"/"thinking off" 整句触发、无模型轮次即时切换。
- 语音前置：early（STABLE_MS=600/控制台不提前/改口撤回）、clarify（TTL 60s/真实词冲突/首轮零工具）、cutoff（MAX_CONTINUES=3）、屏幕窗口上下文 MAX=8。
- Observer/playbooks/resident/standby：triggers/8000 字/优先级、resident 15min/方向+量、standby 150s、agent-memory 8。
- 原生 core.* 工具：10 工具 action/参数/readback、Apple Events、文件路径限制、sh 受控。已实现 `gd-mcp::core_tools`（`CoreToolsExecutor`/`CoreBackend`/`AppleScriptRunner`，真实 `SystemRunner` 静态 argv 无 shell + 15/30s 超时 + 512KiB 输出上限；`LiveRuntimeBackend::from_helper_call` 默认接线，`execute_action` 路由 `core.*`，非 core/未接线仍 `capability_unavailable`/`action_not_found`）：`core.appearance` dark/light/toggle+外观回读；`core.files` list/rename 真实 `std::fs`+readback（拒绝 `..`、symlink 逃逸、`.ssh/.gnupg/.aws/.kube/.config/Keychains/Library/Keychains`；相对路径仅 `~/Desktop`/`~/Documents`，绝对路径限 home；目录 200 项、重命名 50 项上限）、`read_pdf` 静态 JXA/PDFKit 主路径 + `mdls`/`textutil` 回退（64MiB 上限、200k 文本截断、文件存在/大小回读）；`core.reminders` add/list/complete 静态 JXA+列表回读；`core.shortcuts` list/run 列表回读、create 生成 XML plist + `shortcuts sign`（`sign` 非 action；0600 临时输入，回读签名产物）；`core.numbers` create_table/read_table 回读核对；`core.pages`/`core.textedit` write_document 保存路径守卫+脚本/文件回读（`open_with` 为 merged 参数）；`core.quicktime` info/seek（位置/pause 回读）/sample_frames（4–25 默认 16，AVFoundation 静态 JXA，`find_color` 为 merged 参数，帧时间/采样/find_color 回读）；`core.keynote` update_chart 类型/legend 回读；`core.hand_to_user` pause/continue 内部状态；`sh` 不暴露（`core.sh` -> `not_found`）；目录 guide 已补动作/参数/回读说明。测试：`crates/gd-mcp/tests/core_tools_{appearance,files,path_guard,pdf,reminders,shortcuts,iwork,documents,quicktime,runner,mcp}.rs`（fake runner 校验静态 argv/参数/回读/路径拒绝/超时与输出上限/真实临时 home list+rename；MCP `execute_action` 路由与只读/guide 闸）。残余：真实 Apple Events/TCC（自动化/提醒事项/Shortcuts/QuickTime/iWork）与 PDFKit/AVFoundation 真机行为需 owner 设备验收；Shortcuts CLI 无导入命令，create 产物须在 Shortcuts App 手动导入；`find_color` 为采样帧中心像素近似匹配。
- 记忆/任务：TaskStore tasks/notes/history、history/guide history/VoiceContext、fastbrain 四表（TTL/配额/脱敏/加密/GC）、memory 撤销、routines、主目标/16px/checkpoint/清除撤销（测试：`crates/gd-live/tests/sqlite_memory*.rs`）。
- 策略：Registry + 2048 策略（读棋盘/expectimax/每步核验/停止条件/不入例程/provider 无关）。
- 发现/插件：4 工具渐进流程、核心目录（core/canvas/desk/point/providers）、插件加载/示例插件、catalog 版本/guide。
- 自配置/预检：5 个 self-config 工具、permission preflight；服务监督（端口 18790+100、2→60 退避、0.3s 重启、SIGTERM 3s、清理 helper）。
- Channel：Claude Code/Antigravity、standby/resident、delegate、channel attach/tools/call；/agent/task 全链路（§2.1）。已实现 channel hub/版本化协议/SSE/状态机/超时/有界队列/stdio backend 边界/DelegateRun/DelegateDecider/CLI `channel claude|antigravity` 与测试（证据与残余见 §2.1 Channel 控制面条目：真实 Claude/Antigravity CLI 进程、serve 后端接线、完整 delegate loop/verdict 与 `/agent/task` 集成、UI 未建）。
- 浏览器：开关/热加载/损坏全关/browser_off/高风险/CDP lease/web-route/mcp grant 免 grant 范围。已实现 `gd-mcp::browser`（策略/热加载/损坏全关/App-only 写/`mcpBrowserControl` 授权与撤销/`browser_off`/`mcp_browser_off`/高风险拒绝/loopback CDP 发现+JSON-RPC+固定动作/30s lease/web-route native fallback/`/browsers` 路由/CLI/MCP `browser.*`），证据与测试见 §2.2 浏览器控制安全条；残余：真实 Chrome/Chromium 实机 CDP E2E、权威 first-use 提示（当前为 advisory ack + Browsers 设置面板）、Safari fallback 实机、更多动作与自动发现待补。

### 2.7 UI / UX（H-01..H-04；OS-32；SD-25/28/35；SKY-13；X-06/19/25）
- Glisse 组件集成测试（Vitest）；主题 `--lg-*`；明/暗；三语（en/zh-Hans/zh-Hant）。
- 窗口行为：HUD 非激活/fresh-steer-continueLast/⌘N/70–160%/拖≥3pt/点击取 key/点外关/Esc 顺序；Overlay 不抢焦点/点击穿透/贴边折返/显式 sharingType=.none 探针；多屏（Tauri `panel_monitors` 返回消毒后的显示器列表，`NativePanelsPanel` 提供显示器选择器并经 `open_panel(kind, monitor)` 应用 placement；所有屏幕同时 overlay 仍残余）；macOS 原生窗口属性层（`panel_native` + `panel_native_probe`）：通过 NSWindow 设置并**进程内读回**精确 level（Overlay/Point 1000、Draw 999、HUD/Output 3、TaskBoard 0）、collectionBehavior（CanJoinAllSpaces|Stationary|IgnoresCycle|FullScreenAuxiliary）与 sharingType（Draw/Point .none；HUD/Output/TaskBoard ReadOnly，与上游默认一致）；NSPanel nonactivating/CGEventTap 仍残余，真实全屏/Space 行为需真机复核；灵动岛 11 态；确认 UI 默认 3s（1–10）vs API 60s（/agent/task 5–900 默认 300）/hover/manualOnly/无 Return/Esc=拒绝/语音确认不可用提示；Esc 单次停朗读清 ink、1s 双击 killAll 矩阵；三问可测字段；六时钟 see/send/think/act/app/check + waiting 拆分与展示位置。
- 权限引导：顺序 AX→录屏→麦克风→输入监控 + 驱动扩展（重复授权策略/`tccutil` 白名单）；拖拽仅 AX/录屏、吸附、helper 0.4s/10s 与权限 HUD 频率分开、断点恢复、授权后重启、撤销恢复、TCC 清理双条件、三态菜单图标 0/2、1/2、2/2。
- Onboarding 7 页：欢迎 → 首次披露/接收方同意 → 模型-BYOK → 本地模型下载 → 权限（4 项+驱动扩展）→ 语音 → 快捷键；门槛不可跳、重启不隐含同意、consent 覆盖、断点恢复；同意前零会话/零抓帧。
- Settings 14 面板：General/Safety & Privacy/About/Shortcuts/Voice/Skills/Memory/Model/Connected Agents/Service/Permissions/Browsers/HistoryTraces/Support（Account/Purchase 删除、Support 本地化、Skills/Memory 本地化）；搜索；URL scheme set；Connected Agents 12 客户端预设。**Browsers 面板已接真实 Tauri `browser_settings_get/set/ack/mcp_grant`**（共享 `gd-mcp::browser::BrowserPolicy`，`state_dir/browsers.json`，逐浏览器开关/首次确认/MCP grant，App-only 写入，损坏配置 fail-closed 展示；Vitest + 4 个 Tauri 测试）；**Memory 面板已接真实 `memory_settings_get/gc/clear`**（`state_dir/fastbrain-memory.sqlite` 四表 stats/GC/确认清空，缺失 DB 只读不建文件，symlink fail-closed；Vitest + 4 个 Tauri 测试）；**History/Traces 面板已接真实只读 `traces_settings_get`**（`state_dir/traces/traces*.jsonl` 文件大小 + active tail ≤256KiB/≤100 条脱敏事件，symlink fail-closed；Vitest + 4 个 Tauri 测试）；**Service 面板**接真实后端快照（version/helper/relay/session/permissions/registered commands，只读刷新）；**Support 面板**接真实本地诊断摘要复制（无密钥/token/转写/提示词，不上传；无文件导出仍为残余）；**Skills 面板**接真实只读 `skills_settings_get/read`（`config_dir/playbooks` 本地+`synced` Markdown frontmatter name/description/triggers、8000 字符截断、被本地同名覆盖标记 overridden、符号链接/超大/非 UTF-8/格式错误显式列出；`config_dir/plugins` 经 gd-plugin 符号链接安全扫描返回有效 manifest 与无效条目错误码；gd-discovery 目录摘要；缺失目录不创建、不 sync/import/edit、不执行插件、不伪造内置技能；Vitest + 8 个 Tauri 测试）；**Connected Agents 面板**接真实只读 `connected_agents_get`（冻结上游 12 客户端预设：id/顺序/别名/配置路径/命令/复制提示词与片段，服务器标签与 `?client=<id>` 回环 URL 指向 goldendive；`verifiedUpstream` 仅表示上游 OpenSkydive 有客户端指南，不代表 goldendive 实机 E2E；Cursor 不在冻结上游 12 中（用户决定：补真实验证后再加入 Cursor，当前保持 12 并记录残余）；仅探测 `127.0.0.1:18790/health`（750ms/64KiB 上限，固定回环，不读发凭据）；不编辑客户端配置、桌面不托管 `/mcp`、客户端使用日志未接故不显示 Connected；Vitest + 7 个 Tauri 测试）；Settings 现有 18 段（含 Point/Windows/Helper/BYOK/Service/Support 扩展段），核心 Settings 面板均已接真实后端（详见各节残余）。
- 首次披露/接收方 UI、布局变化复核、菜单栏接收方、同意前零抓帧；语音/快捷键/指针/登录项/自定义服务地址/历史搜索/旧步骤脱敏/`--self-test`。
- 输出卡 20s（2–60）/悬停暂停重计/held/栏下或动作点/拖动固定；字幕/答案卡/多 agent 光标 companion；任务板 4 行/6s/20s/+N；Point overlay 全屏 screenSaver 点击穿透/3s 淡出/指针上下文；What's New/离线日志/Agent 菜单；HUD 输出细节。二级窗口 live 内容已接：HUD 显示 SessionTaskDetail + 审批卡 + live steps；TaskBoard 显示 LiveTaskBoardPanel + live steps；Output 显示 OutputCardLive（Draw/Point 仍为明确占位/限制）。
- 无障碍：VoiceOver 标签、键盘可达/顺序、减少动态、增强对比 ≥4.5:1；Glisse 自带 reduced transparency/increased contrast/reduced motion；截图/行为回归。（`apps/desktop` 基线已落：`src/lib/i18n.ts` 三语 en/zh-Hans/zh-Hant + 语言/主题设置持久化、`src/lib/theme.ts` + `src/styles/theme.css` 明/暗主题、跳过链接/focus-visible/reduced-motion/表单与图标标签；测试见 `src/lib/i18n.test.ts`、`src/lib/theme.test.ts`、`src/uiBaseline.test.tsx`；未完成真机 VoiceOver/截图审计与残余英文记录见 `docs/audit/i18n-theme-a11y.md`。）
- 脚本化验收：启动参数、窗口列表、截图回归。
- 安装/多副本/多实例/睡眠暂停（§2.2/2.3）在 UI 状态可见。

### 2.8 工程 / 发布 / 运维（I-01..I-09；X-07/08/09/10/12/14/15/16/22/30/31/32）
- CI 必需 job：fmt/clippy/单测、协议四端/schema、安全回归、rust-anything ≥3 crate、helper 构建/单测、Skypro E2E（实机/定时）、UI Vitest+截图/行为、benchmark（阈值）、cargo audit/deny、secret scan、Windows/Linux 编译+单测（不打包）、macOS 签名/公证门禁；分支保护/超时/缓存。（当前 `.github/workflows/ci.yml` 已覆盖 macOS fmt/clippy + 三平台 `cargo test --workspace --all-targets`（`--locked`）+ Swift helper `swift test`/release build + `security-supply-chain` 的 `cargo audit`/`cargo deny check`（`deny.toml`，含 Tauri lockfile/474 crates 与 workspace 双覆盖）+ CI concurrency 自动取消旧 run + 每 job timeout + npm prod dependency audit；协议四端/schema、安全回归完整矩阵、rust-anything ≥3 crate、E2E、UI、benchmark、secret scan、签名/公证与分支保护仍待补。）
- rust-anything：gd-safety、gd-protocol/DSL、gd-core 子集 bridge→record→diff→gate；contract digest 入 CI。
- 基准：独立 readback、reps/中位、跳过规则、机器/版本；≥10 everyday fixture；可复现脚本与结果；性能预算（§1）。
- 更新：DMG/签名/公证/ad-hoc；自有签名清单；SHA/代码签名/公证；原子 staging/回滚；更新前停服务/helper/bridge；自动检查 UI；版本规范化。（更新引擎已落：清单/签名/下载/staging/原子交换/回滚/代码签名门禁与测试见下条；本地 Tauri App 免费 ad-hoc 打包已落 `scripts/package-desktop.sh`：构建真实 `apps/desktop` `.app` + 内嵌 `Contents/MacOS/goldendive-helper` sidecar、Info.plist 麦克风/Apple Events usage description、helper stdio/socket smoke 与 ad-hoc 签名；helper manager 自动解析同目录 sidecar；DMG 打包、Developer ID 签名/公证、自动检查 UI 与真实停启 hook 仍为残余。）
- 运维：traces 30 天/200MB/索引/`--json`；Seed trace 20 文件×8MiB/0600/0700/坐标仅本地；doctor（helper/权限/session/vision/provider/反检测）；queue；logs；离线诊断包脱敏；无遥测；末 64KB 日志复制；评测 CLI（skydive replay/grounding/eval/chrome-eval/advanced-eval/play-2048/osworld-bench、--record-video/--flywheel-dir）可运行。
- 更新器引擎（SKY-14/X-15/I-05，2026-12-26）：`goldendive update apply --manifest URL|file --yes [--dry-run] [--install-dir DIR] [--state-dir DIR] [--force]` 已实现；`update status/check/plan/rollback` 保持原语义并扩展 `rollback --yes|--dry-run`。版本化清单 `manifest_version=1` + `{version, channel, published_at, sha256, size, url, notes, key_id, signature}`，严格边界/未知字段拒绝/https 或回环 http egress/无凭据/路径安全/同源重定向白名单；Ed25519 对 canonical payload（除 `signature` 外按字典序紧凑 JSON，`sha256` 必须 64 位小写 hex，`notes` 缺省为 `""`）fail-closed 验签，信任 key 来自 `GOLDENDIVE_UPDATE_PUBLIC_KEYS` 或 `<state-dir>/keys.json`（`{"keys":{"<key_id>":"<base64 32B pubkey>"}}`），不打印 key/signature。下载为 6 并发 Range + 单流回退、有界重试/退避/超时、manifest 大小上限、最终长度+SHA-256 校验。staging 为状态目录下 0700 私有目录、文件 0600、ustar 解包拒绝 symlink/hardlink/traversal/绝对路径/重复项；停/启 hook 可注入（默认 no-op，显式警告，不杀无关进程）；安装目录备份到 rollback 目录 + 原子 rename 交换、失败恢复先前版本、状态 JSON（0600）记录 current/previous/rollback path；macOS app bundle 调用静态 argv `codesign --verify --deep --strict`/`spctl --assess`/`xcrun stapler validate`（非 bundle/测试路径跳过并警告）；`--dry-run` 零写入，缺 `--yes` 拒绝变更。测试：`crates/gd-cli/tests/update_apply.rs`（既有签名/清单 tamper/缺签/未知 key/RFC8032 向量、dry-run 无写入、缺 --yes 拒绝、本地回环 HTTP Range 6 并发/忽略 Range 回退/chunked/同源与被拒重定向/超限/SHA 不符/404/503 重试、chmod 0700/0600 与 symlink/traversal/absolute 拒绝、hook 顺序、模拟 swap 失败恢复现场、apply→rollback 恢复、版本回放 409/`--force`）及模块单测（manifest 严格校验、URL 规则、tar、base64/签名）；`cargo deny check` 在 `ring` 直接依赖后仍为 advisories/bans/licenses/sources ok（`ring` 0.17.14 早已由 rustls 锁定，无新增 crate）。**Owner 残余**：Developer ID 证书/notarization 凭据、真实更新源域名/托管与发布 tar、Ed25519 发布私钥及信任 key 下发、真实 `.app` bundle 的 codesign/spctl/stapler 实机验证、helper/service/bridge 真实停启命令（当前 no-op）、自动检查 2.5s/UI pill/卡片/取消/重试/访达/网页回退（UI 未接）；未内置任何假更新源。X-31 ADR-0001..0004 草案已落（Accepted，待 owner 真机/PoC 验收）；X-32 映射表已落 `docs/audit/x32-mapping.md`（2026-12-25，仅目标对等范围，非移植完成）。
- 合规：NOTICE/LICENSE/provenance 完整；PR 模板 `Source: repo@sha`；上游账本；许可名统一。

### 2.9 Phase 0 Spike 修订补充验收
- 统一 Action IR（ADR-0005）：三套输入（StarDive line、OpenSkydive step、Skydive DSL）→ IR → wire → fake executor 黄金样例；`act_together` 2–5；坐标/快照性质（norm1000/px/crop/scale/display、ElementRef/table/capture_id/`c7:17` 过期）；`scroll.unit`/`wait`/`type.submit`/手势不静默近似；5 态 Receipt 与 `ok+observed` 映射一致；dry-run/guide 零输入。
- 实时/Skydive（ADR-0002）：E0 协议回环、E1 坐标/快照、E2 FakeLiveBackend（16k/24k/20ms 包、barge-in/stop、四表/checkpoint、断线 1→32s/30s 重置/复核/不重放/重取画面/关麦取消/鉴权失败不重试）、E4 Replay（默认关/100k/256MiB/0700/脱敏/隔离）；Seed Agent 为可选 Core 适配器不得写不做。
- UI（ADR-0001）：确认 UI 默认 3s（1–10）vs API 60s（/agent/task 5–900 默认 300）；hover/manualOnly/批准来源/无 Return/Esc=拒绝/语音确认不可用提示；Esc 单次 vs 双击 1s killAll 矩阵；Onboarding 7 页（含披露/接收方/驱动扩展）与断点/同意前零抓帧；四权限顺序 AX→录屏→麦克风→输入监控（拖拽仅 AX/录屏，helper 0.4s/10s 与 HUD 频率分开）；三问可测字段；六时钟 waiting 拆分与展示；Island/Pointer/HUD/Output 显式 sharingType 探针；HUD fresh/steer/continue、⌘N、70–160%、拖≥3pt、Esc 顺序；输出卡 20s/悬停重计/held/固定；任务板 4 行/6s/20s/+N；模型可见仅 screen capture && !private、切换即改 sharingType 并重发窗口清单；语音键 5 键+Off、停顿 1–4s 默认 2s、噪声底 10s、STABLE 600 分开；菜单栏/托盘/左键面板右键菜单/Dock/登录项。
- Skypro（C-03/C-08）：sender 身份（PID+start+SecCode/TeamID）白名单 + 事件形状白名单；删除全量 f41>0 / f41==0&&f87==0 默认接管；鼠标/滚轮也检查 f40/定向字段；鼠标 PostToPid 仅前台同窗走 HID 否则 passthrough；hold_ms 租约续期覆盖 5000ms 与 1.5s 看门狗；自身 listen-only tap 注册、bridge 请求鉴权/审计；可见性矩阵 T1–T8 与真机 P0–P6；`degraded.visibility` 标记；E2E 断言重建（不依赖上游 [31] 矛盾计数）。
- 协议契约：35 事件强类型 payload；`crates/gd-protocol/tests/payload.rs` 全部 schema examples 解码/重编码；#98 新增无依赖 Draft202012 校验器、kind4/media 规则与 35 事件边界 fixture，及 gd-protocol/gd-core/gd-mcp/gd-platform/gd-macos-client 共享契约测试（残余：Swift/desktop 进程级 E2E、未来 Windows/Linux client 契约）。
- 参考 sidecar（ADR-0007，Phase 0 部分）：已实现/已测 gd-ref.v1 握手/请求/应答/错误/畸形 JSON/非 UTF-8/EOF/坏版本/unknown/not_implemented，以及 `hello`/`ping`/`echo`/`safety.check`/`lines.parse`/`lines.feed`（按 StarDive@4ac750f3 语义与 80 例 fixture 对拍，含元素表/规范行重写/围栏/norm1000）/`stream.feed`/`grounding.parse`/`safety.rules`/`exec.*`(内存 fake)/`brain.turn`/`provider.stream`/`action.normalize`/`cancel`（ack stub）/`shutdown`；`socket`、`deadline_ms` 超时、协议事件流、ref/recorded 后端与真实上游参考适配器待后续；CI 不连上游。
- gd-model 流式基元：增量 SSE 解析（chunked UTF-8、LF/CRLF/CR、注释、多行 data、id/retry、BOM、`[DONE]`、行/事件上限、flush 丢弃未完成事件）；HTTP/1.1 响应头解析与大小/数量上限、body framing（Content-Length/chunked/SSE/close-delimited）、增量 chunked 解码（hex+扩展/CRLF/分片/trailers/最终块/畸形与上限）；ProviderEvent 映射；单测见 `crates/gd-model/tests/{sse,sse_limits,http,http_framing,http_chunk,stream_pipeline}.rs`。
- 网络传输（owner 2026-12-25 批准最小网络栈）：`gd-model::transport` 使用 reqwest（rustls-tls、json、stream）实现 POST JSON→SSE ProviderEvent 收集（超时/响应大小上限/状态分类/HTTP 头校验）与 tokio-tungstenite（rustls）`connect_websocket`；新增真实 BYOK 客户端（OpenAI-compatible/Qwen DashScope/Anthropic/Gemini 流式+非流式，egress 白名单/HTTPS/secret 脱敏/超时取消重试/有界 SSE，`crates/gd-model/tests/provider_*.rs`）；残余：实时 WebSocket provider、多模态、thinking 全映射、fallback chain/relay、真实 key 冒烟（X-27）。许可/安全审计与 CI 门禁见 `docs/audit/dependencies.md`。
- rust-anything 试点：`action-result.js` 首试点已通过（diff 118/118、fuzz 910/910、gate passed、contract check passed，详见 `docs/audit/rust-anything-pilot.md`）；后续 `gate.py` 规则子集、`commands.py::parse_line`；开发产物在 tools/rust-anything，不进发布二进制。

## 3. "满血"核对流程（发布前）

1. 逐行核对 [feature-inventory.md](feature-inventory.md)：
   - Core / Core（新写）/ Core（工程）/ Core（内部*）→ 已实现且有对应测试（见 §4 映射）；
   - BYOK → BYOK 真路径门禁（X-27）；
   - Plugin → 插件 SDK + 示例插件可加载执行；
   - 1.1 → 源码/CI/协议保留，scope 已声明；
   - Excluded → scope §5 N-* 有理由与替代；
   - Known limitation → UI/文档声明。
2. 每个上游能力回溯审计，报告存入 `docs/audit/`。
3. scope §2.1 七条裁决逐条有实现/测试。
4. 未通过任一项：禁止发布 1.0。

## 4. Inventory → Acceptance 映射（覆盖核对）

| Inventory | 验收小节 | Inventory | 验收小节 |
|---|---|---|---|
| SKY-01..08 | §2.3/§2.4 | OS-01/02/03/04 | §2.1/§2.6 |
| SKY-09/10 | §2.1/§2.3/§2.7 | OS-05..12 | §2.3 |
| SKY-11/12 | §2.3/§2.8 | OS-13/14/15 | §2.4 |
| SKY-13 | §2.7 | OS-16..19 | §2.6 |
| SKY-14 | §2.8 | OS-20 | §2.6 |
| SKY-15/16 | §2.2/§2.7 | OS-21/22 | §2.2/§2.6 |
| SKY-17/24/26 | §2.3/§2.4/§2.8 | OS-23/43 | §2.4 |
| SKY-23/25 | §2.2/§2.3 | OS-24/25/26 | §2.6 |
| SD-01/02 | §2.1 | OS-27/41 | §2.1/§2.6 |
| SD-03/04/05 | §2.2/§2.3 | OS-28 | N-05 |
| SD-06/07/08 | §2.3/§2.6 | OS-29/30/31 | §2.5 |
| SD-09/10 | §2.5/§2.6 | OS-32 | §2.7 |
| SD-11/12/13 | §2.5 | OS-33/34 | §2.2/§2.3 |
| SD-14..17 | §2.5 | OS-35..37/44/45 | N-01/N-11/1.1 |
| SD-18 | §2.4 | OS-38/42/46 | §2.1/§2.8 |
| SD-19/20 | §2.3/§2.6 | OS-39 | 见 X-11 |
| SD-21/22/23 | §2.1/§2.5 | OS-40 | §2.7 |
| SD-24 | N-05 | X-01..04 | §2.1/§2.2 |
| SD-25/26/27/28 | §2.2/§2.4/§2.7 | X-05..10 | §2.8 |
| SD-29/30 | N-01 | X-11/12/23 | §2.6/§2.7 |
| SD-31/32 | §2.8 | X-13/14/15/16 | §2.7/§2.8 |
| SD-33 | §2.8 | X-17/18 | §3 |
| SD-34 | §1 | X-19/20/21 | §2.1/§2.3/§2.5 |
| SD-35/36/37/38/39/40 | §2.5/§2.8/§2.4/§2.7/§2.3 | X-22/24/25/26/27/28/29/30/31/32/33 | §2.1/§2.2/§2.6/§2.7/§2.8/1.1 |
| SD-41/42/43/44/45 | §2.2/§2.3/§2.6 | | |


> 补充映射：SD-46（指针通道）→ §2.4/§2.5；SD-47（Replay）→ §2.5/§2.8；SD-48（披露/接收方）→ §2.2/§2.7；SD-49（设置/历史/自检）→ §2.7；SD-50（instant/Seed trace/评测）→ §2.5/§2.8；OS-47..49（语音前端/音色/模型）→ §2.5；OS-50/51（early/clarify/cutoff/窗口定向）→ §2.2/§2.6；SKY-18..22/27 为 Excluded/Known limitation，按 scope §5 N-* 处理。

> Phase 0 补充映射：ADR-0005 Action IR → SD-06/OS-05/X-04/§2.9；ADR-0002 实时 → SD-14..17/46..50/OS-47..50/§2.9；ADR-0001 UI → SD-25/26/27/28/49/OS-32/51/§2.9；ADR-0007 sidecar → X-36/§2.9；ADR-0006 workspace → X-05/§2.8。

> Phase 0 条目显式映射：X-32 → §2.8（工具/上游测试映射表已落 `docs/audit/x32-mapping.md`，2026-12-25，目标对等范围非移植完成）；X-33 → 1.1（scope OS-45 保留评估）；X-34 → §2.5/§2.8（E-07 语音前端/协议测试、X-31 ADR-0001..0004、X-32 映射表已完成、SKY-14 更新器 6 线程 Range/重定向白名单待实现）；X-35 → §2.1/§2.3/§2.6/§2.9（ADR-0005 Action IR：黄金样例/roundtrip/过期测试）；X-36 → §2.9（gd-ref.v1 sidecar：已实现 ops 与剩余项见 `docs/feature-inventory.md`）；X-37 → §2.8/§2.9（ADR-0005..0007 与 Phase 0 记录核对，见 `docs/adr/`、`docs/audit/phase0.md`）。
