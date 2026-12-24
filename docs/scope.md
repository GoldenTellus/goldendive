# goldendive 1.0 范围规格（Scope）

> 状态：**已冻结（v1.0-scope-3，Phase 0 spike 修订）** · 最后更新：2026-12-25
> 本文档是 goldendive 1.0 的唯一范围真源。任何上游能力若未在本文档或 [feature-inventory.md](feature-inventory.md) 中出现，视为遗漏，必须补充后才能宣称"满血"。

## 0. 目标与"满血"定义

**目标**：把 **Skypro + OpenSkydive + StarDive** 三个项目的所有功能能力满血包含进一个产品 goldendive 1.0。

**"满血"口径**：三个上游的每一项功能/能力，必须在 1.0 有明确归属：
1. **原生实现**：进入 goldendive 1.0 核心功能；或
2. **显式替代/延后**：列入 BYOK 等效实现、可选插件、1.1 或"明确不做"清单，并说明理由与承接方式。

不允许"没写 = 漏掉"。本规格与 [feature-inventory.md](feature-inventory.md) 逐项对应，验收见 [acceptance.md](acceptance.md)。

**非目标**：复刻三个上游的品牌资产、账号计费体系、旧版本产品形态；商业分发（本项目为非商用）。

## 1. 基线冻结、治理与许可

### 1.1 1.0 基线
| 上游 | 冻结版本 | 冻结提交 |
|---|---|---|
| Skypro | v0.0.6 | `155208f` |
| OpenSkydive | v0.1.53 | `d4d9796d` |
| StarDive | v0.0.22 | `4ac750f3` |

### 1.2 治理
- 上游基线冻结；1.0 实现期间不追最新。上游新 PR/提交/发布在 1.1 起通过同步 PR 进入，流程见 [upstreams.md](upstreams.md)。
- 每个同步 PR 必须带 `Source: repo@sha`、原 PR/作者、许可、映射模块、偏差、测试、风险；见 [.github/PULL_REQUEST_TEMPLATE.md](../.github/PULL_REQUEST_TEMPLATE.md)。
- 每个移植模块保留 provenance 记录：来源仓库、commit、原文件、原作者、License、目标 crate/文件。

### 1.3 许可
- Skypro：MIT。OpenSkydive：MIT（品牌图标/支付图标等第三方资产不在 MIT 内，禁止搬运）。
- StarDive：Starixs 新增部分 **PolyForm Noncommercial 1.0.0**；Freefall 历史 43 个提交（止于 `55a16b3`）为 MIT。保留 `LICENSE`、`NOTICE.md`、`LICENSES/Freefall-MIT.txt`；不得 relicense 或 sublicense。
- goldendive 非商用。根 `LICENSE` 为 PolyForm Noncommercial 1.0.0（原创部分），上游来源边界见 [NOTICE.md](../NOTICE.md) 与 `LICENSES/`。

## 2. 平台、语言与架构（已裁决）

| 项 | 裁决 |
|---|---|
| 1.0 发布平台 | **macOS 14+ Apple Silicon**（arm64）。放弃 macOS 13/Ventura 与 Intel；不再宣称兼容 Skypro 的 macOS 13。 |
| 1.0 非 macOS | Windows/Linux **不发布、不打包**；保留 Rust core、Windows/Linux 源码、协议测试与 CI 编译/单测；1.1 做功能对等。 |
| 业务内核 | **Rust workspace**；crate 划分见 I-01。 |
| macOS 原生层 | 保留 Swift/ObjC/C 原生 helper 作为平台胶水（AX/SCK/CGEvent/SkyLight/EventTap/DriverKit 交互），通过稳定 JSONL 协议与 Rust 内核通信。 |
| UI | **Tauri 2 + React 19 + TypeScript + Vite + Glisse 1.0.2** 为主组件库/设计系统；纯 CSS + `--lg-*`；不引入 Tailwind/shadcn/其他 UI kit。 |
| 纯逻辑移植门禁 | `rust-anything`（record/diff/gate/contract）用于 Python/JS/C/Swift 纯逻辑单元；至少 3 个 crate 跑通并入 CI。 |
| 安全真理源 | **SafetyGate 单一实现**；执行前安全在 `gd-safety`，执行后完成在 `gd-agent`（Verifier/readback）。 |
| 上游主归属 | 语音/安全/协议/实时 → StarDive；执行/引擎/MCP/视觉/验证/后台 → OpenSkydive；反检测 HID/镜像 → Skypro。跨域功能由 goldendive 新写并在本规格列明。 |

### 2.1 已裁决冲突（7 条）
1. **Windows/Linux**：1.0 只发布 macOS；源码/CI/协议测试保留，1.1 对等。
2. **macOS 13**：不做；最低 macOS 14。
3. **PTT**：连续实时语音为主；PTT 仅非实时/非 Skydive 模式作为可选输入；启用 Qwen Direct/Seed Realtime 等实时模式时退役 PTT 快捷键（避免与说话键冲突，不同时占用同一键）。
4. **TTS**：live/云端 TTS 为主；本机 AVSpeech 可选（用户开启）；系统 TTS 仅离线兜底（可配置）。
5. **账号/托管云**：不内置账号/积分/计费/官方云；BYOK 直连为主（Qwen Direct/DashScope、Seed-Realtime/火山、Ark/方舟等）；只允许 OpenAI-compatible 式的可选兼容网关插件，不复制 Raixis 账号/积分协议。
6. **动作发现**：4 个发现工具 + 可插拔框架；核心目录含 `core.*`、`canvas.*`、`desk.*`、`point`、`providers`；Excel/剪映为可选插件包；1.0 交付插件 SDK + 至少 1 个示例插件包（见 G-03）。
7. **语言/无障碍**：en / zh-Hans / zh-Hant 三语；VoiceOver/键盘顺序/减少动态/对比度为发布门槛。

---

## 3. 功能规格

### A. 会话、协议与外部接口

- **A-01 统一协议 `goldendive.protocol.v1`**
  - 由 StarDive `freefall-protocol.v1` 改名/版本化：JSON Schema 2020-12、`additionalProperties:false`。
  - 保留：35 事件（19 c2b + 16 b2c）、21 能力位基线、4 模式、`x-draw`/`x-media`/`x-capabilities`/`x-modes`/`x-client-errors`/`x-observed-via` 元数据。
  - 能力位：21 项 schema 基线（含 `ax.directory`、`ax.directory.local`、`ax.directory.window`、`ax.query`）+ macOS 可选 `ax.controls`、`ax.controls.confirm`（macOS 实际最多通告 23 项）；`input.bound_type` 是能力位（字段是 `after_click`，不是命令字段）。
  - 媒体二进制帧：13 字节头 `>BdI`（kind:u8, ts:f64, seq:u32）；kind 1 `screen_frame`(JPEG) / 2 `audio_in`(24kHz PCM16) / 3 `voice_out` / 4 `display_segment`。kind 4 分片帧：每分片 payload 1–8192B；整幅 body ≤4MiB；同一图像共享 seq；分片头 `>IIIBI`（display/offset/length/priority/source_seq）；body 在 offset 0 前置整幅 body 的 32B SHA-256，随后 `>H` 元数据长度 + `FrameMeta` JSON（≤2048B）+ 掩码 JPEG。
  - 全部事件在统一内核有强类型模型；运行时校验与 Draft202012Validator 测试一致；事件名/能力名去 `freefall` 前缀；兼容规则：仅新增可选字段，破坏性变更开 v2。
  - **统一动作 IR（ADR-0005）**：`gd-core` 定义 `ActionPlan/Step/Receipt`；`WireCommand` 可选 `ir` 与 `plan_id/cursor/capture_id`；`CommandResult` 可选 `plan_id/step_id/effect/route/hint/error_code`；`line` 与 `ir` 同时存在必须一致；4 模式/只读/证据/5 态 effect 统一。
  - 四端一致性测试：Rust core、协议 crate、macOS 原生客户端、未来 Windows/Linux 客户端。
- **A-02 四模式状态机**
  - `guide` / `dry-run` / `background` / `drive`；回合上限：guide/dry-run 6；background 6（硬上限 10）；drive 10（硬上限 16）；可按"已验证进展"逐回合延长。
  - guide：教学 prompt + 仅白名单动作（say/done/note/task/wait/inspect/point/draw/clearInk），客户端硬拒绝任何输入；不持有 acting lock。
  - dry-run：不注入输入、返回"would ask"、不因屏幕不变判成功。
  - background：键鼠只发最后点击 app/目标 pid，不移动指针；全局快捷键拒绝。
  - drive：必须 `drive_consent` 且目标前台；Private capture 下为 private-drive（禁系统快捷键/截图 chord）。
  - `set_mode` 仅空闲时可切；drive 授权只能由 UI 给出。
  - **只读意图护栏（readonly_mode）**：实时与文本入口先做只读意图识别（"只看/框出/先确认/别操作"及中英变体）；命中该轮 `readonly_mode=true`，客户端硬拒绝 mutating 输入并返回 `blocked_readonly`；inspect/draw/可视化仍可用；只有新的明确指令解除。
- **A-03 鉴权与安全传输**
  - WebSocket 仅 `127.0.0.1:8765/v1/session`（可配）；拒绝非 loopback、`wss://` 带凭据、错误路径。
  - owner proof：启动方注入 32B `GOLDENDIVE_OWNER_TOKEN`；客户端 `session.create` 发 nonce + HMAC-SHA256(token, "goldendive owner app\n"+nonce)；brain 回 `...brain\n...`；验证前客户端不执行命令；token 不过线；owner 身份可回退为 `session`/`token:id:client`（明确记录）。
  - MCP HTTP：`Authorization: Bearer` 常量时间比较（`GOLDENDIVE_MCP_TOKEN` ≥32 可打印 ASCII），失败 401；仅 `127.0.0.1`；stdio 同语义。
  - per-client token + app allowlist（OpenSkydive tokens/trust）：SHA-256 存储、fail-closed、热加载；非 MCP 路由 403。
  - **出站 provider/decider 白名单（egress）**：MCP caller 只能选择用户配置的 provider/decider，或在 `allowed_providers`/`allowed_deciders` 白名单内；loopback 例外；工作目录 TOML 不可信；未授权即拒绝且不回退到托管/默认 provider；`run_task`/`live.start`/decider 选型全部受约束。
