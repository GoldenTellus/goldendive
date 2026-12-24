# ADR-0007: Python/JS 参考 sidecar 契约（gd-ref.v1）与 Fake 分层

- 状态：Accepted（Phase 0 协议/fake 已实现；真实参考适配器、其余 ops 与 fixtures 待后续；仅测试/对等用途，不进 1.0 运行时）
- 日期：2026-12-25
- 关联：[sidecar-contract.md](../sidecar-contract.md)、scope I-02、feature-inventory X-36/X-08、AGENTS.md

## 背景
goldendive 用 Rust 重写业务内核，但三个上游（Python/JS/Swift）是语义参考与对等测试来源。需要一套**仅开发/测试期**的参考进程契约，既能让 Rust 内核直接对比上游行为，又不把 Python/JS/Node 带入发布运行时。

## 决策
1. **只用于测试**：`gd-ref.v1` 是 dev-only 的参考 sidecar 契约（crate `crates/gd-ref`，`publish = false`，不进发布包）；1.0 运行时只有 Rust 内核 + macOS 原生 helper（Swift/ObjC/C）+ Tauri UI。
2. **传输**：stdio JSONL（每行一个 JSON，UTF-8；stdout 仅协议，stderr 仅日志）；可选 Unix socket（0600）。二进制帧 Phase 0 用 base64。
3. **协议**（详见 `docs/sidecar-contract.md`）：
   - 启动：`--stdio --contract gd-ref.v1`；5s 内 `hello` 握手（v/语言/版本/schema_digest）；不匹配快速退出。
   - 请求：`{"v":"gd-ref.v1","id":N,"op":"...","args":{...},"deadline_ms":...}`；按 id 匹配；可并发。
   - 应答：`{v,id,ok,result}` 或 `{v,id,ok:false,error:{code,message,retryable,detail}}`。
   - 事件：`{v,event:"stream.delta",ref:"id",seq,data}`（仅流式 op）。
   - 控制：`cancel {target:id}`、`shutdown`、EOF 关闭；关闭宽限 2s 后 kill；默认超时 30s（decider 2.5s、确认 60s）。
4. **安全**：临时 cwd、环境变量白名单、secrets 不进 argv、默认无网络；stderr 截尾脱敏；socket 0600；路径/symlink/跨 UID 校验；畸形 JSON 返回 `bad_request` 不崩。
5. **参考来源**：本地 `GOLDENDIVE_REF_ROOT` 可只读导入 `../StarDive`/`../OpenSkydive`；CI 不 clone 上游，只跑 recorded fixtures + 仓库内 fake sidecar。
6. **ops 范围**：`hello/ping/shutdown`；`safety.rules/safety.check`（StarDive gate 纯规则 + fake decider）；`lines.parse/feed`（commands.py）；`stream.feed`（StreamGuard）；`action.normalize`（OpenSkydive action-result.js）；`grounding.parse`；`exec.observe/act/query/frame/hash/reset`（native-fake）；`brain.turn/provider.stream`（fake_brain/ScriptBrain）；事件必须过 `goldendive.protocol.v1` schema。
7. **Fake 分层**：测试可切换 `fake` / `ref` / `recorded` 三种后端（Phase 0 仅 fake；ref/recorded 待实现）；发布二进制不含 ref 代码；CI 用 fake + recorded fixtures。
   - 当前 `gd-ref-fake` 实现协议握手/ping/echo(debug)/safety.check(诊断)/lines.parse+lines.feed(gd-core 初始子集，诊断)/stream.feed(gd-model StreamGuard 诊断)/grounding.parse(gd-vision 诊断)/cancel(stub)/shutdown；其余文档 ops 返回 `not_implemented`，它不是上游语义 oracle。
8. **Provenance**：fixtures 记录 `Source: repo@sha`、文件/作者、License；不盲拷大 fixture（先子集/生成脚本）。

## 后果
- 正向：可在无真机/无 key 下验证协议/安全/回执/流式；上游行为变化可用同一契约对拍（drift 检测）。
- 成本：需维护侧车适配器与 fixtures 许可/大小；参考 sidecar 不是产品运行时，需防止误打包。
