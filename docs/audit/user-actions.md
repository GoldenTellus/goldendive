# 需要 Owner（用户）执行的事项清单

> 下列事项必须由你本人完成（系统权限/驱动/凭据/签名/真机操作/产品决策）；其他可做部分由 agent 继续推进。完成后在本表标记或告诉我。

## 1. 真机 Spike 1/6（Skypro 反检测/输入可见性）

> 前置：P0 免费 ad-hoc 方案已落地（`scripts/package-local.sh` → `dist/local/Goldendive.app` + 嵌套 helper，ad-hoc 签名；见 `docs/audit/p0-local-packaging.md`）；VHID bridge 与安装/卸载/状态脚本也已合入（#69 `f2cb06d`，见 `scripts/README-vhid.md`）。尚未在真实桌面完成 P1–P6/T1–T8；helper 仍缺输入/抓屏/act/query 等，app-side VHID client 与单二进制 `--helper` 打包改造待实现。

- [x] P0 本地免费 ad-hoc 打包与 harness 已验证：`scripts/package-local.sh` 生成 `dist/local/Goldendive.app` + 嵌套 helper；辅助功能/录屏/麦克风/输入监控已在系统设置中开启；终端上下文启动 harness 点击 Check helper 返回 `ok:true, accessibility:true, screenRecording:true`（见 `docs/audit/p0-local-packaging.md`）。
- [x] owner 已确认短期方案：继续当前 ad-hoc 打包 + 终端启动完成 P0 验证；后续打包改造为**主 App 单二进制 + `--helper` 模式**（免费统一 TCC 到主 App 一行；见 `docs/audit/p0-local-packaging.md`）。
- [ ] P0 真机 Spike 1：P1–P4、P6 卸载/重装、**重启后驱动恢复**、active relay worker 内嵌 app（#83）与 TCC 重建后重授权均已完成（2026-12-25 18:xx 最终验证 helper `accessibility:true screenRecording:true`、relay worker `bridge_ready=true listen/post/screen/ax=1`）；worker live control `status/disarm/resume/reset/quit` 通过；仍需 P5 本地物理键鼠/媒体键/200Hz 采样、T8 独立 Karabiner 保留场景与 app UI live opt-in/高风险确认接线。
- [x] P1：管理员安装 Karabiner-DriverKit-VirtualHIDDevice v9.0.0：`package-local.sh` / `build_vhid.sh` / `sudo install_vhid.sh` 成功；包 SHA-256 与 Developer ID 校验通过，UUID 隔离 LaunchDaemons 已加载，bridge 监听 0600 socket，token 文件 0600。
- [x] P2：系统设置 → 登录项与扩展 → 驱动程序扩展：`.Karabiner-VirtualHIDDevice-Manager` 扩展已启用；`systemextensionsctl list` 显示 `[activated enabled]`。
- [x] P3：TCC 已授权：辅助功能、录屏与系统录音、输入监控、麦克风列表中 Goldendive/GoldendiveNative 均为勾选；harness 在 ZCode shell 上下文启动、点击 Check helper 返回 `accessibility:true, screenRecording:true`。`./scripts/vhid_status.sh` 显示 `RESULT: READY`；驱动日志显示 `driver_activated=1 driver_connected=1 virtual_hid_keyboard_ready=1 virtual_hid_pointing_ready=1`。
- [x] P4：`tccutil reset All com.goldendive.app` / `com.goldendive.helper` 后验证 `open` 启动 helper false/false；重新在系统设置添加 `/Applications/Goldendive.app`，四项权限（辅助功能、录屏、输入监控、麦克风）仅余 **Goldendive 单行**且均为 1；`open /Applications/Goldendive.app` 点 Check helper 返回 `accessibility:true, screenRecording:true`（单二进制 TCC 统一验证通过）。
- [ ] P5：物理基线：真实鼠标/输入法/音量亮度键/200Hz
- [x] P6（部分）：`sudo ./scripts/uninstall_vhid.sh --driver-only` 真机演练：驱动扩展反激活、UUID LaunchDaemons/support/logs/manifest 移除、Karabiner 包/收据清理成功（--driver-only 保留用户日志/偏好）；随后 `sudo install_vhid.sh` 重装成功并 READY。发现并修复：反激活后 macOS 报告 **requires reboot**，`Karabiner-VirtualHIDDevice-Manager activate` 会无限等待；#77 增加 20s 上限并继续 daemon 安装，卸载脚本清理空 `org.pqrs` 残留目录。当前扩展重新激活需重启系统；保留独立 Karabiner 安装分支未在真机触发。
- [ ] 运行 T1–T8 注入矩阵（自进程 HID / postToPid / SkyLight / SLPS / IME / SystemDefined / 白名单 / 看门狗）并记录结果
- 详细步骤与判据：`docs/audit/phase0.md` §1；脚本操作与卸载见 `scripts/README-vhid.md`（卸载：`sudo ./scripts/uninstall_vhid.sh [--driver-only]`）。

### P0 实装记录（2026-12-25）

