# ADR-0000: goldendive 1.0 总体架构

- 状态：Accepted
- 日期：2026-12-25
- 决策人：goldendive 项目所有者
- 相关文档：[scope.md](../scope.md)、[feature-inventory.md](../feature-inventory.md)、[upstreams.md](../upstreams.md)

## 背景

goldendive 的目标是把三个互补但独立的项目合并成一个产品，并保留它们持续迭代的能力：

- **Skypro**（macOS，MIT）：内核虚拟 HID 反检测输入、受保护窗口镜像、权限/驱动供应链经验。
- **OpenSkydive**（macOS/Windows，MIT）：后台 Computer Use 执行内核、MCP、视觉 grounding、Verifier/readback、多 lane 并发、跨平台原生 helper。
- **StarDive**（macOS/Windows/Linux，PolyForm 非商用 + MIT 上游）：中文语音、四模式、四层安全闸、35 事件协议、实时语音/Skydive、多端协议客户端与测试体系。

三个项目语言不同（Swift/ObjC/C、JS、Python、Rust、C#），架构不同，存在大量重叠（两套 planner、两套 MCP、三套输入、三套截屏、三套 UI）与产品冲突（账号计费、系统 TTS、PTT、Windows 范围、macOS 版本等）。需要一次性定下终态架构，避免"先做 MVP 再推倒"。

## 决策

### D1. Rust 统一业务内核 + 原生胶水（Rust-first，不是 Rust-only）

- 业务逻辑全部进入 Rust workspace：协议、会话、安全闸、引擎/DSL、provider/decider、视觉 grounding、planner/verifier、MCP、STT 接口、配置/轨迹、CLI。
- Crate 映射：`gd-protocol`、`gd-safety`、`gd-core`、`gd-platform`、`gd-model`、`gd-vision`、`gd-agent`、`gd-live`、`gd-stt`、`gd-mcp`、`gd-discovery`、`gd-plugin`、`gd-config`、`gd-trace`、`gd-desktop`、`gd-cli`、`gd-macos-client`、`gd-windows`（1.1）、`gd-linux`（1.1）；dev-only `gd-ref`（`publish=false`）。
- macOS 平台胶水（AX、ScreenCaptureKit、CGEvent、SkyLight、EventTap、DriverKit 交互）保留 Swift/ObjC/C，通过稳定 JSONL helper 协议与 Rust 内核通信；不为了语言纯洁性重写系统私有 API。
- 理由：Rust 提供单二进制、强类型协议/安全模型、并发安全、与 Tauri/Rust 客户端一致；原生胶水降低 macOS 私有 API 风险。
- 约束：新增纯逻辑模块优先 Rust；跨平台抽象在 `gd-platform`（gd-core 依赖它）；单文件 ≤200 行目标、硬上限 300。

### D2. 平台策略：1.0 macOS 先行，Windows/Linux 1.1 对等

- 1.0 交付 macOS 14+ Apple Silicon（arm64），放弃 macOS 13/Ventura 与 Intel。
- Windows/Linux 不发布、不打包，但保留 Rust core、`clients/core`、Windows/Linux 源码、协议测试与 CI 编译/单测；1.1 做功能对等（OpenSkydive Windows 产品线、StarDive Tauri/CLI/MSI、Linux X11/Wayland 等）。
- 理由：三项目都在 macOS 最强；goldendive 团队资源有限；不能删除已有跨平台资产。

### D3. UI：全新 Tauri 2 + React 19 + TypeScript + Vite + Glisse

- 不复用三家的 UI 代码/品牌/设计语言；仅吸收交互行为与不变量。
- Glisse 1.0.2 作为主组件库/设计系统（MIT，React 组件，Liquid Glass），主题用 `--lg-*`，不使用 Tailwind/shadcn 等其他 UI kit。
- 多个 Tauri 窗口：主窗口 Dashboard、HUD 命令栏、多屏 Overlay、灵动岛/状态胶囊、权限引导、菜单栏/托盘。
- macOS 原生窗口行为（非激活面板、screenSaver 级 overlay、点击穿透、多 Space、NSVisualEffectView 等）用 Tauri + 少量 `objc2`/Swift 插件解决。
- 理由：单一 UI 代码覆盖 macOS→Windows；新设计避免三套旧 UI 与品牌/许可问题；Glisse 满足用户对 Liquid Glass 的偏好。
- 插件交付：1.0 交付 `gd-plugin` SDK + manifest + 至少 1 个示例插件包（Excel 或最小示例），并在 ADR-0004 定稿。
- 风险：WKWebView 对 Glisse backdrop/CORS/透明窗口的限制，列入 Phase 0 spike。

