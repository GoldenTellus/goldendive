# goldendive

> Unified desktop AI agent — merging the best capabilities of **Skypro**, **OpenSkydive**, and **StarDive** into one product.

goldendive 1.0 的目标是把三个项目的**所有功能能力满血包含**在一个 macOS 产品里（Windows/Linux 在 1.1 做功能对等），同时保留三项目持续迭代的上游同步机制。

## 当前状态

**实现阶段（v1.0-scope-3 已冻结，核心内核 / macOS helper / Tauri 壳 / 会话垂直切片 / 插件 / 语音链路持续合并中；尚未达到 1.0 发布门槛，详见 [docs/audit/progress.md](docs/audit/progress.md)）**。

## 文档

| 文档 | 内容 |
|---|---|
| [AGENTS.md](AGENTS.md) | **编码 Agent 工作准则**（红线、范围、安全、许可、测试、PR、DoD） |
| [docs/scope.md](docs/scope.md) | **v1.0 完整范围规格**：协议、安全、执行、语音/实时、看屏、planner、MCP、UI、工程、验收 KPI、明确不做清单 |
| [docs/feature-inventory.md](docs/feature-inventory.md) | **三项目全量功能台账**：逐项映射到 1.0 / BYOK / 插件 / 1.1 / 不做，并标注验收点 |
| [docs/acceptance.md](docs/acceptance.md) | 验收 KPI、测试矩阵、基准/回归门禁 |
| [docs/adr/0000-architecture.md](docs/adr/0000-architecture.md) | 架构决策：Rust 内核、原生胶水、Tauri 2 + React + Glisse、单一安全真理源、三上游模型 |
| [docs/adr/0001-windows-ui.md](docs/adr/0001-windows-ui.md) | 窗口/Overlay 与 UI 行为规格 |
| [docs/adr/0002-live-runtime.md](docs/adr/0002-live-runtime.md) | 实时语音/Skydive 运行时 |
| [docs/adr/0003-upstream-sync-provenance.md](docs/adr/0003-upstream-sync-provenance.md) | 上游同步 PR / provenance |
| [docs/adr/0004-plugin-sdk.md](docs/adr/0004-plugin-sdk.md) | 插件 SDK / manifest |
| [docs/adr/0005-action-ir.md](docs/adr/0005-action-ir.md) | 统一动作 IR |
| [docs/adr/0006-rust-workspace.md](docs/adr/0006-rust-workspace.md) | Rust workspace / async / 错误模型 |
| [docs/adr/0007-reference-sidecar.md](docs/adr/0007-reference-sidecar.md) | gd-ref 参考 sidecar |
| [docs/upstreams.md](docs/upstreams.md) | 上游基线冻结、同步流程 |
| [docs/maintenance.md](docs/maintenance.md) | **长期上游维护协议**：maintainer agent 如何跟踪三上游更新、triage、授权边界、移植、PR 与账本 |
| [docs/sidecar-contract.md](docs/sidecar-contract.md) | gd-ref.v1 参考 sidecar 契约（dev-only） |
| [docs/audit/phase0.md](docs/audit/phase0.md) | Phase 0 spike 结论与待 owner 执行清单 |
| [docs/audit/progress.md](docs/audit/progress.md) | 会话内已合并进度与剩余缺口 |
| [docs/audit/user-actions.md](docs/audit/user-actions.md) | **需要 owner 执行的真机/权限/BYOK/签名事项清单** |
| [docs/upstream-ledger.md](docs/upstream-ledger.md) | 上游同步账本（基线冻结记录） |
| [docs/audit/](docs/audit/) | 文档/上游能力回溯审计记录 |
| [NOTICE.md](NOTICE.md) / [LICENSE](LICENSE) | 来源与许可边界（非商用；StarDive 新增部分 PolyForm Noncommercial，其余 MIT） |
| [.github/PULL_REQUEST_TEMPLATE.md](.github/PULL_REQUEST_TEMPLATE.md) | 带 `Source: repo@sha` 的同步 PR 模板 |

## 1.0 一句话范围

- **平台**：macOS 14+ Apple Silicon（Windows/Linux 源码、协议、CI 保留，1.1 功能对等）
- **内核**：Rust 统一业务内核 + macOS 原生 helper（Swift/ObjC/C 胶水）
- **UI**：Tauri 2 + React 19 + TypeScript + Vite + Glisse（Liquid Glass）
- **能力来源**：
  - StarDive → 中文语音、四模式、四层安全闸、35 事件协议、实时语音/Skydive、指针通道（Dexter）、本机 Replay、首次使用披露
  - OpenSkydive → 后台 Computer Use 执行、MCP、visual grounding、Verifier/readback、多 lane 并发、语音前端/音色/模型管理、Point shots
  - Skypro → 虚拟 HID 反检测、受保护窗口镜像、驱动供应链与权限体验
  - 原创 → Tauri 2 + Glisse UI、统一协议/安全/工具、Plugin SDK、三语与无障碍
- **许可**：非商用；保留各上游来源与许可文本，详见 [NOTICE.md](NOTICE.md)

## 上游基线（1.0 冻结）

| 上游 | 版本 | 冻结提交 |
|---|---|---|
| Skypro | v0.0.6 | `155208f` |
| OpenSkydive | v0.1.53 | `d4d9796d` |
| StarDive | v0.0.22 | `4ac750f3` |

后续上游更新通过同步 PR 进入 goldendive，见 [docs/upstreams.md](docs/upstreams.md) 与 [docs/maintenance.md](docs/maintenance.md)。
