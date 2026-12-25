# 需要 Owner（用户）执行的事项清单

> 下列事项必须由你本人完成（系统权限/驱动/凭据/签名/真机操作/产品决策）；其他可做部分由 agent 继续推进。完成后在本表标记或告诉我。

## 1. 真机 Spike 1/6（Skypro 反检测/输入可见性）

> 前置：P0（构建/固定签名主 App 与 helper）尚未完成：`native/macos-helper/` 已具备 Swift JSONL 协议骨架与只读 `ax` 树查询（`ping`/`health`/`reset`/`shutdown`/`ax`；输入/抓屏/act/query 等为 `unimplemented`；尚无 socket、签名打包与真机 TCC 验证），`apps/desktop` 与 `scripts/` 尚未创建，`scripts/install_vhid.sh` 当前不存在。以下步骤待 P0 与安装脚本落地后才可执行，**不要按现命令直接运行**。

- [ ] P0：构建/固定签名主 App 与 helper（helper 协议骨架 + 只读 AX 已落地；签名 App 打包/helper bundle 与真机权限验证仍待交付）
- [ ] P1：管理员安装 Karabiner-DriverKit-VirtualHIDDevice v9（待脚本交付后按 `sudo scripts/install_vhid.sh` 执行；现阶段如需可暂按上游安装步骤手动安装）
- [ ] P2：系统设置 → 登录项与扩展 → 驱动程序扩展：启用 Karabiner
- [ ] P3：授予权限：屏幕录制（重启生效）、辅助功能、输入监控、麦克风；确认 TCC 列表只出现 goldendive 主 App
- [ ] P4：执行 `tccutil reset` 恢复演练
- [ ] P5：物理基线：真实鼠标/输入法/音量亮度键/200Hz
- [ ] P6：卸载/重装演练：`--driver-only`、force-lock、保留独立 Karabiner
- [ ] 运行 T1–T8 注入矩阵（自进程 HID / postToPid / SkyLight / SLPS / IME / SystemDefined / 白名单 / 看门狗）并记录结果
- 详细步骤与判据：`docs/audit/phase0.md` §1。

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
- [ ] 确认更新源域名/签名密钥（Ed25519 清单）
- 待我实现打包脚本后需要你提供一个可用的 Developer ID 签名环境。

## 5. 产品/范围决策

- [ ] 确认 HUD/Output 的 `sharingType`（当前保守 ReadOnly，待 PoC 定；保持开放）
- [x] Onboarding 7 页与 Settings 14 面板：已由 `v1.0-scope-3` 定稿（见 `docs/scope.md`、`docs/acceptance.md` §2.7），无需再决策
- [ ] 确认哪些插件包在 1.0 作为示例（Excel vs 最小示例）
- [x] 旧品牌/名称/兼容要求：已由 `v1.0-scope-3` 定稿为不保留旧品牌资产（见 `docs/scope.md` 功能规格 H-04），无需再决策

## 6. 上游同步触发方式

- [ ] 已在 docs 约定：无需每日定时；你有空时说"帮我看看三个项目的更新"即可。无需额外动作。

## 7. 依赖审批与供应链

- [ ] 明确确认当前 Rust 直接依赖的许可/安全审批：`serde`、`serde_json`、`sha2`（workspace `Cargo.toml`），`async-trait`（`gd-core`），`tokio`（workspace features `sync`+`time`，`gd-core`/`gd-agent` 正常依赖；dev 测试额外 `macros`+`rt`），以及 `Cargo.lock` 中传递依赖（如 `serde_core`/`serde_derive`/`itoa`/`memchr`/`zmij`/`proc-macro2`/`quote`/`syn`/`unicode-ident`/`libc`/`block-buffer`/`cfg-if`/`cpufeatures`/`crypto-common`/`digest`/`generic-array`/`typenum`/`pin-project-lite`/`tokio-macros`/`version_check` 等）。按 AGENTS §2.4「依赖新增需 owner 同意；新增依赖必须做许可/安全审计」。
  - 现状：这些依赖已在 Phase 0 引入，但仓库内未见 owner 明确审批记录；若此前仅默许/口头批准，请在此明确确认并记录，否则视为待审批。
- [ ] 决定 `cargo audit` / `cargo deny` 门禁：是否作为 CI 必需 job，以及策略（advisories/licenses/sources/bans）与工具版本；当前 `.github/workflows/ci.yml` 无该 job、仓库无 `deny.toml`。
- [ ] 审批通过后：逐项记录许可证与安全审计结论，必要时更新 `NOTICE.md`/`LICENSES/`；未获批前不新增依赖。

## 8. macOS 兼容矩阵与验收采样（真机）

- [ ] macOS 14/15/26 兼容矩阵：在三个版本上分别跑兼容层回归（`slsCaptureOpts` 0x4 vs 0x5、音量/亮度键、SystemDefined、抓屏/权限），记录结果并回填 acceptance §2.3/§2.9；需要真实设备/虚拟机与系统授权。
- [ ] KPI 采样：按 acceptance §1 的 7 组合（整屏/私密 × guide/dry-run/background/drive），每组 ≥100 有效样本；真机、签名测试客户端、隔离目录；离线/模拟/真机分开报告。
- [ ] 指针采样：pointer-check median/P95 与 vhid-off 差值，≥100 样本/模式（acceptance §1 / scope I-03）。

## 9. 仓库管理与分支保护

- [ ] 分支保护/规则集：通过 GitHub API 配置当前返回 403（受当前私有仓库计划限制）；需 owner 在仓库 Settings 中手动开启分支保护/规则集，或升级计划后由 agent 配置。当前 CI 仅按 `.github/workflows/ci.yml` 运行，尚未强制分支保护；请确认采用哪种方式。
