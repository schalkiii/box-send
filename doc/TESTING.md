# 测试地图

这份文档回答三个问题：测试分几层、每条命令跑什么、新增用例往哪里放。架构和发种流程看 `ARCHITECTURE.md`，运行数据和排障看 `OPERATIONS.md`。

## 1. 三层测试

| 层级 | 位置 | 跑的什么 | 是否需要网络 |
| --- | --- | --- | --- |
| 单元测试 | 各模块源码里的 `#[cfg(test)] mod tests` | 纯函数、解析、判重、状态映射、格式化 | 不需要 |
| 本地假服务端到端 | `rust/crates/bsend/tests/coverage_e2e.rs`、`other_version_e2e.rs`、`skip_keywords_e2e.rs` | 起本地假站点和假 qB，走完审阅、上传、下载、挂回、写覆盖记录 | 不需要外网 |
| 真实站点实测 | 人工执行 `bsend` 命令 | 登录、上传、审核、挂回的真实链路 | 需要站点账号和网络 |

真实站点实测不放进 `cargo test`：它会改站点状态、消耗上传额度，不能当成可重复的自动测试。

## 2. 常用命令

```powershell
Set-Location rust

# 全部 crate（含 GPUI GUI）；2026-11-27 实测 GNU 工具链可直接跑，不需要 MSVC 链接器
cargo test --workspace

# 只跑核心库
cargo test -p bsend

# 只跑某个模块
cargo test -p bsend --lib qbittorrent::tests
cargo test -p bsend --lib reseed::tests

# 只跑某一条用例
cargo test -p bsend --lib reseed::tests::exist_marker

# 端到端
cargo test -p bsend --test coverage_e2e
cargo test -p bsend --test other_version_e2e
cargo test -p bsend --test skip_keywords_e2e

# 静态检查与格式（GUI 也在内）
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## 2.1 故障修复后的回放

改完代码或脚本，先用同一草稿跑一次不提交的回放，再谈上线：

```powershell
python scripts\replay-reseed.py --draft 31 --expect '注入本机视频截图 4 张' --expect '13→4' --reject '13→1'
python scripts\replay-reseed.py --draft 85 --expect '注入本机视频截图 3 张' --expect '11→4' --reject '11→1'
python scripts\replay-reseed.py --draft 56 --expect 'source_sel[4] = 10' --expect 'processing_sel[4] = 11' --expect 'team_sel[4] = 5'
```

回放脚本实际调用 `bsend reseed --draft <N>`，不传 `--yes`，不会提交。`--expect` 必须命中真实输出里的字段、图片张数或标题；`--reject` 用来挡住已经修掉的旧现象（例如“11→1”“source_sel[4] = 0”）。

已发种子只能在紧急纠错时人工介入；改动仍先用 `scripts/edit-seed.py` 演练，确认后再 `--apply`，提交后重新抓编辑页复核。修复后按需要补单测或把现场加入回放用例，下一轮不能只靠人工记忆。

## 3. 现有假服务端

- `coverage_e2e.rs`：假站点提供搜索页、详情页、上传页、`takeupload.php`、下载页；假 qB 提供登录、种子列表、文件清单、tracker、导出和添加。需要指定校验进度时用 `qb_server_for_reseed_with_progress`，默认包装器保持 100%。
- `qbittorrent.rs` 的 `mock_qb`：只处理单条 HTTP 连接，记录请求方法、路径和表单；用于登录、版本、清单、文件参数回退、trackers 回退、409、空回包、导出、启停、tracker 汇总、批量文件清单。
- `kimi.rs` 的 `mock_bridge`：本地假 WebBridge，按请求体返回 `ok/data` 或坏 JSON；用于桥接错误、返回类型、HTTP 500、人机验证文案和标签复用。
- `bsend-cli/tests/cli_smoke.rs`：直接启动 `bsend` 二进制，检查版本号、缺配置和坏配置的退出码/错误提示。
- `other_version_e2e.rs` / `skip_keywords_e2e.rs`：分别验证“同名其他版本照发”和“内容类型黑名单在站点请求前拦掉”。

假服务只监听 `127.0.0.1`，测试结束由进程退出回收；不需要外部端口或账号。

## 4. 新增用例怎么写

每条用例先写清三件事：

1. **目标**：要保护哪个行为，失败时用户会看到什么错误；
2. **输入构造**：索引、配置、假站点回包、qB 进度/状态；
3. **检查点**：返回值、覆盖格状态、`reseed-log.jsonl` 字段、请求次数和请求参数。

写法约定：

- 用例之间不能有顺序依赖；临时目录带测试名，不共用固定路径。
- 需要 qB 进度时用 `qb_server_for_reseed_with_progress`，不要改默认 100% 的包装器。
- 测试发现生产代码 bug 时先报告，不为迁就用例改实现。
- 新增状态或审计词时，先补状态映射的穷举测试，再补端到端。

## 5. 覆盖率的现状

2026-11-27 已把覆盖率接入 CI（`.github/workflows/rust.yml` 的 `coverage` job）：Ubuntu + stable + `llvm-tools-preview` + `cargo-llvm-cov`，跑 `cargo llvm-cov --workspace --exclude bsend-gui --lcov --output-path lcov.info`，把 `lcov.info` 作为 artifact 上传。run #115 的行覆盖率 17,058/21,235 = **80.33%**，CI 用 `--fail-under-lines 77` 设了 77% 的硬门槛；门槛低于实际值留出正常波动空间，掉到 77% 以下 CI 直接失败。

本地 Windows GNU 工具链仍不能跑 `cargo llvm-cov`：报 `can't find crate for profiler_builtins`，这是工具链没编 profiler runtime，不是测试失败。要看数字以 CI 的覆盖率为准；本地继续用“测试数 / 模块行数”和“具体未覆盖路径”衡量缺口，不能把测试数当成行覆盖率。

