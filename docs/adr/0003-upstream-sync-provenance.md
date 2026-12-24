# ADR-0003: 上游同步 PR、来源追踪（Provenance）与长期维护

- 状态：Accepted
- 日期：2026-12-25
- 关联：[maintenance.md](../maintenance.md)、[upstreams.md](../upstreams.md)、[upstream-ledger.md](../upstream-ledger.md)、[../AGENTS.md](../../AGENTS.md)

## 决策

1. **一个下游产品，三个持续上游**：Skypro、OpenSkydive、StarDive 作为能力来源；goldendive 不是 fork，不直接 `git merge`；通过**语义移植 + 适配 + 对等测试 + 同步 PR** 吸收更新。
2. **主归属**：语音/安全/协议/实时→StarDive；执行/引擎/MCP/视觉/验证/后台→OpenSkydive；反检测 HID/镜像→Skypro。跨域改动由 goldendive 新写并登记 scope/inventory。
3. **同步周期**：**按需触发**——owner 在对话中主动要求时执行（不设每日定时/后台轮询）；1.0 实现期基线冻结（紧急安全也需 owner 触发/同意）；紧急安全 fast lane 仍须 PR + 自审。
4. **授权边界**（详见 maintenance §5）：
   - Agent 可自主：只读跟踪/triage/映射/低风险同步 PR 起草（docs/tests/bugfix/非行为性能等）。
   - 必须先问 owner：安全/安全闸/权限/隐私/鉴权/egress/反检测、协议破坏性变更、依赖/许可/构建/发布、scope 与 inventory 状态变更、跨上游冲突裁决、UI 行为不变量、账号计费/云/品牌、1.1 内容。
   - 审查/合并：owner 已明确授权由 Maintainer Agent 自审（可派独立复核子 agent）确认无问题且 CI 全绿后合并，无需 owner 逐 PR review；子 Agent 不得自行 merge/直接推 main。永不：跳过自审/CI、复制品牌/支付素材、弱化安全/跳测试、改许可边界。
5. **Provenance 规则**：每个来自上游的文件/crate 在同步时记录 `Source`（repo@sha + 原路径）、`Author`（原作者/PR）、`License`、`Modifications`；保留上游版权头与 LICENSE/NOTICE；非商用边界（StarDive 新增 PolyForm Noncommercial / Freefall MIT / Skypro & OpenSkydive MIT）。
6. **账本**：每次同步更新 `docs/upstream-ledger.md`，字段：`date | upstream | from | to | changes | triage | decision | mapped | license | tests | pr | status`；拒绝/推迟必须写理由与去向。
7. **PR 模板**：`.github/PULL_REQUEST_TEMPLATE.md` 必填 `Source: repo@sha`、原 PR/作者、License、mapped scope/inventory ID、修改文件、偏差、验证命令/结果、风险/回滚、安全许可检查。
8. **许可与品牌**：不搬运品牌图标/支付图标/截图/演示素材/营销文案；Rust-anything 等第三方工具按其许可使用（仅 dev-only 集成）；新增依赖需 owner 同意并审计。
9. **测试**：同步改动必须带对等测试/上游 fixtures（注意大 fixture 不盲拷贝；记录来源与许可，必要时生成子集）；纯逻辑优先 `rust-anything` record/diff/gate/contract。
10. **触发**：仅按 owner 对话触发（不设 cron/每日定时/后台轮询）；运行必须留 ledger/PR/报告链接，不得静默修改；所有子 agent 同样受本 ADR/AGENTS 约束。

## 后果
- 正向：可持续吸收三上游迭代；来源/许可/决策可审计；冲突有主归属和 owner 升级路径。
- 成本：上游高频迭代带来长期 triage/适配工作量；Rust/原生胶水与上游多语言差异导致语义移植成本；需要稳定测试/契约与 provenance 纪律。
