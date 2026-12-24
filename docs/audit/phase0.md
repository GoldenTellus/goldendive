# Phase 0 Spike 汇总（2026-12-25）

四个 Phase 0 分析子 agent 的结论汇总与已落 ADR。所有结论均为只读分析，真机/授权类实验待 owner 执行。

## 1. Spike 1/6 — Skypro 输入 / TCC / 驱动

**代码事实**
- 5 tap = HID/Session/Annotated 三层共 5 个（HID head、Session head/tail、Annotated head/tail）；任一失败全部释放并 1s 重试；陌生 tap 重排限流 100ms / 2s 8 次 / 退避 2s / 同步等待 80ms。
- `f41>0` 普通合成被接管；**同时 `f41==0 && f87==0` 的 pre-spoofed 事件也被 relay**；仅 IME 按路径旁路；后台键盘检查 f40，**鼠标不检查**；SystemDefined 在 macOS 14+ 从 Annotated 排除，HID 延迟到 Session 归一；离线 fail-open；物理鼠标键/Esc ResetAll；看门狗 1.5s/3s。
- `CGEventPostToPid`/`SLEventPostToPid` 在 5 tap 的可见性静态不可确定；`SLPSPostEventRecordTo` 非 CGEvent 预计不可见；Skypro 自身 E2E 对 PostToPid 有覆盖但断言存在不一致（[31] 计数矛盾）。
- TCC：由 app 自身持有；bridge/驱动不持；失效清理仅当 `/Applications/Skypro.app`（或不存在）且新鲜子进程未授权；ad-hoc 重建即失效；Karabiner v9 离线包 SHA-256 `854caad5ccd5bbcd06614bb7421b2202f328816cc3a14cb0a7fbb80c680fcc24` + Team ID `G43BCU2T37`。

**必须改写的边界（已写入 scope C-08/C-03/acceptance）**
- 删除"所有 f41>0 / f41==0&&f87==0 全接管"为默认；改为 sender 身份（PID+start+SecCode 签名/Team ID）+ 事件形状白名单（无 f40/51/91/92、非 IME、非 SystemDefined、非离线）。
- 后台键盘判定扩展到 f41==0 分支与 SkyLight；**鼠标/滚轮同样检查定向字段**；鼠标 PostToPid 仅前台同一窗口可走 HID，否则 passthrough。
- `hold_ms`（0–5000）与 1.5s 鼠标看门狗协调：显式输入租约续期（最大 5000ms），无租约仍 1.5s/3s；测试。
- 自身 listen-only tap（语音键/指针/测试）需注册识别，避免被当成陌生 tap 触发 reseat。
- root bridge 增加请求级鉴权/审计（当前仅同 UID getpeereid）。
- 若 `postToPid`/SkyLight 不可见（或部分不可见）：不影响主架构——**后台继续用 OpenSkydive helper；HID 仅覆盖前台/全局事件**；不要将后台事件改走 HID；不可见类型标 `degraded.visibility`。Go/No-Go 以 T2/T3 可见性矩阵为准。
- TCC/新 bundle id 迁移：替换 `com.skypro.app`/Tester/`/Applications/Skypro.app` 硬编码（manifest/socket/UserDefaults/canonical path/update 校验/uninstall 清理）；helper 由签名 App spawn 继承 responsible process；开发构建需稳定签名或每次重置 TCC。

**真机实验（待 owner 执行）**：P0 构建/固定签名 → P1 `sudo install_vhid.sh`（管理员）→ P2 系统设置启用驱动扩展 → P3 授权录屏/AX/输入监控/麦克风 → P4 `tccutil reset` 恢复 → P5 物理基线（真实鼠标/IME/音量亮度/200Hz）→ P6 卸载/重装演练（`--driver-only`、force-lock、保留独立 Karabiner）。测试矩阵 T1–T8：自进程 HID 前台、`postToPid` 前台/后台键盘/后台鼠标/前台鼠标、SkyLight 键盘/鼠标/scroll/SLPS、IME、SystemDefined、白名单/PID 复用/伪造字段、物理接管与看门狗、关闭反检测/撤销权限/卸载。判据：白名单前台事件 `f41=0&&f87!=0&&f42=0&&f45=1`、事件数不增不减、点击误差≤1px；后台定向事件前台 App/key window/真实指针零变化；非白名单/IME/SystemDefined/物理输入行为不变；卸载无残留。

## 2. Spike 3/5 — 协议 DSL 映射与实时/Skydive 架构

- 两者不是同层：StarDive 行 DSL 是逐行动作/控制文本；OpenSkydive step DSL 是带 app/until/快照/5 态回执的 plan。**不能逐行直译**。
- 统一 `ActionPlan/Step/Receipt` IR（ADR-0005）：typed targets（Point/Region/Element/App/SecretRef）、FrameRef（seq/capture_id/display/size/scale/ts）、5 态 effect、错误枚举、模式/只读、plan_id/cursor、`act_together`。
- 不能 1:1 的 6 类：坐标空间（norm1000/px/crop）、状态式手势（hold/release vs modifiers）、单位语义（scroll pixels/pages、wait ms/condition、type newline/submit）、绘制目标（overlay vs canvas vs real mouse）、缺失动词（quit/fill_password/shift/locate_click/copy/inspect.region/move/focus/right/middle）、回执/错误（ok vs 5 态/自由文本 vs 枚举/dry-run）；另有命名碰撞（point/note/answer）。
- 实时拆分（ADR-0002）：`gd-live`（会话/状态机/重连/DSL/overlay/ROI/四表记忆/Replay/adapter）+ `gd-stt`（VAD/ASR/TTS/模型管理）+ `gd-model`（provider/凭据/egress/WS 传输）；`gd-core` 不依赖 `gd-live`。
- 双主 Qwen Direct/Seed Realtime；Seed Agent/Ark/Gemini Live/OpenAI Realtime/Interactions/Qwen Omni 为可选适配器（Seed Agent 保留在 1.0 scope，不得写成不做）；Raixis/Mars/账号排除。
- Fake-first；四表记忆 tasks/files/history_items/history_blobs（7d/256MiB/加密/脱敏/GC）、重连 1→32s/30s 重置/复核/不重放/重取画面/未确认不补发/关麦取消/鉴权失败不重试、wake 500ms 预录/5s 收束、Replay opt-in 100k/256MiB/0700。
- 风险：音频漂移/回声、WS 重连重复、msgpack 安全、DSL 流式偏移、SQLite 并发膨胀、加密/密钥、overlay 坐标、barge-in 竞态、provider 差异。Phase 0 实验 E0–E4 已列于 ADR-0002。

