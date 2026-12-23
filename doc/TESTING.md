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

# 全部 crate（含 GPUI GUI）；CI 的 Windows runner 和本机都跑这条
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

覆盖率已接入 CI（`.github/workflows/rust.yml` 的 `coverage` job）：Ubuntu + stable + `llvm-tools-preview` + `cargo-llvm-cov`，跑 `cargo llvm-cov --workspace --exclude bsend-gui --lcov --output-path lcov.info`，把 `lcov.info` 作为 artifact 上传，并用 `--fail-under-lines 77` 设硬门槛。最近一次记录的 CI 行覆盖率 82.00%，具体数字看最新 artifact，不在文档里追历史 run。

2026-12-04 r16 的关键文件行覆盖：`reseed/post.rs` 68.90%、`bsend-cli/src/commands.rs` 63.76%、`bsend-cli/src/main.rs` 95.24%，总行覆盖 82.00%（28,229 / 34,424）。

本地 Windows GNU 工具链不能跑 `cargo llvm-cov`：报 `can't find crate for profiler_builtins`，这是工具链没编 profiler runtime，不是测试失败。要看数字以 CI 覆盖率为准；本地继续用“测试数 / 模块行数”和“具体未覆盖路径”衡量缺口，不能把测试数当成行覆盖率。

**当前基线（2026-12-23 核对）**：`cargo test --workspace` 共 **1113 条**全绿，GUI 26 条也能直接编译运行，不再需要 `--exclude bsend-gui`。
（核心库 950、`coverage_e2e` 61、`fixture_secrets` 1、`other_version` 2、`skip_keywords` 2、
CLI 50、`cli_smoke` 21、GUI 26）；Python **201 条**；`cargo fmt --all -- --check` 和
`cargo clippy --workspace --all-targets -- -D warnings` 都通过。GUI 的 26 条是不依赖窗口的纯状态、配置和后台任务测试；CLI 参数定义在 `cli.rs`，命令处理在 `commands.rs`。

最近补的保护，按行为归类：

