# ADR-0001: macOS 窗口 / Overlay 技术实现与 UI 行为规格

- 状态：Accepted（Phase 0 spike 草案，待 Tauri+Glisse PoC 验证后补实测结果）
- 日期：2026-12-25
- 关联：scope H-01..H-04、D-06、acceptance §2.7、ADR-0000

## 决策

1. **UI 栈**：Tauri 2 + React 19 + TypeScript + Vite + Glisse 1.0.2。所有常规控件用 Glisse；禁止 Tailwind/shadcn/其他 UI kit。
2. **窗口唯一配置源**：Rust `gd-desktop` 定义 `WindowKind`/`PanelSpec`；前端不自行建窗，只响应 Rust command/event。
3. **原生插件**：新建 `native/macos-panel`（Swift/objc2）负责 Tauri 无法表达的能力：`NSPanel` nonactivating、`level=.screenSaver`、`collectionBehavior`、`ignoresMouseEvents`/hit rect、`sharingType`、`NSVisualEffectView`、全局/修饰键 `CGEventTap`（语音键）、菜单栏三态。
4. **app 结构**：
   - `apps/desktop/`：React 页面 + `src/windows/` 纯 TS 状态机 + `src-tauri/` 薄宿主。
   - `crates/gd-desktop/`：`WindowKind/PanelSpec` 与窗口状态机纯逻辑（可单测）。
   - `native/macos-panel/`：原生插件。
5. **回退方案**：若 WKWebView 的性能/节流/透明度/毛玻璃/穿透不达标，采用混合：Tauri/React 负责 Dashboard、HUD、Settings；原生 AppKit/Metal 负责 Overlay/Draw/Island。**不得单押纯 Tauri 全窗口**。

## 窗口清单（PanelSpec）

| key | level / 样式 | 焦点与点击 | sharing | 尺寸/位置 |
|---|---|---|---|---|
| overlay（多屏） | NSPanel nonactivating，`screenSaver` | 全穿透，仅 pill 区接管；可成 key 只为 Esc/确认；不激活 | `.none` | 每屏 frame；Quartz 全局坐标 |
| draw | `screenSaver-1`，nonactivating | 全穿透，卡片 hit 才接管；永不 key | 默认 `.none`；模型可见开关开启后 `.readOnly` | 每屏 frame |
| confirm | overlay/岛内状态；独立窗则 nonactivating floating | 可成 key（Esc=拒绝）；“允许本次”非默认、无 Return 键 | `.none` | 跟随锚点/安全区夹边 |
| island | floating，nonactivating | 仅 typing/approval 可成 key | 显式 `.none` | 指针屏/记忆位置 |
| hud | floating，nonactivating | 点击后取 key；拖 ≥3pt；⌘=/+/-/0 缩放 70–160% | 待 PoC 定（默认尝试 `.readOnly`，需探针） | 默认指针屏顶中/记忆左上角/夹边 |
| output | floating，nonactivating | 点击后取 key；透明边穿透 | 待 PoC 定 | 栏下/动作点/拖动固定 |
| point | `screenSaver`，nonactivating | 全穿透、不抢焦点 | `.none` | 每屏 frame |
| permission-helper | floating | 非激活、仅自身可点 | `.none` | 吸附系统设置窗口 |
| dashboard/settings | 普通窗口 | 可 key/main | `readOnly` | 用户位置/屏幕 |
| tray | NSStatusItem | 左键面板/右键菜单 | — | 菜单栏三态（0/2, 1/2, 2/2 = 录屏+AX） |

**注意**：`Overlay/Panel` 的 `sharingType=.none` 必须**显式**设置并由探针验证（上游 StarDive 的 Island、OpenSkydive 的 PointOverlay/CursorCompanion/HUD/OutputFloat 并未统一设置，goldendive 不得假设默认值）。

## 边界接口（Rust 命令/事件，草案）

- commands：`ui_ready(window)`；`window_show(kind,{display_id,anchor})`；`window_hide(kind)`；`window_set_phase(kind,phase)`；`window_set_hit_rects(kind,rects)`；`window_set_sharing(kind,none|readOnly)`；`confirm_reply{confirm_id,approved,source}`；`hud_submit{text}`/`hud_steer`/`hud_stop`/`hud_new_task`；`overlay_stop`/`overlay_dismiss`；`voice_set_paused{bool}`；`permission_open(kind)`；`settings_set(key,value)`。
- events：`state://session`（mode/当前 app/接收方/聆听/审批）；`confirm://request|expired`；`island://phase`；`hud://phase`；`voice://level`；`permission://changed`；`overlay://ink`（仅渲染，非权威）；`window://geometry`。
- 不变量：Rust/`gd-safety` 是唯一决定者；UI 只渲染和上报意图；`confirm_reply` 带原始 `confirm_id` 与来源，Rust 用自身时钟重判超时（不信 UI 倒计时）；“允许本次”无 Return；非 key 面板的 Esc 由原生层回报，不依赖 JS 焦点；重载/重连不得自动批准；每窗口独立 capability ACL。

## 行为不变量（验收用，来源 StarDive/OpenSkydive）

