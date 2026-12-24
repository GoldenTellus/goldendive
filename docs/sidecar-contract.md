# gd-ref.v1 Reference Sidecar Contract

> 仅用于开发/测试/对等验证；**不进入 1.0 发布运行时**。关联 ADR-0007。

## Transport

- 主：stdio JSONL（UTF-8，一行一 JSON；stdout 只输出协议帧，stderr 只输出日志）。
- 可选：Unix domain socket（`0600`，路径通过 `--socket`）。
- 启动参数：`--stdio --contract gd-ref.v1` 或 `--socket <path> --contract gd-ref.v1`。
- 二进制帧：Phase 0 使用 base64 字段；后续可协商专用通道。

## Handshake

1. 客户端启动后将 5s 内读取 sidecar 第一行：
   ```json
   {"v":"gd-ref.v1","event":"hello","language":"python","impl":"star-dive-ref","version":"0.1.0","schema_digest":"<sha256>"}
   ```
2. 不匹配/超时/脏 stdout → 客户端杀掉进程并报 `ref_handshake_failed`。
3. 客户端发送 `{"v":"gd-ref.v1","id":1,"op":"ping","args":{}}`，sidecar 回 `pong`。

## Messages

请求：
```json
{"v":"gd-ref.v1","id":7,"op":"safety.check","args":{"command":"...","context":{}},"deadline_ms":2500}
```
- `id` 单调整数；可并发；按 `id` 匹配。
- `deadline_ms` 可选（默认 30000；decider 2500；确认 60000）。

应答：
```json
{"v":"gd-ref.v1","id":7,"ok":true,"result":{...}}
{"v":"gd-ref.v1","id":7,"ok":false,"error":{"code":"bad_request","message":"...","retryable":false,"detail":{}}}
```
事件（仅流式 op）：
```json
{"v":"gd-ref.v1","event":"stream.delta","ref":"7","seq":3,"data":{"text":"..."}}
```
控制：
```json
{"v":"gd-ref.v1","id":8,"op":"cancel","args":{"target":7}}
{"v":"gd-ref.v1","id":9,"op":"shutdown","args":{}}
```
- EOF 关闭；`shutdown` 宽限 2s 后 kill；未知 op → `error.code=unsupported_op`；畸形 JSON → `bad_request` 不崩溃。

## Ops（Phase 0）

| op | 输入 | 输出 | 参考来源（只读） |
|---|---|---|---|
| `hello`/`ping`/`shutdown` | — | 握手/`pong`/bye | goldendive 适配器 |
| `safety.rules` | `{}` | 规则/阈值/错误码摘要 | StarDive `safety/gate.py` |
| `safety.check` | `command`, `context`, `decider: fake` | `Verdict`（allow/confirm/deny + reason/score） | StarDive `safety/gate.py` 纯规则 |
| `lines.parse` | `line` | `Command`/`Rejected`/`prose` | StarDive `commands.py::parse_line` |
| `lines.feed` | `chunks[]` | 命令/`prose` 流 | StarDive `commands.py::LineParser`（fixture 对拍） |
| `stream.feed` | `deltas[]` | 去重/乱序/重启/分歧事件 | StarDive `brain/stream_guard.py`（fixture 对拍） |
| `action.normalize` | `step`, `note`, `lastAction` | `ActionResult` 5 态/route/evidence/hint | OpenSkydive `src/action-result.js` |
| `grounding.parse` | `text`, `image{width,height}`, `convention` | `pairs[]` / `pixel points` | OpenSkydive `src/vision/grounding.js` |
| `exec.observe/act/query/frame/hash/reset` | `{id,op,...}` | JSONL helper 风格响应/错误码 | OpenSkydive `test/native-fake.js` + `src/executor/native.js` |
| `brain.turn`/`provider.stream` | messages/stream | 流式事件/工具调用 | StarDive `clients/scripts/fake_brain.py`、OpenSkydive `test/fake-brain.js` |

所有事件/命令字段必须能通过 `goldendive.protocol.v1` schema（goldendive 侧强类型模型）。

## Security

- 临时 cwd；环境变量白名单（不传 API keys）；secrets 不进 argv/日志。
- 默认无网络；需要联网的真实验证单独显式启用（BYOK 冒烟）。
- stderr 仅日志且截尾/脱敏；socket 0600；路径/symlink/跨 UID 校验。
- 参考源只读：`GOLDENDIVE_REF_ROOT` 指向本地 `../StarDive`/`../OpenSkydive`；禁止修改上游目录。
- CI 不 clone 上游、不需要 key/fixture 大文件；只跑 recorded fixtures + 仓库内 fake sidecar。

## Fixtures & Provenance

- fixtures 记录 `Source: repo@sha`、原文件、作者、License；大文件（`gate_cases.json`、`lines_cases.json`）先做子集/生成脚本，不盲拷。
- `contract` 摘要（见 rust-anything 试点）入 CI；上游变更后重录检测 drift。