- **qB 单条查询失败不误记缺失**：`QBittorrent::torrent_info` 走 `get_json`，请求失败（超时/连接重置/HTTP 错误）必返 `Err`，回访层按「查下载器进度失败」记 errors、格子不动；`None` 只留给 HTTP 200 且列表确实没有这条。2026-12-21 23:08 现场证明旧版 `.ok()?` 会把失败折成 None，21 条做种中的 sbpt/longpt/yinghua/qingwa 格子被误记「下载器里已找不到挂回种子」。回归测试 `torrent_progress_fails_closed_on_qb_trouble` 覆盖 HTTP 500 报错、200 命中、200 列表无该 hash 三种回包；`torrent_content_path` 同步改 `Result<Option>`。
- **throttle 跨实例测试对慢机器健壮**：`state_file_carries_last_request_and_rate_limit_between_instances` 记录起点时刻、下界按真实墙钟流逝收缩（上界仍锁 60s 地板），不再隐含「两个实例间隔不超过 1 秒」的假设；2026-12-23 本机在编译负载 + USB 盘 I/O 饱和下实测间隔 ~2.15 秒导致旧断言误报。
- **候选被拒映射审核不通过**：候选详情页状态栏红字「拒绝」是终态（青蛙 1119：72 小时过期被拒），`candidate_offer_detail_status` 返回「拒绝」，回访按 `published_review_rejected` 落格子，不再无限停在 `candidate_pending`；「通过」仍返回 None 留给正常详情页/下载链路。覆盖 `candidate_offer_rejected_maps_to_review_rejected`（候选待审→审核不通过、已是不通过则不动）。
- **肉丝发后自检 404 说明**：发后自检改走 `torrent_info()`（旧的 `torrent_state()` 已删除），详情接口 404 单独写“找不到这条种子（HTTP 404）：发布可能还没生效或已被删除，稍后回访再核对”，不再和超时、断连混成“状态读不到”；mock 服务端覆盖 404 与 200（`state=approved`）两种回包，以及详情页缺 id 时不查接口。
- **覆盖备份体检**：`doctor::backup_summary` 只统计时间戳自动命名的 `coverage.json.bak-YYYYmmdd-HHMMSS[-序号]` 普通文件（不算 `coverage.json`、目录、手工命名备份和其他前缀，与清理脚本同一口径），目录不存在返回 `None`；`is_auto_backup_name` 覆盖带序号、手工标签、位数不对、非数字后缀；`backup_advice` 在 30 份或 512 MB 门槛以下保持安静，达到门槛的提示含份数、体积和 `prune-coverage-backups.py --keep 20 --older-than 7` + `--apply` 清理入口；真实数据目录 `doctor --json` 读到 `coverageBackupCount=131`、`coverageBackupBytes=3008121449`，提示行给出 2.8 GB。
- **LongPT 音频档**：MediaInfo 写 `Dolby TrueHD with Dolby Atmos`、标题只写 `TrueHD` 时，`audiocodec_sel` 优先选 `TrueHD Atmos`（9）；没有 Atmos 证据或站点没有 Atmos 档时回退普通 `TrueHD`（19）。
- **青蛙候选详情页回访**：`offers.php?id=…&off_details=1` 的候选详情页在通过前没有下载链接；解析失败时先识别页面标题“候选详情”和状态栏“待定/待审核/候选”，映射为候选待审并保持 `candidate_pending`，普通详情页或状态变成“通过”仍按原逻辑处理；真实页面 dry-run 结果为 `errors=0`、`still_pending=1`。
- **GUI 候选失败提示**：草稿页、总览页、自动发种页顶部共用 `error_hint_from_log`，识别含「失败」或「中断」的日志行（含「转种失败：…」「候选提交失败：…」「快照刷新失败：…」），普通审阅日志不误报；候选中断文案与正式转种区分；确认动作文案由 `confirm_action_label` 单一提供，凭据失效或已消费时提示也按候选/正式区分。
- **运行锁与回访判读**：Python `coverage_lock.py` 的心跳与接管/释放共用 `.takeover` 边车锁，复核 token 与刷新时间在同一临界区，边车忙时跳过本轮；陈旧判定除 2 小时超时外还核对锁内 PID 是否仍存活（Windows `tasklist`、Linux `/proc/<pid>`，探测失败或存活则保守等待，与 Rust `lock.rs` 对齐）；Rust 侧 `is_stale_with_liveness` 另有边界回归，自身 PID、`pid=0`、非法 PID、缺 PID 行都不判陈旧；`doctor.rs` 的 `parse_followup_runs` 遇到「回访跳过」清空待配对开始行，不把撞锁跳过轮与后续孤立结束行错配；`bsend-followup.ps1` 的清理块放在启动前，测试用脚本真实片段在临时目录验证只删过期 `followup-*.tmp`/`*.log`（无 PowerShell 解释器时跳过）。

