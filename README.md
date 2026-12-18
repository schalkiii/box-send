# BoxSend

PT 站自动发种和跨站辅种工具，适合有盒子或长期做种的用户。现在的开发主线是 Rust 版：

- `bsend`：核心引擎；
- `bsend-cli`：命令行 `bsend.exe`；
- `bsend-gui`：桌面界面。

根目录的 `Sources/`、`Tests/` 是早期 Swift 版存档，`windows/` 是打包脚本，都不再作为开发主线。

## 它能做什么

- 从 qBittorrent 里已有内容找出目标站的缺口，自动审阅、检查、上传、挂回做种。
- 判断目标站有没有，以 qB 里的 tracker 为准，不再逐个站点搜索。
- 一个种子只挂一个站点，禁止把多个站的 tracker 合并；上传时写入目标站专属来源标记，让新种子有独立的 hash。
- 发布后从目标站下载种子，作为独立种子加回 qB，不和源种子混在一起。
- 发布后持续核对做种：qB 校验进度、目标站 tracker 回包、站点同伴表看到当前账号，三项一致才算站点已确认做种。
- 按白名单、每日限额、失败冷却（默认关闭）运行，所有发布动作写审计日志。
- 支持 CookieCloud、PT-depiler Gist 同步 Cookie，多主题桌面界面；上传限速默认跟随 qB 全局（`defaultUpLimit=0`，不单独限速）。
- 自动发种只发影视、剧集、纪录片；教育、成人等类型由标题关键词黑名单拦掉。书籍、PDF 等类目只能手动走上传流程，不占自动发种名额。

**当前基线（2026-12-18 核对）**：配置 148 个站，自动发种白名单 45 个（2026-12-17 新增肉丝 rousi）；发种统计 48 个站、去重后 285 条（候选不计入正式发种）；Rust 全量测试 1081 条，Python 维护脚本 180 条。本机 `cargo test --workspace` 含 GUI 22 条也能直接编译运行，不再需要 `--exclude bsend-gui`。`bsend status --json` 提供只读的机器可读索引现状；精确的运行分布以 `bsend status` 和 `bsend stats` 为准。

## 快速开始

```powershell
Set-Location rust
cargo test -p bsend
cargo build --release -p bsend-cli

# 本机 .cargo/config.toml 把产物目录指到 Z:\rust_target；没有这个覆盖的机器改成 .\target\release\bsend.exe
$bsend = "Z:\rust_target\release\bsend.exe"

# 试运行：会审阅和检查，但不上传
& $bsend --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" autopost --dry-run --limit 5

# 真发前只读检查：审阅字段 + 目标站判重 + 发布门禁，不上传、不写覆盖记录
& $bsend --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" preflight --site luckpt --draft 1

# 肉丝 SPA 接口：默认只拉会话/分类/权限并检查本地文件，加 --apply 才真发
& $bsend --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" upload-api --site rousi --torrent .\a.torrent --title "标题" --subtitle "副标题" --description-file .\descr.txt --media-info-file .\media.txt --screenshot .\shot.png --category movies --facet "genre=科幻" --facet "region=usa" --facet "resolution=1080p"

# 转种流水线：rousi 这类 apiKeyStyle=peergo 的站会走同一套 SPA 准备/提交，不再落 [spa_api]
& $bsend --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" preflight --site rousi --draft 1

# 自动循环：每 30 分钟一轮
& $bsend --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" autopost --loop-mode --interval-secs 1800

# 回访审核结论，并核 20 条已发种子的做种状态；--seeding-limit 0 只回访不核做种
& $bsend --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" followup --dry-run
```

`cargo test -p bsend` 只测核心库；要跑全部 Rust 测试用 `cargo test --workspace`。2026-11-27 起 Windows 的 GNU 工具链可直接跑 workspace（含 GUI），不需要 Visual Studio 的 C++ 链接器；换到没有窗口依赖的机器时才用 `--exclude bsend-gui`。

维护脚本是辅助工具，不是主链路；本机第一次跑之前先装依赖：`python -m pip install -r scripts/requirements.txt`。CI 也用这份清单，避免“CI 能过、本机手工脚本缺包”。

第一次使用按这个顺序：

1. 配置 qBittorrent 地址和账号；
2. 同步要发种站点的 Cookie；
3. 如果 qB 里还没有某个站的种子，第一次向该站发种前，在该站配置的 `overrides.announceURL` 填上该站完整 tracker 地址（含个人 passkey）；
4. 配好自动发种白名单和每日限额；
5. 先跑 `status` 和 `report`，确认各站已有多少、缺多少；
6. 再用 `autopost --dry-run --limit 2` 看会做什么；
7. 最后小批量真发，确认站上详情页和 qB 做种都正常。

## 文档

| 文档 | 讲什么 |
| --- | --- |
| `doc/README.md` | 文档索引：现役文档、历史报告存档和证据目录 |
| `AGENTS.md` | 开发命令、目录约定、不能违反的规则 |
| `doc/ARCHITECTURE.md` | 为什么以 qB 为准、一条种子怎么发、辅种怎么判 |
| `doc/OPERATIONS.md` | 数据文件、命令、巡检、排障顺序 |
| `doc/TESTING.md` | 测试分层、跑法、当前基线和缺口 |
| `doc/SITES.md` | 148 个站的清单、44 站自动发种白名单、卡住的站 |
| `doc/SITE-DEBUG.md` | 新站怎么接、上传被拒怎么查 |
| `doc/ROADMAP.md` | 还没做完什么、下一步做什么、有什么风险 |
| `doc/PRIVACY.md` | 公开仓库的凭据/隐私风险和轮换命令 |
| `CHANGELOG.md` | 用户能感觉到的变化 |
| `doc/archive/README.md` | 按日期的审计、测试、洁癖和站点复盘，只作历史证据 |

按日期命名的报告统一放 `doc/archive/`，不再堆在 `doc/` 根目录；结论以现役文档和当前代码/运行态为准。历史报告里的 `artifacts/...` 是当时的证据路径，已在 2026-12-01 清场删除，不要按原路径查找。

## 反馈

QQ 群：951690884（加群密码：鱼佬）。