**2026-12-03 当前基线**：`cargo test --workspace` 共 **852 条**全绿
（核心库 732、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、
CLI 30、`cli_smoke` 5、GUI 22）；`cargo fmt --all -- --check` 和
`cargo clippy --workspace --all-targets -- -D warnings` 都通过。肉丝来源组、截图封面、4xx 硬失败分类和 SPA 审核回访补完后，核心库从 727 到 732，全量从 847 到 852。2026-12-03 晚又补 2 条北洋园 `cname` 回归、1 条 hdfans 地区档回归、1 条账号识别失败保留已确认做种的回归，核心库从 691 到 694，`coverage_e2e` 从 58 到 59，全量 814。随后为 8 MiB 重建补 3 条：lajidui 的 24,576 片上限和完整来源标记、跨文件边界的 pieces 哈希、重建后文件清单不变且只替换 `piece length`/pieces，核心库到 697、全量 817。再为 AVIF/HEIC 首图宽高补 1 条 ISO BMFF `ispe` 测试，核心库到 698、全量 818。最后把熊猫横屏用例改成“没有标题明写横竖屏就不勾”，另加 1 条“其他站仍按 MediaInfo 勾横屏”的回归，核心库到 699、全量 819。2026-12-03 肉丝接口这一轮又补 15 条：`sites/peergo.rs` 14 条（会话脱敏、分类/facet 解析、必填/单选、私有纯 v1、hybrid/v2 拒绝、文本/截图上限、facet 分片、幂等键、回执，以及本地假服务端核对重复 `facet_selections` 分片和请求头）、配置解析 1 条；核心库到 714、全量 834；再补 1 条肉丝 SPA 阻塞文案测试（只指向 `bsend upload-api`，不承诺流水线已接），核心库到 715、全量 835。2026-12-03 收尾把 SPA 准备/提交接进 `reseed`/`preflight`，并补 9 条 SPA/图片识别单测（类型行、地区制片行、分辨率标题优先与 MediaInfo 回退、截图去封面和 6 张上限、MIME 优先后缀、图片文件头拒绝 HTML），全 workspace 实测核心库 724、全量 844。随后补 1 条肉丝上传种子的外层字段清理测试：构造带 `comment` / `created by` 的源种，清理后只留 `announce` + `info`，断言 info hash 不变、外层不残留 `comment`；同时修正 `scan_dict_safe` 把 `skip_value` 的绝对结束下标当长度累加的旧 bug，核心库到 727、全量 847。GUI 的
22 条是不依赖窗口的纯状态、配置和后台任务测试；CLI 参数定义在 `cli.rs`，
命令处理在 `commands.rs`。2026-12-02 新增 `preflight` 的 CLI 参数测试，
覆盖 `--draft`、`--site` 和 `--json` 的组合；同一条审阅渲染测试还补了
JSON 脱敏和判重命中阻断的断言。当天稍晚又加 5 条：结果页里“同片但大小
不同”的条目会单独列成其他版本、没有总大小或解析不出大小就不列；中文
短名按整段包含命中；`preflight` 按简介译名补查，其他版本只提示、没核对完写“未核对”并进警告；LuckPT
卡片式结果页能从标题之后的 `data-col="size"` 单元格读到大小，相邻
单元格之间补空格，避免 `5.1` 和 `2.00 GB` 粘成 `5.12.00`。2026-12-02
再补 9 条：7 条覆盖制作组/分辨率/片源/视频/音频/声道/字幕的特征解析与严格比对
（不同制作组、不同声道、缺制作组分别判“不同版本/信息不足”，只有同组同编码才判
同一版本）；1 条覆盖大小只接受 0.01 个显示单位（1.00 GB 的 10 MiB 内可过、12 MiB
不过，41.37 GiB 与站内 41.46 GB 判不同）；1 条覆盖 LuckPT `team_sel` 回填
「Other」且无中文字幕时不自动勾「中字」。2026-12-03 新增 10 条标签判据测试：标签复选框只收 `tags` 字段、`input + <img>` 图片标签、文字在控件前的 `<label>中字 <input>`、无引号 `type=checkbox`、未知标签阻断、多标签组只勾当前组、MediaInfo 判横竖屏（熊猫没有标题明写时不勾、其他站仍按 MediaInfo 勾）、熊猫 DIY 从标题补勾、剩余站点文案全部有判据的回归用例，以及 `formcheck` 每个判定只输出一次、未知标签显示为 `unknown` 的报表用例；另有 1 条直接走 `prepare_upload`，同时验证 DIY 会勾上、没见过的标签会进必填缺口并阻断提交。2026-12-03 当天又补了 4 条：x265 的 `no-hdr`/`no-dhdr10` 不能判成 HDR、`Bluray x265` 不能判成原盘；NexusPHP 的 `#userlink`/`#curuser` 能认出当前账号；同伴表里当前账号只有纯文本、没有主页链接时仍能匹配。另有 2 条 CLI 冒烟覆盖 `stats` / `preflight` 缺配置退出，1 条 Kimi 后台标签页提示，1 条做种回访保护：同伴表某一轮没看到自己时，已确认的 `reseeded` / `assisted` 不能被打回“做种待确认”。此前 2026-12-01 给地区别名用例补了
`United Kingdom`、`United States`、`New Zealand`、`Mainland China`
四个断言；新增的是断言，不新增测试函数。当天随后加了截图/豆影相关用例：
`autoScreenshots` 配置、`--auto-images` 审阅开关、截图覆盖清单的
`keep_poster`、首图保留、gifyu 可信图床、豆影剧情解析与补全、豆影海报解析。
最新四条覆盖自动截图主链路：自动清单带 `auto: true` 时保留首图并追加本机截图；
`first_media_in_paths` 在第一条成员种子路径失效时会继续试下一条；首图海报判断
会拒绝 16:9 横版截图，同时让竖版、方图和读不出尺寸的图继续保留；WebP
（有损、无损、扩展格式）也能读出宽高，不再把横版 WebP 当海报。另加 1 条
收件箱巡检站点选择测试：只选自动发种白名单里、配置中真实存在的站，
大写站名能归一，未选中的站不进扫描清单。2026-12-02 又加 2 条：带 Key
豆影接口失败后自动退回免 Key 网页接口、IMDb 的 `plot` 与英文 `◎ Description`
解析；itzmx 的 266,240 字节上限在提交前拦截并归入 `pending_offers`。2026-12-02
稍晚再加 1 条：星云阁上传页 `team_sel[4]` 默认 0 时选 `Other=5`，不再把
「请选择一项」提交上去。

