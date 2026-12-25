# Tauri 2 + Glisse PoC (Spike 2)

验证 goldendive UI 选型：**Tauri 2 + React 19 + TypeScript + Vite + Glisse 1.0.2** on macOS WKWebView。

## 当前状态（2026-12-25）

- [x] 前端依赖安装（106 包）
- [x] `npm run build` 通过（Vite 6.4.6 / TypeScript 通过；产物 412.95 kB JS）
- [x] `npx tauri build --debug --no-bundle` 通过（Tauri 2.13.1，debug 二进制 `src-tauri/target/debug/app`）
- [x] 进程启动冒烟（app 启动并运行）
- [x] debug `.app` 构建 + WindowServer 800×600 窗口创建
- [ ] 画面渲染/交互验证：本机自动化截屏对 WKWebView 返回空白（Safari 同页面同样现象），待 owner 在真实桌面人工确认
- [ ] 原生插件（NSPanel/level/sharing/ignoresMouse/NSVisualEffectView/CGEventTap）与页面（overlay/hud/island/settings）仍待补
- [ ] 透明窗口 / 非激活 NSPanel / screenSaver overlay / 点击穿透 / 多 Space 多屏
- [ ] `data-glisse-backdrop` 本地资源/CSP/CORS/canvas 读像素
- [ ] `<dialog>` top-layer 焦点/Esc 行为
- [ ] NSVisualEffectView 毛玻璃透桌面
- [ ] 30fps overlay 性能 / 空闲 CPU
- [ ] `sharingType=.none` 探针（CGWindowList / SCK）
- [ ] 麦克风（Web getUserMedia vs Rust cpal）
- [ ] 全局热键/语音键/菜单栏三态/Dock

## 运行

```sh
cd spikes/tauri-glisse-poc
npm install
npm run dev            # Vite only
npm run build          # frontend build
npx tauri dev          # Tauri dev (GUI)
npx tauri build --debug --no-bundle
```

注意：当前脚手架未包含原生插件（NSPanel/level/sharing/ignoresMouse/NSVisualEffectView/CGEventTap）；这些是下一步 PoC 实验项，见 `docs/adr/0001-windows-ui.md` 与 `docs/audit/phase0.md`。

## 已知事项

- `npm install` 报告 3 个 audit vulnerabilities（1 moderate / 2 critical）；需在正式 Apps 前审计/固定版本（来自 Tauri/Vite 开发依赖链，需 `npm audit` 复核）。
- 当前只验证了能编译/启动；WKWebView 下的 Glisse 渲染/透明/性能等需在真机逐项验证并记录到 ADR-0001。
