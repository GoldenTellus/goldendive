# ADR-0005: 统一动作 IR（ActionPlan / Step / Receipt）与协议适配

- 状态：Accepted（Phase 0 设计；Phase 1 落地协议可选字段）
- 日期：2026-12-25
- 关联：scope A-01/A-04/B-05/C-06/F-03、feature-inventory SD-06/43/44/46、OS-05/08/11

## 背景

StarDive 行 DSL 是"逐行动作/控制文本"；OpenSkydive step DSL 是"带 app、until、快照与 5 态回执的 plan"。两者不是同一层，**不能逐行直译/互相替换**。需要一层统一语义 IR，两端 DSL 仅作为适配器。

## 决策

1. **唯一语义模型**：`gd-core` 定义 `ActionPlan/Step/Receipt`；`gd-protocol` 承载线格式；StarDive `line` 语法与 OpenSkydive step DSL 只做适配器/兼容语法。
2. **IR 结构（草案）**：

```text
ActionPlan { plan_id, cursor?, mode: guide|dry_run|background|drive, readonly,
             app?, frame: FrameRef{seq?,capture_id?,display?,w?,h?,scale?,ts?},
             epoch?, steps:[Step], until?:Condition, timeout_ms?, policy? }
Step { step_id, op, target?:Target, args:Args, fence?:Fence, expect?:Expect }
Target = Point{x,y,space} | Region{x,y,w,h,space} |
         Element{snapshot_id,index?,id?,name?} | App{...} | SecretRef{site,account}
Receipt { plan_id, step_id, cmd_id?, ok, effect, route?, error_code?, evidence?, hint?, at }
```

3. **操作命名空间**（避免同名不同物）：
   - 指针/输入：`pointer.move/click/drag/path/scroll/button`、`key.chord/sequence/down/up`、`text.type`、`secret.fill`
   - 观察/应用：`observe.region`、`element.focus/shift`、`vision.locate_click`、`clipboard.copy`、`app.open/quit`
   - 控制/记忆：`control.say/done/ask`、`memory.note`（区别于 `sheet.note`）、`task.*`
   - 绘制：`overlay.point/draw/clear/erase/answer`（StarDive Guide）与 `canvas.detect/draw/strokes`（OpenSkydive 真鼠标/后台）分离；`answer.insert` 是协议事件，不是 draw
   - 计划：`plan.together {plans:[{cursor,plan}]}`（2–5）
4. **坐标与快照**：`Coord{space:"px"|"norm1000",frame_id}` + `FrameRef`；只在边界转换一次；协议仍发送帧像素；`ElementRef{snapshot_id,index?,id?,name?}` 兼容 StarDive `table` 与 OpenSkydive `capture_id`/`c7:17`；一律复验、过期 `stale_target`/`stale_context`。
5. **模式与安全**：`mode/readonly` 属于 plan；`guide` 仅 overlay/控制白名单且客户端硬拒绝；`dry-run` 不落输入、不报 confirmed；确认由 `gd-safety` 产生，不在 step 中写"已批准"；`readonly_mode` 拒绝 mutating 返回 `blocked_readonly`。
6. **回执/错误**：`Receipt` 采用 5 态 `effect`（confirmed/partial/unverifiable/suspected_noop/refused）；保留 `ok/at/observed` 兼容；`CommandResult` 可选新增 `plan_id/step_id/effect/route/hint/error_code`；错误码统一枚举并入 helper/协议（`blocked_readonly/unsupported_op/ax_focus_failed/needs_focus/permission/screen_locked/stale_*/busy/timeout/auth_failed/not_found/invalid_args`）。
7. **手势与单位**：`hold_ms/modifiers/count/button/option` 显式保存；`scroll.unit`（pixels/pages）、`wait.duration` vs `wait.condition`、`type.submit` 必须明确；缺失能力返回 `unsupported`，禁止静默近似/换算。
8. **协议兼容**：`goldendive.protocol.v1` 只新增可选字段（如 `WireCommand.ir`、`Commands.plan_id/cursor/capture_id`、`CommandResult.effect/route/hint/error_code`）；`line` 保留；`ir` 与 `line` 同时存在必须校验一致；破坏性变更升 v2。四端测试。
9. **适配器**：StarDive `LineParser` → IR；OpenSkydive step DSL → IR；IR → wire → 客户端/helper；每个适配器有黄金样例与能力位（客户端声明支持哪些 op）；不支持项拒绝。

## 后果
- 正向：解决 StarDive/OpenSkydive 语义冲突；执行/回执/安全统一；新 op 可扩展。
- 成本：需要维护两套输入语法适配器 + IR schema 测试；`line` 兼容期双路径需防止双真源。
