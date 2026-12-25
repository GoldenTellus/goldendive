# 依赖许可与安全审计（2026-12-25）

> owner 于 2026-12-25 批准最小网络栈依赖及 `cargo audit` + `cargo deny` CI 门禁；新增依赖需重新审批。

## 直接依赖

| crate | 版本 | 许可 | 用途 |
|---|---|---|---|
| `serde` / `serde_json` | 1.x | MIT OR Apache-2.0 | 协议/配置/轨迹 JSON |
| `sha2` | 0.10 | MIT OR Apache-2.0 | schema/文件哈希、HMAC |
| `async-trait` | 0.1 | MIT OR Apache-2.0 | 异步 Executor trait |
| `tokio` | 1.x（features: sync/time/net/io-util/process/signal） | MIT | 异步运行时/网络/进程 |
| `reqwest` | 0.12（rustls-tls, json, stream；禁用 default-tls/OpenSSL） | MIT OR Apache-2.0 | 真实 provider HTTP/SSE |
| `tokio-tungstenite` | 0.30（rustls-tls-webpki-roots） | MIT | 真实 provider WebSocket/实时 |
| `thiserror` | 2.x | MIT OR Apache-2.0 | 错误类型 |
| `futures-util` | 0.3 | MIT OR Apache-2.0 | Stream/异步组合 |

所有 Rust 依赖均来自 crates.io；无 git 依赖。`Cargo.lock` 当前解析 **178** 个 crate（含传递依赖）。

## 审计结果（本地执行）

- `cargo audit`：扫描 Cargo.lock 178 个依赖，**0 vulnerabilities**（RustSec advisory DB 1691 条）。
- `cargo deny check`：`advisories ok, bans ok, licenses ok, sources ok`。
  - 策略见根 `deny.toml`：
    - advisories：yanked = deny，无 ignore；
    - licenses：仅允许 MIT / Apache-2.0 / Apache-2.0 WITH LLVM-exception / BSD-2/3 / ISC / Unicode-3.0 / Unicode-DFS-2016 / Zlib / CC0-1.0 / BSL-1.0 / MPL-2.0 / CDLA-Permissive-2.0，以及 goldendive 自有 workspace crate 的 PolyForm-Noncommercial-1.0.0；
    - sources：仅 crates.io，unknown registry/git = deny；
    - bans：multiple-versions = warn（当前传递依赖存在少量重复版本，如 `base64`/`block-buffer`/`windows-link`）；内部 path 依赖 wildcard = warn（由 Cargo.lock 固定）。
- 说明：`reqwest` 使用 rustls（禁用 OpenSSL/native-tls）；`tokio-tungstenite` 使用 rustls webpki roots；不会引入 OpenSSL 系统依赖。

## CI 门禁

`.github/workflows/ci.yml` 的 `security-supply-chain` job（ubuntu-latest）运行：

```sh
cargo install --locked cargo-audit cargo-deny
cargo audit
cargo deny check
```

本 PR 及后续 PR 必须通过该 job 才能合并；新增依赖必须在 PR 说明中附来源/许可/审计结论并更新本文件。