## 3. Spike 2/7 — UI 行为与 Tauri+Glisse

- 提取 20 条 UI 行为不变量（详见 ADR-0001）：Overlay 隐身/点击穿透、多屏坐标、省电、Draw 可见性/模型开关、确认倒计时/超时=拒绝/`manualOnly`、Esc 单/双击矩阵、灵动岛 11 态、权限 4 项、Onboarding 7 页（补披露/接收方/驱动扩展）、三问可测字段、六时钟（waiting 拆分）、历史、HUD（fresh/steer/continue、⌘N、70–160%、拖≥3pt、Esc 顺序）、输出卡/任务板、Point overlay、语音键/停顿阈值、菜单栏/托盘。
- 上游差异：Island/PointOverlay/CursorCompanion/HUD/OutputFloat 未显式 `.none`；goldendive 必须全部显式设置并探针验证；权限拖拽 helper 是 0.4s/10s 而非 60fps/15Hz/10Hz；UI 确认默认 3s（1–10）与 API 60s 并存。
- Tauri WKWebView 风险：透明窗口/白闪、非激活 NSPanel、screenSaver/多 Space/多屏、hit-rect 点击穿透、`data-glisse-backdrop` 资源/CSP/CORS、canvas 读像素、`<dialog>` top-layer、毛玻璃透桌面需 NSVisualEffectView、非前台 rAF 节流、麦克风（Web vs `cpal`）、全局热键/修饰键 CGEventTap、`sharingType=.none` 探针。
- PoC 设计：`spikes/tauri-glisse-poc/`（overlay/hud/island/settings/permission-helper + 页面/测试/探针/判据）；失败回退：Tauri 主窗口 + 原生 AppKit/Metal 覆盖层，或 Rust 音频/NSVisualEffectView 垫底。

## 4. Spike 4 — Rust 内核骨架 / gd-ref / rust-anything

- crate 顺序与接口（ADR-0006）：gd-protocol → config/trace → safety → platform → core → model/vision → stt/discovery → agent → mcp → live/plugin → clients → cli/desktop；tokio + 对象安全 async trait；`Send+Sync`；单运行时/lane/Desk/取消/reset RAII。
- `gd-ref.v1` sidecar 契约（ADR-0007 + `docs/sidecar-contract.md`）：stdio JSONL 握手/请求/应答/事件/cancel/shutdown/超时/安全；ops 覆盖 safety/lines/stream/action/grounding/exec/brain；CI 不连上游，用 fake+recorded；本地 `GOLDENDIVE_REF_ROOT` 只读对照。
- rust-anything 试点：首推 `OpenSkydive/src/action-result.js`（零依赖/MIT/5 态）→ `gd-core::ActionResult`；次荐 `safety/gate.py` 规则子集、`commands.py::parse_line`；状态机/async 类（SafetyGate/LineParser/StreamGuard/Lanes）手写 Rust + 上游 fixtures 对拍；开发产物放 `tools/rust-anything/`，不把绑定依赖带入发布。
- Phase 0 测试 10 组（协议/IR、安全六组、fake executor、四模式、确认/审批、MCP 16 tools、rust-anything、gd-ref、helper JSONL、UI 空壳）；布局（crates/gd-*、apps/desktop、native/macos-helper、protocol/schema、fixtures、tools/rust-anything、scripts/ci）；7 个 PR 计划已在 ADR-0006。
- 文档缺口修正：scope 版本统一、crate DAG/trait/错误/async 写入 ADR-0006、sidecar 契约、schema 落库、MCP 16 tools schema 快照、trace/config/helper IPC 契约、许可/fixture 审计、Phase 0 出口标准；见本次 scope/acceptance/inventory 更新。

## 5. 待 owner 执行 / 决策

1. 真机 Spike 1/6 步骤 P0–P6 + T1–T8（管理员/驱动扩展/TCC/物理输入）；Go/No-Go 判据见上。
2. 真机 Spike 2 PoC（Tauri+Glisse 窗口/覆盖层/性能）需 GUI 权限；可在本地运行或授权我启动。
3. BYOK 冒烟（Qwen Direct/Seed Realtime/Ark/OpenAI 等）需要你的 key（仅本地 env/Keychain，不入库）。
4. 依赖新增审批（tokio/async-trait/thiserror/serde/serde_json/sha2/base64/tokio-util/objc2 等）——按 AGENTS 需 owner 同意；Phase 0 骨架可先不引入第三方或用最小依赖。
5. 是否开启每日上游 triage 定时任务（当前仅写协议，未启用）。