- 执行：`./scripts/package-local.sh` → `./scripts/build_vhid.sh` → `sudo ./scripts/install_vhid.sh`（在终端中由你输入管理员密码；脚本未修改 Skypro/独立 Karabiner）；系统设置中启用驱动扩展。
- 结果：`./scripts/vhid_status.sh` → `RESULT: READY`；bridge 进程（root，UUID 命名二进制）运行，socket/endpoint 0600，token 0600，扩展 `[activated enabled]`，Karabiner daemon 运行。
- 驱动日志：`connected to Karabiner daemon`；`driver_activated=1`、`driver_connected=1`、`virtual_hid_keyboard_ready=1`、`virtual_hid_pointing_ready=1`。
- 请求鉴权：读取 manifest 的 `SDInstallEndpointFile`/`SDInstallTokenFile` 后发送 AUTH 首帧 + STATUS，返回 `auth ok=1`、`status ok=1 connected=1 driver_activated=1 driver_connected=1 kbd_ready=1 pointing_ready=1`（bridge pid 66135）。
- TCC 验证：辅助功能/录屏/输入监控/麦克风列表中 Goldendive 与 GoldendiveNative 均为 1；从 ZCode shell 上下文启动 `dist/local/Goldendive.app/Contents/MacOS/Goldendive` 后点击 Check helper，返回 `accessibility:true, screenRecording:true`。注意：从系统设置看到两行是 ad-hoc 无共享 Team ID 的已知限制；终端窗口上下文本次返回 false，`zsh`/ZCode 上下文有效；重建 ad-hoc 后可能需重新勾选/确认。
- P4 已完成：重置 → 失败关闭 → 系统设置重新授权 → 单二进制 LaunchServices 启动 true/true（仅 Goldendive 单行）。
- P6 已完成 --driver-only 卸载/重装演练并修复脚本挂死/残留；**你需要重启一次 macOS 让卡拉比纳驱动扩展从 `[activated waiting for user]` 恢复为 enabled**，重启后运行 `./scripts/vhid_status.sh` / `native/macos-input-relay/.build/macos-input-probe status --json` 确认 `driver_activated=1`。
- 重启后验证（2026-12-25 17:16）：`uptime` 4min；Karabiner 驱动扩展 `[activated enabled]`；`vhid_status.sh` READY；`macos-input-probe status` 显示 bridge connected/`driver_activated=1`/`driver_connected=1`/`kbd_ready=1`/`pointing_ready=1`；helper `accessibility:true, screenRecording:true`；live matrix `ok=true`（T1 三层可见、T2 前台/后台、T3 SkyLight、T5 SystemDefined、T3 SLPS `degraded.slps`）；VHID keyboard 注入在三 tap 观察到 `KeyDown/KeyUp f41=0 f87=4294970766 f45=1`，VHID pointing 观察到 MouseMoved `f87=4294970770`（Annotated f51/f91/f92=125 待核对分类器）。
- 最终重建/TCC 恢复（2026-12-25）：`/Applications/Goldendive.app` 已重建为含内嵌 relay worker 的单二进制；TCC 重置后重新添加 Goldendive 四项权限（辅助功能、录屏、输入监控、麦克风均单行=1）；LaunchServices 启动后 Check helper 返回 `accessibility:true, screenRecording:true`；Check relay worker 返回 `mode=status bridge_ready=true detail=status_ok listen=1 post=1 screen=1 ax=1`。
- P5 部分采集（12s，经 live worker）：共 1727 事件，全部来自 `UURemoteServer`（f41=714, f87=0），decision `pass_normalize`/`non_whitelisted_sender`、safety allow、relayed=0——验证远端合成不被接管；**不是本地物理 HID 基线**。事件间隔 p50=1.42ms / p95=7.45ms（仅 UURemote 输入）。本地物理键鼠事件（期望 f41=0、f87=设备 ID）、媒体键与 200Hz 硬件采样需你在本机物理操作；T8 独立 Karabiner 保留未触发（无独立安装）。

## 2. Tauri + Glisse PoC 真机验证（Spike 2）

- [ ] 允许运行 GUI / 安装 npm 依赖（已获初步批准；本机已有 PoC 构建）
- [ ] 运行 `spikes/tauri-glisse-poc` 并逐项验证：透明窗/非激活 NSPanel/screenSaver overlay/点击穿透/多 Space 多屏/backdrop CORS/canvas 读像素/`<dialog>`/毛玻璃 NSVisualEffectView/30fps/麦克风/sharingType 探针
- 结果回填 `docs/adr/0001-windows-ui.md`；若 Tauri 不达标，决定回退混合原生方案。

## 3. BYOK 冒烟（真实 key，仅本地 env/Keychain，不写入仓库）

- [ ] Qwen Direct（DashScope key）
- [ ] Seed Realtime（火山 key）
- [ ] Ark（方舟 key）
- [ ] OpenAI/Anthropic/Gemini 至少各一（按需）
- 需要你提供 key 到本机环境变量或 Keychain；agent 只读取环境/keychain，不落盘不打印。

## 4. 签名/公证/发布

