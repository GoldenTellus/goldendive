# P0 本地免费打包与 ad-hoc 签名（2026-12-25）

> owner 选择免费方案：不购买 Apple Developer Program，先用 ad-hoc 签名推进 P0 本机 TCC/真机实验；正式分发/公证留到发布前再决定。

## 组成

- `scripts/package-local.sh [output-dir]`（默认 `dist/local/`）：
  1. `swift build -c release --package-path native/macos-helper` 构建 `GoldendiveNative`；
  2. `swiftc -framework AppKit native/macos-app-harness/main.swift` 编译最小 P0 本地 harness App；
  3. 生成 `dist/local/Goldendive.app`：
     - `Contents/MacOS/Goldendive`（P0 harness，bundle id `com.goldendive.app`）
     - `Contents/Helpers/GoldendiveNative.app/Contents/MacOS/GoldendiveNative`（helper，bundle id `com.goldendive.helper`）
  4. `codesign --force --sign -` 对 helper 与主 App 做 ad-hoc 签名并 `codesign --verify --deep --strict` 校验。
- `.gitignore` 忽略 `/dist/`（本地产物不入库）。

## 本地验证结果

- `scripts/package-local.sh` 成功；`codesign -dv`：`Signature=adhoc`，`Identifier=com.goldendive.app`，arm64 Mach-O。
- 启动 `dist/local/Goldendive.app`，窗口正常显示（AppKit，非 WKWebView）；点击 **Check helper** 后：
  - 主 App 通过 `Process` 启动嵌套 `GoldendiveNative.app`，发送 `{"id":1,"op":"health"}`；
  - 收到回复：`{"version":"0.1.0","pid":...,"auth_required":false,"screenRecording":false,"accessibility":false,"id":1,"ok":true}`。
- `accessibility:false`/`screenRecording:false` 是预期：当前 harness/helper 尚未获得 TCC 授权（且 ad-hoc 每次重建后需重新授权）。

## 2026-12-25 真机授权验证记录

- `scripts/package-local.sh` 重建后，在系统设置中为 `Goldendive.app` 开启：辅助功能、录屏与系统录音、麦克风、输入监控（四项均显示开启）。
- 以终端上下文直接启动 `dist/local/Goldendive.app/Contents/MacOS/Goldendive` 后点击 **Check helper**，嵌套 helper 返回：
  `{"ok":true,"accessibility":true,"screenRecording":true,...}` —— helper 继承启动进程的 TCC 授权（与上游 OpenSkydiveNative 行为一致）。
- 重要 ad-hoc 限制：使用 `open dist/local/Goldendive.app` 启动时，helper 返回 `accessibility:false, screenRecording:false`；原因是 ad-hoc 签名没有共同 Team ID，nested `GoldendiveNative.app` 不会继承主 App 的 TCC 条目（上游使用同一 Developer ID 身份签署主 App/helper 才能共享）。
  - 本地免费 P0 验证：从终端运行 App 可执行文件，或单独把 `GoldendiveNative.app` 加入 TCC 列表；
  - 正式分发前使用 Developer ID 同身份签名可消除该限制。
- 麦克风请求需要在 Info.plist 中提供 `NSMicrophoneUsageDescription`（否则 TCC 请求会崩溃）；已加入打包脚本。

## 打包架构决策（2026-12-25，owner 确认）

- 短期：继续用当前 ad-hoc 打包 + **终端上下文启动**完成 P0 真机验证（`dist/local/Goldendive.app/Contents/MacOS/Goldendive`，已验证 helper health `true`）。
- 后续：把打包切换为 **主 App 单二进制 + `--helper` 子模式**——主 App 以 `current_exe --helper` 启动同一可执行文件的 helper 进程，保留 JSONL 协议与进程隔离，同时共享同一 bundle/cdhash，使 macOS TCC 权限统一到主 App `Goldendive` 一行；这是免费条件下首选方案（不再以独立 `GoldendiveNative.app` 作为最终形态）。
- 不采用：免费自签名证书（TCC 无保证）、进程内 dylib（崩溃/FFI 风险高）作为首选。

## 正式 Tauri Shell 本地打包（2026-12-26）

- `scripts/package-desktop.sh [--debug|--release] [output-dir]`（默认 release，输出 `dist/desktop/Goldendive.app`）：
  1. `swift build -c release --package-path native/macos-helper --product GoldendiveNative` 构建 helper；
  2. `npm ci`（缺 `node_modules` 时）+ `npx tauri build --bundles app` 构建真实 `apps/desktop` React/Tauri `.app`；
  3. 把 helper 复制到 `Contents/MacOS/goldendive-helper`（与 Tauri 主可执行同目录；helper manager 自动解析，支持 `GOLDENDIVE_HELPER_BIN` 覆盖）；
  4. `src-tauri/Info.plist` 提供 `NSMicrophoneUsageDescription`/`NSAppleEventsUsageDescription`；
  5. ad-hoc 签名 helper 与 app，并 smoke helper stdio health + AF_UNIX socket 模式。
- 与 P0 harness 的区别：`package-local.sh` 继续用于 P0 AppKit harness；正式产品壳使用 `apps/desktop` 的 Tauri/React 实现。
- 限制：仍是 ad-hoc（无 Developer ID/notarization）；Tauri 侧 helper 是同 bundle 内独立 sidecar（独立 cdhash），实际 TCC 授权/重建后重授权与签名身份仍需真机验证，可能需要在系统设置中分别授权 app/helper；Tauri shell 自身仍拒绝 `--helper`（防止误启动第二个 GUI）。

## 使用与限制（免费 ad-hoc）

1. 运行：`scripts/package-local.sh`；本地 P0 权限继承验证建议直接从终端启动可执行文件：
   `dist/local/Goldendive.app/Contents/MacOS/Goldendive`（或 `open` 后如 helper 报告 false，则将嵌套 `GoldendiveNative.app` 也加入对应 TCC 列表）。
2. 首次 TCC：系统设置 → 隐私与安全性 → 辅助功能 / 屏幕录制 → 添加并勾选 `dist/local/Goldendive.app`（后续 P0 真机步骤同 `docs/audit/user-actions.md`）。
3. 限制：
   - ad-hoc 签名无 Team ID，不能公证/分发给其他 Mac；
   - 每次重新打包二进制哈希变化，TCC 可能需要 `tccutil reset` 或重新勾选；
   - helper 是嵌套 `.app`，TCC 归属/继承需在 P0 真机用 T1–T8 矩阵确认；
   - 该 harness 仅用于 P0 验证（不是产品 UI）；正式 `apps/desktop` Tauri 应用与原生面板仍在后续实现。
