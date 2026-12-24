## 摘要

<!-- 一句话说明这个 PR 做了什么 -->

## 上游来源（如为同步/移植 PR，必填）

- Source: `repo@sha`（如 `stardive@4ac750f3`）
- Upstream PR / author:
- License: MIT / PolyForm-Noncommercial-1.0.0 / Freefall-MIT / 原创
- Mapped scope: `docs/scope.md` 条款 ID（如 C-08）
- Mapped feature inventory: `docs/feature-inventory.md` ID（如 SD-04）
- 修改文件/crate:
- 与原行为的偏差（如有）:

## 变更类型

- [ ] 功能（Core）
- [ ] 修复
- [ ] 安全/安全闸
- [ ] 性能
- [ ] 协议/schema
- [ ] UI/UX
- [ ] 测试/基准
- [ ] 文档
- [ ] 上游同步（带 provenance）
- [ ] 1.1 / 插件（非 1.0 核心）

## 验证

- [ ] `cargo fmt --check`
- [ ] `cargo clippy -- -D warnings`
- [ ] 单元测试（列出）
- [ ] 协议四端/schema 测试
- [ ] 安全回归（哪些用例）
- [ ] 对等测试（rust-anything / 上游 fixtures）
- [ ] 真机 E2E（macOS）
- [ ] 基准（前后对比）
- [ ] UI 截图/行为回归

命令与结果：

```text
<粘贴关键输出/摘要>
```

## 安全与许可检查

- [ ] 未弱化安全闸/确认/证据链；若变更安全规则，已更新 `gd-safety` 单测与 `docs/acceptance.md`
- [ ] 未引入账号/计费/官方托管依赖（或已标为 Excluded/Plugin）
- [ ] 未搬运品牌图标/支付图标/营销素材
- [ ] 保留上游版权/License/NOTICE；已更新 provenance（如适用）
- [ ] 未记录密码/密钥/隐私明文；日志脱敏
- [ ] 默认无遥测

## 风险与回滚

- 风险：
- 回滚方式：
- 是否影响 1.1/Windows/Linux 资产：
