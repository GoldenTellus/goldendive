# goldendive 1.0 功能总台账（Feature Inventory）

> 状态：**v1.0-scope-3** · 与 [scope.md](scope.md) 配套。
> 目的：把 Skypro / OpenSkydive / StarDive 的**全部功能能力**逐项登记，明确 1.0 归属，避免 v1.0 完成后才发现遗漏。

## 状态图例

| 状态 | 含义 |
|---|---|
| **Core** | 1.0 必须原生实现并验收 |
| **Core（新写）** | 上游没有可直接复用的实现，但属于 1.0 必需，由 goldendive 新写 |
| **Core（工程）** | 测试/构建/CI/文档/发布等工程能力 |
| **Core（内部）** | 1.0 内部实现/接口，不对模型或最终用户直接暴露 |
| **Core（内部 QA）** | 内部自检/测试工具，不发布独立 App |
| **BYOK** | 不内置账号/托管，用户自带 key 或本地模型实现等效能力 |
| **Plugin** | 1.0 不内置进核心，以可选插件/技能包提供，保留框架 |
| **1.1** | 1.0 保留源码/接口/协议/CI，1.1 做功能对等 |
| **Excluded** | 明确不做（见 scope §5 N-*），必须有替代或理由 |
| **Known limitation** | 明确的能力边界/限制，如实声明 |

> 说明：状态以 `Core` 开头者均为 1.0 必须项；括号内限定词（工程/内部/内部 QA/内部诊断/新写/验收/合规/文档/修正等）仅说明实现类别或范围，不改变 Core 归属。

> 验收要求：状态为 Core/Core（新写）/Core（工程）/Core（内部*/BYOK/Plugin 的条目必须在 [acceptance.md](acceptance.md) 找到对应测试/验证类别；否则视为未完成。

---

## 1. Skypro（macOS 反检测输入 + 窗口镜像）

