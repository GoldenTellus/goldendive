# ADR-0004: 插件 SDK、Manifest 与示例插件（Excel / 剪映等垂直能力）

- 状态：Accepted（Phase 0/1 定稿；接口细节在 Phase 1 实现）
- 日期：2026-12-25
- 关联：scope F-07、G-03、X-12、N-07、acceptance §2.6/§2.8

## 决策

1. **1.0 交付物**：`gd-plugin`（Rust SDK + manifest + loader）+ `ActionCatalog` 注册表 + 至少 **1 个示例插件包**（Excel 或最小示例）可加载/执行；剪映插件包可在 1.1 提供。
2. **核心 vs 插件**：
   - 核心目录：`core.*`、`canvas.*`、`desk.*`、`point`、`providers`（随 1.0 发布）。
   - 垂直能力：Excel、剪映等作为独立插件包（Plugin），不进入核心目录/核心二进制；通过插件注册加入 `search_actions` / `get_action_guide` / `execute_action`。
3. **插件契约（初稿）**：
   - manifest JSON：`id`、`name`、`version`、`api_version`、`min_goldendive`、`license`、`source/provenance`、`actions[]`（id/触发词/参数 schema/权限/示例）、权限声明（哪些 app、是否需要前台、是否写文件、是否网络）、`readback` 声明、安全级别。
   - 插件只能通过 `ToolContext`/`Executor` 受控 API 执行，不直接拿到 Keychain/文件系统/网络；高危动作（写文件、发送、删除）受 SafetyGate/确认；插件不能绕过 egress/审批/证据链。
   - `execute_action` 执行前后记录 action_id、catalog 版本、guide 读取、readback 证据；插件失败需返回结构化错误、不静默。
   - 插件不随核心发行；安装/启用/禁用需用户显式操作；来源/许可/哈希校验；签名/清单（1.0 可先本地清单，后续签名）。
4. **1.0 示例**：提供最小示例插件（含 manifest + 示例 action + readback 测试 + 文档），验证 SDK 可加载、可发现、可执行、可禁用；Excel 插件作为可选示例/后续交付（如时间允许作为示例）。
5. **限制**：插件不修改核心路由/协议/安全规则；不引入账号/云/遥测；不得封装高风险应用绕过策略；插件必须遵守非商用许可与 provenance。

## 后果
- 正向：垂直能力可扩展而不膨胀核心；1.0 "满血" 通过插件机制承接被排除的垂直目录。
- 成本：需要稳定的插件安全边界、manifest 版本兼容与示例测试；插件跨平台限制（macOS 1.0 先实现）。