本轮审计新增的保护包括：损坏索引在 qB/站点请求前阻断、同清单不同 pieces
不自动推送、真实上传结果统一计日限额、qB 409 不误记已辅种、严格做种证据、
锁 token 丢失后停止 worker、上传最多一次 POST、302/303 与 307/308 分流、
截断回包按状态码分类、最终上传页 URL 解析、GUI 当前审阅凭据、Cookie
损坏保护、上传请求的本地构造错误和 DNS/连接失败明确判失败、Cookie 当前
文件损坏时拒绝覆盖上一份备份、Python 边车锁失败关闭。维护脚本另有 **80 条**
Python 行为测试，`scripts.yml` 会先做 `py_compile` 和 `ruff check scripts`，
再跑 `unittest`。新增的是蓝光影音文件扩展名识别、截图清单原子写入
（成功写入、失败保留旧文件、临时文件不残留）、上传缓存键与损坏缓存拒绝、
上传缓存的按天清理与旧格式按文件时间迁移、缓存锁串行两个写入者，
手工超限报错会提示 `--shrink-oversize`，肉丝只读检查对私有纯 v1、
非私有 v2、info hash 原始区间、截图后缀/空清单、文本字段空值和超限的 9 条回归，
以及豆影接口对 5xx/429 的重试和 403/404 不重试；另加 1 条仓库卫生测试，
直接查 Git 索引，带 shebang 的文件不是 100755 就失败，防止 Linux CI 的
Ruff `EXE001` 再因 Windows 本地看不出可执行位而漏掉。