| ID | 能力 | 1.0 归属 | Scope 条款 | 验收/备注 |
|---|---|---|---|---|
| SKY-01 | Kernel VHID 反检测管线（三层共 5 tap → bridge → Karabiner v9 → IOHID） | **Core**（反检测模式，默认关） | C-08 | 32 项 E2E；f42 泄漏=0 |
| SKY-02 | 5 tap 溯源/保序/自动重排（HID head、Session head/tail、Annotated head/tail；陌生 tap 插入检测、100ms/2s 内 8 次/退避 2s、同步等待 80ms、旧 generation 直通） | **Core** | C-08 | 陌生 tap 插入/限流/退避/重建/超时测试 |
| SKY-03 | 键鼠事件覆盖：move/down/up/drag/scroll（左/右/中）、ANSI/keypad 键、修饰键、6KRO | **Core** | C-08 | E2E 覆盖四注入路径 |
| SKY-04 | 键盘映射/重复/组合键；IME PID/启动时间缓存旁路；音量/亮度/SystemDefined 不误杀 | **Core** | C-08 | IME/SystemDefined 回归 |
| SKY-05 | 能力边界：Unicode/IME、SystemDefined、后台 PostToPid 键盘、离线 → passthrough；f87 缺失但在线仍 VHID 重建；`degraded{reasons[],counts}` 新状态+UI 标记 | **Core**（新写状态） | C-08 | passthrough 归一闪 `f41=0/f87=learned/f45=1/f42=0`；degraded 可见 |
| SKY-06 | 光标收敛（闭环/1px 微步/warp 回退/28→2/40 步/8ms）、滚动间隔 14ms、256 槽队列合并/驱逐/epoch | **Core** | C-08 | 压力/性能测试 |
| SKY-07 | 失败安全：离线 fail-open、物理鼠标键/Esc 接管、1.5s 鼠标/3s 键盘看门狗、force-lock、退出 reset；5s（就绪）/1s（未就绪）健康巡检 | **Core** | C-08 | E2E + 单测 |
| SKY-08 | 受保护窗口镜像：SkyLight、发现/排除表 14 项/自身 PID 跳过/CG+SLS 双判/32–64 上限、同层置下只读鼠标穿透、chrome 拖拽+80ms 隐藏、重排≤3、自适应 3–50Hz、多屏、三计数诊断 | **Core** | D-07 | 手动/截图回归；三计数暴露 |
| SKY-09 | 本地 control socket API 7 命令（status/mode/mirror/vhid_status/inspect_windows/screenshot/synth_click）+ 0600/getpeereid/UUID 路径/长 TMPDIR 回退；仅 status/doctor 只读子集暴露给 MCP；危险命令仅 owner UI/CLI | **Core（内部）** | C-01/C-08/A-04 | MCP 不可调用危险命令；跨 UID/路径越界拒绝 |
| SKY-10 | 反检测自检面板（诊断页，非独立 App）：sharingType 对比、截图、模拟点击、事件分类统计、日志冻结/复制/清空/暂停 | **Core（内部 QA/用户诊断页）** | H-02/I-02 | E2E 脚本驱动；6 类 EventClassifier |
| SKY-11 | 32 项 E2E（4 注入路径、4 SourceState、f42、Unicode/Emoji、200Hz 突发、孤儿按下、SystemDefined、Session 隧道、看门狗）+ `make test` 全套 + `test-ui` + pointer-check | **Core（工程）** | I-02/I-03 | 实机跑；编号重复/缺号按断言清单验收 |
| SKY-12 | Karabiner DriverKit v9.0.0 安装/卸载/供应链：固定 SHA-256（`854caad5...fcc24`）+ Team ID `G43BCU2T37`、离线包、root staging、UUID 路径、LaunchDaemon、manifest 8 键、失败回滚、复用 org.pqrs、`--skip-activate/--reinstall-driver`、本地 pkg、`--driver-only/--skip-deactivate`、旧静态路径清理、降权清残留、`pkgutil --forget`、保留独立安装 | **Core**（反检测组件前置） | C-08 | 安装/卸载脚本测试 + 校验测试 |
| SKY-13 | 权限体验：菜单栏三态（0/2、1/2、2/2 = SR+AX）、双开关、拖拽 TCC 小窗、60fps 弹簧跟随、15Hz 窗矩形/10Hz TCC 轮询、仅系统设置/自身前台显示、关闭自动消失、上下翻转/夹边、pending 4 tick 探针 + `--check-tcc` 子进程、授权后重启 | **Core**（新 UI 重做行为） | H-02/C-08 | UI 行为/截图测试 |
| SKY-14 | 应用更新器：自有签名源、自动检查（延迟 2.5s/可关）、Ed25519/清单签名、SHA-256、代码签名/公证、6 线程 Range/重定向白名单、原子 staging/回滚、停服务/helper/bridge、UI pill/卡片/取消/重试/访达/网页回退、版本规范化；引擎/CLI apply+rollback 与回环服务器/失败用例测试已落（2026-12-26，`acceptance.md` §2.8；残余签名/公证/更新源/真实停启 hook/自动检查 UI） | **Core**（新写适配） | I-05 | 回环服务器/失败用例测试（`crates/gd-cli/tests/update_apply.rs`） |
| SKY-15 | 双语 zh/en、语言缓存/通知 | **Core** | H-04 | 扩展为 en/zh-Hans/zh-Hant |
| SKY-16 | 日志/诊断脱敏、末 64KB 复制、每用户 UUID 日志目录 0700/0600 + O_NOFOLLOW | **Core** | I-06 | 脱敏测试 |
| SKY-17 | 性能预算：200Hz 物理事件零拦截、pointer-check median/p95 与 vhid-off 差值（≥100 样本/模式）、E/P 核分工、按需防休眠 | **Core（验收）** | I-03 | 不以 README 的 `<100ns` 作验收 |
| SKY-18 | macOS 13 arm64 支持 | **Excluded** | N-02 | 1.0 仅 macOS 14+ |
| SKY-19 | Intel / Universal 构建 | **Excluded** | N-02 | arm64 only |
| SKY-20 | 独立 Skypro App / Tester App 产品形态、营销文档、旧 SkyDriver 兼容路径 | **Excluded** | N-08 | Tester 能力并入诊断页自检 |
| SKY-21 | 蓝牙/绘图板/手势/consumer 多媒体 HID 键 | **Excluded**（能力边界） | N-12/C-08 | 仅 ANSI/keypad 鼠标键/滚轮/修饰键 |
| SKY-22 | 非标准路径 IME 旁路 | **Known limitation** | C-08 | 记录限制；不阻塞 1.0 |
| SKY-23 | 接管范围与授权：默认仅接管自身进程（PID+start+SecCode/TeamID）；禁用上游全量 f41>0 与 f41==0&&f87==0 默认 relay；事件形状白名单（无 f40/51/91/92、非 IME/SystemDefined/离线）；鼠标/滚轮也检查定向字段；系统级 opt-in；relay 前硬拒绝；默认关闭+审计；bridge 请求鉴权；自身 listen-only tap 注册；可见性 fallback/degraded.visibility | **Core（新写）** | C-08 | T1–T8/白名单正反例/默认关闭/opt-in/审计 |
| SKY-24 | macOS 14/15/26 兼容策略：`slsCaptureOpts` 14=0x4、15/26+=0x5；SystemDefined 从 Annotated 排除并在 Session 归一；启动日志策略摘要 | **Core（新写/兼容层）** | C-08/D-07 | 三版本镜像 + 音量/亮度键回归 |
| SKY-25 | TCC/进程归属：SR/AX 由签名 app/helper 持 responsible process；bridge/驱动不持 TCC；实时引擎随常驻服务；关窗仍保护；SR 重启、AX 热生效；双条件清理；撤销即时 disarm | **Core（新写）** | C-08 | 关窗仍保护/撤销 disarm/不误清测试 |
| SKY-26 | 失败安全红线"宁可不开，绝不错杀"：离线不吞、半残 tap 回滚、不误杀音量/亮度/IME、不删独立 Karabiner、TCC 双保护 | **Core（验收不变量）** | C-08 | 安全红线测试 |
| SKY-27 | 历史移除/未合并能力（humanized cursor、opt-in Rust helpers、Mode 1/CH9329） | **Excluded**（基线无） | N-08 | 不纳入 1.0 |

---

## 2. OpenSkydive（执行内核 / Agent / MCP / 视觉 / 产品）

