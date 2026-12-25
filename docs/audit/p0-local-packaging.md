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

## 使用与限制（免费 ad-hoc）

1. 运行：`scripts/package-local.sh`，然后 `open dist/local/Goldendive.app`。
2. 首次 TCC：系统设置 → 隐私与安全性 → 辅助功能 / 屏幕录制 → 添加并勾选 `dist/local/Goldendive.app`（后续 P0 真机步骤同 `docs/audit/user-actions.md`）。
3. 限制：
   - ad-hoc 签名无 Team ID，不能公证/分发给其他 Mac；
   - 每次重新打包二进制哈希变化，TCC 可能需要 `tccutil reset` 或重新勾选；
   - helper 是嵌套 `.app`，TCC 归属/继承需在 P0 真机用 T1–T8 矩阵确认；
   - 该 harness 仅用于 P0 验证（不是产品 UI）；正式 `apps/desktop` Tauri 应用与原生面板仍在后续实现。