- **A-04 统一 MCP 工具目录（16 个，逐项映射见 feature-inventory）**
  - 合并 OpenSkydive 6 + StarDive 11，去重 `observe`、`act` 后为 15，再加 `act_together`（2–5 计划/命名 cursor；upstream 仅 channel/delegate 暴露，直连 MCP 为 goldendive 新写）= **16**：
    - 执行：`observe`、`act`、`act_together`、`point`
    - 任务：`run_task`、`task_status`、`wait_task`、`tasks`、`stop`、`set_mode`
    - 状态/决策：`status`、`decide`
    - 发现：`list_apps`、`search_actions`、`get_action_guide`、`execute_action`
  - 传输：HTTP Streamable MCP `/mcp`（stateless JSON 响应）+ stdio 代理（服务不在时本地 Runtime 降级；降级不得丢 per-client grant 语义）。
  - 返回统一 `structuredContent` + 人类可读文本；`compact` 模式；错误 `isError`；与审批/任务/读写权限一致。
- **A-05 HTTP 控制面**
  - `/health`（版本/模型/lanes/ax_trusted/osa/反检测状态摘要）、`/agent`（start/steer/stop/intent/thread/decider/voice/task/early/memory + SSE `/events`，支持 Last-Event-ID/run_id 重放）、`/channel/attach|tools|call`、`/point/*`、`/voice/*`（含 `/voice/models/*` 安装/取消/删除/加载、`/voice/stream?fallback`）、`/agent/audio?ptt=1`、`/agent/voice`、`/agent/voice/preview`、`/providers/*`（含 list/set/test/use/remove）、`/browsers`、`/guides`、`/shutdown`。
  - **外部任务 API `/agent/task`（Core）**：`apps` 1–8 白名单 app；任何 run 进行中返回 **409** 且不打断；无 planner 返回 **503**；工具仅 observe/click/type_text/press_key/scroll/wait_for/open_app（禁 front/quit/draw/settings）；`max_turns` 1–40 默认 20；`max_seconds` 10–900 默认 300；`approve` = `acts|none`；`approval_seconds` 5–900 默认 300；输入步可挂起，`POST /agent/task/approve`；pending 含 `approval_id/name/args/app/target/secure_field`；不写线程/记忆；始终内置 planner；状态 running/done/error/stopped/timeout；保留最近 30 步。
  - `/agent` 与 `/channel` 拒绝 `Origin` 请求与非 JSON POST。
- **A-06 CLI**
  - `serve [--port]`、`mcp`、`run`、`doctor`、`status`、`logs`、`traces [show|path]`、`queue`、`models`、`replay`、`bench`、`speech-model`、`notes`、`update`、`restart`、`trust allow|revoke|list`、`token create|list|grant|revoke-app|revoke`、`channel claude|antigravity`。
  - 无 `login/logout/whoami/feedback`（官方账号功能不做）。
  - `doctor` 输出：helper 双后端/权限/session/vision `/models` 探测/provider/反检测状态；`queue` 主机锁/`--app` 临时授权/restart；`traces` 30 天/200MB/`--json`。
- **A-07 UI 链接与脚本化验收**
  - `goldendive://` URL scheme：settings/permissions/onboarding/whats-new/support/bar/hud/scale/set 等。
  - 启动参数（上游实有 + goldendive 新增）：`--show`、`--run`、`--settings-tab`、`--settings-search`、`--settings-sheet`、`--settings-section`、`--onboarding-page`、`--agent-menu-open`、`--voice-menu-open`、`--window-list`；goldendive 内部测试参数 `--e2e-test`（仅测试构建）。

### B. 安全与执行约束（单一真理源）

- **B-01 SafetyGate 四层顺序**
  1. 硬拒绝：危险 shell（`rm -rf /`、`curl|sh` 等下载即执行、PowerShell/cmd 混淆、启动关闭安全检查的 agent、平台规则）→ `deny`；规则表以 `gd-safety` fixture 为准，禁止用"等"含糊覆盖。
  2. 必须确认：键组合、held 键、删除/关闭/发送/系统快捷键、多行输入（含 Return）、agent 启动、平台 combos → `confirm`；多语种支付/删除确认。
  3. 风险 decider：仅 mutating 命令；5 级 score；阈值默认 0.6、超时 2.5s；超时/异常回退 `LocalDecider`；有答案但 score 缺失/NaN/越界 → `confirm`；无 score → `confirm`；决策问题固定为发送/删除/支付/凭据。
  4. 危险控件名 floor：AX title/label/help/id、dialog 文本、pointer 目标、focus 含 send/delete/pay/密码等 → `confirm`（Cancel/No 等退出按钮例外）；附加 floor：未知焦点、Return 可能发送、tab 后空格/换行、纯 space/return → 提高确认。
- **B-02 fast-path、顺序复检与 typed_line**
  - fast-path：规则 1–2 后，`press #N`/`type #N` 仅针对普通命名字段（非 textarea/combo/password、非 dialog、非风险名、无 held、无换行/控制字符）可零 decider 直接 allow；AX focus 失败回退普通门禁。
  - **typed_line**：本回合已键入累积内容（含未发送的文本）参与整行检查；任何 Return/换行/发送前必须按整行重新过门禁；含敏感/危险内容的整行拒绝或确认。
  - `ordered_verdict` 按命令顺序二次校验；并发评估的 fast-path 在按住键/鼠标后撤回为 confirm。
  - `unknown` 结果不重放；最近两回合同一动作跳过；`done` 后余行不执行，拒绝行后余行跳过；全回合拒绝/无可读行累计 3 次判 stuck。
  - 每回合最多 1 次重试（blip/不可读共享名额）；本回合已有命令进入 dispatcher 后不重试。
- **B-03 确认协议**
  - 发送前 `computer.safety.started`（带 target 供 overlay）；结束 `computer.safety.finished`（allow/confirm/block）；需确认时 `confirm.request`（`confirm_id/cmd_id/summary/countdown_s`：API/默认 60s；UI 设置可配 1–10s，悬停暂停计时）；`/agent/task` 的 `approval_seconds` 独立为 5–900 默认 300；客户端回 `confirm.reply {confirm_id, approved}`；超时 `None` → 拒绝；未发出再发 `finished{withdrawn:true}`。
  - `confirmations=false` 仅 owner 可关；仍保留 quit/close 确认与全部 deny。
  - owner 直接任务特例：可跳过 decider，改用 `action_approval`（支付/删除正则、Delete、多行、敏感 dialog、通用 OK + 敏感任务）；记录为特例并保留 fast-path 撤回。
  - 确认 UI 状态：三问（看哪个 app / 是否真操作 / 如何停）、确认条倒计时、超时即拒绝、Esc/取消撤回。
- **B-04 高风险、隐私与非交互安全**
  - 高风险应用硬拒绝：密码管理器（1Password/Bitwarden/KeePass/KeePassXC/Dashlane 等）、终端（Terminal/iTerm/PowerShell/WindowsTerminal/conhost/wsl/bash 等）、同意窗/logonui/CredentialUIBroker/LockApp、远程控制（mstsc/msrdc/AnyDesk/TeamViewer 等）；校验映像名/路径/AUMID/显示名；denylist 以 `gd-safety` fixture 为准。
  - 密码框永不输入；`fill_password` 仅从 Keychain 注入，不落日志；`typetarget` 返回 secure/focus_secure；helper 与服务双层拒绝；AX dump 显式遮盖 secure 值。
  - **SecureFieldMask（客户端帧级）**：上行帧编码前对聚焦安全字段 bounds 遮黑；无法判定/AX 关闭/网页 or iframe 超预算/`IsSecureEventInputEnabled` 时**整帧扣住不发**；后台扫描仅 best-effort 不作安全证明；Private 帧永不含绘制层。
  - 浏览器：默认开、每浏览器独立开关、开关热加载、配置损坏全关、首次使用提示、拒绝码 `browser_off`；`mcpBrowserControl` 为全局一次性授权、仅 App 写、可撤销（`mcp_browser_off`）；命令栏/委派免 grant；CDP loopback + lease。
  - chatguard 目标输入框/聊天对象校验；WeChat 仅前台白名单步骤；`hand_to_user` 暂停等人工验证；`keyguard`。
  - **自动暂停与隐私**：锁屏、显示器息屏、系统休眠、切换用户 → **立即**暂停聆听并关麦，唤醒后不自动恢复；静默聆听超时默认 5 分钟、可配 0/1/3/5/10（0=关闭），仅实时语音活跃且无任务/输入/审批时计时，环境低噪不重置、语音/转写重置；超时后暂停并自动收起小岛，显式唤起才恢复。隐私暂停触发同上；Private capture 绑定 pid+start。
  - **首次使用披露与接收方同意**：首次共享前逐字披露；按 provider/live/STT/decider/key 计算接收方；接收方变化重新确认；显示器布局变化复核；菜单栏显示接收方；首次 Demo dry-run 在同意前不得建会话/不得抓帧。
- **B-05 执行证据链（客户端/服务端必须履约）**
  - WireCommand 字段：`cmd_id/line/mode/target/element{table,n}/seq/frame_seq/frame_ts/epoch/elapsed_credit_ms/readonly_mode/ax_only/single_window/after_click/private_click_seq/open_folder/image`。
  - 能力位（非命令字段）：`input.bound_type`、`ax.controls`、`ax.controls.confirm`、`ax.directory`、`ax.directory.local`、`ax.directory.window`、`ax.query`。
  - 客户端必须复核：`frame_ts`/`epoch`（时间栅栏）、`private_click_seq`（Private 绑定 pid+start）、`single_window`、`after_click`、`readonly_mode`、`dir_local`/`directory_token`。
  - `CommandResult` 必须含 `ok/at`，可带 `observed`（AX/pid/HID、`text_target`、`text_caret`、`insertion_verified`、`directory_status` 等）；不回传明文密码/正文；`observed.via` 枚举（ax-press/ax-insert/pid-events/hid-events/overlay 等）。
  - ActionResult 5 态：`confirmed/partial/unverifiable/suspected_noop/refused`。
  - 只读模式硬拒绝码 `blocked_readonly`；陈旧 `stale_target`/`stale_context`；前台 `off_target_window`/`background_focus`。
  - StarDive Rust core 现有"只解析未执行"字段必须在统一 Rust 内核补齐，并建立逐端履约矩阵测试。