| ID | 能力 | 1.0 归属 | Scope 条款 | 验收/备注 |
|---|---|---|---|---|
| OS-01 | MCP server：HTTP Streamable `/mcp` + stdio 代理；`observe`/`act`/发现 4 工具 | **Core**（合并进统一 16 工具目录） | A-04 | MCP 协议/客户端集成测试 |
| OS-02 | per-client token/应用白名单/trust/审批/密钥管理/Keychain | **Core** | A-03/B-04 | 安全测试 |
| OS-03 | 渐进发现框架：list_apps → search_actions → get_action_guide → execute_action | **Core** | F-07 | 发现工具单测 |
| OS-04 | 发现目录：catalog（excel/jianying/canvas/desk/providers/point） | canvas/desk/point/providers **Core**；Excel/剪映 **Plugin** | F-07/G-03/D-06 | 插件加载测试 |
| OS-05 | Engine 计划 DSL（click/type/fill_password/key/scroll/drag/strokes/draw/shift/locate_click/quit/wait/copy/open）+ `until` 精确语义 + prelocate + keepWidth + 结果归一化 | **Core** | C-06/F-03 | 引擎单测（fake executor）；五种等待正反例 |
| OS-06 | Executor 契约：op 列表/JSONL/错误码/单实例/并发 id/timeouts/health | **Core** | C-01 | helper 协议 roundtrip |
| OS-07 | 多 app lane 并发、共享/独占、跨进程 desk 前台锁、live-queue、presence | **Core** | C-05 | lanes/desk/presence 测试 |
| OS-08 | `act_together` 多光标（2–5 计划、命名 cursor、同 app 仅 pointer-only/Excel 内容并发、typing/key/AX index 串行、draw 拒绝、按 cursor 返回） | **Core（新写）** | A-04/C-05 | 工具名/数量/并发断言 |
| OS-09 | AX 树/动作/capture_id/陈旧拒绝/owner 索引/菜单守卫/typetarget（含 role/label/multiline/window）/媒体窗口/Electron AX | **Core** | C-02/C-03 | 单测 + 实机 |
| OS-10 | 后台输入：public `CGEventPostToPid`、私有 SkyLight、Chromium primer、Electron 默认 SkyLight + brief-focus 回退 | **Core** | C-03 | 实机 + E2E |
| OS-11 | 输入细节：drag 14 步/scroll 回退顺序/type Unicode/PartialLanding/key **repeat 1–200**/type chunk 12/scroll 分页 | **Core** | C-03 | 单测 + 实机 |
| OS-12 | 应用/窗口/会话：后台启动、实例/主窗选择、窗口列表、quit denylist、锁屏/会话检查 | **Core** | C-04 | 单测 + 实机 |
| OS-13 | SCK 单窗口抓屏/OCR/hash/max_width/重试/可操作错误 | **Core** | D-01 | 抓取测试 |
| OS-14 | SCK 实时流 + 共享指示器（2×2@1fps/linger 4s/idle 60s/用户停/禁用开关） | **Core** | D-02 | 实机 + 配置测试 |
| OS-15 | Vision grounding：provider 流式早停、batch/parallel/sequential、坐标 convention、fallback 链、TokenMeter | **Core** | D-04 | 单测 + 基准 |
| OS-16 | Agent loop：thread/projection/预算/steer/并行工具调用/空回复 nudge/abort/continue；默认 speed 40/60/100、32768 token 预算、STALL_TURNS 5、循环 12×3、8 次 memory | **Core** | F-02 | fake LLM 测试 |
| OS-17 | mergeSteps / skipClosing / closing readback（仅回读证明可结束） | **Core** | F-02 | 单测 |
| OS-18 | Verifier 盲判（最多 2 次）/idle/webcheck/failure 分类 | **Core** | F-02 | 单测 |
| OS-19 | CloudFallback / provider fallback 链 | **BYOK**（本地/BYOK 备用 provider 链） | F-02/E-06 | 单测 |
| OS-20 | native-tools 10 工具真实 action/参数/readback：system_appearance(mode)、files(list/rename/read_pdf)、reminders(add/list/complete)、shortcuts(create/list/run；sign 非 action)、numbers(create_table/read_table)、pages/textedit(write_document)、quicktime(info/seek/sample_frames；find_color merged)、keynote(update_chart)、hand_to_user；Apple Events + readback；路径禁 .ssh/.gnupg/.aws/.kube/.config/Keychains | **Core**（并入 `core.*` 发现目录） | F-04 | 每工具 readback/路径拒绝 |
| OS-21 | 浏览器控制：默认开、每浏览器开关、热加载、损坏全关、首次提示、`browser_off`、高风险拒绝、CDP 租 tab/web-route、mcpBrowserControl 一次性 grant、内部免 grant、CDP loopback/lease | **Core** | G-01/B-04 | 单测 + 实机 |
| OS-22 | 安全护栏：highRiskRefusal/guardInputs/approvals/browsers/chatguard/keyguard/secrets/密码框/WeChat 前台 | **Core** | B-04/B-06 | 安全测试 |
| OS-23 | Point shots/mark_screen（ring 默认 6s，2–30s）/forward（orca/terminal/model/app，app 最多 4 图、焦点/剪贴板恢复、不按 Return）/批次生命周期/early 原图 | **Core** | D-05 | 单测/实机 |
| OS-24 | Channel 委派：Claude Code、Antigravity（decider/standby/resident；attach/tools/call；delegate idle 180s；stdio 15min） | **Core** | G-02/F-02 | channel 测试 |
| OS-25 | Observer / playbooks（triggers/8000 字/优先级） / resident（shift 后 15 分钟/方向+量） / standby（150s） / agent-memory 8 | **Core** | F-02/F-05 | 单测 |
| OS-26 | self-config 工具（open_settings/resize_bar/place_bar/change_settings/product_docs）+ permission preflight | **Core** | F-06 | 单测 |
| OS-27 | HTTP 控制面（/health /agent /agent/task /channel /point /voice /providers /browsers /guides /shutdown）+ SSE Last-Event-ID 重放 | **Core** | A-05 | HTTP 测试 |
| OS-28 | 账号/登录/计费/credits/credit cap/refund/receipts/购买/托管模型/Mars Voice/Mars-Live/云记忆/技能云同步/Intercom/usage 上传 | **Excluded** | N-05 | BYOK 直连 + 本地记忆替代 |
| OS-29 | STT：Apple/Doubao/本地 Qwen3-ASR/SenseVoice/Whisper/X-ASR/Parakeet；Silero VAD/early/intent/rewrite/fallback | **Core**（统一进 E-02；Mars 排除） | E-02 | 语音测试 |
| OS-30 | TTS：Gemini/Doubao TTS、live voice；原"永不用系统声" | **Core（裁决调整）** | E-03 | 云端/live 为主，本机 AVSpeech/系统 TTS 兜底 |
| OS-31 | 实时：Gemini Live/Doubao Seed-Realtime/Mars-Live/live video | **Core**（统一 live；Mars 排除） | E-05 | live fake 测试 |
| OS-32 | macOS App UI：HUD、菜单栏、**Settings 14 面板**、**Onboarding 7 页**（含披露/接收方/驱动扩展）、拖拽 helper、任务板、输出卡、光标 companion、point overlay、What's New、URL scheme、离线日志、更新器、登录项/Dock、Connected Agents 预设 | **Core（新 UI 重做）** | H-02 | 行为/截图测试；Account/Purchase 删除；Support 本地化 |
| OS-33 | macOS helper 安全缺口：请求级 token、helper 侧 high-risk/密码拒绝、secure 字段遮盖、新增错误码 | **Core（新写）** | B-06/C-01 | 安全测试 |
| OS-34 | macOS helper 多屏/全屏/区域抓屏 + display/scale/旋转/镜像分组/离屏 Space + 镜像/display graph 接口 | **Core（新写）** | C-01/D-01 | 多屏测试 |
| OS-35 | Windows helper + WinUI App 全产品线 | **1.1** | N-01 | 源码/CI/协议测试保留 |
| OS-36 | Windows 本地 ASR/VAD/声纹/DPAPI/DirectComposition/MSI/Inno | **1.1** | N-01 | 同上 |
| OS-37 | Linux（规划） | **1.1** | N-01 | 源码/协议测试保留 |
| OS-38 | 测试/基准/CI/发布/文档（**207 个 `*.test.js` 文件**、10 个 e2e 文件、bench 框架、release） | **Core（工程）** | I-02/I-03/I-05 | 对等子集 + 方法学 |
| OS-39 | 首启无账号本地模型/BYOK 向导 + fallback（与 X-11 同一实现） | **Core（新写）** | E-06/F-06 | 首启测试 |
| OS-40 | 三语 en/zh-Hans/zh-Hant | **Core** | H-04 | 与 StarDive 统一补 zh-Hant |
| OS-41 | `/agent/task` 全链路：apps 1–8；409（run 中）/503（无 planner）；工具限制；max_turns 1–40/默认 20；max_seconds 10–900/默认 300；approve acts\|none；approval_seconds 5–900/默认 300；挂起/`/agent/task/approve`/pending 字段；不写线程记忆；内置 planner；状态 running/done/error/stopped/timeout；最近 30 步 | **Core** | A-05/F-02 | 409/503/审批超时/无记忆/1–8 测试 |
| OS-42 | Relay/自定义 API：Settings›Model›Relays；providers.list/set/test/use/remove；OpenAI/Anthropic 格式+auto 检测；base URL 归一；test `max_tokens=1`；列模型；fallback 触发码 401/403/404/408/429/5xx/529；失败冷却 60s；key 0600/Keychain、不落日志；app token 只 list | **Core** | E-06/A-05 | add/test/use/remove/failover/key 脱敏 |
| OS-43 | Canvas：canvas.detect（最大纯色矩形）、canvas.draw（前台+desk 锁+fit/smooth、PencilKit 必须 draw）、canvas.strokes（后台 shared）；仅用户要求画图可调用 | **Core** | D-06/F-07 | 超边缩放/居中/并发/前台恢复 |
| OS-44 | `chatgpt` executor backend（外部 ChatGPT 桌面 runtime） | **Excluded** | N-11 | 原生 helper 替代；不移植第三方 runtime |
| OS-45 | Context Hub（跨 agent 记忆/文件索引 recall/find_files/remember；上游未实现提案） | **1.1** | N-01/后续 | 1.0 不做实现；保留评估 |
| OS-46 | Windows/Linux 资产保留：`native-win/`、`app-win/`、`src/platform/win32*`、协议/e2e/CI、StarDive `clients/windows*`/`clients/linux*`、X11/Wayland/AT-SPI/AppImage | **Core（工程）**（实现为 1.1） | N-01/X-16 | CI 编译+单测保留 |
| OS-47 | 实时音频监听 `/agent/audio?ptt=1`：PCM16 16k→brain/listener；start_task/steer_task/stop_task/not_for_me；5s 预缓冲；SILENCE_MS=500；10min/3 失败重连；自动增益 | **Core** | E-01/E-05/E-07/A-05 | 音频链路/重连测试 |
| OS-48 | 朗读反馈/音色：进度播报、`/agent/voice`、`/agent/voice/preview`、Settings›Voice›Voices、语音状态 label | **Core** | E-03/E-07/H-02 | 反馈/音色测试 |
| OS-49 | 本地语音模型管理：`/voice/models/*` 安装/取消/删除/加载；URL/文件夹添加、SHA、runtime 下载；`/voice/stream?fallback` | **Core** | E-02/E-06 | 安装/取消/回退测试 |
| OS-50 | 语音前置安全/交互：early（STABLE_MS=600、控制台不提前、改口撤回）、clarify（TTL 60s、真实词冲突、首轮零工具）、cutoff（MAX_CONTINUES=3）、屏幕窗口上下文 MAX=8 | **Core** | F-02/E-02 | early/clarify/cutoff/窗口上下文测试 |
| OS-51 | 微信窗口定向 `act {window:<title>}`（type/key/wait，逐键校验标题）；Device Hub cmd 默认/[] 普通点击；iPhone Mirroring 高风险；Connected Agents 12 客户端预设 | **Core** | C-03/B-04/H-02 | 窗口定向/高风险/预设测试 |