### D4. 单一协议、单一安全真理源、单一工具目录

- 对外会话协议：`goldendive.protocol.v1`，以 StarDive 35 事件/21 基线能力位（macOS 可选 +2 → 23）/4 模式/13 字节媒体头（含 kind4 分片：每分片 1–8192B、body≤4MiB、offset0 32B SHA-256、同图像同 seq）为底改名版本化；四端 schema 测试。
- 安全：SafetyGate 四层顺序只在 `gd-safety` 实现；执行前安全由 SafetyGate，动作后完成校验由 `gd-agent` Verifier/readback；客户端/服务端双层拒绝与证据链字段履约。
- 工具：MCP 工具目录合并去重（**16 个统一工具** = OpenSkydive 6 + StarDive 11 − 2(observe/act) + act_together），HTTP + stdio 一致；`act_together` 直连 MCP 为 goldendive 新写。
- 理由：避免两套安全规则/确认/工具导致语义漂移；保证 StarDive 客户端硬约束与 OpenSkydive 执行语义统一。
- 出站 provider/decider 白名单（egress）归 `gd-safety`/`gd-model`：MCP caller 只能选择用户配置或 allowed 列表内项，loopback 例外，CWD 配置不可信，未授权拒绝不回退。

### D5. 上游主归属与持续同步

- 每子系统主上游：
  - 语音/安全闸/协议/实时/Skydive → StarDive
  - 执行引擎/Executor/MCP/视觉 grounding/Verifier/后台/Windows 执行 → OpenSkydive
  - 反检测 HID/窗口镜像/驱动供应链 → Skypro
- 1.0 基线冻结：Skypro v0.0.6 (`155208f`)、OpenSkydive v0.1.53 (`d4d9796d`)、StarDive v0.0.22 (`4ac750f3`)。
- 上游后续变化通过同步账本 + 同步 PR（语义移植 + 对等测试 + provenance）进入；不使用直接 `git merge`。
- 理由：三个上游每天高频迭代、语言/架构不同；主归属避免三方冲突。

### D6. 非商用与来源边界

- goldendive 为非商用项目。
- StarDive 新增部分为 PolyForm Noncommercial 1.0.0（Freefall 历史 43 提交 MIT）；OpenSkydive/Skypro 为 MIT。保留所有 LICENSE/NOTICE/源文件头；不搬运品牌图标/支付图标/营销素材。
- 按 crate/文件记录 provenance，未来如需商业化可替换受影响部分。
- 接入 `rust-anything`（MIT）作为纯逻辑移植的 record/diff/gate 门禁。

### D7. 1.0 冲突裁决（7 条）

1. Windows/Linux：1.0 只发布 macOS，资产保留，1.1 对等。
2. macOS 13：不支持，1.0 最低 macOS 14。
3. PTT：连续实时语音为主；PTT 仅在非实时/非 Skydive 模式作为可选输入；启用 Qwen Direct/Seed Realtime 等实时模式时退役 PTT 快捷键，不同时占用同一键。
4. TTS：live/云端 TTS 为主；本机 AVSpeech 可选（用户开启）；系统 TTS 仅离线兜底（可配置）；`say` 为协议事件。
5. 账号/托管云：不做；BYOK 直连 Qwen Direct/Seed-Realtime/Ark 等；不内置 Raixis 账号/积分/托管；只允许 OpenAI-compatible 式可选兼容网关插件，不复制 Raixis 账号协议。
6. 发现目录：4 工具 + 框架；核心 `core.*` + `canvas.*` + `desk.*` + point + providers；Excel/剪映为可选插件包；1.0 交付插件 SDK + manifest + 至少 1 个示例插件包。
7. 语言/无障碍：en/zh-Hans/zh-Hant；VoiceOver/键盘顺序/减少动态/增强对比（≥4.5:1）为发布门槛。

## 后果

- 正面：统一架构避免返工；安全/协议/工具单一实现；UI 一套；三上游能力有归属；保留可商用化切割空间。
- 负面/风险：Rust 重写体量大（MacOS MVP 粗估 2–3 个月以上）；Tauri+Glisse 在 WKWebView 的行为需 spike；macOS 私有 API 升级风险；上游同步工作量长期存在。
- 缓解：Phase 0 spike；rust-anything 对等门禁；feature-inventory 逐项验收；上游冻结基线。

## 未决/后续 ADR

- ADR-0001: 具体窗口/overlay 技术实现（Tauri 插件 vs objc2）
- ADR-0002: 实时语音/Skydive Rust 运行时与 provider 适配器
- ADR-0003: 上游同步 PR 与 provenance 细则
- ADR-0004: 插件包格式（Excel/剪映/skill）