- **IMDb 判重区分其他版本**：IMDb 命中同片后再核对目标详情页总大小，大小不同按其他版本继续，大小相同、详情页大小读不出或源大小缺失仍保守阻断；gtk《广告狂人》同名不同文件现场有回归测试。
- **肉丝 SPA**：来源组必选、截图第一张当封面、4xx 硬失败分类、审核回访读接口 `state`（404 走详情接口判缺失，映射为站上已找不到，`review_404_maps_to_no_such_torrent`）、发布后做种核验读 `/api/v1/torrents/{id}` 和 `/peers`（标题/大小/state/上传者/做种者/当前账号匹配，404 不误判成普通网络错误；404 mock 同时断言请求路径是 `/api/v1/torrents/{id}`，避免任意路径都回 404 的假通过）、缺详情 URL 时按名称+总大小检索并下载核对 info hash（命中才写回 URL，hash 不一致保持 `Verifying`；找回时详情接口明确 404 或 `state=deleted` 落 `gone_from_site`，不无限重试）、上传种只留 `announce` + `info`、`scan_dict_safe` 下标 bug；判重命中按标题 + 大小（同名不同大小不命中、缺大小按标题命中）、外部 id 从字段/URL 尾段取数字（完整 IMDb URL 不被 `https` 里的 `tt` 带偏）、临时种子文件名非法字符/120 字截断/Windows 保留名/结尾点/空标题兜底、临时目录 stem 清洗且同秒连续调用不撞目录。
- **标签判据**：每个复选框都有“自动勾/明确不勾”结论，未知标签阻断；多标签组只勾当前分类组；熊猫横竖屏不能只按 MediaInfo；HDR 否定声明和 `Bluray x265` 不能误判。
- **源种转载权限**：禁转/限转只认种子级标题、详情行、NexusPHP 标签行、pter 标签链接和简介行首；ptsbao/hdvideo 的站点通用提示不能误拦；真实 pter/monika 详情页有固定断言，门禁对禁转、限转、无标记三态都有覆盖。
- **站内判重换序**：同大小允许技术参数换序的词元容忍匹配，`S01E01-E41`/`S01-S13` 按季集形状卡死，不让不同集数范围误命中；GTK 7696 和同大小不同集数反例都有回归。
- **跨站工具签名清洗**：`CSAUTO`、`工具自动发布` 引用块按源站残留清掉；pthome 的 `By CSAUTO` 不再进入提交简介。
- **站点专属标题与禁发组**：大青虫电视剧补年份和 `S01E01-EN`，已有 `SxxExx` 不重复；`has_episode_marker` 认连写季集；`team_sel` 空/0 时有 Other 就回填；pthome 的 FGT/HDHome/Mp4Ba/RARBG 禁发词在预检和真发前拦截。
- **账号与做种证据**：NexusPHP `#userlink` / `#curuser` 识别；同伴表纯文本显示名能匹配；某一轮没看到自己不能把已确认的 `reseeded` / `assisted` 降级。
- **截图和豆影**：自动清单 `auto: true` 才允许覆盖；首图宽高支持 PNG/JPEG/GIF/WebP/AVIF/HEIC；手工超限默认报错，显式 `--shrink-oversize` 才改图；豆影接口 5xx/429 重试、403/404 不重试。
- **上传和挂回**：损坏索引在请求前阻断、同清单不同 pieces 不自动推送、上传最多一次 POST、302/303 与 307/308 分流、HTTP 200 未识别回包先站内核对、5xx 但正文仍是上传表单也按未确认（葡萄汁 200341 现场）、`existed` 和候选区区分。
- **候选区入口**：上传页（含表单外提示）明写“只进候选区/不支持直接发布”时，普通模式 `G1 发布入口` 直接 Block；`--candidate --yes` 只允许这种页面，普通上传页即使有 `waitcheck` 也会被 Block。候选模式支持两种入口：页面有 `waitcheck` 时勾选后提交（audiences 等），或站点单独的 `isoffer=1` 候选表单（北洋园 `upload.php?isoffer=1` → `takeupload.php?isoffer=1`，没有 `waitcheck`）直接提交原字段；候选页抓取和候选表单提交都有假服务端测试。候选回包跳 `details.php` 时按详情页标题 `@待审核` 或详情表 `rowhead` 的“候选种子”标记落 `candidate_pending`，不会误记成正式发布；北洋园候选提交后会把候选种子下回来挂进 qB 以满足“候选期间保持做种”，但状态仍是 `candidate_pending`。回包没有任何候选证据时落“结果未确认”的 `candidate_pending`，不会掉进正式发布分支。覆盖候选门禁放行、普通页拒绝、缺 `waitcheck` 拒绝、`isoffer=1` 候选表单、`waitcheck=0` 覆盖、候选跳转 `offers.php`、候选提示页、候选详情页、无候选证据、`CandidatePending` 回访保持与放行后收尾；简繁体/简繁混排和普通页面不受影响。**`bsend pull` 也读详情页审核标记**：候选/待审/拒绝不会被挂回结果里的 `Verifying` 覆盖，`seeded=false` 时保留原来的 `verifyHash`；`review_hold_and_seeding_outcomes_persist_distinct_cells` 和 `same_hash_pull_keeps_verify_hash_for_next_seed_check` 覆盖。
- **候选 CLI/GUI**：CLI 解析 `--candidate` 必须带 `--yes`、候选模式进入配置加载、`status` 输出候选待审分组、`audit` 输出候选待审并压掉旧的误判行；GUI 覆盖“候选待审”chip、结果文案矩阵、候选确认按钮文案和标签唯一性。2026-12-22 起 GUI 也支持候选提交：草稿页「候选审阅」复用 `review_reseed_with_options_candidate` 和 `review_gate_results_candidate`，只允许站点明写只能进候选区的页面通过；确认时按凭据里的 `candidate` 标记走 `run_reseed_reviewed_candidate`，只落候选待审、不挂 qB。候选凭据和正式凭据共用同一张草稿槽位、互相覆盖且只能消费一次；GUI 的新增覆盖是纯函数测试（按钮文案），真实窗口按钮仍靠手工验证。站点侧另有“候选标记只认详情页标题里的 `@待审核`、详情表 `rowhead` 里的‘候选种子’，或明写的‘种子状态为候选’”的反例测试，避免侧边栏/导航的泛字样把正式种误判成候选，也避免把已发布种子详情页里残留的“候选提示”历史评论当成当前候选；`bsend stats` 和 `bsend audit` 各有一条“旧 posted 行被后补 candidate_pending 压掉”的统计口径测试。
- **CLI 报表**：`sites` 的 JSON 字段、Markdown 表头/竖线转义、人读表头都有真实二进制断言；`stats` 用临时 `auto-audit.jsonl` 证明候选不进正式发种；`cookies` 覆盖已过期、鉴权字段、缺失站点和非法 `--from`；`report` 覆盖空索引提示、站点行和 JSON 落盘；`status --json` 在候选待审夹具上断言 camelCase 字段、snake_case 状态键、待跟进分类和空索引合法 JSON。这组测试不连 qB、不请求外网。
- **杏坛图床**：CSRF 标签大小写、登录页单双引号 action、`strategy_id` 的 hidden/select、禁用项、属性边界、回包相对地址/`key` 兜底/主机大小写、文件名与 MIME 兜底、简介字段优先级都有断言；`imagebed.rs` 行覆盖从 51.9% 升到 66.2%。
- **标签覆盖**：全部 `TagKey` 的 `rule_for` 映射和 `auto_reason` 文案、声明/题材/编码类 `Never` 分支、`normalize_label` 的零宽字符/全角加号/首行截断/站点附注、`is_tag_field` 和站点标签字段组都有直接断言；`tags.rs` 行覆盖从 55.5% 升到 76.1%。
- **只读预览**：页面带 `upload-preview.js` / `.upload-preview-trigger` 时，正式 POST 前调用 `upload_preview.php`；`ok=true` 下预览 `error` 或候选区提示在正式提交前拦，网络/非 JSON/HTTP 非 2xx/`ok=false` 只记警告。单测覆盖端点解析、候选区、error、普通警告；mock 站点测试断言候选/错误只 POST 预览端点、不碰 `takeupload.php`，预览服务自身失败时仍会提交正式种子。audiences 的 `[mediainfo]` 标签有单独回归。
- **夹具密钥守卫**：`fixture_secrets` 递归按字节扫描 `Tests/BoxSendTests/Fixtures/`，`passkey=` 只允许两个已知占位值；二进制 `.torrent` 也读，发现其他 32 位十六进制值就失败并报文件路径和字节位置，不打印真实值。2026-12-12 历史改写后新增，防止公开历史再次出现真实 passkey。
- **v2 file tree**：`bencode::file_list` / `total_length` 现在解析 v2-only 的 `file tree`，支持多文件、单文件空键和 hybrid 优先 v1 `files`；嵌套超过 64 层按损坏数据拒绝。`matcher` 的 v2 指纹测试证明没有 v1 pieces 时也能读出文件清单和总大小；v2-only 仍没有 `pieces`，分片比对返回 `None` 转人工，不能当相同。
- **hybrid `.pad` 重建**：`torrent_rewrite::rewrite_for_target_with_piece_rebuild` 遇到路径含 `.pad` 的清单项不再拒绝，而是按清单长度用全零字节参与 v1 分片计算（磁盘上不需要存在 `.pad` 文件）；`rebuild_hashes_pad_files_as_zeros` 断言跨文件边界的 pieces、`.pad` 归类和文件清单不变。
- **发布窗口**：`gates::publish_window_block_reason` 用固定 UTC+8 计算，覆盖 gtk、LongPT、樱花；`evaluate_publish_gates_at` 让单测喂固定时间，不再依赖跑测试当天是不是周末。周六 11:59 阻断、12:00 放行、周日 23:59 仍放行、周一 00:00 阻断都有用例。
- **自定义下拉**：`ui-dropdown` 的 hidden input + `data-value` 能解析并回填；解析范围只在上传表单块内，导航栏的筛选下拉不会被算成提交字段。
- **青蛙退审规则**：BDInfo 原盘的音频下拉按标题关键字选（`DTS-HD MA` → 10），标题认不出才回退 `Other`；`AVC` 不再被 `is_bluray_disk` 当成重编码排除，带 BDInfo 的 `Blu-ray AVC` 会勾「原生原盘」，Remux/x264/x265 仍排除；青蛙/novahd 的剧集标题补 `S01` 和年份，并按 `S01` 在年份前排序，满足站点“选了剧集类别标题必须含 S**E**”的检查。重交后详情页还留着旧退审横幅时，回访先剥掉“审核不通过，原因：”等固定前缀，再允许两边按前缀匹配，站点用 `<br>`/`<b>` 截断也能保持“等审核”，不会过了 24 小时又打回；太短的泛化文案不参与前缀匹配。三条规则各有独立回归测试。
- **gatecheck 共享门禁**：CLI 直接复用 `evaluate_publish_gates`，新增回归测试证明候选区页面在 `gatecheck` 结果里同样出现 `G1 发布入口`，不会再出现“演练看不到、真发才拦”。
- **肉丝 SPA 只读演练**：`formcheck` / `gatecheck` 通过 `drill_upload_form_with_config` / `prepare_upload_with_config` 给 `apiKeyStyle=peergo` 站点走只读接口准备路径；`cli_smoke` 用只接受 GET 且记录请求路径的本地桩同时跑两条命令，断言 `formcheck.json` 提交地址与字段数、`gatecheck --json` 的 `type=电影` 与演练简介，请求日志确认没有 POST 且覆盖会话、权限、分类与 facet 五个 GET 路径；另一条回归测试覆盖未配置、只配 `usesAPIKey`、配了其他 `apiKeyStyle` 三种情况，断言两条命令仍以 `[spa_api]` 阻断并提示“当前演练没有配置 apiKeyStyle=peergo”，且只请求两次 `GET /upload.php`，不碰任何 SPA 接口。
- **脚本卫生**：截图清单原子写、上传缓存按天清理且锁串行、仓库卫生测试直接查 Git 索引里的 100755 可执行位。