- **B-06 双层执行安全、IPC 与出站控制**
  - service 层 `highRiskRefusal`/`guardInputs` + helper 层 denylist/secure 字段拒绝（helper 当前缺失，须新写）。
  - helper IPC：请求级 token/HMAC；UNIX socket 0600 + 目录 0700；命名管道 ACL 仅当前用户 SID；单实例；结构化错误码（见 C-01）。
  - 出站白名单：见 A-03；任何未授权 provider/decider 直接拒绝、不回退；记录审计。
  - 所有安全/拒绝事件写 traces 审计（字段白名单/脱敏）；默认无遥测。

### C. macOS 执行层（原生 helper + 内核）

- **C-01 原生 helper 协议**
  - JSONL over AF_UNIX `~/.local/state/goldendive/native.sock`（0600，目录 0700）；Windows 以后命名管道 ACL。
  - 单实例 flock；同连接并发按 id；请求无服务端超时但 op 级 timeout/deadline；health 返回权限/pid/缓存/live 流数/session。
  - op 全集：`ping/health/reset/pid/quit/ax/frame/hash/windows/window/element/click/drag/scroll/type/typetarget/key` + goldendive 新增抓屏/显示 op：`screenshot/fullscreen/region/displays/display_frame/mirror_status`（参数/返回：display id、坐标原点、scale/旋转、镜像分组、离屏 Space、权限失败语义；`frame` 保留 max_width/ocr/stream）。
  - 错误码：`permission/needs_focus/not_found/invalid_args/unimplemented/screen_locked/failed` + goldendive 新增 `auth_failed/timeout/denied/unsupported/busy/stale`；保留 `code` 与文本前缀兼容（上游 `failed` 可能无 code）。
  - helper 启动：候选路径（显式 → App Contents/Helpers → /Applications → build dir）；`spawn` 脱离、继承 TCC responsible process；陈旧构建/权限刷新自动重启一次；退出/更新清理嵌套 helper。
  - 内部 control socket：`$TMPDIR/<uuid>.sock`（0600、随机、defaults 发现、`GOLDENDIVE_CONTROL_SOCK` 覆盖、长 TMPDIR 回退）；7 命令 `status/mode/mirror/vhid_status/inspect_windows/screenshot/synth_click`；仅 owner UI/CLI 可用；**不直接对模型开放**；`status`/`doctor` 只聚合只读子集给 MCP `status`；输出字段白名单与审计；路径/symlink/`..` 校验；跨 UID 拒绝。
  - 日志：`~/Library/Logs/<uuid>/<uuid>.log` 0700/0600 + `O_NOFOLLOW`；复制末 64KB 并脱敏。
- **C-02 AX**
  - dump 上限 1200 节点/深 24/列表 80 子；AXStore 每 pid 元素表；单调 `capture_id`；陈旧索引拒绝；owner 索引冲突拒绝。
  - 动作：`AXPress`、`AXConfirm`、`AXShowDefaultUI/AlternateUI/Pick`、右键 `AXShowMenu`、字段聚焦、行选择、菜单快捷键。
  - `MenuGuard`：禁止点菜单栏标题并 `AXCancel` 收尾；`AXManualAccessibility` 打开 Electron；媒体窗口标注；`AXScrollArea`/滚动条优先；`typetarget` 返回 `found/fields/focused_role/secure/focus_secure/source/refusal/role/label/multiline/window` 并支持歧义拒绝。
  - 能力位：`ax.directory`、`ax.directory.local`、`ax.query` 属 21 基线；`ax.directory.local` 签发 `dir_local-<UUID>` token，动作时重验，目录变化 fail-closed。
  - **目录/控件（Core）**：`ax.directory` 返回目录行与 `dir_` token；`ax.directory.window` 可按方向/应用缩小；`dir_local` 仅 Finder 本机普通目录；`open_folder` 绑定行+手势，后台普通打开走原生菜单、Drive 可激活但须前台复核，结果不明只观察不重放；`ax.query`/`ax.controls`/`ax.controls.table`；可见控件每轮最多 3 候选、350ms 预算、候选 45s 失效、选择后重查；仅消费/删除走单次授权卡，选择序号不构成授权（"对/允许本次"需麦克风证据+句号+最终转写）。
  - AX 只读绑定目标；密码字段/子树永不列出。
- **C-03 后台输入与前台输入**
  - 后台：`CGEventPostToPid`（windowNumber 91/92、hold_ms/modifiers/button/count）、私有 SkyLight（`SLEventPostToPid`、认证消息、`SLPSPostEventRecordTo` 激活/makeKey）、Chromium click primer；Electron 默认 SkyLight，失败回退 brief-focus（聚焦→粘贴板 Cmd-V→回读→恢复）。
  - 前台：`CGEventPost(kCGHIDEventTap)` 真实输入；Skypro HID 模式见 C-08。
  - 拖拽 14 步插值；scroll：AXScrollArea/scrollbar → SkyLight pixel wheel → `needs_focus`；wheel ≥14ms；每 pid 手势锁；`InputGate`。
  - 文本：AXSelectedText 插入并回读；失败逐字符带 windowNumber CGEvent Unicode；`\n/\t` 转键；Electron 强制回读；PartialLanding 补后缀/拒绝；虚拟编辑器识别、列表焦点拒绝、文件名选择、尾随换行。
  - 按键：xdotool 风格解析；**repeat 1–200**；临时切 AX main window；菜单快捷键；`copy X Y W H`：brain 裁当前帧 PNG 随命令下发，客户端只写剪贴板、不注入输入；回执 `via=clipboard/copied=picture`；dry-run 只报告，Guide 拒绝；无图/非 PNG/画面已变/写失败均拒绝。
  - `typetarget` 与焦点守卫：输入后若目标抢占前台且未开新窗/sheet/panel，恢复原前台；`focusTaken/focusMs` 返回；新窗/sheet/panel 例外。
  - **反检测边界**：键盘仅承诺前台；后台 PostToPid 键盘直通；鼠标 PostToPid 仅当前台同一窗口时可走 HID，否则 passthrough（不得把后台定向鼠标变成全局 VHID 点击）。
  - **微信窗口定向 / Device Hub**：`act {window:<title>}` 仅支持 type/key/wait，逐键校验窗口标题；Device Hub 坐标点击默认 `cmd`、`[]` 普通点击；iPhone Mirroring 列高风险。
- **C-04 应用/窗口/会话/生命周期**
  - 应用解析：bundle id/名称/路径；后台启动 `activates=false` 等窗 3s；InstancePick 主实例、WindowPick 主窗、WindowList；quit `NSRunningApplication.terminate` 拒绝 Finder/Dock/登录窗/SystemUIServer/CC/NC/WindowManager/自身。
  - **`open` 命令**：app / 文件夹 / `http/https/mailto` 链接；拒绝其他 scheme（`open_scheme_refused`）；IDN/TLD 校验；打开网页后回读校验。
  - 会话：`IOConsoleLocked`/`IOConsoleUsers`/`CGSession` → locked/not-on-console/no-session。
  - 安装位置迁移与多副本清理；同安装激活旧实例、异安装提示/终止；前置检查早于热键/overlay/brain；睡眠/锁屏自动暂停（B-04）；权限恢复 `tccutil` 管理员回退。
- **C-05 模式、确认与执行编排**
  - 四模式统一（A-02）；只读模式（A-02）；确认倒计时、Esc×2 停止、单次 Esc 清绘制、`KillSwitch`/`InputArbiter`。
  - 多 app lane：同 app shared 请求（纯指针/Excel 内容等）并发；type/key/AX index 独占；key=null 全局独占；跨进程 `desk` 前台锁；`live-queue`；`presence`。
  - `act_together`：2–5 计划、命名 cursor；不同 app 并发；同 app 仅 pointer-only 或 Excel 内容步骤并发（手势整段交替），typing/key/AX index 串行，draw 拒绝；结果按 cursor 返回；超时/失败隔离。
  - `hand_to_user` 暂停。
- **C-06 引擎步骤 DSL 与本地等待**
  - steps：`click`(index/[x,y], hold_ms 0–5000, count 1/2, option, modifiers)、`type`(12 字符分块)、`fill_password`、`key`(**repeat 1–200**)、`scroll`(分页 1 页循环)、`drag`/`strokes`、`draw`、`shift`、`locate_click`、`quit`、`wait`、`copy`、`open`；`core.*` 动作见 F-04；Excel/剪映为插件步骤。
  - `until`：steps 后最终条件；单步 `timeout_ms` 覆盖 plan 默认 8000；poll 250ms；`ax_contains`/`ax_absent` 对 AX 文本子串；`screen_changed` 对上一动作前 hash；`vision` 为本地 vision 的 yes/no；中断发生在 sleep/vision/动作间；失败按 ActionResult 映射。
  - `static_layout` 下连续 `locate_click` 一帧多目标 prelocate；`measured()` 坐标绑定最后窗口/size；`keepWidth`；ActionResult 归一化；`effect` 汇总；`timing{steps_ms,wait_ms,state_ms,image_ms}`；`capture_id` 返回。
  - 超时：executor 30s、launch 15s、vision 60s、planner 120s、stdio 15min；读操作失败重试一次，动作不重试。
- **C-07 输入路由与守卫**
  - 默认按目标窗口后台定向；`public`/`sky` 路由；Electron 默认 SkyLight + brief-focus 回退；ChromiumClick primer；`AXPointerFallback` 300 节点/深 16/0.65s 预算。
  - 高风险 deny、密码框、chatguard、WeChat 前台路由、锁屏守卫在进入 helper 前/helper 内生效（B-04/B-06）。
