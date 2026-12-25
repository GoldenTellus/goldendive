# 审计记录（Audit）

本目录保存 goldendive 范围/功能覆盖/文档质量审计记录。

## 2026-12-25 文档与满血覆盖审计（5 个子 agent）

审计对象：`docs/scope.md`、`docs/feature-inventory.md`、`docs/acceptance.md`、`docs/adr/0000-architecture.md`、`README.md`、`NOTICE.md`、`docs/upstreams.md`。
上游基线：Skypro v0.0.6 (`155208f`)、OpenSkydive v0.1.53 (`d4d9796d`)、StarDive v0.0.22 (`4ac750f3`)。

五路审计：
1. Skypro 覆盖审计：发现 P0（接管范围/能力边界/TCC 归属/macOS 14-15-26 兼容/Tester/更新器/socket 暴露）、P1（tap 退避/驱动 flags/镜像细节/权限细节/日志/UUID/更新器 UX/测试矩阵/红线）、P2。
2. OpenSkydive 覆盖审计：发现 P0（`/agent/task`、Relay、Canvas、chatgpt backend、act_together 归属）、P1（until/agent 工具/observer-playbooks/native-tools 细节/point/onboarding 与 settings/benchmark）、P2。
3. StarDive 覆盖审计：发现 P0（自动暂停双机制、SecureFieldMask 帧级遮蔽、只读意图护栏）、P1（能力位/目录控件/重连/wake/主目标/16px/checkpoint/Overlay 隐身/copy/strategies/PTT 退役）、P2（draw 计数/三表/TaskStore/routines/帧差双口径/KPI 分层/TTS/Raixis/edition/onboarding）。
4. 内部一致性与颗粒度审计：发现 P0/P1/P2（scope↔inventory 双向缺项、acceptance 缺 ID 映射、repeat 冲突、draw 计数、desk 归属、工具映射、插件交付、LICENSE、BYOK 门禁、默认值、CI、crate 映射、N 清单）。
5. 历史缺口闭合审计：11 项历史缺口 8 完整闭合、3 部分闭合、0 未闭合；新增 P0 egress 白名单与若干 P1。

处理：以上发现已合入 `v1.0-scope-2` 文档修订（scope/inventory/acceptance/ADR/NOTICE/README 等）；后续每个上游能力回溯审计继续记录于本目录。

## 残余与复核（2026-12-25 第二轮）

- 第一轮 11 项历史缺口：8 完整闭环、3 部分闭环，已全部在 v1.0-scope-2 中补写；第二轮复核发现的 P0（ADR 15→16 工具、ADR D7 口径、crate 映射 gd-platform/gd-plugin、kind4 分片语义、native-tools 精确 action 表、Dexter 指针通道、Skydive Replay、首次披露/接收方同意、语音前端/语音模型管理、early/clarify/cutoff）及 Phase 0 spike 修订已在 `v1.0-scope-3` 中补齐（scope/acceptance/inventory + ADR-0001..0007 + phase0.md）。
- 待后续核验项：ADR-0001..0004 定稿仍待 owner/真机验证（Tauri+Glisse PoC 实测、BYOK 冒烟、插件 SDK Phase 1 等）；P1 细节（多屏 8KiB/参考图阈值、确认倒计时/PTT/TTS 语义矩阵、Seed trace 限额、instant 完整词组、微信窗口定向/Device Hub）已写入 scope/inventory/acceptance。X-32 工具/上游测试映射表已完成并落 `docs/audit/x32-mapping.md`（2026-12-25）；进度台账见 `docs/audit/progress.md`（当前基线 `1c7be54`：703 workspace tests passed, 0 failed；Swift helper 197 tests；desktop Vitest 166 + Tauri Rust 118 tests；VHID/input relay 测试通过）。

## rust-anything 试点（2026-12-25）

- `docs/audit/rust-anything-pilot.md`：OpenSkydive `src/action-result.js` 首试点通过 diff 118/118、fuzz 910/910、gate passed、contract check passed；产物位于 `tools/rust-anything/action-result-rs/`（dev-only，不发布）。

## X-32 工具 / 上游测试映射（2026-12-25）

- `docs/audit/x32-mapping.md`：统一 16 工具映射（OpenSkydive 6 + StarDive 11 − 2 去重 + `act_together`）与对等测试目标范围（OpenSkydive 207 test files/10 e2e、StarDive 441 文件/4,166 用例基线，均为上游目标口径，非已移植计数）；当前实现为 gd-mcp 目录/注册表 + JSON-RPC dispatcher + JSONL stdio transport。