- **北洋园收尾**：`finalize_tjupt_fields` 的 MediaInfo 前置、旧块清理、副标题去重和数字片名都有回归；`tjupt_gate_sees_finalized_subtitle_and_mediainfo` 证明门禁看最终 `small_descr`/`descr`，不是源页旧值；`edit-seed.py` 的副标题去重、英文名推导、MediaInfo 嵌入和动态 `cname`/`ename`/`district`/`specificcat` 读取有 20 条纯函数测试，`chinese_name_from_subtitle` 也已同步“跳过 `--` 前缀和版本方括号”的规则。Rust `tjupt_finalize_matches_shared_python_fixture` 和 Python `MediaInfoEmbedTest.test_matches_rust_shared_fixture` 共读 `rust/crates/bsend/tests/fixtures/tjupt_finalize_cases.json`，锁定副标题保留全角分隔符、大小写图片标签和 MediaInfo 精确输出。**北洋园明确拒发页**：`<h2>错误！</h2>` 后写“系统检测到以下禁止发布的内容…规则编号：N”时由 `site_error_page_detail` 识别为 `站点拒绝：…`；`h2_error_page_is_site_rejection_not_unknown` 证明它不再落“未识别/未确认”，也不会进入 `posted_unresolved` 的站内核对路径。**候选链路三处回归**：`tjupt_keeps_mediainfo_block_even_when_form_has_technical_info` 证明上传页有 `technical_info` 独立栏时不会把简介里的 `[mediainfo]` 剪成只剩图片；`first_image_pos_is_absolute_when_multiple_images_exist` 证明多图时第二张图的相对偏移不会冒充第一张图位置；`category_rule_cname_skips_release_tag_bracket_for_series` 证明 `国产剧--伪装者[无台标完整版 全41集1080P]` 落 `cname=伪装者`，不把版本说明当片名。2026-12-09《伪装者》候选 [656010](https://www.tjupt.org/details.php?id=656010) 用这三条通过预检。

维护脚本的 201 条 Python 行为测试由 `scripts.yml` 先跑 `py_compile`、`ruff check scripts`，再跑 `unittest`。

**MSRV**：`rust/Cargo.toml` 声明 `rust-version = "1.88"`，CI 的 `MSRV 1.88` job 跑 `cargo check -p bsend -p bsend-cli`。本地已用 `cargo +1.88.0-x86_64-pc-windows-gnu check -p bsend -p bsend-cli` 验证通过；1.88 是当前依赖（`cookie_store`、`icu_*`、`time`）的真实下限，1.82/1.85 已证实不够。

## 5.1 Markdown 检查

2026-11-30 起，常驻文档接入 `markdownlint-cli 0.50.0`；CI 的 `scripts.yml`
新增 `markdown` job，检查 `AGENTS.md`、`CHANGELOG.md`、`README.md`、
`rust/**/*.md` 和 `doc/*.md`，当前零错误。

`rust.yml` 和 `scripts.yml` 都支持 `workflow_dispatch`；推送事件没有自动排上队时，可在 Actions 页面或 `gh workflow run <workflow>` 手动复跑当前 `master`，不必用空提交制造事件。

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

- `qbittorrent.rs`：全量列表已走 `all_torrents()` 分页，50,001 条假服务端用例覆盖；多条「校验中」格子的收尾由 `e2e_collect_verifying_checks_each_hash_tracker_status` 覆盖，3 条不同 hash 各自查 qB 并分别验证 `tracker 已回包 / 还没回包 / 报错` 的备注与请求次数。4 万条规模下不做全量 tracker 查询，只在收尾和做种核验时按 hash 查。
- `bsend-cli`：`cmd_status`、`cmd_report`、`cmd_audit`、`cmd_autopost`、`cmd_pull`、`cmd_inbox`、`cmd_followup` 的命令处理已拆到 `commands.rs`；CLI 单测 49 + `cli_smoke.rs` 21 条。集成冒烟覆盖版本号、缺配置、坏配置、`stats` 缺配置、`preflight` 缺配置五条退出路径，以及本地假上传页跑完整 `gatecheck --json`（真实配置加载、构造字段、落 `gatecheck.json`）、本地只读接口桩跑完整 `formcheck`/`gatecheck` 肉丝 SPA 演练、`audit` 候选统计输出、`sites` 的 JSON/Markdown/人读三种输出、`stats` 的候选排除、`cookies` 的过期/鉴权/缺失站点、`report` 的空索引提示和单条内容报表/JSON；真实站点网络命令仍缺。
- `bsend-gui`：状态文案、审核配色、配置路径、审阅凭据、确认动作与失效提示文案、错误提示判据与中断文案、结果映射、坏索引快照和 Cookie 文件保护已有 26 条纯状态/文件测试；真实窗口渲染与按钮可用性仍没有自动化。
- `kimi.rs`：`fetch_search_html` 已覆盖“整页列表被当结果页”“验证码页”“后台标签页”“导航超时但结果页已打开”四种回包；`cargo test -p bsend kimi` 9 条通过。仍缺 `prepare_search_page` 在空会话里新建标签页的真实浏览器回放，不能把假服务测试当成浏览器流程已全覆盖。
- `coverage_e2e.rs`：审核状态链路已覆盖上传被拦截、候选入口、回访的“未审 / 审核不通过 / 站上已找不到”，以及审核通过后下载站点种子并挂回 qB；仍缺的是其他业务分支，不是审核状态本身。
- `review.rs` 的发布后做种核验已有假站点端到端，覆盖同伴表、异站 tracker、暂停态、未回包、未见自己、URL 找回和严格确认；`Seeding` 人工 pull 留 hash、没有 URL 的格子也走找回，新增 `manual_pull_seeding_with_hash_is_recoverable_not_manual`，仍缺真实浏览器/站点兼容性验证。
- `scripts/`：已有 201 条行为测试（含锁、截图目标解析、图床上限和 dry-run 前置检查）；`prune-coverage-backups.py` 覆盖演练不删盘、`--apply` 只删超过保留份数的旧备份、`--older-than` 保留未到期备份、手工命名备份默认保护与 `--include-named`、默认保留 20 份、缺 `coverage.json` 的目录拒绝执行且不删文件、负数参数报错和人读/`--apply` 文案切换；`set-cell-status.py` 已覆盖未知状态/缺参数/未知内容键/未知站点格不写盘不备份、`--review-reason` 保留与清理、同秒备份不覆盖、另一个进程占着运行锁时 `--dry-run` 仍立即成功且不改锁文件，以及无临时文件残留；`set-cell-note.py` 已覆盖缺 note 不误改后续格、原格式与转义保留、同秒备份不覆盖和无临时文件残留；`coverage_lock.py` 覆盖替换失败保留原文件并清临时文件、备份重名追加序号、心跳与接管/释放共用边车锁串行化（边车忙时跳过本轮、不中断心跳）；`reclassify-old-drafts.py` 覆盖只改旧草稿项且备份回放一致；`migrate-coverage-status-names.py` 覆盖演练不写盘和 `--apply` 原子迁移保留备份；`site-post-stats.py` 覆盖成功结果过滤、`existed=1` 排除、两份日志去重、最后时间取大、UTC/带时区/无时区时间解析和坏日期不崩。`download-site-torrent.py` 覆盖参数数量、按 host 过滤坏 cookie、详情页缺下载链接、回包不是 torrent 不写盘、`&amp;` 链接还原、成功写盘和两次请求都带 cookie。`swap-descr-images.py` 覆盖 BBCode 大小写标签、顺序替换保留排版、HTML 优先且不改 BBCode、张数不匹配返回 2 不写盘和空链接过滤。`rehost-descr-images.py` 覆盖图片提取顺序/去重/过滤、pixhost 主机名判定、下载请求头与内容校验失败、成功替换并保留 CRLF、已是 pixhost 跳过、相似域名不误跳、残留非 pixhost 返回 1 和中途失败不写输出。`clean-live-descr.py` 覆盖源站引用块按域名删除且保留本站引用、图片 [url] 包裹仅同链接解包、技术参数三种块删除并保留截图段、cookie 子域匹配和站点 URL 解析；同时有跨平台导入回归测试，清掉 `LOCALAPPDATA`/`TEMP`/`TMP` 后仍能导入 `clean-live-descr.py`、`fetch-descr.py`、`fix-bbcode-descr.py`。`fix-bbcode-descr.py` 覆盖多重 `%22`/`%2522` 引号清理与 `]` 编码、CSS 颜色解析、HTML 转 BBCode 常见标签和 legend 跳过、HTML 判定、简介字段优先级和 takeedit 表单解析。`replay-reseed.py` 覆盖缺可执行文件/配置、子进程超时、非零退出、`--expect` 缺失、`--reject` 命中、默认过滤、`--show` 覆盖过滤和 `--full` 完整输出。`fetch-descr.py` 覆盖参数数量、未知站点、无 takeedit 表单不写盘、成功写字段和简介文件、cookie 按父域过滤并跳过坏行、Referer 请求头、缺简介字段时保留字段清单。`scan-site-messages.py` 覆盖站点筛选、Cookie 精确/父域匹配、消息链接提取与 20 条上限、行文本截断、登录跳转/标题判定、HTTP 非 200、网络异常和 JSON 落盘；解析已改用标准库 HTMLParser，不再依赖 BeautifulSoup；`scripts/requirements.txt` 只保留 `requests`。`browser-inbox-check.py` 覆盖浏览器守护调用参数与 HTTP 异常、页面结果解析与顶层 `value` 兜底、坏 JSON/网络异常截断、站点列表遍历、JSON 落盘和关闭会话失败不报错；`imgbox-upload.py` 覆盖会话 UA 与 CSRF 提取/缺失报错、图库 token 请求与响应校验、上传大小前置检查、多文件请求载荷与句柄关闭、无文件/HTTP 失败处理、缺文件返回 2、命令行 JSON/人读输出和上传异常返回 1；`rousi-upload-check.py` 覆盖接口 `items` 包装与裸列表兼容、只读预览不泄露 CSRF、缺权限/邮箱未验证/必填分类字段告警、缺 `csrf_token` 和未知分类报错。至此 `scripts/` 下维护脚本均有行为测试；其余脚本的参数组合、坏输入和原子写端到端覆盖仍不完整。

详细的历史用例和缺口记录在 `archive/TEST-REPORT-2026-11-27.md` 和 `archive/TEST-REPORT-2026-11-25.md`，只作当时基线。当前未完成项看 `ROADMAP.md`，不要再往本文件追加按日期的测试流水。