- [ ] Developer ID Application / Installer 证书与 notarization 凭据（或允许 ad-hoc 本地构建先不公证）
- [ ] 确认 goldendive bundle id（默认提议 `com.goldendive.app`）与 Team ID
- [ ] 确认更新源域名/签名密钥（Ed25519 清单）：更新引擎已落（`goldendive update apply/rollback`，2026-12-26）；需要你提供真实更新源域名/托管（发布未压缩 ustar tar + 签名 manifest）、Ed25519 发布公钥（写入本机 `GOLDENDIVE_UPDATE_PUBLIC_KEYS` 或 `<state-dir>/keys.json`，格式 `{"keys":{"<key_id>":"<base64 32-byte public key>"}}`）与私钥签名流程；Developer ID/公证凭据用于真实 `.app` bundle 的 codesign/spctl/stapler 门禁。
- 待我实现打包脚本后需要你提供一个可用的 Developer ID 签名环境。

## 5. 产品/范围决策

- [x] 确认 HUD/Output 的 `sharingType`：跟随上游默认 **ReadOnly**（Playbook：Overlay/Draw/Point/Island/Confirm .none；HUD/Output ReadOnly；Draw 模型可见开关后续可按 StarDive 模式切 ReadOnly）
- [x] Onboarding 7 页与 Settings 14 面板：已由 `v1.0-scope-3` 定稿（见 `docs/scope.md`、`docs/acceptance.md` §2.7），无需再决策
- [x] 确认 1.0 示例插件：`plugins/excel` + `plugins/jianying` + `plugins/sample-minimal` 三个都保留为 1.0 示例（sample-minimal 作为 SDK 最小示例）
- [ ] Connected Agents Cursor 真实验证（用户决定：补验证后加入 Cursor；冻结上游 12 暂无 Cursor；需要 Cursor 客户端实机验证指南后再加入/替换）
- [x] 旧品牌/名称/兼容要求：已由 `v1.0-scope-3` 定稿为不保留旧品牌资产（见 `docs/scope.md` 功能规格 H-04），无需再决策

## 6. 上游同步触发方式

- [ ] 已在 docs 约定：无需每日定时；你有空时说"帮我看看三个项目的更新"即可。无需额外动作。

## 7. 依赖审批与供应链

- [x] owner 已批准（2026-12-25）：最小网络栈 `reqwest`（rustls-tls，不用 OpenSSL）、`tokio-tungstenite`（rustls）、`thiserror`、`futures-util`，以及 `tokio` 扩展 features（net/io-util/process/signal）；原有 `serde`/`serde_json`/`sha2`/`async-trait`/`tokio` 一并确认。
  - 许可/安全审计结论见 `docs/audit/dependencies.md`（`cargo audit` + `cargo deny check` 结果）。
- [x] owner 已批准：`cargo audit` + `cargo deny` 作为 CI 必需 job（`security-supply-chain`，策略见根 `deny.toml`）。
- [x] owner 已批准（2026-12-26）：将 Tauri 已传递依赖的 `objc2 0.6.5` / `objc2-app-kit 0.3.2` 提为 macOS target 直接依赖，用于原生 NSWindow level/collectionBehavior/sharingType 设置与读回（详见 `docs/audit/dependencies.md`）。
- [ ] 后续新增依赖仍需 owner 审批并更新 `docs/audit/dependencies.md` 与 `NOTICE.md`。

## 8. macOS 兼容矩阵与验收采样（真机）

- [ ] macOS 14/15/26 兼容矩阵：在三个版本上分别跑兼容层回归（`slsCaptureOpts` 0x4 vs 0x5、音量/亮度键、SystemDefined、抓屏/权限），记录结果并回填 acceptance §2.3/§2.9；需要真实设备/虚拟机与系统授权。
- [ ] KPI 采样：按 acceptance §1 的 7 组合（整屏/私密 × guide/dry-run/background/drive），每组 ≥100 有效样本；真机、签名测试客户端、隔离目录；离线/模拟/真机分开报告。
- [ ] 指针采样：pointer-check median/P95 与 vhid-off 差值，≥100 样本/模式（acceptance §1 / scope I-03）。
- [ ] 基准工具（已可运行，真机结果仍需你执行）：方法学与记录格式见 `docs/benchmarks/README.md` / `docs/benchmarks/results/TEMPLATE.json`；helper 延迟用 `./scripts/bench/run-helper.sh --json --out docs/benchmarks/results/<date>-<machine>-helper.json`（或 `goldendive bench`），离线模拟用 `goldendive bench --offline --json`（标记 `offline/simulated`，不得当真机 KPI），检查单用 `goldendive bench kpi --dry-run --json`（`status: pending_owner_device`）。真机 KPI/pointer-check/32 E2E 结果回填 `docs/benchmarks/results/`，不得伪造或复用上游数字。

## 9. 仓库管理与分支保护

- [ ] 分支保护/规则集：通过 GitHub API 配置当前返回 403（受当前私有仓库计划限制）；需 owner 在仓库 Settings 中手动开启分支保护/规则集，或升级计划后由 agent 配置。当前 CI 仅按 `.github/workflows/ci.yml` 运行，尚未强制分支保护；请确认采用哪种方式。
