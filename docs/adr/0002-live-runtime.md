# ADR-0002: 实时语音 / Skydive Rust 运行时与模块边界

- 状态：Accepted（Phase 0 设计；BYOK 冒烟待 Phase 1）
- 日期：2026-12-25
- 关联：scope E-05/E-06/E-07、feature-inventory SD-14..17/46..50、OS-47..50、acceptance §2.5

## 决策

1. **模块拆分**：
   - `gd-live`：长会话语义——状态机、音频/帧泵、barge-in、DSL 循环、工具调用、视觉 TileDiff/ROI、四表记忆、checkpoint、Replay、重连。
   - `gd-stt`：VAD/onset、wake、ASR trait、utterance clean、TTS trait、本地模型管理。
   - `gd-model`：provider catalog、Keychain/凭据、egress 检查、WS/SSE 传输、token 用量。
   - `gd-core` 不依赖 `gd-live`；通过 `Executor`/`CommandSink` 注入执行。
2. **适配器优先**：`LiveAdapter` 统一 `connect/send_audio/send_frame/send_text/send_tool_result/events/close` + 能力字段（`audio_rate/max_fps/prefers_crops`）。
   - 双主通道：Qwen Direct（DashScope，基线 qwen3.8-omni-flash-realtime）、Seed Realtime（火山）。
   - 可选适配器：Seed Agent、Ark 按句/`ark_seed`、Gemini Live、OpenAI Realtime、Gemini Interactions、Qwen Omni、`qwen-omni`。
   - 不接入 Raixis/Mars hosted（N-05）；BYOK 直连 key 走 Keychain/env。
3. **Fake-first**：先用 `FakeLiveBackend`/fake executor/内存四表跑通协议回环、工具回执、断线与重连，再做 Qwen/Seed 真 key 冒烟。CI 不依赖真实 key/网络。
4. **共享 Skydive 运行时不变量**（1.0 必须）：
   - DSL StreamParser、VAD/onset、barge-in/stop 词、overlay/ink、TileDiff 32×32 + ROI guard、cruise 768/inspect 2048 双预算、主目标保护、16px 点击簇防打转、checkpoint、清除记忆撤销旧回填/在途历史。
   - 四表 SQLite：tasks/files/history_items/history_blobs；7 天 TTL、256MiB 配额、脱敏、可选加密、shared-blob-safe GC；单写者/WAL/通道化，避免持锁 await。
   - 重连：1→2→4→8→16→32s 退避、稳定 30s 重置；重连前复核会话/模型/共享范围/授权/麦克风；不重放断线音频、工具调用、历史转写；重连后重取画面；未确认动作不补发；关麦取消重试；鉴权失败不重试。
   - wake：本地 24kHz PCM 检测 + 500ms 预录 + 20ms 包；约 5s 静默收束；非固定唤醒词。
   - Replay：默认关、显式 opt-in；录制原声/共享画面/模型消息/动作；上限 100k 事件/256MiB；目录 0700；未加密警示；与诊断包隔离；关闭即停写。VoiceContext/Seed trace content-free。
5. **协议/IR**：实时 DSL → `gd-core` 统一 `ActionPlan/Step/Receipt`（ADR-0005）；overlay/ink 与执行动作分命名空间；`dsl_to_*` 只覆盖执行类子集，overlay 走独立事件。
6. **overlay/ROI**：所有 overlay 带 `frame_seq/epoch/coord_space`；像素↔norm1000 单点转换；snapshot/capture_id 过期 fail-fast。

## 风险与 crate（版本以 Cargo.lock 为准）
- 音频：`cpal` 采集/播放，`rubato` 重采样；固定 20ms 包/PTS/seq 对齐；先测时钟漂移/回声/barge-in。
- WebSocket：`tokio-tungstenite` + `rustls`（或 reqwest WS）；显式状态机 + CancellationToken；epoch 去重；故障注入。
- msgpack/Dexter：`rmp-serde`；限长/限深/数组上限；fuzz。
- DSL 解析：手写字节扫描器（`memchr`/小状态机），黄金语料 + `proptest` 对拍 Python/JS。
- SQLite：`rusqlite`（bundled）或 `sqlx`；单写 actor；事务化 GC/VACUUM；配额崩溃测试。
- 加密/密钥：AEAD（`chacha20poly1305`/`aes-gcm`）、`security-framework`、`zeroize`/`secrecy`；密钥缺失 fail-closed；迁移独立格式。
- 并发：`tokio-util::CancellationToken`；动作不可重放；每 plan 一个 owner；lane 串行；竞态回归。

## Phase 0 最小实验
- **E0 协议回环**：StarDive 行 DSL / OpenSkydive step / Skydive DSL → IR → wire → fake executor → Receipt；覆盖全部动词、4 模式、确认/拒绝/超时、stale/capture_id、readonly、dry-run/guide；dry-run/guide 零输入；0 重复派发；5 态映射一致；未知字段拒绝。
- **E1 坐标/快照性质**：norm1000/pixels/crop/多屏/scale/display 变换；元素 table/capture_id/`c7:17` 过期；scroll 单位不静默转换；act_together 同 app 共享/独占。
- **E2 Fake 实时/Skydive**：FakeLiveBackend + 脚本 VAD；16k/24k、20ms 包；barge-in/stop；部分 DSL；overlay/ROI；四表记忆/checkpoint；各阶段断线；退避/不重放/重取画面/关麦取消。
- **E3 BYOK 冒烟**（Phase 1）：Qwen Direct（DashScope）+ Seed Realtime（火山）各一次真实会话；无账号依赖；缺 key 降级；记录 P50/P95 与错误分类；Secret 不进日志。
- **E4 Replay**：默认关；开启录制/停止/断线；目录权限/上限/脱敏/隔离。

## 后果
- 正向：实时/Skydive 与执行解耦，provider 可插拔；fake 先行使协议/记忆/重连可无 key 测试。
- 风险：音频时序/回声、SQLite 并发、DSL 流式边界、多 provider 差异；需 E2 故障注入与真机 BYOK 冒烟。
