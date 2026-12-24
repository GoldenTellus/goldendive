# gd-ref.v1 Reference Sidecar Contract

> 仅用于开发/测试/对等验证；**不进入 1.0 发布运行时**。关联 ADR-0007。
>
> **当前实现状态（Phase 0 初始）**：`crates/gd-ref`（`publish = false`，dev-only）+ `gd-ref-fake` 已实现 JSONL 握手/请求/应答/错误处理、`ping`、`echo`（debug-only）、`safety.check`（gd-safety 诊断，非上游 oracle）、`lines.parse` / `lines.feed`（gd-core 行 DSL，按 StarDive@4ac750f3 `commands.py`/`draw.py` 语义并与 80 例 fixture 对拍，含元素表/规范行重写/围栏/norm1000；非上游 oracle）、`stream.feed`（gd-model StreamGuard 诊断）、`grounding.parse`（gd-vision 诊断）、`safety.rules`、`exec.observe/act/query/frame/hash/reset`（内存 fake helper 诊断）、`brain.turn`/`provider.stream`（gd-model FakeProvider 诊断）、`action.normalize`（gd-core ActionResult 移植）、`cancel`（ack stub）、`shutdown`、EOF/非 UTF-8/错误版本/畸形 JSON/行过长处理。`socket`、`--socket`、`deadline_ms` 超时执行、协议事件流、ref/recorded 后端尚未实现。真实 Python/JS 参考 sidecar、fixtures、recorded/ref 后端待后续 PR。

## Transport

- 主：stdio JSONL（UTF-8，一行一 JSON；stdout 只输出协议帧，stderr 只输出日志）。
- 可选：Unix domain socket（`0600`，路径通过 `--socket`）。
- 启动参数：`--stdio --contract gd-ref.v1` 或 `--socket <path> --contract gd-ref.v1`（socket/参数解析尚未实现；当前 fake 仅 stdio，忽略参数）。
- 二进制帧：Phase 0 使用 base64 字段；后续可协商专用通道（未实现）。

## Handshake

1. 客户端启动后将 5s 内读取 sidecar 第一行（`hello`；`schema_digest` = `gd_protocol::schema_sha256()`，即 `protocol/schema/goldendive.protocol.v1.json` 的 SHA-256）：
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
- `deadline_ms` 可选（默认 30000；decider 2500；确认 60000）。**当前 fake 仅解析不执行**；真实 sidecar/客户端负责超时（`timeout`/`cancelled`）。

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
- EOF 关闭；`shutdown` 宽限 2s 后 kill；未知 op → `error.code=unsupported_op`；已知但未实现 op → `error.code=not_implemented`；畸形 JSON/非 UTF-8/行 >1MiB → `bad_request`/`line_too_long` 不崩溃；畸形请求 id 固定为 0（客户端按非法响应处理，不复用）。
- `ok` 响应示例：`ping` → `{"pong":true}`；`shutdown` → `{"bye":true}`；`echo` 仅 debug 用；`cancel` → `{"cancelled":<target>,"stub":true}`（不取消任何任务）。
- 错误码：`bad_request`、`bad_version`、`unsupported_op`、`not_implemented`、`line_too_long`（后续：`timeout`、`cancelled`）。`detail` 字段可选，省略时不输出。

## Ops（Phase 0）

