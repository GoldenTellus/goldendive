# NOTICE

goldendive 是非商用项目，合并并衍生自以下上游项目。所有上游名称、版权与许可文本均予保留。

## 来源与许可

| 上游 | 基线版本 / 提交 | 许可 | 许可文件 |
|---|---|---|---|
| Skypro (`https://github.com/tu95/Skypro`) | v0.0.6 / `155208f` | MIT | [LICENSES/Skypro-MIT.txt](LICENSES/Skypro-MIT.txt) |
| OpenSkydive (`https://github.com/Mars-CRM-Agent/OpenSkydive`) | v0.1.53 / `d4d9796d` | MIT（部分品牌/支付图标等第三方资产不在 MIT 内） | [LICENSES/OpenSkydive-MIT.txt](LICENSES/OpenSkydive-MIT.txt)、[LICENSES/OpenSkydive-NOTICE.md](LICENSES/OpenSkydive-NOTICE.md) |
| StarDive (`https://github.com/starixs/StarDive`) | v0.0.22 / `4ac750f3` | Starixs 新增部分：PolyForm Noncommercial 1.0.0；Freefall 历史 43 个提交（止于 `55a16b3`）：MIT | [LICENSES/StarDive-PolyForm-Noncommercial-1.0.0.txt](LICENSES/StarDive-PolyForm-Noncommercial-1.0.0.txt)、[LICENSES/Freefall-MIT.txt](LICENSES/Freefall-MIT.txt)、[LICENSES/StarDive-NOTICE.md](LICENSES/StarDive-NOTICE.md) |

### 重要说明

- **非商用**：StarDive 新增部分的 PolyForm Noncommercial 1.0.0 仅允许非商业用途；goldendive 作为非商用项目使用。任何商业用途需另行取得版权方书面授权。
- **不得 relicense / sublicense**：goldendive 不改变上游许可；衍生分发必须保留本 NOTICE、各 LICENSE 及 `Required Notice`。StarDive 上游 `NOTICE.md` 中关于非商业/商业授权的原文继续适用。
- **来源隔离**：按 crate/文件记录 provenance；新代码原创；来自上游的文件保留原版权头与来源记录。
- **不搬运资产**：三个上游的品牌图标、头像、截图、演示素材、支付图标、营销文案等不在本项目的许可范围（见 OpenSkydive NOTICE 的品牌/支付图标例外）。goldendive 使用原创品牌与资产。
- **第三方组件**：Skypro 内置 Karabiner-DriverKit-VirtualHIDDevice v9.0.0（保持原始 pkg 字节与 SHA-256/Team ID 校验）；OpenSkydive `VoiceGlowKit` 为 MIT；`rust-anything` 为 MIT；TypeScript/React/Glisse/Tauri 等依赖各自许可。
- **Rust crates.io 依赖**：`serde`/`serde_json`/`sha2`/`ring`（Apache-2.0/ISC，更新清单 Ed25519 验签；原为 rustls 传递依赖）/`async-trait`/`reqwest`/`tokio-tungstenite`/`thiserror`/`futures-util`/`tokio`/`rusqlite`（`bundled` 内置 SQLite，SQLite 为 public domain；`libsqlite3-sys` 为 MIT）及传递依赖的许可与安全审计见 [docs/audit/dependencies.md](docs/audit/dependencies.md)（MIT/Apache-2.0/BSD/ISC/Unicode/Zlib/MPL-2.0/CDLA 等；`cargo audit`/`cargo deny` CI 门禁）。
- **许可边界跟踪**：Feature inventory 与 PR 模板要求每个同步 PR 标注来源仓库、commit、原作者、License 与目标文件。

## goldendive 自身

除明确标注来源的上游衍生部分外，goldendive 原创代码与文档采用 PolyForm Noncommercial 1.0.0（见仓库根 `LICENSE`），并保留未来按来源切割/替换的可能。

> 说明：`LICENSES/StarDive-NOTICE.md` 与 `LICENSES/OpenSkydive-NOTICE.md` 为上游原文照录，其中相对路径以上游仓库为准；本项目不修改其原文。