---

## 3. StarDive（语音/安全/协议/实时/客户端）

| ID | 能力 | 1.0 归属 | Scope 条款 | 验收/备注 |
|---|---|---|---|---|
| SD-01 | 35 事件协议 / 21 能力位基线（macOS 可选 +ax.controls/+ax.controls.confirm → 23）/ 4 模式 / 13 字节媒体头 / 4 种 kind（含 kind4 `>IIIBI` 扩展） | **Core** | A-01 | 协议 schema 测试 |
| SD-02 | 协议改名/版本化 + 四端一致性校验 | **Core** | A-01/I-02 | `goldendive.protocol.v1` 测试 |
| SD-03 | 四模式：guide/dry-run/background/drive 语义、回合预算、prompt/白名单/consent、set_mode 仅空闲、drive 仅 UI 授权 | **Core** | A-02 | 模式测试 |
| SD-04 | SafetyGate 四层（硬拒绝/必确认/decider/floor）+ fast-path + 本地 fallback + 畸形/无 score→confirm + 多语支付/删除 | **Core** | B-01/B-02 | 安全回归全绿 |
| SD-05 | 确认：60s 超时=拒绝、`withdrawn`、`typed_line`、unknown 不重放、重复动作跳过、stuck、顺序二次校验、fast-path 撤回、fast-path 遇 held 撤回 | **Core** | B-02/B-03 | 安全回归全绿 |
| SD-06 | 命令 DSL / LineParser（20+ 动词、draw/ink/元素命令、copy/open、宽容解析） | **Core** | C-06/F-03 | 解析单测 |
| SD-07 | StreamGuard 去重/乱序/重启分歧停轮 + 提前派发 + 并行安全评估 + keeps_app 连续派发 | **Core** | F-01 | Brain 单测 |
| SD-08 | 提前完成 0.8 / done 复核 / 每回合一次重试（已派发不重试）/ 重复动作守卫 / 动态回合延长 / 3 次拒绝 stuck | **Core** | F-01 | Brain 单测 |
| SD-09 | 多语快捷词 instant + 15s 重复窗口 | **Core** | E-04 | instant 单测 |
| SD-10 | routines：name≤80/request≤512/target≤256/steps 1–40/最多 32 条；只存 action/role/label/word；`run <name>`；缺失回 planner；**客户端实现** | **Core（新写客户端）** | E-04 | routines 测试 |
| SD-11 | STT 本地 SenseVoice/Qwen3-ASR/Whisper + 云端 OpenAI/Groq/Gemini/Ark/DeepSeek/Bailian/openai-compatible + Apple/Doubao/X-ASR/Parakeet 兼容 | **Core** | E-02 | 语音测试 |
| SD-12 | VAD/onset、提前转写 auto/on/off、部分转写触发、中文最终转写、`MAX_TALK_S=120`、停词直接 stop、`clean_transcript` | **Core** | E-02 | 语音测试 |
| SD-13 | TTS：本机 AVSpeech（用户开启）/OpenAI `gpt-4o-mini-tts` 可选/live `voice_out`/`say` 事件/本机 SFSpeech 回退（绝不 Apple 服务器）/系统 TTS 离线兜底 | **Core** | E-03 | 语音测试 |
| SD-14 | Qwen Direct 全链路（基线 qwen3.8-omni-flash-realtime，DSL/VAD/barge-in/overlay/TileDiff/ROI/4 表记忆/idle/CUA） | **Core** | E-05 | live fake/基准 |
| SD-15 | Seed Realtime/Seed Agent/Ark 按句/Gemini Live/OpenAI Realtime/Gemini Interactions/Qwen Omni | **Core**（双主 + 可选适配器） | E-05 | 适配器 fake 测试 |
| SD-16 | 共享 Skydive 运行时：DSL、VAD/onset、barge-in、overlay/ink、TileDiff/ROI、cruise 768/inspect 2048、四表加密 SQLite（TTL/配额/GC/脱敏）、主目标保护、16px 防打转、checkpoint 续接、清除记忆撤销旧回填/在途历史、重连（1→32s/30s 重置/复核会话模型共享授权麦克风/不重放/重取画面/未确认不补发/关麦取消/鉴权失败不重试）、trace/flywheel/private replay、wake（500ms 预录/5s 收束） | **Core** | E-05 | 运行时单测/基准/断线测试 |
| SD-17 | 实时视觉：SeedView 屏号/视口 2fps、Gemini/OpenAI/Interactions 视频帧、Qwen 帧+ROI；deepseek_vlm 归 planner/vision | **Core** | E-05 | 适配器测试 |
| SD-18 | 多屏联动：2–64 画面、镜像分组、操作屏优先、参考屏只读 1fps/480px、无坐标映射、`screen.segments.v1` 限制、隐私暂停 | **Core** | D-03 | 多屏测试 |
| SD-19 | AX directory / screen_directory / `dir_` token / `ax.directory.local` 签发 `dir_local-<UUID>`（动作重验/fail-closed）/ `ax.directory.window` / folder action / `ax.query`/`ax.controls`/`ax.controls.table` / 可见控件 350ms/3 候选/45s 失效/选择后重查/单次授权卡 | **Core** | C-02/B-05 | 目录/控件/token 失效测试 |
| SD-20 | 任务/历史/记忆：TaskStore 三表 tasks/notes/history、app-notes、instructions、guide history、VoiceContext（16k token）、fastbrain 四表记忆、撤销/清理 | **Core** | F-05 | 记忆测试 |
| SD-21 | MCP 11 工具 + 控制 socket（unix/loopback token）+ Bearer | **Core**（合并进 16 工具） | A-04/A-03 | MCP 测试 |
| SD-22 | CLI（run/serve/mcp/doctor/models/replay/bench/speech-model/notes 等）+ 补齐 status/logs/traces/queue | **Core** | A-06 | CLI 测试 |
| SD-23 | 22 vendor providers / deciders（local/structured/openai/gemini/jev/nemotron） | **Core**（Raixis 排除/兼容网关插件） | E-06 | provider/decider 测试 |
| SD-24 | Raixis 登录/账号/edition/hosted/feedback/官方更新 | **Excluded** | N-05/N-06 | BYOK 直连 + 自建更新 |
| SD-25 | macOS Swift app 行为：Overlay/Draw/Island 11 态/权限步骤+输入监控/SecureFieldMask/ScreenCapturer/EventPoster/AX 回读/快捷键/Esc/Onboarding 断点/语音播放；默认 sharingType=.none | **Core**（新 UI 重做行为） | H-02/H-03 | 行为测试/验收清单 |
| SD-26 | **draw 精确口径**：15 形状/动作 + clear（highlight 别名）；每轮≤12、10s≤24、keep/@id 保留≤8、答案卡≤2/轮、屏上总元素≤24；card≤600/answer≤4000/stroke 2–48 点；`@id`/color/keep/width 1–24/speed/icon；不盖密码框；Esc 清 | **Core** | D-06 | 绘制/限额/安全测试 |
| SD-27 | SecureFieldMask 帧级 fail-closed、Private capture pid+start、single_window/after_click/private_click_seq/readonly_mode、只读意图 | **Core** | B-04/B-05/D-01/D-06 | 安全测试 |
| SD-28 | 安装位置迁移/多副本清理、应用多实例；锁屏/息屏/休眠/切换用户立即暂停关麦、唤醒不自动恢复；静默超时默认 5 分钟、可配 0/1/3/5/10（0=关）、仅实时活跃且无任务/输入/审批计时、环境低噪不重置、语音/转写重置、超时收起小岛、显式唤起恢复；权限恢复 `tccutil` | **Core** | C-04/B-04/H-02 | 单测/实机/状态测试 |
| SD-29 | Windows Tauri 桌面 + Rust CLI/MSI + bridge/native.py/local ASR/VAD/声纹/DPAPI/overlay | **1.1** | N-01 | 源码/CI 保留 |
| SD-30 | Linux CLI X11/Wayland/AT-SPI/AppImage | **1.1** | N-01 | 源码/CI 保留 |
| SD-31 | Rust clients core/protocol/windows/linux + Rust brain 部分迁移 | **Core 种子**（core/protocol）；其余 1.1 | I-01/I-02 | 编译/协议测试 |
| SD-32 | 测试基线（441 文件/4,166 用例记录在案，按 suite 记当前值）/协议四端/基准/CI/release | **Core（工程）** | I-02/I-03/I-05 | 对等子集 |
| SD-33 | 设计规范/ADR/技术账本/发布说明 | **Core（文档）** | I-08 | 行为基线 |
| SD-34 | KPI：≥95%、P50≤1s、P95≤2s、零误操作、零重复派发；七组合分层、≥100 样本、guide/dry-run 零派发、六段 P50/P95 | **Core（验收）** | I-04 | 真机分层测试 |
| SD-35 | PTT（原官方/Qwen 多步退役） | **Core（裁决：可选）** | E-01/E-05 | 实时模式退役 PTT；不同时占键 |
| SD-36 | DMG/签名/公证/ad-hoc、edition 隔离 | **Core**（自有签名；edition 不做） | I-05/N-08 | 发布测试 |
| SD-37 | "2048 高清"抓屏 | **Core（修正）** | D-01/D-03 | 默认 1280/可配 2048/inspect 4096；token 预算 768/2048 区分 |
| SD-38 | 语言 zh-Hans + en（无 zh-Hant） | **Core**（扩展三语） | H-04 | 新增 zh-Hant |
| SD-39 | macOS 14+、arm64 | **Core** | 2/N-02 | 与裁决一致 |
| SD-40 | Skypro 镜像/HID 集成（StarDive 无） | **Core（跨项目）** | C-08/D-07 | 见 SKY |
| SD-41 | 只读意图护栏：实时/文本入口识别"只看/框出/先确认/别操作"等；`readonly_mode=true`；mutating 硬拒绝 `blocked_readonly`；inspect/draw 仍可用；新指令解除 | **Core** | A-02/E-05/F-01/F-08 | 中英意图测试/硬拒绝测试 |
| SD-42 | 本地策略框架 + 2048 策略：Registry requested/read/choose/verified/result/max_steps/max_seconds；像素+同帧控件读棋盘、expectimax、每步读回核验、未确认/共享变化即停、游戏状态不入例程；provider 无关化 | **Core**（框架+2048；provider 无关化新写） | F-05/F-08 | 策略单测/读回/停止条件 |
| SD-43 | `copy X Y W H`：brain 裁当前帧 PNG 随命令下发；客户端只写剪贴板不注入输入；回执 `via=clipboard/copied=picture`；dry-run 只报告，Guide 拒绝；无图/非 PNG/画面已变/写失败拒绝 | **Core** | C-03/F-03 | 命令/回执/拒绝测试 |
| SD-44 | `open` 命令：app/文件夹/http/https/mailto；拒绝其他 scheme（`open_scheme_refused`）；IDN/TLD 校验；打开网页后回读 | **Core** | C-04/C-06 | 命令/安全/回读测试 |
| SD-45 | 出站 provider/decider 白名单（egress）：MCP caller 仅用户配置或 allowed 列表；loopback 例外；CWD TOML 不可信；未授权拒绝不回退 | **Core** | A-03/B-06 | 白名单/未授权/不回退测试 |
| SD-46 | 指针通道（StarDive Dexter）：`point "instruction"`，单目标 app + pointer lane，DexterPointer（dexter-server protocol 106 msgpack），虚拟光标，帧盾/Private 绑定，配置 pointer/dexter_url/pointer_guard_box/max_seconds/max_presses/cleartext，MCP point、CLI --pointer、doctor 探测；OpenSkydive point shots 归 `execute_action` point.* | **Core** | D-08/A-04/E-06 | 指针通道/拒绝/降级测试 |
| SD-47 | 本机 Skydive Replay（opt-in 诊断）：录制麦克风原声/共享画面/模型消息/动作，`run-…/index.html`+`ep-…`，红色计时、停止监听/Esc/断线继续、100k 事件/256MiB、未加密警示、与诊断包隔离、留存/清理；VoiceContext/Seed trace 保持 content-free | **Core（内部诊断，opt-in）** | E-05/F-05/I-06 | Replay 开关/警示/清理测试 |
| SD-48 | 首次使用披露与接收方同意：逐字披露、按 provider/live/STT/decider/key 计算接收方、变化重确认、布局变化复核、菜单栏显示接收方、同意前零会话/零抓帧、首次 Demo dry-run | **Core** | B-04/H-02/H-03 | 未同意零抓帧/变更再确认测试 |
| SD-49 | 设置/历史/自检细节：麦克风选择、口语语言、partial_every_s、朗读引擎/音色/语速/试听、指针容差、开机登录、自定义服务地址、Safety/Privacy/About、历史搜索/复制/已批准项/旧步骤脱敏/Replay in Dry-run、`--self-test` 开发者工具 | **Core** | H-02/H-03 | UI/历史/自检测试 |
| SD-50 | instant 完整快捷词组（go back/forward/reload/new tab/undo/find/page up-down/next-previous/right click/press chord/another page/half page 等 + 西语/中文映射，15s/30 notches/85%/10 pages/60 chars 阈值）；Seed trace 20 文件×8MiB、0600/0700、坐标仅本地；skydive CLI replay/grounding/eval/chrome-eval/advanced-eval/play-2048/osworld-bench、`--record-video`/`--flywheel-dir` | **Core** | E-04/E-05/F-05/I-03 | instant/评测 CLI 测试 |