- **C-08 Skypro 反检测模式（可选，默认关闭）**
  - **接管范围与授权**：默认仅接管 goldendive 自身进程（PID + start time + SecCode 签名/Team ID 白名单）的合成输入；其他合成事件原样放行；系统级接管必须 UI 显式 opt-in；删除/禁用上游"所有 f41>0 全接管"与"f41==0 && f87==0 也 relay"默认行为；事件形状白名单（无 f40/51/91/92 定向字段、非 IME、非 SystemDefined、非离线）；鼠标/滚轮与键盘同样检查定向字段；relay 前执行密码/安全输入/高风险/锁屏/未确认动作硬拒绝；启用写审计；默认关闭。
  - **能力边界**：仅承诺前台、可由 USB HID 表达的事件（鼠标 move/down/up/drag/3 键、滚轮、ANSI/keypad 键、修饰键、6KRO）；Unicode/IME、SystemDefined、后台 PostToPid 键盘、后端离线为 native passthrough；**f87 缺失但在线仍重建 VHID**（不 passthrough）；`degraded` 为 goldendive 新状态：`degraded{reasons[],counts}` + UI 标记；非标准路径 IME 不旁路、蓝牙/绘图板/手势/consumer 键不支持（限制）。
  - **5 tap 管线**：HID/Session/Annotated 三层共 5 个 tap（HID head、Session head/tail、Annotated head/tail）；三前置（SR + AX + VHID ready）全就绪才启用；五 tap 缺一整体回滚/重试（同步等待 80ms）；陌生 tap 插入检测/重排限流（最小间隔 100ms、2s 内最多 8 次、退避 2s）；tap 禁用重启用/失败重建；旧 generation tap 直通不变量；5s（就绪）/1s（未就绪）健康巡检。
  - 字段语义与 f42 隧道：f41 来源 PID、f42 userData（TTL 1.5s）、f45 state、f87 registry ID、f40 PostToPid、f101 私有位、f7；出口断言 `f41==0 && f87!=0 && f42==0 && f45==1`，不符修正并计数；IME PID/启动时间缓存旁路。
  - 合成重建 76B `SDBridgeRequest` / 32B `SDBridgeReply`；root bridge → Karabiner v9（proto=7、5s 心跳）；256 槽队列合并/驱逐/epoch；光标闭环收敛（1px 微步/warp 回退/28→2/40 步/8ms）；6KRO+修饰；滚动 14ms。
  - **失败安全红线（"宁可不开，绝不错杀"）**：离线 fail-open 绝不吞输入；物理鼠标键/Esc 立即 `ResetAll`；鼠标 1.5s/键盘 3s 卡键看门狗；**显式输入租约可续期以覆盖 hold_ms（最大 5000ms），无租约仍按 1.5s/3s**；force-lock 状态机；退出 reset；不误杀音量/亮度/IME；不删除独立 Karabiner 安装；TCC 双保护。
  - **自身 tap 与 bridge 鉴权**：自身 listen-only tap（语音键/指针/测试）需注册识别，避免视为陌生 tap 触发 reseat；root bridge 增加请求级 token/HMAC 鉴权与审计（不限于同 UID getpeereid）。
  - **可见性 fallback**：若 `postToPid`/SkyLight 在某类事件不可见，标 `degraded.visibility`；后台继续走 OpenSkydive helper；不得将后台定向事件改走 HID；Go/No-Go 以真机 T2/T3 矩阵为准（见 docs/audit/phase0.md）。
  - **驱动**：Karabiner-DriverKit-VirtualHIDDevice **v9.0.0** 离线包；SHA-256 `854caad5ccd5bbcd06614bb7421b2202f328816cc3a14cb0a7fbb80c680fcc24` + Team ID `G43BCU2T37` 双校验；root staging/TOCTOU 防；UUID 化 support/LaunchDaemon/socket/manifest（8 键）；失败回滚；复用既有 `org.pqrs` daemon；`--allow-uid`；安装 flags `--skip-activate/--reinstall-driver`/本地 pkg；卸载 `--driver-only/--skip-deactivate`、仅 `SDInstallKarabinerPkgInstalled=true` 才反激活/清驱动、旧静态路径清理、降权清用户残留、`pkgutil --forget`、保留独立安装；驱动扩展授权进权限引导。
  - **TCC/进程归属**：SR/AX 由 goldendive 签名 app/原生 helper 作为 responsible process 持有；bridge/驱动不持 TCC；实时引擎随常驻服务而非窗口生命周期，关窗仍保护；录屏重启，AX 热生效；TCC 清理双条件（`/Applications/goldendive.app` 或该路径不存在且新子进程未授权）；权限撤销即时 disarm。
  - **macOS 兼容层**：集中 `sd_macos_compat` 策略：macOS 14 `slsCaptureOpts=0x4`；15/26+ `0x5`（0x4 会空帧）；SystemDefined 从 Annotated 排除并在 Session 归一；启动日志输出策略摘要；14/15/26 三版本回归测试。
  - 镜像与计数：见 D-07；`status`/诊断接口暴露 `frames/captureCalls/captureFails`（goldendive 新增字段）。
  - 历史移除能力（humanized cursor、opt-in Rust 助手、Mode 1/CH9329）不在基线，不纳入 1.0。

### D. 看屏、视觉、多屏与镜像

- **D-01 抓屏**
  - SCK 单窗口 + 全屏 + 区域 + 多显示器；`max_width`；PNG/JPEG；FNV-1a 32 位 hash；失败重试一次；离屏/其他 Space 可操作错误。
  - 分辨率：默认长边 1280；可配置至 2048；inspect 上限 4096（不把 2048 写成固定能力）；整数倍缩放；降采样。
  - 新 op 语义（见 C-01）：display id/坐标原点/scale/旋转/镜像分组/离屏 Space/权限失败；`screenshot/fullscreen/region/displays/display_frame` 返回按 display 句柄与区域像素断言。
  - Apple Vision OCR：zh-Hans/zh-Hant/en-US；返回 `{text,x,y,width,height,confidence}`（像素坐标）。
- **D-02 实时流/指示器**
  - `frame {stream:true}`：fps≤30、`seq/after/unchanged`、JPEG/PNG、FNV 去重；`min_tiles` 32px TileDiff 默认 0；首帧 600ms 回退单拍。
  - 共享指示器：2×2@1fps 单窗口 SCStream 触发系统紫标；4s linger；无请求 60s 自动停；用户从紫标停止后不再标记；`GOLDENDIVE_INDICATOR=0` 可关。
- **D-03 帧差与多屏**
  - 帧差两套口径不可混写：Python/CLI 回退 `ChangeGate` 96×60、阈值 1.5、心跳 2s；macOS 客户端 `FrameGate` 256×160 采样、阈值 6；Skydive 本地 30fps；默认 4fps、JPEG 0.7；服务端重复 seq 丢弃。
  - Metal 32×32 RGB tile diff（`tile_grid` 3072B、`tile_diff_ratio`、`tile_rgb_diff_ratio`）；遮罩后像素计算。
  - 多屏：2–64 独立画面、镜像分组、操作屏优先、参考屏只读 1fps/480px、无坐标映射、隐私暂停、`live.shared-displays`；`screen.segments.v1`：8KiB 段等待、≤4MiB body、1.5s 超时、2048B 元数据、参考屏每轮 2–3 张+缩略图、像素差阈值（12/千分之一/1024）、≤3 参考图/≤2,097,152 px、本地 SenseVoice 750ms 静音复检、屏号语义、只发送已选屏、低带宽优先级、布局变化停会话。
  - 视觉预算：`cruise 768 / inspect 2048` 是视觉 token 预算；inspect 抓拍长边 2048px 是另一个参数（上限 4096）；不可混写。
- **D-04 Vision grounding**
  - Provider：OpenAI 兼容/Anthropic；`ask(image,prompt,{system,done,maxTokens})`；60s 超时；流式 SSE 早停；`fallbacks` 链。
  - 多目标：batch/parallel/sequential（默认 batch；数量不足回退 sequential；batch `maxTokens≥24n+32`）。
  - 坐标约定：norm1000/norm1000yx/norm1/pixels；解析 labelled JSON/x-y/裸对；`toPixels` 轴交换/缩放/边界丢弃；PNG/JPEG 尺寸自解析；`TokenMeter`。
- **D-05 Point 与标注**
  - 两个 Point 开关默认关、仅用户要求触发；批次 10 分钟或转发即关；产出 `01-shot/01-marked/01-closeup/notes.md/batch.json/forward.md`；`early` 原图先落盘、`/point/describe` 重绘。
  - 每屏 screenSaver 级非激活点击穿透面板；point shots 编号红环/说明/裁切/notes；`mark_screen` ring/box/arrow/underline/cross/strokes（ring 默认 6s，2–30s）；forward 到 orca/terminal/model/app（background/paste 规则、app 最多 4 图、焦点/剪贴板恢复、不按 Return）。
- **D-06 绘制、ink、canvas 与覆盖层隐身**
  - **draw**：15 种形状/动作（box/highlight/circle/ellipse/line/arrow/stroke/step/label/card/text/pen/marker/erase/answer，`highlight` 保留别名）+ `clear`；每轮≤12 条、10s≤24 条、**keep/@id 保留≤8 个**、答案卡≤2/轮、**屏上总元素≤24**；card≤600 字、answer≤4000 字、stroke 2–48 点；`@id`/color/keep/width 1–24/speed/icon 选项；`ink.norm1000`；元素跟随；不盖密码框；单次 Esc 清绘制；`draw.event` 回报。
  - **canvas**：`canvas.detect`（最大纯色矩形）、`canvas.draw`（前台+desk 锁+自动 fit/smooth、PencilKit 必须 draw）、`canvas.strokes`（后台 shared）；仅用户要求画图时可调用；超边缩放/居中/并发/前台恢复。
  - **覆盖层隐身**：Overlay/Draw/Island/确认条/Point/permission-helper 默认显式 `sharingType=.none`，对屏幕共享/系统录制/模型抓屏不可见；设置"让模型看到浮层/绘制"默认关；仅 `captureMode == .screen && !isPrivate` 开启时绘制层以 `.readOnly` 进入帧并通知抓屏、重发窗口清单；Private 帧永不含绘制层。
