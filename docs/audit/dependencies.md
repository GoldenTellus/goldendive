# 依赖许可与安全审计（2026-12-25，2026-12-26 更新）

> owner 于 2026-12-25 批准最小网络栈依赖及 `cargo audit` + `cargo deny` CI 门禁；新增依赖需重新审批。
> owner 于 2026-12-26 明确批准新增 `rusqlite`（`bundled` feature；MIT / 内置 SQLite 为 public domain）用于 TaskStore SQLite 三表（`tasks`/`notes`/`history`）及后续 fastbrain 四表（F-05）。

## 直接依赖

| crate | 版本 | 许可 | 用途 |
|---|---|---|---|
| `serde` / `serde_json` | 1.x | MIT OR Apache-2.0 | 协议/配置/轨迹 JSON |
| `sha2` | 0.10 | MIT OR Apache-2.0 | schema/文件哈希、HMAC、更新 artifact SHA-256 |
| `ring` | 0.17.14（已是 rustls 传递依赖；现为 gd-cli 直接依赖） | Apache-2.0 AND ISC | 更新清单 Ed25519 签名验签（`crates/gd-cli/src/update/signature.rs`） |
| `async-trait` | 0.1 | MIT OR Apache-2.0 | 异步 Executor trait |
| `tokio` | 1.x（features: sync/time/net/io-util/process/signal） | MIT | 异步运行时/网络/进程 |
| `reqwest` | 0.12（rustls-tls, json, stream；禁用 default-tls/OpenSSL） | MIT OR Apache-2.0 | 真实 provider HTTP/SSE |
| `tokio-tungstenite` | 0.30（rustls-tls-webpki-roots） | MIT | 真实 provider WebSocket/实时 |
| `thiserror` | 2.x | MIT OR Apache-2.0 | 错误类型 |
| `futures-util` | 0.3 | MIT OR Apache-2.0 | Stream/异步组合 |
| `calamine` | 0.41.0 | MIT | Excel `.xlsx` 读取（owner 于 2026-12-26 批准；需 MSRV 1.89） |
| `rust_xlsxwriter` | 0.107.0（default-features=false） | MIT OR Apache-2.0 | Excel `.xlsx` 写入（owner 批准） |
| `rusqlite` | 0.44.0（default-features=false, features: bundled） | MIT（内置 SQLite 为 public domain） | TaskStore SQLite 三表；后续 fastbrain 四表（owner 于 2026-12-26 批准；MSRV 1.89） |
| `libsqlite3-sys`（传递） | 0.41.0（bundled） | MIT | 内置 SQLite C 源码与 FFI（SQLite 为 public domain） |

所有 Rust 依赖均来自 crates.io；无 git 依赖。`Cargo.lock` 当前解析 **214** 个 crate（含 calamine/rust_xlsxwriter 与 rusqlite/libsqlite3-sys 传递依赖）；workspace `rust-version` 为 **1.89**（calamine 0.41/zip 9/rusqlite 0.44 要求）。

更新器引擎把已存在于 `Cargo.lock` 的 `ring` 0.17.14（此前由 rustls/hyper-rustls/tokio-rustls 传递锁定）提升为 `gd-cli` 直接依赖，并在 `gd-cli` 中启用仓库原有的 `serde`/`sha2` workspace 依赖；`Cargo.lock` 无新增 crate/版本（仅 `gd-cli` 依赖列表变化），未引入 OpenSSL 系统依赖。`ring` 的 crates.io 许可为 `Apache-2.0 AND ISC`，均在 `deny.toml` 白名单内；更新后本地复跑 `cargo deny check` 仍为 `advisories ok, bans ok, licenses ok, sources ok`。

`rusqlite` 0.44.0 的传递新增为 `fallible-iterator` 0.3.0、`fallible-streaming-iterator` 0.1.9、`pkg-config` 0.3.34、`vcpkg` 0.2.15（均 MIT/Apache-2.0）。关闭 rusqlite default features 以避免 wasm-only 的 `ffi-sqlite-wasm-rs`/`sqlite-wasm-rs`，仅启用 `bundled`，由 `libsqlite3-sys` 的 `cc` 构建脚本编译内置 SQLite amalgamation（public domain），不链接系统 SQLite 或 OpenSSL。

## 审计结果（本地执行）

- `cargo audit`：扫描 Cargo.lock 214 个依赖，**0 vulnerabilities**（RustSec advisory DB 1691 条；exit 0）。
- `cargo deny check`（含 calamine 0.41/rust_xlsxwriter 0.107、rusqlite 0.44.0/libsqlite3-sys 0.41.0 与更新器 `ring` 直接依赖后）：`advisories ok, bans ok, licenses ok, sources ok`。`deny.toml` 无需改动：MIT/Apache-2.0 已在白名单；内置 SQLite 源码为 public domain，不是独立 crates.io 包许可元数据。
- 旧版 calamine 0.35/rust_xlsxwriter 0.95 因 RUSTSEC-2026-0628 / RUSTSEC-2026-0548 被拒绝，故使用最新版本；新传递依赖许可（zip/quick-xml MIT、flate2/zopfli/zlib-rs、cfb/uuid/byteorder/memchr/constant_time_eq 等）均在 deny 白名单/组合许可内。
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

## 2026-12-26 owner 批准：objc2 直接依赖（原生 macOS 面板窗口层）

- `apps/desktop/src-tauri/Cargo.toml` 新增 macOS target 直接依赖：`objc2 = "0.6.5"`、`objc2-app-kit = "0.3.2"`（features `std`, `NSWindow`）。
- 两者此前已由 Tauri/tao 传递引入并存在于 `apps/desktop/src-tauri/Cargo.lock`（`cargo deny`/`cargo audit` 已覆盖），许可 MIT/Apache-2.0；不是树外新 crate。
- 用途：通过 Tauri `ns_window()` 对自家面板窗口执行精确 NSWindow level（1000/999/3/0）、collectionBehavior 与 sharingType 设置/读回；不引入 CGEventTap/TCC 权限。
- owner 于 2026-12-26 通过 AskUserQuestion 批准。