1. Overlay：borderless nonactivating；level=screenSaver；ignoresMouseEvents=true；sharingType=.none；collectionBehavior 跨 Space/fullScreenAuxiliary/stationary/ignoresCycle；仅确认 pill 可成 key；丢弃自身注入事件；点击穿透仅 pill 命中区。
2. 多屏：Quartz 全局 top-left；每屏一个全屏 panel；safe-area 内缩 10；pill 水平夹边；caption 右优先/左回退；按屏幕归属显示；坐标在显示/裁剪/缩放后不漂移。
3. 省电：活跃 60Hz；idle 指针呼吸 12Hz 或 0.25Hz 轮询；ink/confirm/气泡/指针运动恢复 60Hz。
4. Draw：默认 `.none`；模型可见开关默认关；仅 `screen capture && !private` 才可加 `draw.visible`；开启时 `.readOnly` 并通知抓屏；Private 永不含绘制层；panel 永不 `canBecomeKey`；仅卡片/hit 区可点；answer 可关闭/复制/滚动；ink 上限 24；Esc/clear 清空。
5. 确认：UI 默认 3s（可配 1–10s，越界夹紧）；API 默认/超时 60s（`/agent/task` approval_seconds 5–900 默认 300）；`requestWindow` 到期不可暂停；hover 仅暂停本地计时；超时=拒绝（永不后台执行）；拒绝永远计数；`manualOnly` 禁 hover；批准来源仅点击/键盘、注入事件/太早点击忽略；“允许本次”无 Return；Esc=拒绝；VoiceOver 播报完整倒计时；语音确认不可用要提示。
6. Esc 矩阵：单次用户 Esc → 停朗读 + 清 ink/绘制（不吞普通 Esc，不把停止监听当停止任务）；1s 内第二次 → killAll：停任务/审批/采集、label→paused、实时语音进 `listeningPaused`；confirm 中 Esc=拒绝；文本输入/弹窗焦点时按字段归属处理；OpenSkydive HUD 顺序：先停听→再停 run→再关栏。
7. 灵动岛 11 态：hidden/invitation/ready/typing/listening/processing/working/approval/reply/finished/problem；超时 invitation 9s、ready 12s、finished 2.4s、reply 14s、暂停聆听 6s；hover 取消计时、菜单打开顺延、`canStop`/question 抑制；refresh 优先级 decision > invitation > listening > typing > problem > processing/working/reply > finished/ready；仅 typing/approval 可成 key；level floating。
8. 权限引导：顺序 AX → 录屏 → 麦克风 → **输入监控**（goldendive 新增第 4 项；与 AX 的重复授权策略、驱动扩展单列、`tccutil` 白名单）；仅 AX/录屏可拖；授权不弹系统 alert，而是打开系统设置并停靠 helper；**权限引导 HUD（新设计）与拖拽 helper（平台行为：0.4s 轮询/10s 自动关）分开实现/验收**，不强制套用 Skypro 的 60fps/15Hz/10Hz；菜单栏三态图标 0/2、1/2、2/2 及 tooltip；仅系统设置或自身前台显示；关闭自动消失、上下翻转/夹边。
9. Onboarding **7 页**：欢迎 → 首次披露/接收方同意 → 模型-BYOK → 本地模型下载 → 权限（4 项+驱动扩展）→ 语音 → 快捷键；门槛页不可跳过；重启恢复不隐含同意；完成需 consent 覆盖且门槛均 seen；每页保存；同意前不建会话、不抓帧；重启显示恢复横幅/待补权限。
10. 首次披露/接收方：接收方 = planner/live/STT/decider/key 并集；loopback/本地模型不列；接收方变化重新同意；布局变化复核；菜单栏显示接收方；旧 stored consent 迁移；同意前零会话/零抓帧。
11. 三问（可测字段）：ready/approval/history 必须显示——①看哪个 app + 接收方；②动作 + 麦克风态；③停止/拒绝路径。
12. 六时钟：see/send/think/act/app/check；`act` 展示时拆出 `waiting`（`act-waiting` 与 waiting 分列）；`totalMs = [see,send,think,act,app,check].sum`；数据来自 ClockReport 按 cmd_id 归当前 session；必须定义展示位置。
13. 历史：搜索仅 title/result/app 名；复制结果 2s 反馈；只记录实际批准项；失败步骤只显示动作词表；不落原始命令/输入；旧记录可读；今天/昨天/更早分组；上下键切换。
14. HUD：非激活 floating；run 阶段 idle/running/queued/finished/failed 与聆听独立；输入 `fresh/steer/continueLast`；⌘N 新任务；⌘=/+/-/0 缩放 70–160%（步长 10%）；点击才取 key；拖 ≥3pt；点外关闭空闲栏；Esc 顺序先停听→停 run→关；默认指针屏顶中，记忆左上角并夹边。
15. 输出卡/任务板：结果卡 20s（2–60）淡出；悬停暂停、离开从满时重计；sign-in/allow/打开转录/可 key/排队不消失；透明边穿透；默认栏下或动作点，拖动后固定；任务板最多 4 行，6s 无步骤判完成，20s 移除，多余 `+N`。
16. Point overlay：每屏 screenSaver 非激活点击穿透；不抢焦点；标记 3s 后淡出；指针上下文跳过自身忽略鼠标窗口。
17. 语音键/停顿：语音键左⌃默认、Fn、左/右⌥、右⌘、Off；一下开听/一下发送、按住说话；按住期间其他键取消；语音模式停顿 1–4s（默认 2s，0.5 步长）且需识别器 finalized；噪声底约 10s 自适应；barge-in 停朗读；暂停聆听≠停止任务；静音/波形态可见；STABLE_MS=600 与停顿阈值分开。
18. 菜单栏/托盘：左键面板/右键菜单；历史/暂停/停止/设置/退出；Dock 激活/登录项与菜单栏状态一致。
19. 无障碍：VoiceOver 标签、键盘顺序、减少动态、增强对比 ≥4.5:1；Glisse 自带 reduced transparency/increased contrast/reduced motion 不重复实现；三语 en/zh-Hans/zh-Hant。