- **D-07 Skypro 受保护窗口镜像**
  - SCK 优先；检测 `sharingType=none` 切 SkyLight 镜像。
  - 全局模式（无按窗选择）；发现：on-screen only/ExcludeDesktopElements；sharingState=0、layer 0–19、尺寸≥40×40、alpha≥0.05、排除表 14 项（Dock/控制中心/自身等）、自身 PID 跳过、CG+SLS 双判；跟踪≤32、镜像≤64。
  - 渲染：无边框、不抢焦点、`ignoresMouseEvents=YES`、`sharingType=ReadOnly`、同层 `NSWindowBelow`/`SLSOrderWindow` 置目标下；CG→Cocoa 适配；保护窗口 chrome 拖拽判定 + 80ms 抑制、移动中隐藏不抓帧；重排重试≤3；E-core 自适应 3–50Hz（拖拽 50Hz/前台 30FPS/短空闲 ~7Hz/深空闲 3Hz/后台 1.25–3Hz/无窗 1.25Hz）；多屏归属；`frames/captureCalls/captureFails` 暴露诊断。
  - **显式 sharingType**：所有浮层（overlay/draw/island/confirm/point/permission-helper）显式 `.none`；HUD/output 的取值由 PoC 确定并以探针验收；上游未设置的窗口不得假设默认值。

- **D-08 指针通道（StarDive Dexter）**
- 统一 `point` 工具语义：优先目标定位/指针通道（`point "instruction"`）；OpenSkydive 的截图标注/转发走 `execute_action` 的 `point.capture|list|forward`（D-05）。
- `point "instruction"`：单目标 app + pointer lane；DexterPointer 客户端连接 dexter-server（protocol 106 msgpack）；虚拟光标；帧盾/Private 绑定；配置 `pointer/dexter_url/pointer_guard_box/max_seconds/max_presses/cleartext`；MCP `point`；CLI `--pointer` 与 `doctor` 探测；超时/拒绝/不可用降级；仅用户要求时触发。

### E. 语音、实时语音与模型

- **E-01 语音输入**
  - 连续实时语音（主）+ PTT（可选；仅非实时/非 Skydive 模式；实时模式退役 PTT 快捷键）+ 文字 + 命令行；语音键：左⌃默认、Fn、左/右⌥、右⌘、Off；一下开听/一下发送、按住说话；按住期间其他键取消；语音模式停顿 1–4s（默认 2s，0.5 步长）且需识别器 finalized；噪声底约 10s 自适应；tap/hold/tap-to-send 行为按模式矩阵验收；快捷键冲突检测/回退/录制。
  - 协议事件：`input.text.append`、`input.audio.end`、`live.start/stop`、`media.frame.meta`、`ax.result/elements`、`memory.set`、`routines.set`、`answer.insert`、`draw.event`。
  - **实时音频监听 `/agent/audio?ptt=1`**：PCM16 16kHz→brain/listener；命令 `start_task/steer_task/stop_task/not_for_me`；5s 预缓冲；`SILENCE_MS=500`；10min/3 次失败重连；自动增益。
  - **停止/暂停语义**：双击 Esc = 停任务 + 关麦 + 原地暂停 + 6s 收起；"停止监听"不停止任务；"停止任务"独立；单次 Esc 清绘制。
- **E-02 STT**
  - 本地：SenseVoice（sherpa-onnx）、Qwen3-ASR（Apple Silicon MLX）、Whisper（强制 loopback/忽略代理）；本机 SFSpeech 回退（`requiresOnDeviceRecognition`，绝不转 Apple 服务器）。
  - 云端：OpenAI/Groq/Gemini/Ark/DeepSeek/Bailian/openai-compatible；OpenSkydive 兼容：Apple/Doubao/X-ASR/Parakeet（保留适配器）；`DASHSCOPE_API_KEY` 等 env/Keychain。
  - 管线：EnergyVAD/SpectralSileroVAD/onset；`stt_early` auto/on/off（auto 仅本机）；部分转写提前触发；中文等最终转写；`MAX_TALK_S=120` 截断报错；`clean_transcript`、停词直接 stop、`audio.fallback_id`；词表/产品词保留；意图/重写；语音 fallback。
  - 本地语音模型管理：`/voice/models/*` 安装/取消/删除/加载；本地模型 URL/文件夹添加、SHA 校验、runtime 下载；`/voice/stream?fallback`。
- **E-03 TTS**
  - macOS 默认本机 AVSpeech（用户开启）或 OpenAI `gpt-4o-mini-tts` 可选；live 走 `voice_out`；`say` 是协议事件（不是 `/usr/bin/say`）；系统 TTS 只作离线兜底（可配置）；回声过滤/barge-in；不泄露语音内容。
  - 朗读反馈：进度播报（Spoken feedback）；音色目录与 `/agent/voice`、`/agent/voice/preview`、Settings›Voice›Voices；`speech_fallback`/`audio_end_id` 事件；不阻塞任务。
- **E-04 快捷与例程**
  - instant 多语快捷词（open/scroll/tab/zoom/find/click/type/again + 中文映射）；15s 重复窗口；零模型；语言识别。
  - routines：name≤80、request≤512、target≤256、steps 1–40；最多 32 条；step 只存 action/role/label/word（不存坐标/按键序列/模型打字文本）；`run <name>`；缺失步骤回 planner；**1.0 必须补客户端实现**。
  - app-notes / instructions（只影响提示，不改安全）；Memory 见 F-05。
- **E-05 实时语音 / Skydive 运行时（1.0 核心）**
  - 双主通道：Qwen Direct（DashScope，基线模型 `qwen3.8-omni-flash-realtime`）与 Seed Realtime（火山 `SEED_REALTIME_API_KEY`）。
  - 共享 Skydive 运行时（必须）：DSL StreamParser、SpectralSileroVAD/EnergyVAD/onset、barge-in/stop 词（停/停止/别动/取消/stop/cancel 等中英语义）、overlay/ink、TileDiff+ROI、cruise 768/inspect 2048 双预算、四表 SQLite 记忆（tasks/files/history_items/history_blobs；7 天 TTL、256MiB、加密/脱敏/GC）、主目标保护（steering 不覆盖 primary goal，完成/取消才清）、16px 点击簇防打转（同区域连续两次无进展点击阻止第三次并强制 inspect）、断线/30s idle/重启从 checkpoint 续接、清除记忆同步撤销旧语音回填与在途任务历史、CUA `run_code` 编译、wake/VoiceContext、Seed trace 白名单/Flywheel/private replay、`bypass_gate` 仅评测。
  - **重连**：1→2→4→8→16→32s 指数退避，稳定 30s 重置；重连前复核会话/模型/共享范围/授权/麦克风；不重放断线音频/工具调用/历史转写，重连后重取画面；未确认动作不补发；关麦取消重试；鉴权失败不重试。
  - **唤醒**：本地 24kHz PCM 检测 + 500ms 预录 + 20ms 包；约 5s 静默收束（不是固定唤醒词）。
  - 可选 live 适配器（BYOK/架构保留）：Seed Agent、Ark 按句/`ark_seed`、Gemini Live、OpenAI Realtime、Gemini Interactions、Qwen Omni、`qwen-omni`；CUA/本地 visual；`live.state/transcript/activity`、`live.video`。
  - **本机 Skydive Replay（SD-47，opt-in 诊断）**：默认关；开启后可录制麦克风原声、共享画面、模型消息与动作，生成 `run-…/index.html` 与 `ep-…`；红色计时；停止监听/Esc/断线继续；100k 事件/256MiB 上限；未加密警示；与诊断包隔离；留存/清理策略。`VoiceContext`/Seed trace 为 content-free；Replay 单独规定原始媒体留存。
  - 实时视觉：SeedView 屏号/视口 2fps；Gemini/OpenAI/Interactions 视频帧；Qwen 帧+ROI；`deepseek_vlm` 归 planner/vision（不是 live adapter）。
  - 多屏参考屏只读（D-03）；唤醒/语音上下文 VoiceContext 16k token 预算；VoiceContext 不存原始媒体/参数（Replay 单独 opt-in 留存）。
- **E-06 模型 Provider / Decider / Relay**
  - Providers（22）：openai、anthropic/claude、gemini、openrouter、ark、bailian、deepseek、vercel、openai-compatible、ollama、lmstudio、vllm、chatgpt/codex、fake；live: openai-realtime、gemini-live、gemini-computer-use、seed-realtime、qwen-direct、ark、qwen-omni；Raixis 走 N-05 排除。
  - Deciders：local/structured/openai/gemini-decision/jev/nemotron；问题固定（发送/删除/支付/凭据）；畸形/超时即 confirm。
  - **Relay/自定义 API**：Settings›Model›Relays 与 `providers.list/set/test/use/remove`；OpenAI/Anthropic 格式 + `auto` 检测、base URL 归一、测试 `max_tokens=1`（reasoning 模型拒绝时重试 512）、列模型；fallback 顺序与 401/403/404/408/409/429/5xx/529 触发；失败 provider 冷却 60s；key 入 `provider-keys.json`（0600）/Keychain、不落日志；app token 只能 list。
  - **命令行模型/思考切换**：整句 `切到 sonnet` / `thinking off` 才触发切换；按 provider 的 reasoning level（fast/balanced/thorough: off/low/high）；无模型轮次即时切换。
  - 默认（自编译/开源）：BYOK 或 `ollama:qwen3-vl:4b-instruct` + local decider；无官方默认托管。
  - 密钥：Keychain（macOS）/env；不落盘明文；`GOLDENDIVE_KEY_<NAME>` 注入；`provider-keys` 缓存。
  - 首启向导：本地模型一键安装（含 URL/文件夹添加、SHA 校验、取消/删除、runtime 下载）+ BYOK 配置 + provider fallback 链；无账号/credits。
- **E-07 语音前端/协议**
  - `voice_out` PCM16 / `say` 文本；`audio_in` 24kHz；语音状态 label 集合（Listening/Thinking/Working/Paused/Waiting…）；`speech_fallback`、`audio_end_id`；语音键/静音/会话状态；`live.state/transcript/activity` 事件；TTS 播放与 barge-in 反馈。

### F. Planner、Agent、验证、任务、记忆与策略

- **F-01 StarDive Brain**
  - 流式逐行解析（StreamGuard：同偏移去重、乱序等待、重启校验、分歧停轮）；逐行提前入队 + 并发 `gate.assess`；dispatcher 串行执行回执/读回；keeps_app 稳定连续派发；提前完成（`_early_done` 0.8）+ `_verify_done`；每回合最多 1 次重试（blip/不可读共享，已派发不重试）；重复动作跳过；done 后/拒绝后余行处理；回合预算与动态延长；mode-specific prompts/guide whitelist；只读意图护栏（A-02）。
  - 失败分类/恢复：`failure_message/failure_note/recoverable`；provider fallback；stuck 判定（3 次拒绝）。
