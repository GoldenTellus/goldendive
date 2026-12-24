# rust-anything 试点记录（action-result.js）

- 日期：2026-12-25
- 目标：验证 `rust-anything` 6.4.0 在 goldendive 纯逻辑移植流程中的可用性
- 上游：OpenSkydive v0.1.53 (`d4d9796d`) `src/action-result.js`（MIT）
- 目录：`tools/rust-anything/action-result-rs/`（dev-only，不进入发布 workspace 二进制）
- 映射：feature-inventory X-08 / ADR-0006 / ADR-0007；后续可将接受的语义迁入 `gd-core::Receipt`/action-result 合同

## 结果

| 步骤 | 结果 |
|---|---|
| bridge | `actionResult/fromHelperReply/resultForStep/resultForError/summarizeEffects/stepNote` 6 exports napi-rs |
| record | `--count 0 --inputs inputs.jsonl --from-tests -- node --test test/action-result.test.js` → **118 cases**, 0 threw, line coverage 111/111 (100%) |
| diff | **118/118 exact match** |
| fuzz | 910/910 fresh cases match（默认 seed 3468593；另复测 6 个 seed 全 0 failed） |
| gate | **Gate passed**（fmt/clippy/tests/held-out/behavior/coverage/size；无 accepted diffs/无放宽） |
| contract | sha256 `14ca0212498615c17beaf5b48500a9649ee316d0335e83f68acb38dee24040f5`；`contract --check` 118 matched, passed |

## 备注/遗留

- gate 提示原文件 5 个条件未覆盖（route/typeof note 等）与无单元测试基线，不影响本次 gate/held-out；后续补充输入可覆盖。
- `src/js.rs`/`src/wire.rs`/`index.cjs` 为工具生成；`src/port.rs` 为移植实现；`cases.jsonl`/`inputs.jsonl`/`recorded-from.json` 记录来源与许可。
- 下一步：补全 `gd-ref-fake` 的真实参考 ops 时，可用该 crate 的结果/案例作为 `action.normalize` 的 oracle 参考。
