# 需要 Owner（用户）执行的事项清单

> 下列事项必须由你本人完成（系统权限/驱动/凭据/签名/真机操作/产品决策）；其他可做部分由 agent 继续推进。完成后在本表标记或告诉我。

## 1. 真机 Spike 1/6（Skypro 反检测/输入可见性）
- [ ] 管理员安装 Karabiner-DriverKit-VirtualHIDDevice v9：`sudo scripts/install_vhid.sh`（或按 `docs/audit/phase0.md` P1）
- [ ] 系统设置 → 登录项与扩展 → 驱动程序扩展：启用 Karabiner（P2）
- [ ] 授予权限：屏幕录制（重启生效）、辅助功能、输入监控、麦克风；确认 TCC 列表只出现 goldendive 主 App（P3）
- [ ] 执行 `tccutil reset` 恢复演练（P4）
- [ ] 物理基线：真实鼠标/输入法/音量亮度键/200Hz（P5）
- [ ] 卸载/重装演练：`--driver-only`、force-lock、保留独立 Karabiner（P6）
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
- [ ] 确认 HUD/Output 的 `sharingType`（当前保守 ReadOnly，待 PoC 定）
- [ ] 确认是否保持 Onboarding 7 页（新增披露/接收方/驱动扩展）与 Settings 14 面板
- [ ] 确认哪些插件包在 1.0 作为示例（Excel vs 最小示例）
- [ ] 确认是否有必须保留的旧品牌/名称/兼容要求（当前按不保留处理）

## 6. 上游同步触发方式
- [ ] 已在 docs 约定：无需每日定时；你有空时说"帮我看看三个项目的更新"即可。无需额外动作。