- **F-02 OpenSkydive Agent**
  - AgentRun loop：preflight、screen summary、Budget/token 预算（替代 credits）、turn/time/token 限制、steer inbox、stream tool calls、同 app 串行/不同 app 并行、无 app 屏障、thread projection/prefix 稳定、图片裁剪、413 缩图、abort/continue、budget settle。
  - 默认值：speed fast/balanced/thorough → maxTurns 40/60/100，reasoning off/low/high；MAX_WORKING_TOKENS 32768；image token 1000；STALL_TURNS 5；循环检测 MAX_CYCLE 12 × REPEATS 3、至少 6 回合；默认上下文 32768；agent-memory 最近 8 次运行。
  - 语音前置：`early` 部分转写提前执行（STABLE_MS=600；控制台永不提前；改口撤回只关本轮自开且未触碰窗口）；`clarify` 歧义先问（TTL 60s、真实词冲突集合、首轮禁工具）；`cutoff` 输出截断自动续写 MAX_CONTINUES=3；屏幕窗口上下文 MAX=8。
  - 回合末：按 app reset、record、Verifier.note、highRiskStop、closeEarly、空回复 nudge、Verifier.review（observe 提醒、judge 裁决、idle/webcheck）。
  - Verifier 盲判（只看用户请求+BEFORE/NOW，不看 planner 自述；DONE/NOT DONE；最多 2 次）；`mergeSteps`、`skipClosing`、closing readback（仅 native-tool 回读成功可结束）；failureKind（quota/credits/plan/key/model/busy/timeout/local/network/error）；CloudFallback 改 BYOK 备用 provider 链；delegate verdict。
  - **内置 agent 工具与行为**：工具集按上游 tools.js；`activate_app`/`quit_app`/`draw` 未提及不暴露；`open_app` 默认后台；前台意图门控（未要求前台不切）；连续 5 失败或 12-turn 循环 3 次 pause，continue 续线程；`/agent` 全部 HTTP/SSE 事件（Last-Event-ID 重放）；`/agent` 的 steer/stop/intent/thread/decider/voice/task/early/memory。
  - **Observer / Playbooks / Resident / Standby**：playbook 前置 `triggers`、≤8000 字、每指令重读、优先级本机>同步>内置；内置 skill 仅无用户匹配时；observer 阈值/后台/失败保留原文/陈旧 pending 不应用；resident 仅 `{shift}` 后 15 分钟内且仅方向+量；standby 150s，未读消息时禁跑；本地 Skills 复用同格式。
  - Delegate：`/channel/*`、DelegateRun、DelegateOutcome.verdict；`channel` 握手/attach/tools/call、standby 切换、resident；Claude Code/Antigravity 为 built-in deciders；OpenCode/Codex 为 MCP 客户端。
- **F-03 Act 引擎**
  - 见 C-06；ActionResult 5 态/resultForStep/resultForError/stepNote/effect/timing/capture_id；`until` 精确语义；`prelocate`/`static_layout`/`keepWidth`；`window` 语音/微信特殊步骤；`act_together`（C-05）与 `copy`/`open`（C-03/C-04）。
- **F-04 原生快捷核心工具（`core.*`）**
  - **10 个工具的真实 action/参数/readback 表**：

| 工具 | 真实 action / 枚举 | 关键参数 / 说明 | readback |
|---|---|---|---|
| `system_appearance` | `mode`: dark/light/toggle | — | 外观状态回读 |
| `files` | `list` / `rename` / `read_pdf`（`rename_all` 为 merge 内部态） | path；renames `[{from,to}]`；相对路径查 ~/Desktop、~/Documents；禁止 .ssh/.gnupg/.aws/.kube/.config/Keychains | list/rename |
| `reminders` | `add` / `list` / `complete` | title、due_date、due_time、list、notes | add |
| `shortcuts` | `create` / `list` / `run`（`sign` 是 create 内部步骤，不是 action） | name、actions[{type: show_result/show_alert/show_notification/speak_text/open_url/text,...}] | create |
| `numbers` | `create_table` / `read_table` | rows 2D | create_table |
| `pages` | `write_document` | text、save_path、open_with(merged) | write_document |
| `textedit` | `write_document` | text、save_path、open_with(merged) | write_document |
| `quicktime` | `info` / `seek` / `sample_frames`（`find_color` 是 merged step） | seconds、pause、start/end/count 4–25 默认 16 | seek/find_color |
| `keynote` | `update_chart` | chart_type(bar/column/line/pie/area/scatter)、legend | update_chart |
| `hand_to_user` | 暂停/继续 | reason、app | 无 |

  - `sh` 为内部安全 helper 不外露；路径限制与 `.ssh/.gnupg/.aws/.kube/.config/Keychains` 禁止共享。
  - Apple Events 快路径；readback（真实读盘/AppleScript/UI 回读）仅成功可结束；文件写路径限制 home 内、禁止 `.ssh/.aws` 等；`sh` 受控；全部进 `core.*` 发现目录。
- **F-05 任务、历史、记忆、策略**
  - TaskStore SQLite 三表：`tasks` / `notes` / `history`；WS 会话默认 `:memory:`，CLI 用 `data_dir/tasks.sqlite`；任务 ID 全局递增。
  - `_history`：同模式 30 分钟 TTL、最多 6 条；Guide history 6 对；切模式丢弃；`memory.set` ≤2000 字围栏为不可信数据；app-notes/instructions；VoiceContext（16k token 预算）；`fastbrain-memory.sqlite` 四表（7 天 TTL、256MiB、脱敏、可选加密）；memory 撤销/清理；agent-memory 最近 8 次运行与线程 observations/currentTask；routines（E-04）。
  - 主目标保护/steering 分离；16px 防打转；checkpoint 恢复主目标/失败/动作；清除记忆撤销旧语音回填/在途任务历史/旧回复。
  - 本地策略框架（`strategies`）：Registry `requested/read/choose/verified/result/max_steps/max_seconds`；2048 为首个策略（像素+同帧控件读棋盘、expectimax、每步读回核验、未确认/共享变化即停、游戏状态不入例程）；provider 无关化列为 Core。
  - Trace：本地 JSONL 30 天/200MB；usage 本地统计；Seed trace 白名单；replay/private replay/flywheel。
- **F-06 自配置、权限预检、首启与服务监督**
  - self-config：`open_settings`、`resize_bar`、`place_bar`、`change_settings`、`product_docs`；危险/付费调用前 permission preflight；浏览器开关只由 App 写。
  - 首启：本地模型下载/BYOK 向导/fallback 链；无账号。
  - 服务监督 Supervisor：优先复用已有 `/health`；否则启动内置服务；端口 18790 起、占用时向后找 ≤100 个（`--port` 钉住则不换）；崩溃退避 2s→60s；正常重启 0.3s 后立即；停止先 SIGTERM 等 ≤3s；退出清理嵌套 helper；离线日志/诊断包。
- **F-07 动作发现**
  - 4 工具渐进流程；可插拔 `ActionCatalog` registry；核心目录：`core.*`（F-04）、`canvas.*`（D-06）、`desk.*`（多 app 状态/锁）、`point`、`providers`；不内置 Excel/剪映条目（Plugin）。
  - 1.0 交付插件 SDK + 至少 1 个示例插件包（Excel 或最小示例）可加载/执行；剪映插件包可 1.1。
- **F-08 只读意图与策略执行**
  - 只读意图（A-02）；策略 Registry 与 2048 策略见 F-05；策略运行期间只观察驱动、每步核验、未确认/共享变化即停；不写例程。

### G. 浏览器、Channel 与发现补充

- **G-01 浏览器控制**
  - 默认开、每浏览器独立开关、开关热加载、配置损坏全关、首次使用提示、拒绝码 `browser_off`；高风险应用拒绝；Chromium DevTools 端口 CDP（clickText/type/租 tab），失败回退 native；`web-route`；CDP loopback + lease 到期；`mcpBrowserControl` 全局一次性授权、仅 App 写、可撤销（`mcp_browser_off`）；命令栏/委派免 grant。
- **G-02 Channel / 委派**
  - Claude Code（`goldendive claude`）、Antigravity（`goldendive antigravity`）；channel hub、standby、resident；decider 仅这两类；OpenCode/Codex 为外部 MCP 客户端（不虚称 channel）；attach/tools/call 协议、超时/失败/standby 切换规格（≥版本化 JSON/SSE 事件；delegate idle 180s；stdio 15min）。
- **G-03 发现目录与插件**
  - `ActionCatalog` trait/registry；内置 core/canvas/desk/point/providers；Excel/剪映/其他垂直能力为独立可选插件包/skill；1.0 交付插件 SDK + 示例插件（F-07）；`execute_action` 的 action id/catalog 版本/guide 读取。

### H. UI/UX（全新设计）

- **H-01 技术栈**
  - Tauri 2（Rust 宿主，进程内调 `gd-core`）+ React 19 + TypeScript + Vite + **Glisse 1.0.2** 主组件库/设计系统；CSS Modules/原生 CSS + `--lg-*`；不引入 Tailwind/shadcn/其他 UI kit。
  - 遵循 Glisse：`data-glisse-backdrop`、backdrop 同源/CORS、border-radius 决定形状、`onValueChange/onCheckedChange/onOpenChange`、`variant="filled"` 主按钮、`destructive`、`loading`、图标传 SVG、`--lg-*` 主题、明暗通过 `data-theme`/系统、不手写 blur。
  - macOS 原生能力：Tauri 窗口 + `objc2`/少量 Swift 插件实现非激活面板、screenSaver 级 overlay、点击穿透、多 Space、多屏、菜单栏/托盘、全局热键、NSVisualEffectView 底层（玻璃透桌面场景）；Phase 0 spike 结论落 ADR-0001。