## Spike 2 PoC（Tauri + Glisse on WKWebView）

目录 `spikes/tauri-glisse-poc/`（Tauri 2、React 19、TS、Vite、Glisse 1.0.2）。

### 当前实际状态（2026-12-25 真机运行记录）

- 已构建 `src-tauri/target/debug/bundle/macos/goldendive-poc.app`（`npx tauri build --debug --bundles app`）并启动；WindowServer 创建了 800×600 的 `goldendive PoC` 窗口。
- 当前 PoC 代码仅含最小 Glisse 组件页面（`Glass` + `SegmentedControl` + `Switch` + `Button`，见 `src/main.tsx`）；尚无前文设想的 `overlay.html`/`hud.html`/`settings.html`、Canvas ink、`data-glisse-backdrop`、`<dialog>` 或 `scripts/probe-window.sh`。
- 本机自动化截屏（Computer Use / `screencapture`）对 Tauri WKWebView 内容返回空白白屏，Safari 打开同一本地页面也呈同样现象，因此**无法用当前自动化环境确认 WKWebView 内 Glisse 是否实际渲染或交互**；已为 PoC 页面加上可见错误提示与深色渐变背景（便于后续人工确认），但透明窗/NSPanel/overlay/sharingType/性能等尚未实现和验证。
- 结论：Spike 2 **仍未完成**；需要 owner 在真实桌面手动运行该 `.app` 验证页面渲染与交互，并补做 `native/macos-panel` 原生插件（NSPanel/level/sharing/ignoresMouse/NSVisualEffectView/CGEventTap）实验后才能给出 Go/No-Go。

### 计划中的 PoC 完整内容（待补）

- 窗口：`overlay`（全屏透明/screenSaver/非激活/穿透/可切 hit 矩形）、`hud`（600×136 floating）、`island`、`settings`、`permission-helper`。
- 页面：`overlay.html`（Canvas ink 30fps + Glisse backdrop 卡 + `<dialog>` + pill）、`hud.html`、`settings.html`。
- 关键验证点与判据：
  1. 透明窗口：无白底/圆角残留；桌面像素透出。
  2. 非激活面板：显示/收起不改前台 app、不抢键盘；仅点击输入/审批成 key。
  3. screenSaver/多 Space/多屏：全屏 app 之上可见、跨 Space 跟随、多屏坐标正确。
  4. 点击穿透：空白穿透、pill 可点、拖拽不误触。
  5. `data-glisse-backdrop` 本地资源/CSP/CORS：控制台零错误；canvas 读像素成功（跨源保护检查）。
  6. `<dialog>` top-layer：可显示；Esc 只关 dialog、不误触发全局停止；不抢目标 app 焦点（或明确允许）。
  7. 毛玻璃透桌面：CSS `backdrop-filter` 只模糊 webview 内部；需 `NSVisualEffectView` 垫底；明暗/降低透明度材质变化。
  8. 30fps overlay：非前台 rAF ≥30fps；idle CPU 目标 <5% 单核；内存/GPU 预算内。
  9. 麦克风/Rust 音频：两类方案各录 3s；权限弹窗/拒绝路径明确。
  10. 全局热键/语音键/菜单栏三态/Dock policy；11. `sharingType=.none` 探针 `CGWindowList` sharingState=0 且 SCK 录屏不含。
- 命令：`pnpm test`（窗口状态机 Vitest）、`cargo test`（面板探针单测）、`pnpm tauri dev`、`scripts/probe-window.sh`（CGWindowList/sharingState）、`screencapture`、`sample <pid> 5`；真机阶段需 owner 授权。
- 失败回退见上文第 5 点。

## 后果
- 正向：Tauri/Glisse 共享一套前端、UI 行为不变量有明确验收；原生插件最小化。
- 风险：WKWebView 节流/透明/毛玻璃/多屏性能；若失败，覆盖层回退原生 AppKit/Metal（接受双实现成本）。
- 未决：`hud`/`output` 的 sharingType 取值、毛玻璃方案、Rust 音频 vs Web 麦克风由 PoC 定。