---

## 4. 跨项目 / 裁决 / 工程

| ID | 事项 | 1.0 归属 | Scope 条款 | 验收/备注 |
|---|---|---|---|---|
| X-01 | 单一安全真理源（SafetyGate）；动作前 vs 动作后校验分离 | **Core** | B-01/F-02 | 安全测试 |
| X-02 | 单一协议 `goldendive.protocol.v1` | **Core** | A-01 | 四端测试 |
| X-03 | 单一 MCP 工具目录（合并 6+11 去重 + act_together = 16） | **Core** | A-04 | MCP 测试/映射表 |
| X-04 | 客户端履约字段矩阵：`frame_ts/epoch/elapsed_credit_ms/readonly_mode/ax_only/single_window/after_click/private_click_seq/open_folder/image/dir_local/directory_token`；能力位 `input.bound_type/ax.controls/ax.controls.confirm/ax.directory.window/ax.directory/ax.directory.local/ax.query`；`bound_type` 非命令字段 | **Core** | B-05 | 安全/协议测试 |
| X-05 | Rust workspace + 原生 helper 边界 + crate 映射 | **Core** | I-01 | 架构审查 |
| X-06 | Tauri 2 + React 19 + TS + Vite + Glisse 1.0.2 UI | **Core** | H-01 | UI 测试/截图 |
| X-07 | 上游基线冻结 + 同步账本 + 同步 PR 模板 | **Core（工程）** | 1/upstreams | 流程审计 |
| X-08 | rust-anything 移植门禁（≥3 crate） | **Core（工程）** | I-02 | contract/gate 跑通 |
| X-09 | 基准方法 + 可复现结果（独立 readback/reps/机器版本/跳过规则） | **Core（工程）** | I-03 | benchmark 报告 |
| X-10 | 许可证/provenance/NOTICE/根 LICENSE | **Core（合规）** | 1.3 | 文件核对 |
| X-11 | 首启本地模型/BYOK 向导 + fallback | **Core（新写）** | E-06/F-06 | 首启测试 |
| X-12 | 插件机制：ActionCatalog + Plugin SDK + manifest + 安全文件 loader + 至少 1 个示例插件包（Excel 或最小示例）；Excel/剪映插件包为 Plugin | **Core** | G-03/F-07/N-07 | 插件加载/执行测试；ADR-0004（loader/catalog/sample-minimal/PluginHost 已落，Excel/剪映插件包待补） |
| X-13 | 三语 en/zh-Hans/zh-Hant + 无障碍门槛（VoiceOver/键盘/减少动态/对比度≥4.5:1） | **Core** | H-04 | 无障碍测试 |
| X-14 | 默认无遥测、日志脱敏、本地诊断包 | **Core** | I-06 | 隐私测试 |
| X-15 | 自有签名更新源 + Ed25519/清单 + 原子替换/回滚 + 自动检查 UI；清单/签名/下载/staging/原子替换/回滚引擎与测试已落（2026-12-26，残余更新源托管/签名密钥/自动检查 UI） | **Core** | I-05 | 更新测试（`crates/gd-cli/tests/update_apply.rs`） |
| X-16 | Windows/Linux 源码、Rust core、协议测试、CI 编译保留 | **Core（工程）** | 2/N-01 | CI 检查 |
| X-17 | 7 条冲突裁决落地（scope §2.1） | **Core** | 2.1 | scope 对照审查 |
| X-18 | 明确不做清单的替代/归属完整（N-01..N-15） | **Core** | N-01..N-15 | 每项有 owner |
| X-19 | A-07 UI 链接与脚本化验收（URL scheme + 启动参数） | **Core** | A-07 | 启动参数/URL 测试 |
| X-20 | C-07 输入路由与守卫（public/SkyLight/Electron/brief-focus/AXPointerFallback） | **Core** | C-07 | 路由/回退测试 |
| X-21 | E-07 语音前端/协议（label/voice_out/speech_fallback/audio_end_id） | **Core** | E-07 | 事件/标签测试 |
| X-22 | I-07 工程安全（Cargo audit/deny、secret scan、依赖许可审计、helper IPC 鉴权、路径限制） | **Core（工程）** | I-07 | CI 门禁测试 |
| X-23 | F-06 服务监督/自配置/权限预检/首启/诊断 | **Core** | F-06 | 单测/首启测试 |
| X-24 | C-05 KillSwitch/InputArbiter/只读模式/act_together 编排 | **Core** | C-05 | 安全/并发测试 |
| X-25 | H-03 UI 行为不变量（三问/六时钟 see-send-think-act-app-check/Overlay invisibility/确认超时拒绝） | **Core** | H-03 | 行为验收 |
| X-26 | 出站 provider/decider 白名单（egress，见 SD-45） | **Core** | A-03/B-06 | 白名单/拒绝测试 |
| X-27 | BYOK 发布门禁：主通道真实 key 冒烟、缺失 key 降级、无账号首启 | **Core（验收）** | N-05/I-04 | 真 key 冒烟测试 |
| X-28 | 性能预算：helper ping/health、ax/frame、冷启动、RSS、overlay fps、回归偏差 | **Core（验收）** | I-03 | 基准测试 |
| X-29 | 已知边界/限制声明（C-08、D-03、N-*） | **Core（文档/UI）** | §6/§5 | UI 可见提示 |
| X-30 | CI 必需 job（fmt/clippy/单测/协议/安全/rust-anything/helper/E2E/UI/bench/audit/secret scan/Windows-Linux compile/签名公证） | **Core（工程）** | I-09 | CI 配置审查 |
| X-31 | ADR-0001..0004 定稿（Tauri 窗口、实时运行时、同步 PR、插件 SDK） | **Core（工程）** | I-08 | ADR owner/里程碑 |
| X-34 | E-07 语音前端/协议测试、X-31 ADR、X-32 映射表入 docs/audit/、SKY-14 更新器 6 线程 Range/重定向白名单 | **Core（工程）** | E-07/I-02/I-05 | 测试/文档核对 |
| X-35 | 统一 Action IR（ActionPlan/Step/Receipt，ADR-0005）：命名空间/坐标/快照/5 态/错误码/line 与 step 适配/IR 可选协议字段 | **Core** | A-01/A-04/C-06/F-03 | 黄金样例/roundtrip/过期测试 |
| X-36 | gd-ref.v1 参考 sidecar（ADR-0007/sidecar-contract.md）：Phase 0 已实现 `crates/gd-ref`（publish=false, dev-only）+ gd-ref-fake 的握手/请求/应答/错误/EOF/坏版本，以及 `hello`/`ping`/`echo`/`safety.check`/`lines.parse`/`lines.feed`（80 例 StarDive fixture）/`stream.feed`/`grounding.parse`/`safety.rules`/`exec.*`（内存 fake）/`brain.turn`/`provider.stream`/`cancel`（stub）/`shutdown`；剩余 `socket`/`deadline`/协议事件流/ref-recorded 后端待后续；`action.normalize` 已接 gd-core ActionResult；CI 不连上游 | **Core（工程）** | I-02/ADR-0007 | sidecar 帧/错误/权限测试 |
| X-37 | ADR-0005..0007（Action IR/workspace+async/error/gd-ref）与 Phase 0 spike 记录 | **Core（工程）** | I-08 | ADR/审计文档核对 |
| X-32 | 上游工具/测试映射与对等子集清单（6+11→16；207 test files/10 e2e；4,166 用例子集；映射表见 `docs/audit/x32-mapping.md`，2026-12-25 完成；对等子集为目标范围，未移植） | **Core（工程）** | I-02/A-04 | 映射表入 `docs/audit/` |
| X-33 | Context Hub（OpenSkydive 未实现提案） | **1.1** | OS-45 | 保留评估，不纳入 1.0 |

---

## 5. 工具映射（A-04）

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

**计数**：OpenSkydive 6 + StarDive 11 = 17；去重 observe、act 两个 → 15；加 act_together → **16 个统一工具**。

## 6. 已知边界 / 限制（如实声明，不是遗漏）

- Skypro 反检测仅覆盖前台、USB HID 可表达事件；Unicode/IME/SystemDefined/后台键盘 passthrough + `degraded` 标记；f87 缺失但在线仍重建 VHID。
- 反检测模式默认关闭、显式 opt-in、只接管自身进程输入。
- 非标准路径 IME 不旁路；蓝牙/绘图板/手势/多媒体键不支持。
- 1.0 仅 macOS 14+ arm64；Windows/Linux/Wayland 等 1.1 对等。
- 旧品牌/账号/计费/云功能不移植。
- 私有 API（SkyLight、CGEvent 私有字段、SLEventPostToPid、SLPSPostEventRecordTo、AX 私有）的系统升级风险通过兼容层与降级策略管理。
- 768/2048 视觉 token 预算与 2048px inspect 抓拍长边是不同口径；ChangeGate/FrameGate 双口径见 D-03。
- 上方状态图例外：SKY-22 为 Known limitation，OS-45/X-33 为 1.1。