| op | 输入 | 输出 | 参考来源（只读） |
|---|---|---|---|
| `hello`/`ping`/`shutdown` | — | 握手/`pong`/bye | goldendive 适配器 |
| `ping` | — | `{"pong":true}` | goldendive 适配器 | **已实现** |
| `echo` | any | 原样返回 args（debug-only） | goldendive 适配器 | **已实现** |
| `safety.check` | `command`（必填 string）, `readonly?` | `{verdict,reason,layer,source}`（使用 gd-safety 初始规则，非上游 oracle） | StarDive `safety/gate.py` 语义参考（未对拍） | **已实现（诊断）** |
| `cancel` | `target` | `{cancelled,stub:true}`（ack stub，不取消任务） | goldendive 适配器 | **stub** |
| `shutdown` | — | `{"bye":true}` 后退出 | goldendive 适配器 | **已实现** |
| `safety.rules` | `{}`（或省略） | gd-safety 层序/阈值/错误码/规则计数摘要 | StarDive `safety/gate.py` | **已实现（诊断快照，非上游 oracle）** |
| `lines.parse` | `line`（必填）, `width?`, `height?`, `index?`, `elements?` | `{kind:"command",command:{verb,args,line,index}}` / `{kind:"rejected",rejected:{raw,reason,index}}` / `{kind:"none"}` | StarDive `commands.py::parse_line` + `draw.py::parse`（fixture 对拍） | **已实现（fixture 对拍）**（gd-core，非上游 oracle） |
| `lines.feed` | `chunks[]`（必填）, `width?`, `height?`, `space?`, `elements?` | `{events:[...],prose:[...],pending,count,in_fence,source}` | StarDive `commands.py::LineParser`（fixture 对拍） | **已实现（fixture 对拍）**（gd-core，不 flush；`pending` 返回未完成尾行；`space=norm1000` 需 width/height） |
| `stream.feed` | `deltas[]`（每项 `{text,offset,attempt?}`） | `{events:[{kind,...}],emitted,next_offset,source}` | StarDive `brain/stream_guard.py`（fixture 对拍） | **初始子集**（gd-model StreamGuard，非上游 oracle） |
| `action.normalize` | `step`+`note?`+`lastAction?` 或 `error`（+`refused?`/`aborted?`）或 `op`+`reply?` | `{effect,route?,evidence?,hint?,source:"gd-core-action-result"}` | OpenSkydive `src/action-result.js` | **已实现**（gd-core 移植，与 rust-anything 试点并行） |
| `grounding.parse` | `text`（必填）, `image{width,height}`（必填）, `convention?`（pixels/norm1000/norm1000yx/norm1） | `{points:[{x,y}],pair,`yes`,convention,source}` | OpenSkydive `src/vision/grounding.js` | **初始子集**（gd-vision，非上游 oracle） |
| `exec.observe/act/query/frame/hash/reset` | `{id?,op?,app?,...}` | JSONL helper 风格响应/错误码；per-app seq/hash/capture_id；reset 清除 | OpenSkydive `test/native-fake.js` + `src/executor/native.js` | **已实现（内存 fake，无 OS/输入调用）** |
| `brain.turn`/`provider.stream` | messages/deltas/text/fail 等 | 单 JSON 结果含 `events[]`（不发射协议事件帧） | StarDive `clients/scripts/fake_brain.py`、OpenSkydive `test/fake-brain.js`、`gd-model::FakeProvider` | **已实现（FakeProvider 诊断，非上游 oracle）** |

所有事件/命令字段必须能通过 `goldendive.protocol.v1` schema（goldendive 侧强类型模型）。

## Security

- 临时 cwd；环境变量白名单（不传 API keys）；secrets 不进 argv/日志。
- 默认无网络；需要联网的真实验证单独显式启用（BYOK 冒烟）。
- stderr 仅日志且截尾/脱敏；socket 0600；路径/symlink/跨 UID 校验。
- 参考源只读：`GOLDENDIVE_REF_ROOT` 指向本地 `../StarDive`/`../OpenSkydive`；禁止修改上游目录（尚未实现参考适配器）。
- CI 不 clone 上游、不需要 key/fixture 大文件；Phase 0 只跑仓库内 fake sidecar 协议测试；真实 recorded fixtures 后续补充。

## Fixtures & Provenance

- fixtures 记录 `Source: repo@sha`、原文件、作者、License；大文件（`gate_cases.json`、`lines_cases.json`）先做子集/生成脚本，不盲拷。
- `crates/gd-core/tests/fixtures/line_parity.json`：Source: StarDive@4ac750f3（`commands.py`/`draw.py`/`act/keys.py`/`open_links.py`），PolyForm Noncommercial 1.0.0 + Freefall MIT；80 条精选命令由上游 Python `parse_line()` 只读录制，`tests/line_parity.rs` 对拍 verb/args/规范行与 rejected/none 分类。
- `contract` 摘要（见 rust-anything 试点）入 CI；上游变更后重录检测 drift。