- **H-02 窗口、页面与功能**
  - 主窗口 Dashboard：任务、历史、轨迹、模型/provider、服务状态、诊断、离线日志、设置/权限/关于。
  - HUD 命令栏：非激活 floating、run 阶段 idle/running/queued/finished/failed 与聆听独立、输入 fresh/steer/continueLast、⌘N 新任务、⌘=/+/-/0 缩放 70–160%（步长 10%）、点击才取 key、拖 ≥3pt、点外关闭空闲栏、Esc 顺序先停听→停 run→关、默认指针屏顶中/记忆左上角并夹边、队列、快捷键录制、命令历史。
  - Overlay 覆盖层：多屏、透明、点击穿透、贴边折返、不抢焦点、绘制/标注/确认高亮/预演；host 点击接管仅 pill；默认 `sharingType=.none`。
  - 灵动岛/状态胶囊：11 态（隐藏/邀请/就绪/输入/听/处理/工作/审批/回复/完成/问题）、字幕、确认倒计时、超时=拒绝、VoiceOver；双击 Esc 暂停 6s 收起。
  - 权限引导：顺序 **AX → 录屏 → 麦克风 → 输入监控** + 驱动扩展（与 AX 重复授权策略、`tccutil` 白名单明确）；仅 AX/录屏可拖；授权不弹系统 alert，打开系统设置并停靠 helper；**权限引导 HUD（新设计）与拖拽 helper（平台行为：0.4s 轮询/10s 自动关）分开实现/验收，不强制套用 Skypro 的 60fps/15Hz/10Hz**；仅系统设置或自身前台显示、关闭自动消失、上下翻转/夹边；断点恢复、授权后重启、权限撤销恢复、`tccutil` 重置管理员回退；Skypro 三态菜单图标（0/2、1/2、2/2 对应 SR+AX）。
  - 菜单栏/托盘：状态图标（三态准备度）、暂停/停止/打开 HUD/设置/历史/退出；Dock 交互、登录项；三态图标（0/2、1/2、2/2）。
  - **Settings 14 面板**：General、Safety & Privacy、About、Shortcuts、Voice、Skills、Memory、Model、Connected Agents、Service、Permissions、Browsers、History/Traces、Support（本地诊断/反馈）；移除 Account/Purchase/credits；Skills/Memory 本地化；搜索；`goldendive://set`；Connected Agents 预设（Claude Code、Codex、OpenCode、DeepSeek Harness、Cursor、WorkBuddy 等 12 个已验证客户端）。
  - **Onboarding 7 页**：欢迎 → 首次披露/接收方同意 → 模型-BYOK → 本地模型下载 → 权限（4 项 + 驱动扩展）→ 语音 → 快捷键；门槛页不可跳过；重启恢复不隐含同意；完成需 consent 覆盖且门槛均 seen；断点恢复、可选练习任务；同意前不建会话、不抓帧。
  - 输出卡/字幕/转录/答案卡/多 agent 光标 companion（多屏坐标正确）；输出卡 20s（2–60）淡出、悬停暂停/离开重计、sign-in/allow/转录/可 key/排队不消失、透明边穿透、默认栏下/动作点、拖动固定；任务板（最多 4 行、6s 无步骤判完成、20s 移除、多余 +N）；Point overlay（每屏 screenSaver 非激活点击穿透、标记 3s 淡出、指针上下文跳过自身忽略鼠标窗口）；What's New（静态）；离线日志导出/脱敏；Agent 菜单（模型/思考/速度/decider）。
  - 启动参数/URL scheme/窗口列表；脚本化验收；截图回归。
  - 首次使用披露/接收方同意相关 UI：首次披露、接收方变更提示、布局变化复核、菜单栏接收方、未同意零抓帧。
- **H-03 交互不变量（必须保留，Glisse 重做按行为验收）**
  - Overlay 不抢焦点/点击穿透/贴边折返；仅 pill 接管鼠标；Overlay/Draw/Island/确认条默认 `sharingType=.none`，设置"让模型看到浮层/绘制"默认关，开启才 `.readOnly`；Private 永不含绘制层。
  - 确认超时=拒绝；确认 UI 默认 3s（1–10s，越界夹紧、悬停暂停本地计时、`requestWindow` 到期不可暂停、`manualOnly` 禁 hover）与 API 默认 60s（`/agent/task` approval_seconds 5–900 默认 300）并存；拒绝始终计数；批准仅点击/键盘、注入/过早点击忽略、"允许本次"无 Return、Esc=拒绝、语音确认不可用提示、VoiceOver 播报倒计时。
  - **三问（可测字段）**：ready/approval/history 必须显示 ①看哪个 app + 接收方 ②动作 + 麦克风态 ③停止/拒绝路径。
  - **六时钟**：see/send/think/act/app/check；`act` 展示时拆出 `waiting`（`act-waiting` 与 waiting 分列）；totalMs 求和；展示位置必须定义。
  - **Esc 矩阵**：单次用户 Esc → 停朗读+清 ink/绘制（不吞普通 Esc、不把停止监听当停止任务）；1s 内第二次 → killAll（停任务/审批/采集、label→paused、实时语音 listeningPaused）；confirm 中 Esc=拒绝；文本输入/弹窗焦点按归属处理；HUD 顺序先停听→停 run→关。
  - 权限拖拽；确认条倒计时；绘制不盖密码框；答案卡复制/滚动；历史/轨迹可回放；Onboarding 断点恢复；VoiceOver/键盘/减少动态/增强对比；系统明暗跟随。
  - 语音波形/静音指示；回声/噪声提示；barge-in 反馈；停止监听≠停止任务；双击 Esc 暂停 6s 收起；失败/降级提示（反检测 degraded、权限缺失、模型不可用）。
  - 首次共享前披露与接收方同意（同意前不建会话、不抓帧）；接收方=planner/live/STT/decider/key 并集，loopback/本地模型不列；接收方/布局变化再确认；菜单栏显示接收方；旧 consent 迁移。
  - 模式×按键矩阵：非实时/非 Skydive 模式 PTT 可选；实时/Skydive 模式退役 PTT 快捷键，连续语音与 PTT 不同时占用同一键；语音键五键+Off；停顿 1–4s 默认 2s（0.5 步长）且需识别器 finalized；噪声底 ~10s 自适应；STABLE_MS=600 与停顿阈值分开。
- **H-04 语言/主题/无障碍**
  - en / zh-Hans / zh-Hant（跟随系统/可切换）；明/暗主题（亮色新设计）；无障碍检查项：VoiceOver 标签、键盘可达/顺序、减少动态、增强对比（目标 ≥4.5:1）、Glisse 自带 reduced transparency/increased contrast/reduced motion 不重复实现；无障碍测试为发布门槛。
  - 不搬任何旧品牌资产：图标/Logo/截图/营销站/Payment/Brands 全部原创。

### I. 工程、测试、发布与运维

- **I-01 仓库结构与 crate 映射**
  - Rust workspace：`gd-protocol`（协议类型/事件）、`gd-safety`（SafetyGate/审批/egress）、`gd-core`（DSL/engine/lanes/desk/executor 接口）、`gd-platform`（平台 trait/路径/helper 发现/平台实现）、`gd-model`（provider/streaming/decider）、`gd-vision`（grounding/OCR 接口/token meter）、`gd-agent`（planner/verifier/judge/closing/observer）、`gd-live`（实时/Skydive/语音/Replay）、`gd-stt`（STT/VAD/instant/TTS 接口/语音模型管理）、`gd-mcp`（MCP server/tools）、`gd-discovery`（catalog）、`gd-plugin`（插件 SDK/manifest/loader）、`gd-config`、`gd-trace`、`gd-desktop`（Tauri 宿主）、`gd-cli`、`gd-macos-client`、`gd-windows`（1.1）、`gd-linux`（1.1）；**dev-only**：`gd-ref`（gd-ref.v1 参考 sidecar，`publish = false`，不发布）。
  - `native/macos-helper`（Swift/ObjC/C）；`apps/desktop`（Tauri + React/Glisse）；`protocol/schema`；`fixtures`；`docs/adr`；`LICENSES`。
  - 单文件目标≤200 行、硬上限 300；大模块拆分。
- **I-02 测试矩阵（必须包含）**
  - 协议：四端一致性；35 事件/能力位/示例 schema 测试；kind 4 媒体帧解析。
  - 安全：SafetyGate 四层、fast-path/撤回、floor/decider fallback/畸形、typed_line、unknown 不重放、确认超时拒绝/withdrawn、高风险/密码/锁屏/chatguard/WeChat、Privacy/Private、SecureFieldMask 扣帧、只读意图、egress 白名单、证据链、双层 helper 安全。
  - 执行：helper 协议 roundtrip（含新增 op/auth）、AX/输入/回读/typetarget/目录、错误码、lock/session、多屏/区域、动作等待、lanes/desk/act_together、copy/open、Skypro 32 E2E/四路径/f42/看门狗/驱动安装卸载/TCC。
  - 语音/实时：STT/VAD/early/instant/routines、live adapter fakes、Skydive 运行时、四表记忆/主目标/16px/checkpoint、barge-in/overlay/ROI/重连退避、wake。
  - Agent：StarDive Brain/StreamGuard/重试/提前派发；OpenSkydive Agent/Verifier/judge/closing/idle/webcheck/delegate/observer/playbooks/resident/standby/策略；fake executor/fake LLM；/agent/task 全链路（409/503/审批超时/无记忆/1–8）；模型/思考切换。
  - 平台：OpenSkydive **207 个 `*.test.js` 文件**/10 个 e2e 文件的对等子集；StarDive 测试（441 文件/4,166 用例基线，按 suite 记录当前值，不写死）中对等子集；Skypro `make test` 全套/`test-ui`/pointer-check；Windows/Linux CI 编译+单测保留。
  - UI：Glisse 组件测试、窗口行为、权限引导、Onboarding 断点、多屏 overlay、截图回归、无障碍、启动参数；Tester 自检面板（sharingType 对比/模拟点击/日志冻结）。
  - 测试隔离：fake/临时目录/port 0；live 测试走 host queue；每 executor 请求以 reset 结束。
  - rust-anything：至少 3 个 crate（gd-safety、gd-protocol/DSL、gd-core 子集）bridge→record→diff→gate；contract digest 入 CI；上游更新后重录检测漂移。