**MSRV**：`rust/Cargo.toml` 声明 `rust-version = "1.88"`，CI 的 `MSRV 1.88` job 跑 `cargo check -p bsend -p bsend-cli`。本地已用 `cargo +1.88.0-x86_64-pc-windows-gnu check -p bsend -p bsend-cli` 验证通过；1.88 是当前依赖（`cookie_store`、`icu_*`、`time`）的真实下限，1.82/1.85 已证实不够。

## 5.1 Markdown 检查

2026-11-30 起，常驻文档接入 `markdownlint-cli 0.50.0`；CI 的 `scripts.yml`
新增 `markdown` job，检查 `AGENTS.md`、`CHANGELOG.md`、`README.md`、
`rust/**/*.md` 和 `doc/*.md`，当前零错误。

`.markdownlint.json` 只关掉与仓库现有写法冲突的规则，每条都有具体原因：

- `MD013`（行长度）：中文段落按整行书写，按 80 列硬折会切碎句子和链接。
- `MD034`（裸 URL）：站点详情、证据链接需要直接可点，包成 Markdown 链接
  会让长表格更难读。
- `MD060`（表格列样式）：现有表格手工对齐，逐列补空格会产生无意义的大 diff。
- `MD036`（用加粗代替标题）：站点和运维文档用加粗短句做分层标签，改成标题
  会打乱原有目录层级。
- `MD024` 设为 `siblings_only`：同一父标题下不重复，跨版本的同名小节允许。

按日期的审计、测试、收尾报告是历史证据，列在 `.markdownlintignore`，不参与
格式门禁；要改历史报告时先另存新日期文件，不直接重写旧证据。

## 6. 当前缺口

- `qbittorrent.rs`：全量列表已走 `all_torrents()` 分页，50,001 条假服务端用例覆盖；tracker `status` 已能读，但扫描 4 万条种子的批量路径还没逐条核对 status。
- `bsend-cli`：`cmd_status`、`cmd_report`、`cmd_audit`、`cmd_autopost`、`cmd_pull`、`cmd_inbox`、`cmd_followup` 的命令处理已拆到 `commands.rs`；CLI 单测 30 + `cli_smoke.rs` 5 条。集成冒烟覆盖版本号、缺配置、坏配置、`stats` 缺配置和 `preflight` 缺配置五条退出路径，真实配置加载和网络命令仍缺。
- `bsend-gui`：状态文案、审核配色、配置路径、审阅凭据、结果映射、坏索引快照和 Cookie 文件保护已有 22 条纯状态/文件测试；真实窗口渲染与按钮可用性仍没有自动化。
- `kimi.rs`：`prepare_search_page` 的 40 轮等待、后台标签 `visibilityState=hidden` 分支仍缺。
- `coverage_e2e.rs`：审核状态链路已覆盖上传被拦截、候选入口、回访的“未审 / 审核不通过 / 站上已找不到”，以及审核通过后下载站点种子并挂回 qB；仍缺的是其他业务分支，不是审核状态本身。
- `review.rs` 的发布后做种核验已有假站点端到端，覆盖同伴表、异站 tracker、暂停态、未回包、未见自己、URL 找回和严格确认；仍缺真实浏览器/站点兼容性验证。
- `scripts/`：已有 10 条锁行为测试；参数解析、坏输入、原子写和 dry-run 的脚本级覆盖仍不完整。

详细缺口和新增用例记录见 `TEST-REPORT-2026-11-27.md`；旧 `TEST-REPORT-2026-11-25.md` 只作历史基线。当前审计结论见 `AUDIT-REPORT-2026-12-03.md`。