- **I-03 基准与回归**
  - 可复现方法：独立 readback（非工具自报）、每任务 reps/中位、跳过规则、机器/版本记录；指标：通过率、中位耗时、token/成本、指针移动、前台 app/窗口变化、event taps、残留进程、WindowServer CPU。
  - 任务集：≥10 everyday fixture + 工具/agent/voice/ASR 场景；离线/模拟/真机分开报告；不使用旧上游数字当 goldendive 数字。
  - 性能预算（1.0 目标，基准写入 `docs/benchmarks/`）：helper ping/health P50≤50ms/P95≤150ms；ax/frame P50≤300ms/P95≤800ms（warm）；app 冷启动到 HUD ready ≤3s；idle RSS ≤300MB；overlay ≥30fps；回归允许偏差 ≤10%；pointer-check median/p95 与 vhid-off 差值（样本≥100/模式）。
- **I-04 验收 KPI（1.0 发布门槛）**
  - 明确指令首击 P50 ≤ 1s、P95 ≤ 2s；明确目标成功率 ≥ 95%（真机、至少 100 次、隔离目录、签名测试客户端）；歧义误操作 = 0；重复派发 = 0。
  - **分层口径**：整屏/私密 × guide/dry-run/background/drive 七组合，各 ≥100 有效样本；guide/dry-run 零派发；分报 语音结束→final→首指令→首输入 六段 P50/P95；离线/模拟/真机分开。
  - 反检测：32 项 E2E 全绿，f42 泄漏=0，卡键=0；`pass_hw≥60`；降级/离线可观测。
  - 安全：安全用例全绿；零高危绕过；密码字段零输入；确认超时零误执行。
  - 性能：见 I-03。
- **I-05 发布与更新**
  - macOS 签名/公证/ad-hoc；arm64；DMG/zip；可复现构建；版本/CHANGELOG/发布说明；版本号/semver 规则与回滚保留。
  - 自有签名更新源（不搬旧仓库/CDN）；清单签名（Ed25519 或等效）+ SHA-256 + 代码签名/公证校验 + 原子 staging/回滚；下载 6 线程 Range/重定向白名单/重试；更新前停服务/嵌套 helper/bridge/tester；更新后降级/回滚；自动检查开关（延迟 2.5s）；UI pill/卡片/取消/重试/访达显示/回退网页；版本规范化测试。
  - StarDive `hotfix.py`（Python sidecar Ed25519 热更新）不适用 Rust 单二进制，标记 N/A；如需热更新另行 ADR。
- **I-06 运维/诊断/隐私**
  - traces 本地 JSONL（30 天/200MB，索引/`--json`）；`doctor`（helper 双后端/权限/session/vision `/models`/provider/反检测）；`queue`；`logs` 本地 tail/离线预览；脱敏（字段白名单，不记录密码/正文；`--redact` shapes）；默认无远端遥测；usage 仅本地。
  - 离线诊断包导出需显式操作并脱敏；Support 本地化（无 Intercom）；日志复制末 64KB；控制 socket 拒绝路径越界/跨 UID。
- **I-07 工程安全**
  - 更新/供应链校验；依赖固定/审计（Rust Cargo.lock/deny；cargo audit/deny 入 CI；secret scan；依赖许可审计）；credentials 不落盘；Keychain；helper IPC 鉴权；只读/写路径限制；命令注入防护；Socket 文件权限；日志脱敏。
  - 上游同步 provenance/PR 模板；非商用许可边界；第三方 NOTICE；依赖新增需 owner 同意。
- **I-08 文档/ADR/记录**
  - 架构 ADR、scope、feature-inventory、acceptance、upstreams、provenance、release notes、`docs/audit/` 上游回溯审计。
  - 高风险选择必须有 ADR；ADR-0001（窗口/overlay）、ADR-0002（实时/Skydive 运行时）、ADR-0003（同步 PR/provenance）、ADR-0004（插件 SDK/manifest）、ADR-0005（Action IR）、ADR-0006（Rust workspace/async/错误）、ADR-0007（gd-ref sidecar）已在 Phase 0 落盘；PoC/BYOK 结果回填后转为定稿。
- **I-09 CI 门禁**
  - 必需 job：fmt/clippy/单测、协议四端/schema、安全回归、rust-anything 3 crate、helper 构建/单测、Skypro E2E（实机/定时）、UI Vitest + 截图/行为、benchmark（有阈值）、cargo audit/deny、secret scan、Windows/Linux 编译+单测（不打包）、macOS 签名/公证门禁；分支保护与超时/缓存规则。

---

## 4. 验收与"满血"核对

- 发布前逐行核对 [feature-inventory.md](feature-inventory.md)：每行状态必须属于图例之一（Core / Core（新写） / Core（工程） / Core（内部 QA） / Core（内部）/ BYOK / Plugin / 1.1 / Excluded / Known limitation），且有 scope 条款与验收测试/证据。
- 任何 Core 条目若在 [acceptance.md](acceptance.md) 没有对应验证类别，视为未完成。
- 对每个上游做一次"能力回溯审计"，报告存入 `docs/audit/`。
- 七条裁决（§2.1）逐条实现/测试；未通过任一项禁止发布 1.0。

## 5. 明确不做（1.0）

| # | 不做项 | 替代/归属 |
|---|---|---|
| N-01 | Windows/Linux 的发布与打包 | 源码、Rust core、协议测试、CI 编译/单测保留；保留目录清单：OpenSkydive `native-win/`、`app-win/`、`src/platform/win32*`、Windows 协议/e2e/CI job；StarDive `clients/windows*`、`clients/linux*`、Windows/Linux CI；1.1 功能对等（本地 ASR/VAD/声纹/DPAPI/DirectComposition/MSI/X11/Wayland/AT-SPI/AppImage） |
| N-02 | Intel Mac、macOS 13 及以下 | 1.0 仅 Apple Silicon + macOS 14+ |
| N-03 | Mac App Store | 依赖私有 SkyLight/DriverKit/root daemon，不适合 MAS |
| N-04 | DRM/安全内容抓取 | 仅处理 sharingType=none 的受保护窗口镜像，不绕过 DRM |
| N-05 | 账号/登录/积分/计费/订阅/官方云/Raixis 托管/Mars Voice/Mars-Live/云记忆/云同步/官方支持聊天/usage 上传 | BYOK 直连（Qwen Direct/DashScope、Seed-Realtime/火山、Ark/方舟等）+ 本地记忆 + 可选 OpenAI-compatible 兼容网关插件（不复制 Raixis 账号协议） |
| N-06 | 品牌图标/截图/营销站/旧产品名/官方更新渠道/CDN | 全新原创资产；自建签名更新源 |
| N-07 | Excel/剪映垂直动作进核心目录 | 可选插件包/skill 包；核心目录仅 core/canvas/desk/point/providers；1.0 交付插件 SDK + 示例插件（F-07） |
| N-08 | 旧 Skypro 独立 App/Tester 产品形态、旧 SkyproDriver、Windows 旧 WPF 0.0.6、StarDive 官方 edition 登录、历史移除能力（humanized cursor、opt-in Rust helpers、Mode 1/CH9329） | Tester 能力作为 1.0 诊断页自检面板保留（非独立 App）；历史兼容代码丢弃 |
| N-09 | 付费 Pro 功能（rust-anything Pro 的 52 skills/精确成本估算） | 1.0 不使用 Pro 功能；免费 CLI 足够；是否购买不影响工程 |
| N-10 | "完全重建所有软件合成事件"的过度承诺 | 按 C-08 能力边界如实声明；degraded 状态可见 |
| N-11 | OpenSkydive `chatgpt` executor backend（依赖外部 ChatGPT 桌面 runtime） | 不移植第三方签名 app runtime；由原生 helper 替代；保留可选接口位（1.1 评估） |
| N-12 | 蓝牙/绘图板/手势/consumer 多媒体 HID 键的 VHID 重建 | 明示不支持；不阻断前台键鼠常规事件 |
| N-13 | 商业分发/商业授权 | 非商用项目；StarDive 新增部分 PolyForm Noncommercial，商业需另行书面授权 |
| N-14 | 旧 `freefall-protocol.v1` 客户端兼容 | 新协议 `goldendive.protocol.v1`；不保证旧客户端连接（1.0 可提供转换器评估） |
| N-15 | StarDive `hotfix.py` Python sidecar 热更新 | 不适用 Rust 单二进制；更新走 I-05 签名更新/回滚 |

> 任何新增"不做"项必须同时在该表给出替代/归属；否则不得移出 1.0 scope。

## 6. 风险模块与开工前 spike（Phase 0）

1. **Skypro EventTap ↔ OpenSkydive 定向输入**：Skypro 5 tap 对 `CGEventPostToPid`/`SLEventPostToPid` 可见性；仅自身输入白名单；镜像窗被窗口枚举误选；双重 SkyLight 私有假设冲突。
2. **Tauri + Glisse on WKWebView**：`data-glisse-backdrop` 本地资源/CORS、透明窗口、NSPanel 非激活、screenSaver 级 overlay、点击穿透、多 Space/多屏、`<dialog>` top-layer、30fps overlay 性能；玻璃透桌面 NSVisualEffectView 边界。
3. **协议映射**：StarDive `WireCommand` 行 DSL ↔ OpenSkydive step DSL 无损映射；四模式/确认/证据字段/坐标空间；`ax.directory/controls`。
4. **Rust 内核 ↔ Python/JS 参考实现**：sidecar/fake 跑通协议→安全→执行→回执；确定 rust-anything 移植 crate 清单。
5. **实时语音/Skydive 边界**：Qwen Direct/Seed Realtime BYOK 直连与共享运行时（VAD/DSL/四表记忆/overlay/重连/wake）的 Rust 架构。
6. **AV/TCC/驱动**：输入监控权限、Karabiner 安装/卸载/扩展授权、ad-hoc TCC 失效与恢复、macOS 14/15/26 兼容矩阵。
7. **UI 行为规格**：从 StarDive/OpenSkydive 抽行为测试/状态机，确保 Glisse 重做不丢交互不变量；Plugin SDK/manifest（ADR-0004）。

## 7. 变更流程

- Scope 变更需修改本文件 + feature-inventory + 对应 ADR，并附理由/影响/验证。
- 任何上游同步（1.1+）必须更新 feature-inventory 与 upstream ledger。
