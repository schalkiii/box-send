# Changelog

## [Unreleased]

### Fix — 候选被站点拒绝后回访正确落审核不通过（2026-12-23）

- 青蛙 Poirot 合集候选 1119（2026-12-20 提交）72 小时过期被站点拒绝：候选详情页状态栏红字「拒绝」，但 `candidate_offer_detail_status` 的状态白名单只有「待定/待审核/候选」，「拒绝」落回普通解析失败，格子无限停在 `candidate_pending`，回访每轮都报「打不开详情页，不算结论」。现在「拒绝」作为终态被识别，回访按 `published_review_rejected` 落格子；「通过」仍返回 None 留给正常详情页/下载链路（当前无现场，保守不接）。
- 新增回归测试 `candidate_offer_rejected_maps_to_review_rejected`（候选待审→审核不通过、已是不通过则 Keep）与 `candidate_offer_detail_page_status_is_recognized` 的拒绝分支；核心库 949→950、全量 1112→1113。

## [Unreleased]

### Fix — throttle 跨实例限流地板测试不再对墙钟流逝敏感（2026-12-23）

- `state_file_carries_last_request_and_rate_limit_between_instances` 原先断言第二个实例读回的等待落在 `[59s, 60s]`，隐含「两个实例之间墙钟流逝不超过 1 秒」的假设；本机在 cargo 编译负载 + USB 盘 I/O 饱和下实测流逝 ~2.15 秒，等待被算成 57.85s 而误报失败。现在测试记录起点时刻，下界按真实流逝时间收缩（保留 200ms 容差），上界仍锁 60s：测试意图（限流地板跨实例延续、不当首访放行）不变，对慢机器不再脆弱。
- 该失败是本机重门禁（全量 `cargo test --workspace`）中唯一非确定性用例，修掉后门禁可恢复全绿基线。

### Docs — 记录本机 cargo fork 构建链与慢构建归因（2026-12-23）

- 本机 `cargo` 已于 12-23 03:01 被 huacnlee/cargo fork 替换（原版留作 `cargo.rustup.exe`）：有意忽略所有 target-dir 配置（`--target-dir`/`CARGO_TARGET_DIR`/`build.target-dir`），项目中间产物放 `~/.cargo/targets/<项目>-<hash>/`、依赖共享复用并自动 GC、二进制仍落 `./target`。`doc/OPERATIONS.md` 新增 1.0 节「构建链」记录行为、实测耗时（单测目标重编 ~14 分钟、全量 test ~36 分钟，瓶颈是缓存所在的 Z 盘 USB 小文件 I/O，非测试执行）、GC 配置与回退官方版的方法；`AGENTS.md` 构建目录条目同步补充，并标注 12-22 的「GUI 编译停滞 D 盘临时通道」对 fork 无效，防止按旧模式误诊。

## [Unreleased]

### Fix — qB 单条查询失败不再误记「种子已不在下载器」（2026-12-23）

- `QBittorrent::torrent_info` 旧版把请求失败（超时/连接重置/HTTP 错误）用 `.ok()?` 静默折成 `None`；2026-12-21 23:08 计划回访撞上 qB 忙碌期，21 条正在做种（progress=100%）的 sbpt/longpt/yinghua/qingwa 格子被误记「下载器里已找不到这条挂回种子」。现在 `torrent_info` 走 `get_json` 失败必返 `Err`，回访层按「查下载器进度失败」记 errors、格子不动；`None` 只留给 HTTP 200 且列表确实没有这条。
- 同步收紧 `torrent_meta` / `torrent_progress` / `torrent_content_path` 的失败语义：`torrent_content_path` 从 `Option` 改 `Result<Option>`，调用方不再把「查不到」与「查询失败」混写；`verify` 回查失败仅影响提示，不影响 add 结论。
- 新增回归测试 `torrent_progress_fails_closed_on_qb_trouble`（HTTP 500 必须 Err、200 且列表含该 hash 才 Some、200 但列表无该 hash 才 None）；核心库 948→949、全量 1111→1112。
- 运行态修复：21 个被误记的格子 note 已改为「查询曾失败被误记缺失；已核实种子在 qB 做种」，保留 verifyHash 供下轮回访正常核验；qB 里 6 条外接盘掉线残留的 `error` 态种子已通过 start 端点恢复做种（`doctor` 的 `torrentErrors` 归零）。

版本以 git tag 为准（Rust workspace 当前 `0.2.2`）。这里只记**用户可见和行为变化**；逐条排查过程、当时测试条数和旧站点结论在 `doc/archive/CHANGELOG-DETAIL-2026-12-04.md`，现役规则看 `doc/ARCHITECTURE.md`、`doc/OPERATIONS.md`、`doc/SITES.md`。

## [Unreleased]

### Fix — 覆盖备份体检只统计自动命名备份（2026-12-23）

- 体检原先把手工命名的 `coverage.json.bak-*`（如 `-reattach`、`-before-rousi-whitelist`）也计入份数和体积，但清理脚本默认不删这些，导致按提示清完自动备份后体检提示会一直挂着。现在 `doctor::backup_summary` 只认时间戳自动命名（`coverage.json.bak-YYYYmmdd-HHMMSS[-序号]`，与 `scripts/prune-coverage-backups.py` 同一口径），手工命名备份不计入。
- 单测改为只统计自动命名备份，并新增命名判定用例（带序号、手工标签、位数不对、非数字后缀等）；真实数据目录 `doctor --json` 实测 `coverageBackupCount=131`、`coverageBackupBytes=3008121449`（2.8 GB，原口径为 152 份/3480383909 字节）；核心库 947→948 条、全量 1110→1111 条。按提示清理后剩 20 份自动备份，低于 30 份门槛，提示自动消失。

### Fix — 肉丝发后自检把 404 与读取失败分开（2026-12-23）

- `reseed/spa.rs::verify_posted_state` 原先走 `torrent_state()`，详情接口回 404 时只写“肉丝接口状态读不到：接口请求失败（HTTP 404）”，和超时、断连混在一起；现在改走 `torrent_info()`（与审核回访同一条路径），404 单独写“肉丝接口上找不到这条种子（详情接口 HTTP 404）：发布可能还没生效或已被删除，稍后回访再核对”，200 仍写接口状态。`PeergoClient::torrent_state()` 没有调用方后已删除。
- 新增 mock 服务端单测 `posted_state_note_reports_404_as_missing_and_reads_state`：断言 404 与 200（`state=approved`）两种回包、详情页缺 id 时不查接口；Rust 核心库 946→947 条、全量 1109→1110 条。

### Feature — 体检统计覆盖备份并给清理提示（2026-12-23）

- `bsend doctor` 新增覆盖备份体检：`doctor::backup_summary` 扫描数据目录里的 `coverage.json.bak-*` 普通文件，统计份数和体积；`doctor::backup_advice` 在达到 30 份或 512 MB 时给出清理提示（先跑 `scripts\prune-coverage-backups.py --keep 20 --older-than 7` 演练，再加 `--apply`），没到门槛时不输出、`advice` 为 `null`。JSON 新增 `coverageBackupCount`、`coverageBackupBytes`、`coverageBackupAdvice`；终端在计划任务段后多打一行提示。
- 真实数据目录实测：`coverageBackupCount=152`、`coverageBackupBytes=3480383909`，提示写出“152 份、3.2 GB”；新增 2 条核心库单测（只统计 `coverage.json.bak-*` 普通文件、目录缺失返回 `None`、份数/体积两个门槛），Rust 核心库 944→946 条、全量 1107→1109 条。

### Feature — 覆盖备份清理脚本（2026-12-23）

- 新增 `scripts/prune-coverage-backups.py`：`coverage.json` 每次改写前都会另存一份 `coverage.json.bak-*`，只增不减，本机数据目录已堆到 152 份、3.2 GB。脚本默认只演练，按「无条件保留最新 N 份（默认 20）+ 可选 `--older-than` 天」列出将删的备份，`--apply` 才真正删除；只让时间戳自动命名的备份（`coverage.json.bak-YYYYmmdd-HHMMSS[-n]`）参与清理，手工命名备份默认保护（`--include-named` 才一并处理）；目录里没有 `coverage.json` 时直接拒绝，避免指错目录；只删普通文件，不碰 `coverage.json` 本身；`--json` 给脚本消费。
- 实测演练本机数据目录：152 份备份共 3.2 GB（自动命名 131、手工命名 21），`--keep 20 --older-than 7` 预计删除 111 份、释放 2.4 GB（未执行 `--apply`）。
- 新增 `scripts/tests/test_prune_coverage_backups.py` 9 条测试：演练不删盘、`--apply` 只删超过保留份数的旧备份、`--older-than` 保留未到期备份、手工命名保护与 `--include-named`、默认保留 20 份、缺 `coverage.json` 的目录拒绝且不删文件、负数参数报错、人读/`--apply` 文案切换；Python 维护脚本测试 192→201 条。

### Docs — 校正 ROADMAP 基线日期与计数（2026-12-23）

- 顶部基线日期改为 2026-12-23；「等本机重编 release」更新为已重编并备份旧版的记录；GUI 纯测试数 23→26。

### Fix — 肉丝审核回访 404 归为「站上已找不到」（2026-12-23）

- `reseed/spa.rs` 的 `review_mark` 原来用 `torrent_state()` 读状态，详情接口回 404 时会落进普通接口错误，回访日志写成「打不开或解析失败」、格子停在原状态（2026-12-23 05:08 回访日志里 rousi 10674 即此现场）。现在改走 `torrent_info()`：404 → `NoSuchTorrent` → 回访记为 `gone_from_site`，日志写「站上已找不到」。
- 新增 mock 服务端回归 `review_404_maps_to_no_such_torrent`（断言请求只到 `/api/v1/session` 与 `/api/v1/torrents/<id>`）；Rust 核心库 943→944 条、全量 1106→1107 条。

### Test — 回访脚本清理逻辑补自动化回归（2026-12-23）

- 新增 `scripts/tests/test_followup_script_cleanup.py`：断言清理块位于「开始回访」之前且包含 1 天前 `.tmp` / 30 天前 `.log` 两个筛选条件；有 `pwsh` 或 `powershell` 时把脚本里的真实清理片段写进临时目录执行，验证只删 2 天前 `.tmp` 与 40 天前 `.log`、保留当天 `.tmp` 与近期 `.log`（无解释器时跳过）。Python 维护脚本测试 190→192 条。

### Fix — 回访脚本启动前清理遗留临时输出（2026-12-23）

- `scripts/bsend-followup.ps1` 原来的日志清理只删 30 天前的 `followup-*.log`，且放在脚本末尾；被外部终止的回访走不到末尾清理，重定向输出 `followup-*.out.tmp` / `.err.tmp` 永久留下（本机日志目录现存 12-03、12-17、12-18、12-21 共 8 个）。
- 清理块前移到启动前：1 天前的 `followup-*.tmp` 与 30 天前的 `followup-*.log` 一并删掉，当天文件不受影响；UTF-8 解析零错误，临时目录演练确认只命中过期 tmp 与 40 天前日志。Rust 1106 / Python 190 基线不变。

### Test — Rust 锁陈旧判定补边界回归（2026-12-23）

- `lock.rs` 新增 `stale_check_ignores_self_pid_and_missing_pid`：锁文件写的是自己进程 PID、`pid=0`、非法 PID 或缺 PID 行时都不判陈旧，不能按存活线索提前接管（与 Python `coverage_lock.py` 的测试口径一致）。
- Rust 核心库 942→943 条、全量 1105→1106 条。

### Chore — 文档记录本机 GUI 编译停滞的临时通道（2026-12-23）

- `AGENTS.md` 构建目录条目补充：Z 盘上 `bsend-gui` 编译停滞（无 rustc 子进程、CPU 停滞）的判据，以及改用 `CARGO_TARGET_DIR=D:/rust_target_gui_check`（含 clippy/全量测试用法）并在跑完后 `cargo clean` 清理的做法；不改仓库 `.cargo/config.toml`。

### Fix — GUI 凭据失效提示区分候选与正式流程（2026-12-23）

- 点「确认候选」但审阅凭据已失效、已消费或被正式审阅覆盖时，`start_reseed` 此前固定写「无法确认转种：…」；现在按当前凭据的候选标记给出「无法确认候选：…」。
- 确认动作文案抽成 `confirm_action_label`，`confirm_button_label` 复用同一来源；新增 1 条纯函数测试，GUI 测试 25→26 条、Rust 全量 1104→1105 条。

### Fix — GUI 候选失败错误提示与中断文案对齐（2026-12-22）

- 草稿页、总览页、自动发种页顶部此前只认「失败」开头或含「中断」的日志行，而实际失败日志写「转种失败：…」「候选提交失败：…」「快照刷新失败：…」等，并不都以「失败」开头，导致失败时红色提示条不显示；现在三个视图共用 `error_hint_from_log`，按「含失败或中断」统一判定，普通审阅/提交日志仍不误报。
- 候选流程中断不再写成「转种流程中断」，按模式区分「候选提交流程中断」与「转种流程中断」；新增 2 条纯函数测试，GUI 测试 23→25 条、Rust 全量 1102→1104 条。

### Fix — Python 维护锁按 PID 存活判定陈旧锁（2026-12-22）

- `scripts/coverage_lock.py` 的 `_is_stale` 原先只看锁文件是否超过 2 小时未更新；Rust `lock.rs::is_stale_with_liveness` 还会在锁未超时但记录的 PID 已不存在时提前接管。现在两侧对齐：Windows 用 `tasklist`、Linux 查 `/proc/<pid>`，探测失败或 PID 仍存活时保守等待满 2 小时（避免 PID 复用误抢活锁）。
- 新增 3 条回归测试覆盖「死 PID 提前接管」「活 PID 不抢」「各平台探测失败关闭」，并把 `test_takeover_rechecks_and_keeps_fresh_lock` 的新持有者夹具改为当前进程 PID（与 Rust 对应测试一致）；Python 维护脚本测试从 187 条增至 190 条。

### Fix — 体检不把撞锁跳过轮与后续结束行错配（2026-12-22）

- `doctor.rs` 的 `parse_followup_runs` 遇到「回访跳过」时清空待配对开始行：撞锁跳过轮本来不写「回访结束」，此前若日志里随后出现孤立的结束行，会被错配成一次真实回访结果。新增单测覆盖；同步校正测试基线文档（上一轮新增 `doctor` 单测后基线仍写 1100/940，现与实测 1102/942 对齐）。

### Fix — Python 维护脚本心跳与锁接管/释放串行化（2026-12-22）

- `scripts/coverage_lock.py` 的心跳刷新原来只做「复核 token → `os.utime`」，与接管/释放用的 `.takeover` 边车锁不在同一临界区；旧持有者可能在复核通过后、刷新前被接管，随后把新持有者的锁续命。现在心跳也在边车锁内复核 token 并刷新时间（与 Rust `lock.rs` 的 `touch_owned` 对齐），边车被占用时跳过本轮、不中断心跳，接管与释放仍失败关闭。
- 新增两条回归测试覆盖「心跳复核期间接管被边车挡住」和「边车忙时跳过本轮、释放后恢复刷新」，Python 维护脚本测试从 185 条增至 187 条；`ruff check scripts` 通过。

### Fix — 后台回访撞运行锁不再记失败（2026-12-22）

- `scripts/bsend-followup.ps1` 识别 bsend 的“已有长任务在跑”错误：写“回访跳过：另一个长任务正在占用运行锁，本轮不记失败”并 `exit=0`，不写“回访结束 exit=”行，`doctor` 继续看上一次真正跑完的回访。背景是 2026-12-22 11:08 计划任务 `BoxSend Followup` 撞上另一个长任务占锁，被记成 `exit=1`，体检和计划任务状态都误报失败。
- `scripts/set-cell-status.py --dry-run` 改为不拿运行锁：先校验参数和状态，只有真实写入时才拿 `bsend-state.lock` 再读 `coverage.json`。此前预演也会无条件抢锁，另一个长任务正在跑时会白等 20 秒后报“已有长任务在跑”，和“预演不碰盘”不符。新增回归测试确认锁文件被别的进程占着时预演仍立即成功且不改锁文件；Python 维护脚本测试从 184 条增至 185 条。

### Performance — coverage.json 落盘改紧凑 JSON（2026-12-22）

- `ContentIndex::save` 从带缩进的 `serde_json::to_string_pretty` 改为紧凑 `serde_json::to_vec`；仍是明文 JSON、字段名不变，Rust 与 Python 脚本照常用 `json.loads` 读。原有 `persistence_roundtrip` 单测补断言落盘文本不含换行缩进。
- 用真实索引跑 `coverage-bench`：`src_bytes=23689140 out_bytes=15447848 contents=4131 members=43288 load_ms=94 save_ms=49 merge_ms=117 idle_changed=false`，文件缩小约 8.24 MB（34.8%），整份写盘量同步下降；12-09 同基准记录的保存 125 ms 因机器状态不同只作量级参考。尚未改动的部分是 `coverage.json` 仍然整份读写。
- `scripts/coverage_lock.py` 新增 `compact_json_text`，`set-cell-status.py`、`migrate-coverage-status-names.py`、`reclassify-old-drafts.py` 三个整份写回脚本统一改用它，避免手工改一格又把刚压小的 `coverage.json` 写回带缩进的大文件；对应脚本测试补紧凑格式断言，Python 维护脚本测试 184 条通过。

### Feature — GUI 草稿页支持候选审阅与确认候选（2026-12-22）

- 转种草稿卡片新增「候选审阅」按钮：候选审阅复用候选模式字段构造（`review_reseed_with_options_candidate`）和候选门禁（`review_gate_results_candidate`），只有站点页面明写只能进候选区的页面才能审阅通过；普通上传页点它会直接被门禁拦下，不会把正式页面降级成候选。
- 审阅凭据记录来源模式。候选审阅通过后主按钮显示「确认候选」，确认时复用同一份字段走新增的 `run_reseed_reviewed_candidate`，只提交候选并落 `candidate_pending`，不下载种子、不挂 qB、不冒充正式发布；正式审阅仍显示「确认转种」并走 `run_reseed_reviewed`。两种审阅共用同一张草稿的凭据槽位，互相覆盖，且都只能确认一次。
- 说明页和草稿页提示同步补充候选流程；新增 GUI 单测 `confirm_button_label_distinguishes_candidate_from_formal`。

### Fix — 青蛙候选详情页回访保持候选待审、LongPT 52521 确认做种（2026-12-22）

- 青蛙候选 [1119](https://qingwapt.com/offers.php?id=1119&off_details=1) 的候选详情页在通过前没有下载链接，回访原先报“详情页解析不出标题/下载链接”。`sites/nexusphp.rs` 新增 `candidate_offer_detail_status`，只认带 `off_details=1`、标题含“候选详情”、状态栏为“待定/待审核/候选”的页面；`fetch_torrent_page_marked` 解析失败时先返回新的 `CandidateOfferPage` 错误，`review.rs` 的 `seen_from_error` 将其映射为 `Seen::Candidate`，覆盖记录保持 `candidate_pending`，不再当成解析失败。新增两个单测；用真实页面跑 `followup --dry-run --sites qingwa --limit 10 --seeding-limit 0 --json` 得到 `checked=1`、`errors=0`、`still_pending=1`，明细为“候选详情页：状态为「待定」”。
- LongPT [52521](https://longpt.org/details.php?id=52521)《土拨鼠之日》在 2026-12-22 05:28 后台回访中确认：qB 校验 100%、tracker 已回包（做种 1 / 下载 1）、站点同伴表看到当前账号在做种；覆盖记录从 `published_checking_seed` 更新为 `reseeded`。
- 回访发送 cookie 时不再按过期时间丢弃非空值（空值仍只在无过期时间时携带）：ptlgs 的 `c_secure_*` 过期时间已过但服务器仍认可，旧逻辑把 8 条待审详情页误判成登录墙。`config.rs` 的 `cookie_header_for` 去掉过期过滤并扩展示例测试；用新 release 演练 `followup --dry-run --sites ptlgs --limit 10 --seeding-limit 0 --json` 得到 `checked=8`、`errors=0`、`still_pending=8`（全部“未审”）。xingyunge 的保存 cookie 发给服务器后仍跳登录页，需要重新登录该站；不是过期过滤问题。

### Feature/Fix — 大合集自动升 16 MiB 分片实测通过、同 hash 待确认落账修正（2026-12-20）

- 大合集分片：`torrent_rewrite.rs` 新增 `rebuild_piece_size_for_piece_limit`，按站点每片上限从默认分片档位翻倍直到不超上限；`reseed.rs` 在 `piece_limit_for_site` 命中时按实际档位重建并记录 MiB。樱花 24,576 片上限下 274.06 GiB 波洛合集由 8 MiB（35,080 片）自动改 16 MiB（17,540 片），窗口内真发 [129113](https://pt.yinghuapt.top/details.php?id=129113) 一次通过，站点目标种实测 `piece length=16,777,216`，已挂回 qB 校验 100%，覆盖 `published_checking_seed` 等回访确认做种。新增单测 `piece_size_bumps_when_preferred_over_piece_limit`。
- 同 hash 挂回：`reseed.rs` 新增 `same_hash_target_state` 区分“只挂别站/未校验完”“只挂目标站但 tracker 未回包”“tracker 已确认做种”。只挂目标站、校验 100% 但 tracker 未回包时不再记成 `same_hash_skip`，改为 `Verifying`（`published_checking_seed`）并保留 `verifyHash`，审计记 `existed_pending`；haoxue 23943 重新 `pull` 已从误写的同 hash 跳过恢复为做种待确认。新增 e2e 用例 `e2e_same_hash_target_only_unconfirmed_marks_verifying`。
- 体检口径：`doctor_review_without_seed` 只把未挂回 qB 的待审正式种子算缺口，候选（如青蛙 offers）提交时本来就不上传种子，不再被报成漏挂；`doctor_review_needs_human` 识别备注“人工已确认不重发”，11 个历史 `gone_from_site` 人工项关闭后 `reviewNeedsHuman=0`；2026-12-20 18:50 用新 release 复核 `pendingTotal=117`、`reviewWaiting=101`、`reviewWithoutSeed=0`、`reviewNeedsHuman=0`，qB 40,415 条种子。
- 文档：记录用户决定——GitHub 公开历史旧对象不清理、haidan/hdsky/pter 三个站 passkey 不换，按已接受风险保留，不再当作待办。

### Feature/Fix — 青蛙候选提交补链接回查、LongPT 蓝光重编码媒介规则（2026-12-20）

- 青蛙 `offers.php` 候选提交已实测创建 Poirot 候选 [1119](https://qingwapt.com/offers.php?id=1119&off_details=1)（状态 `[待定]`、0 票、覆盖 `candidate_pending`，未挂 qB）；提交只交标题、海报、简介，不上传 `.torrent`。
- `reseed/upload.rs` 的 `submit_offers_form` 在回包 200 且没有明确错误、但没命中候选页标记时，改为只读回查 `offers.php` 列表，按 `off_details=1` 链接的标题精确匹配并回填候选详情地址；找不到仍落未确认，避免重复提交。新增对应单测。
- LongPT `fill_longpt_quality_fields` 补规则：标题为 HDTV，或标题含 `Blu-ray/BluRay` 且含 `AVC/HEVC/x264/x265/H.264/H.265`、同时不含 Remux/DIY/原盘时，`medium_sel[4]` 自动选 Encode；`DIY@Audies` 等蓝光 DIY 仍保持 Blu-ray。新增单测。已发种子 [52449](https://longpt.org/details.php?id=52449) 被站内自动审核以“标题检测媒介为 Encode、选择媒介为 Blu-ray”退审，已用 `scripts/edit-seed.py` 把媒介改成 Encode 并保存；下午回访确认审核已结束，站点同伴表暂未看到当前账号，覆盖 `published_checking_seed`。
- LongPT 发布前检查继续拦截首图不是竖版/方图海报的草稿（《伪装者》横版截图被拦），并要求人工核对账号权限和临时公告；本窗口内新发《Murder by Death》[52476](https://longpt.org/details.php?id=52476) 和原有 [52451](https://longpt.org/details.php?id=52451)《女权之声》。下午 `followup --sites longpt` 确认三条审核都已结束：52451 同伴表看到当前账号，升 `reseeded`；52449、52476 分别因同伴表暂未看到/ tracker 未回包保持 `published_checking_seed`。

### Fix — 北洋园编辑页回填剧集分类并补齐 656010 海报（2026-12-20）

- `scripts/edit-seed.py` 的 `fetch_category_fields` 读取编辑页动态字段时新增 `specificcat`，避免保存剧集种子时把“剧集类型”清空、主标题丢掉 `[大陆]` 前缀；`scripts/tests/test_edit_seed.py` 新增 `CategoryFieldsTest.test_reads_specificcat_for_tv_series`（20 条纯函数测试），Python 维护脚本测试从 183 条增至 184 条。
- 北洋园 [656010](https://www.tjupt.org/details.php?id=656010) 按管理组 2026-12-17 评论“缺少海报”处理：豆瓣 `25994712` 竖版海报上传 pixhost 后放到简介第一张图，简介图片 3 张增至 4 张；并补回首次保存被清掉的 `specificcat=大陆`，主标题恢复 `[大陆][伪装者][The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING]`，详情页仍为 `@待审核`。

### Code quality — 肉丝上传接口只读检查统一 `api_items` 解析（2026-12-18）

- `scripts/rousi-upload-check.py` 新增 `api_items`，`capabilities`、`categories`、`facets` 三处回包都统一兼容 `{"items": [...]}` 与裸列表，和 Rust `sites/peergo.rs` 的 `items()` 行为一致；原先缺权限分支的裸列表回包会抛 `AttributeError`。

### Fix — 肉丝上传接口只读检查脚本正确读取 items 包装并补规划测试（2026-12-18）

- `scripts/rousi-upload-check.py` 的 `build_plan` 原来把 `/api/v1/categories` 和分类 `facets` 回包当成裸列表遍历；接口实际返回 `{"items": [...]}`，会导致分类集合为空、直接报“分类不在肉丝分类里”。现在与 Rust 的 PeerGo 客户端一致，先取 `items`，兼容旧的裸列表回包。
- `scripts/tests/test_rousi_upload_check.py` 新增 `BuildPlanTests`：用本地假 Session 验证正常预览只发 GET、`post=false`、输出不含 CSRF 令牌且载荷带上 `facet_selections`；缺 `torrent.submit` 权限、邮箱未验证、必填分类字段未选都会告警；缺 `csrf_token` 和未知分类直接报错。Python 维护脚本测试从 180 条增至 183 条。

### Fix — 未配置 peergo 的肉丝 SPA 演练明确提示并补请求边界测试（2026-12-18）

- `gate_error_message` 对肉丝 SPA 的阻塞提示改为“当前演练没有配置 apiKeyStyle=peergo”，不再把传了配置但 `apiKeyStyle` 不是 `peergo` 的情况说成没带配置。
- `cli_smoke` 的本地接口桩改为记录每次请求的方法和路径；现有带配置演练用例新增断言：没有任何 POST，且请求覆盖 `/api/v1/session`、`/api/v1/me/capabilities`、`/api/v1/categories`、`/api/v1/categories/movies/facets` 与 `/upload.php`。
- 新增 `rousi_spa_without_peergo_stays_blocked_without_api_requests`：分别覆盖未配置 `overrides`、只配 `usesAPIKey`、配了其他 `apiKeyStyle`，断言 `formcheck` / `gatecheck` 仍返回 `[spa_api]` 阻塞，且每个命令只各发一次 `GET /upload.php`，不请求任何 SPA 接口。

### Feature — formcheck/gatecheck 对肉丝 SPA 走带配置的只读演练（2026-12-18）

- `bsend formcheck` 与 `bsend gatecheck` 改用带配置的演练入口：`apiKeyStyle=peergo` 的站点（如肉丝）先读 SPA 会话、`torrent.submit` 权限、分类与 facet，再构造字段并跑门禁；只 GET 只读接口，绝不提交种子。其他静态表单站行为不变。
- 新增 `reseed::drill_upload_form_with_config` 并公开 `reseed::prepare_upload_with_config` 供 CLI 调用；原来不带配置的 `drill_upload_form` / `drill_upload_form_with_rules` 保持兼容。
- 新增 `cli_smoke` 端到端测试 `formcheck_and_gatecheck_drill_rousi_spa_with_config`：本地接口桩只接受 GET，校验 `formcheck.json` 的接口提交地址与字段数、`gatecheck --json` 的 `type=电影` 和演练简介，并断言 `[spa_api]` 与“只读演练没有带配置”不再出现。Rust 全量测试 1080 条通过。

### Fix — 肉丝 SPA 只读演练提示不再误称转种流水线未接（2026-12-18）

- `gate_error_message` 对肉丝 `SpaApi` 的提示改为说明只读演练未带配置所以拿不到静态表单，实际转种和 `preflight` 在配置 `apiKeyStyle=peergo` 后走 JSON 接口；单独入口 `bsend upload-api --site rousi ...` 仍可用。
- 更新回归测试，断言不再出现“转种流水线还没有接”，并保留“不会声称自动发种已完成”的保护。

### Feature — `bsend status --json` 输出机器可读的索引现状（2026-12-18）

- `bsend status` 新增 `--json`，输出 camelCase JSON：`indexPath`、`contents`、`memberTorrents`、`goneContents`、`resolvedSources`、`byStatus`、`followUpTotal`、`followUp`、`postedUnresolved`、`postedUnresolvedItems`、`pendingByStatus`、`whitelistWithoutDrafts`、`draftCountsBySite`、`enabledDrafts`、`disabledDrafts`、`reseedDraftItems`、`totals`、`sites`、`waitSource`。
- 覆盖状态键沿用索引里的 snake_case 名称（如 `published_awaiting_review`、`published_checking_seed`）；待跟进固定包含 `pending_offers`、`candidate_pending`、`published_awaiting_review`、`published_review_rejected`、`gone_from_site` 五类数组，空分类也保留空数组，方便脚本直接取值。
- 原有的人读输出保持不变；空索引时 `--json` 仍输出合法 JSON，不提前退出。新增 CLI 解析、状态键与待跟进分类单测，以及带候选待审夹具的 `status --json` 端到端测试；Rust 全量测试 1079 条通过。

### Fix — hybrid 种子的 `.pad` 对齐文件支持重建分片（2026-12-17）

- `torrent_rewrite::rewrite_for_target_with_piece_rebuild` 不再拒绝路径含 `.pad` 的文件清单项；`.pad` 不要求磁盘上真实存在，按清单长度用全零字节参与 v1 分片计算。
- 新增 `rebuild_hashes_pad_files_as_zeros` 单测，覆盖 `.pad` 归类、跨文件边界 pieces 和源文件清单不变；Rust 全量测试 1076 条通过。

### Fix — 北洋园收尾的 Rust/Python 两套实现对齐并共用样例（2026-12-17）

- `scripts/edit-seed.py` 的 `subtitle_without_main_names` 和 `embed_mediainfo` 改为与 Rust `finalize_tjupt_fields` 同一套输出：保留原分隔符（包括全角 `｜`），旧 MediaInfo 块按同样规则删除，图片标记不区分大小写，MediaInfo 输出精确一致。
- 新增共享样例 `rust/crates/bsend/tests/fixtures/tjupt_finalize_cases.json`，Rust 和 Python 测试读取同一份文件，防止北洋园副标题去重和 MediaInfo 位置规则再次漂移；Rust 全量测试 1075 条、Python 180 条通过。

### Fix — 维护脚本在 Linux CI 缺少 Windows 环境变量时也能导入（2026-12-17）

- `scripts/clean-live-descr.py`、`scripts/fetch-descr.py`、`scripts/fix-bbcode-descr.py` 在模块导入阶段直接读取 `LOCALAPPDATA` 或 `TEMP`，Linux CI 的 Python 测试因此报 `KeyError`；现在缺少这些变量时回退到用户目录或系统临时目录，Windows 下路径保持原样。`clean-live-descr.py` 的输出目录改用已解析的 `BASE / "evidence"`。
- 新增 1 条回归测试，在清掉 `LOCALAPPDATA`、`TEMP`、`TMP` 的子进程里导入这三个脚本；Python 全量测试 179 条通过。

### Fix — 站点发种统计脚本兼容新版 Ruff 的时间解析检查（2026-12-17）

- `scripts/site-post-stats.py` 的 `unix_seconds` 仍把末尾 `Z` 规范成 `+00:00` 后再解析，避免丢失 Python 3.10 兼容性；改成显式判断后缀后，本机 Ruff 0.17.7 的 `FURB162` 不再报错，现有 UTC/带时区/无时区解析测试继续通过。

### Chore — 清理维护脚本不再使用的 BeautifulSoup 依赖（2026-12-17）

- `scripts/scan-site-messages.py` 改用标准库 HTMLParser 后，`scripts/requirements.txt` 里不再需要 `beautifulsoup4`；依赖清单和 `doc/OPERATIONS.md` 同步只保留 `requests`。

### Test — 补 imgbox 上传脚本行为测试（2026-12-17）

- 新增 5 条行为测试覆盖 `scripts/imgbox-upload.py`：会话请求头和 CSRF 提取、图库 token 请求与响应校验、上传大小前置检查、多文件请求字段和句柄关闭、无文件/HTTP 失败处理、缺文件返回 2、命令行 JSON/人读输出和上传异常返回 1。
- 至此 `scripts/` 下维护脚本均有行为测试；Python 全量测试 178 条通过。

### Test — 补浏览器收件箱检查脚本行为测试（2026-12-17）

- `scripts/browser-inbox-check.py` 的主流程收进 `main()`，站点列表提为 `SITES` 常量，行为保持不变；直接运行时仍扫描原 12 个站并写 `BoxSend/evidence/browser-inbox-YYYYMMDD.json`。
- 新增 3 条行为测试覆盖守护调用 JSON 载荷与 HTTP 异常、页面结果解析和顶层 `value` 兜底、坏 JSON/网络异常截断、站点遍历、JSON 落盘和关闭会话失败兜底；Python 全量测试 173 条通过。

### Fix — 站内消息扫描脚本移除未安装的 BeautifulSoup 并补行为测试（2026-12-17）

- `scripts/scan-site-messages.py` 原来依赖本机 Python 没装的 `bs4`，直接运行会 `ModuleNotFoundError`；现在用标准库 `HTMLParser` 提取标题、消息链接和所在行文本，保留 `viewmessage` 链接最多 20 条、行文本截断 280 字、Cookie 精确/父域匹配和登录判定。
- 新增 1 条端到端行为测试覆盖站点白名单筛选、Cookie 精确/父域匹配、消息链接提取与截断、登录跳转/标题判定、HTTP 500、网络异常和 JSON 落盘；Python 全量测试 170 条通过。

### Fix — 肉丝移入自动发种白名单，北洋园客户端结论纠正（2026-12-17）

- 用户确认把肉丝（rousi）移入自动发种白名单：本机 `boxsend.json` 已将 `rousi` 从 `assist.reseedPausedSites` 移出并加入 `assist.autoReseedSites`（自动白名单 45 个、转种暂停 34 个）；JSON 解析、`bsend status` 均通过，备份 `boxsend.json.bak-20261217-before-rousi-whitelist`。
- 复核北洋园网页：账号页 BT 客户端表显示当前 qBittorrent/5.3.0 两个会话做种数 53+157、最后活跃 17:52；656010、656835 详情页同伴表都看到 `Schalkiii / qBittorrent/5.3.0` 做种。此前“tracker 拒绝 qB、站点 0 做种者、需换客户端”的活跃文档和覆盖备注结论作废；656010、656835 覆盖备注已更新为 2026-12-17 复核结果，候选待审状态未变。
- `bsend followup --sites tjupt` 复核：652794、356456 做种确认，656010、656835 仍候选待审，656479 覆盖同步为站上已找不到。

### Fix — 简介图片转存脚本按原顺序处理并保留换行（2026-12-17）

- `scripts/rehost-descr-images.py` 提取图片原来先列完 BBCode 再列 HTML，和简介里的实际出现顺序不一致；现在按出现位置排序，只接受 `http://`、`https://` 链接。
- pixhost 判定原来只查字符串 `pixhost.to/`，别站链接的查询参数里带这段文字会被误跳过；现在按主机名匹配 `pixhost.to`、`pixhost.cc` 及子域。
- 读取简介原来用文本模式会吞掉 CRLF 换行，写回时把排版换行改掉；现在按字节解码、原样写回。
- 新增 12 条行为测试，覆盖图片提取顺序/去重/过滤、pixhost 主机名判定、下载请求头与内容校验失败、成功替换并保留 CRLF、已是 pixhost 跳过、相似域名不误跳、残留非 pixhost 返回 1、中途失败不写输出。

### Fix — Windows 并发原子写同进程串行化并扩大重试窗口（2026-12-17）

- 2026-12-17 推送前全量测试中 `atomic_write_survives_concurrent_writers` 再次偶发失败。`rename_with_retry` 在 Windows 上对同进程多个写线程增加互斥，只串行替换目标文件这一步，写临时文件仍可并行；瞬态错误（拒绝访问 5 / 共享冲突 32 / 锁冲突 33）重试从 6 次扩到 10 次，退避间隔 5/10/20/40/80/160/200/200/200 毫秒（200 毫秒封顶），永久错误仍立即失败并清掉临时文件。

### Fix — 简介抓取脚本参数和输出目录校验（2026-12-17）

- `scripts/fetch-descr.py` 参数不足时原来直接抛 `IndexError`，未知站点抛 `StopIteration`，`%TEMP%\bsend-review` 不存在时写文件失败，cookie 里混入坏行也会崩；现在参数不对返回 2，未知站点返回 1 并给中文提示，按需创建输出目录，cookie 过滤空值和非对象行。
- 新增 5 条测试覆盖参数、未知站点、无表单不写盘、成功写字段/简介文件与 cookie 过滤、缺简介字段保留字段清单。

### Test — 补重放检查脚本行为测试（2026-12-16）

- 新增 5 条测试覆盖 `scripts/replay-reseed.py`：可执行文件/配置缺失返回 2、子进程超时返回 2、非零退出返回 1、`--expect` 缺失和 `--reject` 命中提示并失败、默认行过滤/`--show` 覆盖/`--full` 完整输出，以及通过汇总文案。

### Fix — 简介转 BBCode 的 URL 引号清理（2026-12-16）

- `scripts/fix-bbcode-descr.py` 的 `clean_url` 处理 `%2522` 时按 6 个字符截断，实际 `%2522` 只有 5 个字符，导致多重编码的图片地址被吃掉首尾字符；同时带外层双引号和尾随 `%22` 混用时只清一遍，尾随编码引号会留下。现在按实际长度循环清理首尾 `%22`/`%2522` 和外层引号。
- 新增 6 条测试覆盖 URL 清理、CSS 颜色、HTML 转 BBCode、HTML 判定、简介字段选择和 takeedit 表单解析。

### Test — 补已发布简介清理脚本测试（2026-12-16）

- 新增 5 条测试覆盖 `scripts/clean-live-descr.py` 的纯函数：按源站域名删除 `[quote]` 并保留本站引用、只解包链接与图片地址相同的 `[url]` 包裹、删除参数信息/MediaInfo 块同时保留截图段、cookie 按子域匹配并跳过空值、站点 URL 去尾斜杠及未知站点报错。

### Test — 补简介图片替换脚本行为测试（2026-12-16）

- 新增 5 条测试覆盖 `scripts/swap-descr-images.py`：BBCode 大小写标签按顺序替换且不改排版、HTML 与 BBCode 混排只处理 HTML 链接、张数不匹配返回 2 且不写文件、空链接过滤、无图片时默认按 BBCode 零命中处理。

### Test — 补站点种子下载脚本行为测试（2026-12-16）

- 新增 5 条测试覆盖 `scripts/download-site-torrent.py`：参数不对返回 2 且不建会话、cookie 按 host 过滤并跳过坏行、详情页没有 `download.php?id=` 链接时不写文件、下载回包不是 torrent 时不写文件、相对链接和 `&amp;` 还原后成功写盘且两次请求都带 cookie。

### Fix — 发种统计对坏日期不再崩（2026-12-16）

- `scripts/site-post-stats.py` 读取日志里混入的坏 `at` 字符串时，`datetime.fromisoformat` 会直接抛错导致整份统计失败；现在非法日期按 0 处理，不带时区的日期按北京时间解释，布尔值不当成数字时间。
- 新增 3 条测试，覆盖成功结果筛选、带 `existed=1` 的旧记录排除、两份日志跨文件去重、最后发种时间取最大、坏 JSON 行跳过、JSON 输出排序和文字表格时间格式。

### Fix — 手改覆盖记录脚本改为原子写、唯一备份（2026-12-16）

- `scripts/set-cell-note.py` 和 `scripts/set-cell-status.py` 原来直接 `write_text` 覆盖 `coverage.json`，中途异常会把整份覆盖记录写坏；现在统一通过 `coverage_lock.py` 先写同目录临时文件、`fsync` 后再 `os.replace` 替换，失败会清掉临时文件。
- 备份名只用秒级时间戳，同一秒连续执行会覆盖上一份备份；现在由共享 `backup_file` 生成，重名时自动追加 `-1`、`-2`；`reclassify-old-drafts.py` 也改用同一套锁、原子写和备份逻辑。
- `migrate-coverage-status-names.py` 也改用同一套唯一备份和原子写，历史备份不再因同秒重跑被覆盖。
- 新增 8 条 Python 测试，覆盖替换失败不破坏原文件、重建后无临时文件残留、同秒两次备份都保留，以及旧草稿重分类、状态名迁移脚本的演练/写回行为。

### Fix — set-cell-note 只改目标格（2026-12-16）

- `scripts/set-cell-note.py` 原来在目标格没有 `note` 时会继续向后找下一个 `"note":`，把后面别的格子的说明改掉；现在按键和格的 JSON 对象区间限定范围，找不到就退出 1，不备份不写盘。
- 新增 5 条黑盒测试：缺参数、未知内容键、未知站点格、缺 note 不误改后续格，以及正常替换保留原缩进/重复键/转义并生成备份。

### Fix — 青蛙简介固定“感谢 quote → 海报 → 影片信息”顺序（2026-12-16）

- 青蛙种子 209982《Liar Game S01》因“影片封面图位置错误，必须放置在简介文字（如 ◎译名 等）的最上方”退审：旧版 `posterFirst` 把海报顶到了感谢 `[quote]` 前面。现在青蛙简介开头有感谢/说明时保留 `[quote]` 在最前，再把第一张图提到 quote 之后、`◎译名` 等正文正上方；没有感谢 quote 的仍按海报最前处理。开头段落识别同时兼容 CRLF 换行、以“说明”开头的段落和 `[quote=...]` 写法。
- 同批把 AGSVPT/青蛙简介正文里的「编码参数」MediaInfo 块剪掉（独立 `technical_info` 栏保留），感谢/说明统一用 `[quote]` 包住；12-15 的规则这次终于用本机 Rust 工具链跑通 `cargo fmt --check` 和 qingwa 相关单测，并重编 `Z:\rust_target\release\bsend.exe`。
- 实站修种子：青蛙 209982 简介已改为 `[quote]...[/quote]` → 海报 → ◎译名 正文，编辑页回读一致，覆盖记录改回 `published_awaiting_review` 等自动复审。

### Fix — Windows 并发写状态文件时 rename 短暂占用会重试（2026-12-16）

- `atomic_write` 在 Windows 下并发 rename 到同一目标时，偶尔被另一个线程、杀毒或索引器短暂占用，MoveFileEx 返回拒绝访问（5）/共享冲突（32）/锁冲突（33），导致整个写入失败。现在这三类错误按 5/10/20/40/80 毫秒退避重试，最多 6 次；永久错误（目录占位、路径不存在等）仍立即失败并清掉临时文件。
- 2026-12-16 全量并行测试曾复现 `atomic_write_survives_concurrent_writers` 报 `os error 5`，单独复跑通过；新增 Windows 错误码判定的单测。

### Fix — 体检直接读计划任务状态（2026-12-15）

- 回访日志只能说明“有人跑过一次回访”，分不清是手工还是计划任务，也看不到任务被禁用或上次结果非 0。`bsend doctor` 现在直接读 Windows 计划任务 `BoxSend Followup` 的上次运行时间、上次结果和下次运行时间。
- 计划任务上次结果不是 0、从未运行、没有下一次运行时间、或超过 12 小时没跑时，体检会单独给建议；日志正常也不会盖住计划任务本身的失败。
- `doctor --json` 增加 `scheduledLastRun`、`scheduledLastResult`、`scheduledNextRun`、`scheduledAdvice`；读不到计划任务（非 Windows 或任务没装）只写“读不到状态”，不影响体检其余部分。
- 本机实测：上次 2026-12-15 05:08、结果 1、下次 11:08，体检直接指出计划任务上次失败，不再需要手工去任务计划程序对照。
- 任务从未运行、或没有下一次运行时间时，终端分别写“从未运行”“没有下一次”，不显示“两万天前/已到期”。
- 计划任务正在运行时 Windows 返回结果 267009（0x41301），体检写“正在运行、等这一轮结束”，不再误报失败；从未运行的结果码 267011（0x41303）同样按“从来没跑过”处理。

### Fix — 体检不再把手工空跑当成后台回访（2026-12-15）

- `bsend doctor` 原来只读最新一份日志的最后一条 `exit`。手工跑 `followup --limit 0 --seeding-limit 0` 验证连接后，体检会显示“后台回访正常”，掩盖计划任务上一次失败。
- 现在从新到旧找真正带额度的回访，`limit=0` 且 `seeding-limit=0` 的空跑跳过；整份日志只有空跑时，退回最近一次空跑并明确写“只验证 qB 连接，不能代表计划任务跑过”。
- `doctor --json` 增加 `followupEmptyRun`，脚本能区分真实回访和空跑。

### Feat — 收件箱可以只看未读（2026-12-15）

- `bsend inbox` 新增 `--unread`：先筛掉已读消息，再列列表、再决定读哪几条正文；终端会写“已忽略 N 条已读”，`--json` 也只输出未读消息。
- 和 `--bodies N` 一起用时，正文只从筛完的未读消息里挑，不再浪费请求去读几十条已读历史。
- 筛消息不改站点状态：打不开的站、分类统计和标题都照常保留。
- 实站验证：青蛙、熊猫、观众站三个站共列出 28 条已读被忽略、0 条未读，命令仍 `exit=0`。

### Fix — qB WebUI 卡住时登录会重试（2026-12-15）

- 2026-12-15 05:08 计划任务首次按修好的脚本跑：exe 已经正确用上 `Z:\rust_target\release\bsend.exe`，但 qB 进程在、9091 端口能连、HTTP 登录包挂住几分钟不回，回访只试一次就 `exit=1`（`os error 10053`）；05:18 恢复，手工空跑 0.6 秒通过。
- qB 登录只对请求没通重试，最多 3 次、每次间隔 15 秒（超时、连不上、连接被重置）；密码错、HTTP 错误不重试，避免把认证失败拖成慢重试。
- `doctor` 的失败建议补上“qB WebUI 暂时卡住（端口通但几十秒不回包）”，不再只提示找不到 exe 或 qB 没开。

### Feat — 收件箱可按需读消息正文（2026-12-15）

- `bsend inbox` 原来只按标题和行文字分类，管理员写的不通过原因、删种理由都看不到，只能自己开浏览器翻消息。
- 新增 `--bodies N`：每个站只打开“审核不通过 / 删种 / 警告 / 下载受限”这几类消息的详情页，未读优先，最多试 N 条；正文抽成一行纯文本、截到 400 字，终端写在消息下面，`--json` 放进 `body` 字段。
- 仍然只读：不点“标记已读”、不回信、不改覆盖记录；单条读不到只提示，不影响其它条。
- 实站验证：青蛙能读出“标题勾选了 Other / 未选原生或 DIY 标签”这类拒绝原因，熊猫能读出“去除横屏BOR标签 / 勾选DIY标签”，麒麟读出“图片少于 2 张 / 断种过久被删”，财神读出“超过七天未做种被清理 / MediaInfo 栏为空”，UBits 读出“无人做种先做种再等审核 / 缺海报图”，观众站读出“Poirot 合集禁转”。
- 页面结构做了两处适配：青蛙把整页包在 `td#nav_block.text` 里，先按外层单元格和导航词排除，避免把菜单当正文；观众站正文在 `div.pm-view__body`，已补选择器和单测。
- 观众站列表不是表格行，而是 `div.pm-item-row`；原来按最近的 `tr` 取行文字，会把整张列表算进每条消息，“种子认领结算通知”被误判成删种、发件人和时间也空着。现在按 `pm-item-row` 取本行，发件人读 `.pm-item__user`、已读/未读读 `.pm-item__status`；实测认领通知回到“其他”，两条删种正文分别读出“禁转合集”和“web 二压”。

### Feat — 体检报告后台回访最近一次结果（2026-12-14）

- `doctor` 读 `dataDir\logs` 里最新一份 `followup-*.log`，终端写“后台回访：上次 N 小时前结束 exit=0（日志名）”。
- `exit≠0` 会直接提示看日志（最常见是找不到 bsend.exe、qB 没开，或 qB WebUI 暂时卡住）；`exit=0` 但超过 12 小时没跑会提示检查计划任务。
- `doctor --json` 增加 `followupLastExit`、`followupLastRun`、`followupLog`、`followupAdvice`。背景：后台回访曾因找不到 exe 连跑几天 `exit=1`，体检完全看不出来。

### Fix — 后台回访能找到 Z 盘的 bsend.exe（2026-12-14）

- 计划任务 `BoxSend Followup` 从编译目录改到 `Z:\rust_target` 后每次都 `exit=1`：`bsend-followup.ps1` 写死找 `rust\target\release\bsend.exe`，而报错又发生在建日志目录之前，日志里一点痕迹都没有。
- 新增 `scripts/find-bsend.ps1`：按 `BOX_SEND_EXE` → `CARGO_TARGET_DIR` → `.cargo/config.toml` 的 `target-dir` → `rust\target` → `Z:\rust_target` → PATH 找；`bsend-followup.ps1`、`live-smoke.ps1`、`site-matrix.ps1` 共用。
- 回访脚本先建日志目录再找 exe：找不到时把找过哪些路径写进当天 `followup-YYYYMMDD.log`；找到时日志开头写明实际用的 exe。

### Fix — qB 还没加载完时体检照样能跑（2026-12-14）

- 上一轮的缩水保护会让 `doctor` 在 qB 刚启动时整条命令报错，日志、报错种子这些检查也跟着看不到。
- 现在种子数读不到只标成“种子数没查到：…”，`torrentCount` 给 `null`、原因写在 `torrentCountError`，其余检查照常输出；唤醒影响范围不拿 0 条去算，避免写出误导结论。

### Fix — qB 半加载时不覆盖同步缓存（2026-12-14）

- qB 刚启动、种子还没加载完时，`/sync/maindata` 会先回一部分种子；程序原来把它当全量写进缓存，覆盖扫描就会把“qB 里明明有”看成“没有”，最坏会去站点重发。
- 现在两条全量落盘路径都先比条数：缓存里不少于 500 条、且这次少了超过 10% 时直接报错，旧缓存保持不动，提示等 qB 加载完再跑。
- 确认真的删了这么多条时，设环境变量 `BOX_SEND_ALLOW_QB_SHRINK=1` 放行。

### Feat — 体检列出下载器里报错的种子（2026-12-14）

- qB 重启、还在加载种子时曾出现 24 条种子停在 `missingFiles`（加载完成后 qB 自行恢复成正常做种）；`doctor` 原来只在日志里刷“恢复 Torrent 失败”，看不到是哪几条，这种短暂错误态和真的文件被删也分不出来。
- 现在 `doctor` 先按 `torrents/info?filter=errored` 查错误态种子：终端列前 5 条的名称、状态和保存路径，`--json` 给全量 `torrentErrorItems`（`hash`、`name`、`state`、`savePath`）和条数 `torrentErrors`。
- 查询失败只记 `torrentErrorsError`，不挡整份体检；这一类内容已经不可能做种，盘符没挂上要先接盘，目录真被删只能重下或删种。

### Fix — qB 连不上时直接说清是 WebUI（2026-12-14）

- qB 没启动时，命令只回“qBittorrent 登录请求没通，检查 url/网络”，后面再跟一句底层“由于目标计算机积极拒绝”；看不出是 qB 本身没开，还是地址写错。
- 现在报错直接写成“连不上 qB WebUI（http://127.0.0.1:9091）：确认 qBittorrent 已经启动、WebUI 地址和端口正确；刚启动时它要先加载完种子才会应答”，并补了一条连不上本地端口的单测。

### Fix — 回访和自检用同一套“上次看过”时间（2026-12-13）

- `doctor` 的“下一批回访”原来只看 `last_review_check`，`followup` 在旧记录缺这个字段时会退回 `last_seed_check`（修复前两个字段写的是同一个值）；同一批格子两边排出来的“最久没看”顺序会差开，自检给出的下一批可能和实际回访顺序对不上。
- 现在两边都走 `SiteCoverage::review_check_time()`：审核相关状态优先用审核回访时间，旧记录退回做种核验时间；不相关的状态不看做种时间，避免把做种核验当成审核回访。

### Fix — 站点请求节奏跨进程保留（2026-12-13）

- 原来的每站请求间隔、限流退避和 60 秒地板只存在当前进程里；`autopost`、`followup`、`preflight` 各起一个新进程时，第一个请求总被当成首访立即发出，紧挨着的两个命令会背靠背撞站点限流。
- 现在把每个站的上次请求时间（毫秒墙钟）、退避倍数和限流地板写到数据目录的 `throttle-state.json`，下个命令启动时读回来继续排队；文件损坏或写不进去只当没有状态，不影响发种和回访。
- 状态文件是原子写，只存站点 ID 和三个数字，不落 Cookie、passkey 或种子信息。
- 多个线程或命令同时写同一份台账时，临时文件名按进程号和序号区分，不再共用固定的 `.tmp`；并发覆写不会互相截断，最终文件总是完整 JSON。
- 两个命令同时跑时，写盘前会先合上磁盘上另一个命令新增的站点，后跑的不会把先跑的节奏整表覆盖掉；原子写在写入或改名失败时删除自己的临时文件，不在数据目录留垃圾。
- 状态文件里的上次请求时间如果被改坏或系统时钟跳到了很远的未来，读回时最多按 5 分钟后处理，不会拿一个几百年后的时间把命令卡死，也不会让时间相加溢出崩溃。

### Feat — 自检查看下一批回访格子（2026-12-13）

- `bsend doctor` 原来只报“等站点审核/候选 109 个”，看不出下一批该看谁；现在按上次回访时间从旧到新列前 10 条，带名称、站点、上次回访时间和详情页链接，`--json` 增加 `reviewWaitingItems`。
- 只读展示，不触发站点请求；终端时间超过一天按“N 天前”显示。

### Fix — 本地 MediaInfo 不再重复加载整份覆盖记录（2026-12-13）

- 生成 MediaInfo 时原来先把 23 MB 的 `coverage.json` 整份读进内存取内容项，紧接着 `local_media_file` 又整份读一次；内容多时白读一次、白解析一次。
- 现在把已经取到的内容项直接交给找视频的函数，一次命令只读一份；自动截图路径同样只读一次。行为不变，只是少一次全量解析。

### Feat — 自检的人工项列出名称和站点链接（2026-12-13）

- `bsend doctor` 原来只说“另有 3 个格子等审核但种子没挂回”“另有 7 个格子需要人工处理”，要人工去 23 MB 的覆盖记录里翻是哪几条。
- 现在这两个数字下面逐条打印 `[状态] 名称（站点）详情页链接`，`--json` 同步给出 `reviewWithoutSeedItems` 和 `reviewNeedsHumanItems`（字段 `name`、`site`、`status`、`url`，没有链接给 `null`）。
- 只影响展示，不改变格子状态，也不触发任何站点请求。

### Feat — 做种核验补逐条明细（2026-12-13）

- `followup` 的做种核验原来只报“确认做种 N、还在等 N、下载器里找不到 N”，批量核验时看不出是哪一条；`--json` 的 `seeding` 也没有明细。
- 现在每条都带站点、名称、详情页链接、结论和备注，终端在汇总后打印“逐条：”；`--json` 的 `seeding.items` 同字段，`outcome` 用 `confirmed / pending / gone / missing / error / no_budget / needs_manual`。
- 覆盖全部分支：确认做种、校验中、同伴表没看到自己、站上已找不到、下载器里找不到、打不开、没领到额度、缺详情 URL 需人工补记录。

### Fix — 回访默认限制 20 条（2026-12-13）

- `followup --limit` 原来不填就不截断，会把当前 109 个待审格子连同 `--all` 的已做种条目一次跑完，每条最多两次站点请求；后台脚本靠固定 `--limit 80` 掩盖了这个问题。
- 现在不填默认 20，`0` = 这轮不看；分批仍按 `lastReviewCheck` 轮转，所有格子都会覆盖到。

### Fix — 回访明细把“新记下候选待审”单独标出（2026-12-13）

- 详情页写着“候选种子”、覆盖记录还是别的状态时，程序会改写成“候选待审”，但逐条结论落到兜底的“跳过”，汇总里也没有候选计数；终端看起来像什么都没发生。
- 新增 `marked_candidate` 计数和“新记下候选待审”结论，终端汇总报“候选待审 N”，自动发种的审核回访日志同样带上；单测覆盖候选和等审核两条路径。

### Fix — 回访明细把“站上已找不到”单独标出（2026-12-13）

- 原来的“仍是不通过或站上没有”把两种结论混在一起；cspt 260049/260050 明明返回“没有该ID的种子”，终端却看不出是站点删了还是审核没过。
- 现在详情页说没有这条种子时，逐条明细和 JSON 的 `outcome` 都写 `still_gone`，终端显示“站上已找不到”；仍挂旧退审横幅的继续显示“已修正、仍挂旧横幅”。

### Feat — 回访结果补逐条明细（2026-12-13）

- `bsend followup` 原来只报“选出 N 条、仍待审 N、仍不通过 N”，看不出是哪一条；今天 5 个格子只能手翻 `coverage.json` 才找到名称和详情页。
- 终端在汇总后逐条列出站点、名称、结论、站点原话/备注和详情页链接；`--json` 新增 `items`，每条带 `site`、`name`、`url`、`outcome`、`detail`。
- 汇总数字和覆盖状态写入逻辑不变；打不开、没领到额度、演练未收尾也各占一条明细，不再只涨计数。

### Feat — 收件箱分类补审核通过和下载受限（2026-12-13）

- `bsend inbox` 原来只分“审核不通过/删种/警告/其他”，`种子审核通过`、`种子被删除`、`下载权限已被临时限制` 和 `【LongPT种子自动审核】` 都落进 `other`，终端默认不显示，只能翻 JSON 才看得到。
- 新增 `ReviewApproved`（标签“审核通过（提示）”）和 `DownloadRestricted`（“下载受限”）；“种子被删除”补进删种，“自动审核”补进警告。汇总行同时报审核通过和下载受限条数。
- 分类仍只按列表标题/行文字做提示，不读正文、不改覆盖状态；真正结论继续以详情页审核标记为准。
- 单测用第 102 轮真实标题回放，并断言同一行同时出现“审核不通过”和“审核通过”时拒绝优先。

### Fix — 下载页“没有该权限”不再误报成 cookie 失效（2026-12-13）

- qingwa 两条待审种下载时回 32 KB HTML，正文是“你没有该权限！”；旧 `download_notice` 只认“无权”，没命中就落成“可能 cookie 失效或下载链接错误”，把人往登录态上带。
- 关键词补 `没有该权限`，并把提示提取改成先找包含关键词的最小页面元素，再取该元素里的一句；页眉统计和导航不再被倒进错误信息。现在输出是“站点提示：你没有该权限”，能直接看出是站点权限/审核态，不是 cookie。
- `notice_extraction` 单测补真实页面结构（带页眉统计和“审核中心”导航）与纯文本退化路径；不改变下载成功路径。

### Chore — 第 98 轮：待审格子补挂回 qB（2026-12-13）

- 用 `bsend pull` 逐一核对 52 个“等审核/候选但没挂回种子”的格子，49 个目标种其实已经在 qB 里，只是覆盖记录缺 `verifyHash`；补记后 doctor 的 `reviewWithoutSeed` 从 52 降到 3，`pendingTotal` 从 59 升到 106（能查 tracker 的格子变多，不是新增积压）。
- 涉及 ptlgs、tangpt、baozi、xingyunge、lajidui、crabpt、hdvideo、city13、cyanbug、tey、hdfans、tjupt、muxuege、pthome；状态都保持“等审核/候选”，只补挂回凭据，没有一条被写成做种确认。
- 剩余 3 个：qingwa 2 条下载链接返回 32 KB HTML（页面可开，种子下载被拦）；haoxue 1 条仍跳登录页。两者都不算已挂回，等站点侧或登录态恢复再试。
- 两次连接重置（tangpt 74000、baozi 83738）和一次 city13 TLS 中断（88467）按重试边界重跑后成功，未重投上传。

### Feat — doctor 单列审核失败格子（2026-12-13）

- `bsend doctor` 新增 `reviewNeedsHuman`：统计 `published_review_rejected` 和 `gone_from_site` 的格子，终端补一句“另有 N 个格子审核没过或站上已找不到，需要人工处理”。
- 这部分不再混进 `reviewWaiting`；等审核、未挂回、已出结论三类数字分开看，避免把“等站点”和“要人改”混成一个待办数。
- 新增 `doctor_review_needs_human` 的单测断言，文档同步到 `doc/OPERATIONS.md`。

### Chore — 第 83–93 轮：待审队列逐站回访（2026-12-13）

- pthome 6 条、tjupt 7 条、xingyunge 7 条、cyanbug 7 条、crabpt 7 条、muxuege 5 条、tey 4 条、qingwa 3 条、xingtan 1 条、haoxue 1 条，共 48 条逐站回访；除 tjupt 1 条已记的“站上已找不到”、qingwa 2 条“已修正但站点还挂旧横幅”外，全部仍等审核。
- 没有一条审完可收尾，也没有新的退审、删种或管理员留言；不重发、不私信。
- haoxue 仍跳登录页；`--cookiecloud` 拉取 1024 个域名的 cookie 后仍无效，按“打不开不算结论”保留，等用户重新登录。
- 多站合并跑会因慢站拖到 15 分钟以上，后续按站分开跑，单站用 `--limit` 控制条数。

### Chore — 第 81–82 轮：下一批待审与收件箱（2026-12-13）

- hdvideo 8 条、ptlgs 8 条、baozi 7 条、tangpt 7 条，共 30 条回访，页面全部仍标“等审核”，0 收尾、0 退审、0 打不开。
- 四站收件箱只读扫描：没有退审、删种或管理员留言；baozi 的 9 条未读都是幸运大转盘、认领结算等系统消息，hdvideo 的 3 条未读都是认领结算。
- 30 条一起跑会因慢站在 15 分钟内跑不完；后续按站分开跑，单站 `--limit` 控制条数。

### Feat — doctor 单列未挂回的待审格子（2026-12-13）

- `bsend doctor` 原来只报 `pendingTotal`（按 hash 去重、只算已挂回 qB 能查 tracker 的格子），本次实机是 59；覆盖记录里等审核/候选其实有 109 个格子，其中 52 个还没挂回 qB。
- JSON 新增 `reviewWaiting`（所有等审核/候选格子）和 `reviewWithoutSeed`（其中没挂回 qB 的），终端补一句“另有 N 个站点格子等审核或候选，种子还没挂回 qB，不在上面的待核验队列里”。
- 新增 `doctor_counts_candidate_and_pending_review_as_waiting` 单测；文档写清 `pendingTotal` 不能当全部待办数。

### Chore — 第 76–77 轮：待审队列与收件箱（2026-12-13）

- 回访 city13、hdfans、lajidui 共 30 条，页面全部仍标“等审核”，没有一条能收尾；这 30 条覆盖了当前待审队列的大头。
- 三个站的收件箱只读扫描：city13 3 条、hdfans 10 条、lajidui 10 条，都是系统结算/补偿或旧公告，没有新的退审、删种或管理员留言（扫描结果在 `%TEMP%\bsend-inbox-round77-20261213.json`）。
- 剩余 59 条待核验基本都是 `published_awaiting_review` / `candidate_pending`；只能等站点审核，不重发、不给管理发私信。

### Feat — 做种核验可按名称筛选（2026-12-13）

- `bsend followup` 新增 `--seeding-only <片段>`：只筛做种核验候选，按名称、不区分大小写；审核回访不受影响。
- 用于人工点名复核：`bsend followup --sites sbpt --limit 0 --seeding-limit 5 --seeding-only Intouchables`，不用再靠 `lastSeedCheck` 轮转碰运气。
- 新增 `seeding_content_filter_matches_name_case_insensitively` 单测；`cmd_followup` 参数超过 clippy 阈值，按现有命令入口惯例显式 allow。
- release 重建后实测：sbpt《The Intouchables》[22039](https://sbpt.link/details.php?id=22039) 确认做种（tracker 做种 2 / 下载 0，同伴表看到自己 2 / 0）；rousi《周星驰》[10674](https://rousi.pro/torrents/10674) 也确认（tracker 做种 1 / 下载 1，同伴表这次看到自己 2 / 1）。`bsend doctor` 待核验 61 → 59，`published_checking_seed` 清零。

### Chore — 第 74 轮复核：sbpt 再确认一条（2026-12-13）

- sbpt《蜘蛛侠：平行宇宙》校验 100%，tracker 已回包（做种 20 / 下载 0），同伴表看到当前账号在做种，已确认；https://sbpt.link/details.php?id=20565
- rousi《Bitter Moon》[10571](https://rousi.pro/torrents/10571) 复确认；《周星驰》[10674](https://rousi.pro/torrents/10674) 这轮没轮到。
- `bsend doctor` 待核验 61；`published_checking_seed` 只剩 rousi《周星驰》和 sbpt《The Intouchables》[22039](https://sbpt.link/details.php?id=22039)。轮转按 `lastSeedCheck` 排序，这两条最近刚核过，排在大量旧格子后面；下一轮给做种核验加名称筛选，避免只能反复轮转才能点到指定条目。

### Chore — 第 73 轮复核：xdy/sbpt 九条确认（2026-12-13）

- xdy 确认 4 条：《伪装者》[8392](https://xdypt.vip/details.php?id=8392)、《Quick Change》[7877](https://xdypt.vip/details.php?id=7877)、《人民的名义》[8049](https://xdypt.vip/details.php?id=8049)、《金枝欲孽》[8073](https://xdypt.vip/details.php?id=8073)。
- sbpt 确认 5 条：《白色巨塔》[21670](https://sbpt.link/details.php?id=21670)、《终结者：创世纪》[21671](https://sbpt.link/details.php?id=21671)、《金刚狼3》[21672](https://sbpt.link/details.php?id=21672)、《指环王：双塔奇兵》[20567](https://sbpt.link/details.php?id=20567)、《复仇者联盟3》[20569](https://sbpt.link/details.php?id=20569)。
- 这 9 条都要求校验 100%、tracker 回包、站点同伴表看到当前账号；`bsend doctor` 待核验从 63 降到 61，`published_checking_seed` 只剩 rousi 周星驰和 sbpt《The Intouchables》。
- xdy 这轮还查了 5 条，4 条确认、1 条仍在等；没有把任何一条写成“已做种”。

### Chore — 第 72 轮复核：rousi 周星驰仍未确认（2026-12-13）

- rousi《Bitter Moon》[10571](https://rousi.pro/torrents/10571) 复核确认做种（做种 1 / 下载 0）。
- rousi《周星驰》[10674](https://rousi.pro/torrents/10674) 再次核验：qB 校验 100%，tracker 已回包（做种 1 / 下载 1），但 PeerGo 同伴表仍只列下载者 shigure152，没有当前账号；备注已明确写成“做种 0 / 下载 1”，继续保留 `published_checking_seed`，不凭 qB 上传量改已做种。
- 这轮没有发现新的代码缺口；同伴表接口对这条就是不列本账号，下一轮继续按轮转复核。

### Chore — 第 71 轮复核：xdy/sbpt/itzmx 四条确认（2026-12-13）

- sbpt《如父如子》[21668](https://sbpt.link/details.php?id=21668)、《宝宝巴士之奇妙的节日》[21669](https://sbpt.link/details.php?id=21669)、《金枝欲孽》[21673](https://sbpt.link/details.php?id=21673) 校验 100%，tracker 回包，同伴表看到当前账号在做种。
- xdy《金枝欲孽》[8073](https://xdypt.vip/details.php?id=8073) 校验 100%，tracker 回包（做种 2 / 下载 0），同伴表看到当前账号在做种（做种 1 / 下载 0）。
- itzmx《欺诈游戏 S01》[13134](https://pt.itzmx.com/details.php?id=13134) 校验 100%，tracker 回包（做种 1 / 下载 0），同伴表看到当前账号在做种（做种 2 / 下载 0）。
- xdy《人民的名义》[8049](https://xdypt.vip/details.php?id=8049) 首次回访时 qB 读不到 tracker 列表，重试后 tracker 回包，但同伴表仍未确认，继续留 `published_checking_seed`。
- `bsend doctor` 待核验仍为 63；这轮确认 4 条，同时有其他格子转入待核验。

### Chore — 第 70 轮复核：qingwa 两条确认（2026-12-13）

- 《侠女 A Touch of Zen》[208804](https://qingwapt.com/details.php?id=208804) 校验 100%，tracker 已回包（做种 0 / 下载 0），站点同伴表看到当前账号在做种（做种 1 / 下载 0），覆盖升 `reseeded`。
- 《弥留之国的爱丽丝 S01》[209538](https://qingwapt.com/details.php?id=209538) 校验 100%，tracker 已回包（做种 10 / 下载 0），同伴表看到当前账号在做种，覆盖升 `reseeded`。
- `bsend doctor` 待核验从 65 降到 63。

### Chore — 第 69 轮复核：tjupt 两条确认（2026-12-13）

- 《我们的父辈》[652794](https://www.tjupt.org/details.php?id=652794) 校验 100%，tracker 已回包（做种 33 / 下载 0），站点同伴表看到当前账号在做种，覆盖升 `reseeded`。
- 《广告狂人 S01-S07》[356456](https://www.tjupt.org/details.php?id=356456) 校验 100%，tracker 已回包（做种 10 / 下载 1），同伴表看到当前账号在做种（做种 8 / 下载 0），覆盖升 `assisted`。
- tjupt 的《About Kim Sohee》[656924](https://www.tjupt.org/details.php?id=656924) 和《Coraline》[656835](https://www.tjupt.org/details.php?id=656835) 仍是 `candidate_pending`，等候选审核，不重复提交。
- `bsend doctor` 待核验从 67 降到 65；期间 qB WebUI 有一次登录超时，30 秒后重试正常。

### Chore — 第 68 轮复核：ptfans 五条全部确认（2026-12-13）

- 《伪装者》[11367](https://ptfans.cc/details.php?id=11367)、《迷失 S01-S06》[11202](https://ptfans.cc/details.php?id=11202)、《知否》[11124](https://ptfans.cc/details.php?id=11124)、《人民的名义》[11125](https://ptfans.cc/details.php?id=11125)、《大侦探波洛 S01-S13 合集》[11111](https://ptfans.cc/details.php?id=11111) 都校验 100%，tracker 已回包，站点同伴表看到当前账号在做种，覆盖升 `reseeded`。
- 这 5 条此前分别停在“tracker 还没回包”或“同伴表没看到自己”；本轮用新备注格式复核，同伴表结论同时带做种和下载数。
- `bsend doctor` 待核验从 71 降到 67；ptfans 不再有做种待确认条目。

### Fix — 同伴表结论同时写作种和下载数（2026-12-13）

- 旧版只写“0 个做种者”，把“1 个下载者、0 个做种者”和“整个同伴表为空”混在一起；rousi《周星驰》[10674](https://rousi.pro/torrents/10674) 就是接口只列了下载者、没列本账号。
- 现在确认和未确认备注都写“做种 X / 下载 Y”，状态判断不变；新增 `peer_swarm_note_shows_both_counts` 单测，`cargo test --workspace` 1031 条全绿。

### Chore — rousi《周星驰》做种诊断（2026-12-13）

- PeerGo 会话账号 Schalkiii，种子 `state=published`；`/peers` 只有 1 个下载者 shigure152（进度 8%），没有当前账号。
- qB 里这条 `progress=1`、`state=stalledUP`、已上传 419,364,864 字节、做种约 13.7 小时；tracker 嵌套 endpoint 的 HTTPS IPv4 `192.168.10.111:44091` 是 `status=2`（做种 1 / 下载 1），IPv6 endpoint 超时或截断，wss tracker 不支持。
- 结论：tracker 已通过 IPv4 回包，但 PeerGo 同伴表没列本账号，按严格规则仍保持 `published_checking_seed`，不写已做种；也不能因为 qB 有上传量就跳过同伴表。

### Chore — 第 64–66 轮复核：新增确认 6 条（2026-12-13）

- ptba《Aquarela》[110506](https://1ptba.com/details.php?id=110506) 确认做种：校验 100%、tracker 回包（做种 1 / 下载 1）、同伴表看到当前账号。
- itzmx 确认 4 条：《The Intern》[13195](https://pt.itzmx.com/details.php?id=13195)、《Bitter Moon》[13196](https://pt.itzmx.com/details.php?id=13196)、《周星驰合集》[13222](https://pt.itzmx.com/details.php?id=13222)、《坠入》[13159](https://pt.itzmx.com/details.php?id=13159)；《12 Angry Men》tracker 回包但同伴表本轮没看到自己，保留此前状态。
- rousi《Bitter Moon》[10571](https://rousi.pro/torrents/10571) 确认做种；《周星驰》[10674](https://rousi.pro/torrents/10674) 仍是 tracker 回包（做种 1 / 下载 1）但同伴表 0 个做种者，保持 `published_checking_seed`。
- `bsend doctor` 待核验从 74 降到 71。日志在 `%TEMP%\bsend-followup-round64..66-*.log`。

### Chore — 第 60–63 轮按站复核：17 条确认做种（2026-12-13）

- ptzone 最旧 5 条确认 2 条：《Murder by Death》[205898](https://ptzone.xyz/details.php?id=205898)、《About Kim Sohee》[198693](https://ptzone.xyz/details.php?id=198693)；3 条详情页 HTTP 500（知否 192545、绝世天劫 200341、伪装者 194730）只记没结论。
- ptba 连续两批确认 6 条：Suffragette [108586](https://1ptba.com/details.php?id=108586)、金枝欲孽 [106718](https://1ptba.com/details.php?id=106718)、The Disguiser [106937](https://1ptba.com/details.php?id=106937)、绝世天劫 [106938](https://1ptba.com/details.php?id=106938)、Murder by Death [108696](https://1ptba.com/details.php?id=108696)、Liar.Game [108701](https://1ptba.com/details.php?id=108701)。
- panda 确认 4 条：Liar.Game [141840](https://pandapt.net/details.php?id=141840)、Murder by Death [142607](https://pandapt.net/details.php?id=142607)、The Disguiser [143621](https://pandapt.net/details.php?id=143621)、A Touch of Zen [142727](https://pandapt.net/details.php?id=142727)。
- 凤凰确认 5 条：金枝欲孽 [39719](https://pt.521.best/details.php?id=39719)、知否 [40235](https://pt.521.best/details.php?id=40235)、Alice in Borderland [39726](https://pt.521.best/details.php?id=39726)、The Disguiser [39664](https://pt.521.best/details.php?id=39664)、广告狂人 [39168](https://pt.521.best/details.php?id=39168)。
- 以上都要求 tracker 回包且站点同伴表看到当前账号；只 tracker 回包、同伴表没看到的不算。`bsend doctor` 待核验从 79 降到 74，剩下顶部是 rousi《周星驰》、ptba《Aquarela》和 itzmx 两条。日志在 `%TEMP%\bsend-followup-round60..63-*.log`。

### Fix — 做种核验失败的格子也推进轮转（2026-12-13）

- 旧版遇到详情页 500、登录墙、找回接口失败时只记日志，不更新 `lastSeedCheck`；这些格子会一直停在最旧位置，每轮都先占请求额度，健康的格子反而排不上。
- 现在失败尝试也推进 `lastSeedCheck`，只改轮转时间，不改状态、备注和结论时间；打不开仍然不算结论，不会写成失败或已做种。
- 新增 `touch_seed_check_only_moves_rotation_time` 单测；`cargo fmt`、`clippy -D warnings` 和 `cargo test --workspace` 1030 条全绿。

### Chore — 第 54 轮回访：20 条做种核验、11 条确认（2026-12-13）

- `followup --seeding-limit 20` 回访 119 条详情页：4 条审核结束收尾，1 条 ubits 旧种落 `gone_from_site`，2 条退审修正后站点仍挂旧横幅、继续等审核，105 条仍在等审核。
- 做种核验 20 条：11 条确认做种（dubhe、dragonhd、lemonhd、itzmx、railgun、fenghuang、pthome、cangbao、agsvpt），1 条 rousi 的 tracker 已回包但同伴表没看到当前账号、保持下一轮复核，8 条详情页 500 打不开（hdbao 4、oshen 3、ptzone 1）。
- 打不开、登录墙、HTTP 500 都只记“这轮没结论”，没有写成失败或已做种；完整日志在 `%TEMP%\bsend-followup-round54-20261213.log`。
- 随后按站复核：kufei 确认 6 条、rousi 确认 1 条、ptzone 确认 4 条、ptsbao 确认 5 条做种；rousi《周星驰》[10674](https://rousi.pro/torrents/10674) 仍是 tracker 回包但同伴表 0 个做种者，保持 `published_checking_seed`。doctor 待核验仍有 80 条，继续按站轮转。

### Fix — doctor 先列新发种子并报待核验总数（2026-12-13）

- 旧版把待核验格子按 hash 排序后截断 10 条，终端又只报截断后的条数；覆盖记录超过 10 条时，LongPT [52054](https://longpt.org/details.php?id=52054) 和樱花 [126721](https://pt.yinghuapt.top/details.php?id=126721) 都看不到，容易误判成没挂回 qB。
- 现在按“刚发布等 tracker > 候选待审 > 已发布待审”排序，同一优先级里刚出结论的排前面，再按最久没核验的排；终端报 `共 N 条，列出前 10 条`，JSON 新增 `pendingTotal`。
- 新增 `doctor_pick_priority` 回归测试；全量门禁顺带修了 `gatecheck_runs_full_cli_against_a_fake_upload_page` 的偶发 `connection refused`：mock 站点线程只等 10 秒，全量并行时子进程还没启动就退出，现在放宽到 60 秒。`cargo test --workspace` 1029 条全绿。

### Fix — 樱花超过 24,576 片时按 8 MiB 重建（2026-12-13）

- 樱花真发《周星驰作品合集》[126721](https://pt.yinghuapt.top/details.php?id=126721) 时，183 GiB 源种的 47,014 片被站点回 `Too many pieces`；`piece_limit_for_site` 补 `yinghua = 24,576`，按 8 MiB 重建为 23,507 片、486,700 字节后一次提交成功。
- 站点改写了 `info.name` 和目标 hash（构造 `0e5e4e95…`、目标 `1a969223…`）；pieces 和文件清单一致后挂回 qB，校验 100%。回访时 tracker 已回包、站点同伴表看到当前账号在做种，覆盖升为 `reseeded`。
- 同轮 LongPT 真发《弥留之国的爱丽丝 S01》[52054](https://longpt.org/details.php?id=52054)，构造 hash `0cf9a084…`、目标 hash `7901427e…`；页面已无审核标记，回访确认 tracker 回包、同伴表看到当前账号，覆盖 `reseeded`。gtk 的《广告狂人 S01-S07》命中站内 [4183](https://pt.gtkpw.xyz/details.php?id=4183&hit=1)，没有提交。

### Feat — 发布窗口代码级拦截（2026-12-12）

- gtk、LongPT、樱花三个站统一按北京时间 `周六 12:00–周日 23:59` 判定；窗口外 `G1 发布窗口` 直接阻断，窗口内也输出 Pass 结论，真发、预检、候选提交共用同一条门禁，不再只靠人工看日期。
- 窗口判断是纯函数，单测覆盖周六 11:59 关闭、12:00 打开、周日 23:59 仍开、周一 00:00 关闭；另有跨周窗口边界测试，避免把周末窗口写成整周放行。
- 发布窗口按固定 UTC+8 计算，不读本机系统时区；账号等级、站点临时公告仍由 preflight 人工核对。

### Feat — v2-only 种子解析 file tree（2026-12-12）

- `bencode::file_list` / `total_length` 现在能读 v2 `file tree`：多文件按目录递归、单文件空键回退 `info.name`；hybrid 优先 v1 `files`，不会把同一批文件算两遍。
- v2-only 仍然没有 v1 `pieces`，`pieces_hash` 返回 `None`，分片比对照旧转人工，不能因为文件清单读出来就当内容相同。
- 新增 bencode 和 matcher 回归：多文件树、单文件树、hybrid 优先级、根名忽略、空树/坏树拒绝、v2 指纹和总大小。

### Feat — sbpt 续发两条并确认做种（2026-12-12）

- sbpt：[22110](https://sbpt.link/details.php?id=22110)《下一个素熙》，源 carpt 48561，构造 hash `16576c5c…`，站点改写目标 hash `79d7852b…`。
- sbpt：[22111](https://sbpt.link/details.php?id=22111)《怪宴》，源 UBits 31668，构造 hash `b5712066…`，目标 hash `1354c401…`。
- 两条都在 pieces 和文件清单一致后挂回 qB；回访时 qB 校验 100%、tracker 回包、站点同伴表看到当前账号，覆盖升为 `reseeded`。ptcafe `138911` 同轮回访也升为 `reseeded`。
- 同一轮回访里 ptzone `205898` 详情页仍回 HTTP 500，覆盖保持 `published_checking_seed`，没有把“打不开”写成“已做种”。

### Fix — preflight 提前报告“本地已有同站旧记录”（2026-12-12）

- 麒麟、sbpt 的《伪装者》草稿在站内搜索没有命中，但本地内容索引已经记着目标站有同一条；旧 `preflight` 只查站内判重，显示 `ready=true`，真发时才被“本地同名旧记录”拦下。
- `TargetDuplicateScan` 新增 `local_existing`；站内判重没命中时读取内容索引里的同站覆盖，记下状态、内容键和详情页链接。`ready()` 要求它为空，`blockers()` 输出“本地已有同站旧记录（状态，内容键，链接）；真发会跳过上传”，文本和 JSON 都带 `localExisting`。
- 麒麟 `--draft 1` 已用新二进制回放，预检直接给出本地旧记录 [483983](https://www.hdkyl.in/details.php?id=483983)，不再等真发才停。

### Feat — 低发种站续发 ptlgs、ptba、ptsbao、ptzone、苦啡、ptcafe、rousi、lajidui、tjupt、hdvideo（2026-12-12）

- ptlgs：[115970](https://ptlgs.org/details.php?id=115970)《下一个素熙》，目标 hash `e79ff412…`，页面标“未审”。
- ptba：[110506](https://1ptba.com/details.php?id=110506)《Aquarela》，目标 hash `9156ec1b…`。
- ptsbao：[138693](https://ptsbao.club/details.php?id=138693)《怪宴》，原简介的 Amazon 海报已换成豆瓣海报并转存 pixhost，目标 hash `105fa17c…`。
- ptzone：[205898](https://ptzone.xyz/details.php?id=205898) 同一条《怪宴》，目标 hash `a7f89be1…`。
- 苦啡：[143480](https://kufei.org/details.php?id=143480)《女权之声》，`medium_sel[4]=5`（BD DIY），目标 hash `66ce02f8…`。
- ptcafe：[138911](https://ptcafe.club/details.php?id=138911)《女权之声》，目标 hash `5520a1e9…`。
- 肉丝：[10674](https://rousi.pro/torrents/10674)《周星驰作品合集》，目标 hash `43c146d1…`；第一次因外部图床超时未提交，第二次成功。
- lajidui：[87846](https://pt.lajidui.top/details.php?id=87846)《诈欺游戏 S01》，目标 hash `7d8baa83…`，页面标“未审”。
- 北洋园：[656924](https://www.tjupt.org/details.php?id=656924)《下一个素熙》，候选已提交，目标 hash `fbb01f90…`。
- hdvideo：[79983](https://hdvideo.top/details.php?id=79983)《弥留之国的爱丽丝 S01》，目标 hash `6f54998b…`，页面标“未审”。
- 以上除标记外都是发布成功、从目标站下载种子核对 pieces 和文件清单后挂回 qB；tracker 未回包的按“做种待确认”记，不写成已做种。

### Fix — 肉丝外部截图下载超时自动重试（2026-12-12）

- 肉丝接口提交前要逐张下载简介图；`img3.pixhost.to` 偶发读取超时会让整条在 POST 前中止，站点其实一次都没收到。
- `fetch_external_image` 现在最多尝试 3 次，每次间隔 800ms，三次都失败才中止；每次仍是独立请求，不带肉丝 Cookie 发给第三方图床。
- 实测第一次上传因第 3 张图超时中止，第二次原样重跑成功发布 10674，说明是图床抖动而不是种子或字段问题。

### Fix — 苦啡选中 BD 档后不再留「Blu-ray 选项没配对」提示（2026-12-12）

- 苦啡专用回填已经把 `medium_sel[4]` 选成「BD DIY」，通用匹配留下的“名里有 Blu-ray 但选项没配对”提示仍在审阅里出现，容易被误读成字段没填。
- 选中苦啡 BD/UHD 档后清掉这条通用提示；补断言到 `kufei_maps_bd_labels_by_structure`。

### Fix — 判重把「Complete」整包和季集范围认成同一条（2026-12-12）

- pthome 上已有《伪装者》整包，站点标题写 `The Disguiser Complete HDTV 1080p AAC x264-JING`，本地发布名是 `The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`；判重只允许缺 1 个词元，`2015` 和季集范围两个关键字都把结果挡掉，预检误报“没有命中”。
- 词元比对新增一条受限等价：只有「Complete」一侧没写年份、另一侧是连续季集范围（`S01E01-E41`、`S01-S13`）时，才把季集范围和年份当作可互相替代；两侧年份不同、或两个不同季集范围，仍判为不同种子。
- 分词同时修正：`x264-JING`、`AAC-JING` 以前把连字符全删，编码和制作组粘成 `x264jing` / `aacjing`，两边词元对不上；现在只保留 `Blu-ray`、`WEB-DL`、`DTS-HD` 等介质写法的连写，季集范围 `S01E01-E41` 也保住，其余连字符按分隔符拆开。`x265-GROUP` 不再因为粘连被当成和 `x264-GROUP` 同一条。
- 新增单测：Complete 整包对 S01E01-E41 命中 pthome 58420；Complete 带不同年份不能命中；连字符制作组下的编码差异仍判不同；介质连字符和季集范围保留，单个 `S01E01` 不算范围。

### Fix — 苦啡蓝光档按结构映射到 BD/UHD 档（2026-12-12）

- 苦啡上传页媒介档写「BD 原盘 / BD DIY / BD Remux / UHD原盘 / UHD DIY / UHD Remux」，没有「Blu-ray」字样，通用匹配把《女权之声》的 `medium_sel[4]` 留成 0。
- 新增苦啡专用回填：1080p 蓝光 DIY →「BD DIY」，普通 1080p 蓝光 →「BD 原盘」，4K 蓝光 DIY →「UHD DIY」，Remux 按对应 Remux 档；只按标题/结构判断，不用「Blu-ray」泛词硬套。
- 新增单测 `kufei_maps_bd_labels_by_structure`，覆盖 DIY、普通原盘、4K DIY 三种档位。

### Fix — 审阅页也显示发布门禁阻断（2026-12-12）

- `bsend reseed --draft N` 的审阅只打印预检结论，禁发词、图片下限这类发布门禁阻断不显示；pthome 的 `DiY@HDHome` 草稿预检能从 `bsend preflight` 看到「G4 禁发词」阻断，审阅页却仍写“预检通过”。
- 审阅页现在同时算一遍最终发布门禁，逐条列出阻断项；门禁未通过时结尾明确写“不能真提交”，不再让人把审阅当成可以发。
- 新增单测 `review_gate_lines_surface_blockers`。

### Fix — 做种核验不再把改完重交的旧退审横幅当新拒绝（2026-12-12）

- LongPT 实测：51992 已补「中字」「分集」并重交，做种核验仍从详情页读到旧退审横幅，把格子写成 `published_review_rejected`，还清掉了重交凭据。
- 做种核验现在先看 `review_fixed_at` / `review_fixed_reason`：当前是等审核、确有重交时间、横幅文案与旧原因相同，就只记“旧横幅”并继续做种核验，不改审核状态；换了新原因仍照常打回。
- 新增单测 `seeding_check_ignores_stale_rejection_banner_after_fix`，覆盖同原因、换原因、缺凭据、非等审核四种边界。

### Security — 公开历史凭据脱敏并加夹具守卫（2026-12-12）

- haidan、hdsky、pter 三个站点的真实 passkey 曾出现在公开 GitHub 历史的 fixture 里；已用 `git filter-repo` 改写提交、分支和标签，并强制推送。当前树和本地可达历史只保留占位值，二进制 `.torrent` 也重建为合法 bencode。
- 新增 `fixture_secrets` 测试：递归按字节扫描 `Tests/BoxSendTests/Fixtures/`，`passkey=` 只允许两个已知占位值，二进制 `.torrent` 也检查；发现真实形态值就失败并报文件路径和位置，不打印真实值。
- 强制推送只改引用，GitHub 仍可能按旧提交 SHA 保留旧对象；三个站的 passkey 必须在站点侧轮换，GitHub 旧对象清理要用户明确确认后走 Support 或重建仓库。详见 `doc/PRIVACY.md`。

### Fix — AGSVPT 完结剧集也勾「分集」，简介删掉编码参数（2026-12-12）

- AGSVPT 实测：552129《伪装者》被退审“未选择分集标签；请删去简介中的MediaInfo”。
- 标签规则给 AGSVPT 例外：完结剧集仍勾「分集」（值 48）；其他站保持“完结整包不勾分集”。
- AGSVPT 提交前从简介正文删掉「编码参数」块，保留独立技术信息栏、截图标题和图片；`edit-seed.py` 增加 `--strip-encoded-params` 供已发种子补改。
- 同一篇还有一条新退审“请补充海报”：原简介第一张是 1280×714 横版截图，不是竖版海报；已从豆瓣取 540×757 海报放简介第一张，覆盖改为 `published_awaiting_review`，等站点重审。页面仍显示旧退审横幅，站点不会因编辑自动清掉。

### Fix — 退审原因允许 4 字短句和嵌套前缀（2026-12-12）

- AGSVPT 的“未选择分集标签”只有 7 个字，旧门槛 8 字会把同一条旧横幅当成新拒绝；门槛降到 4 字，仍拒绝“缺少海报”这类不同短原因。
- LongPT 的自动审核会套 `审核不通过，原因：【站点】：审核不通过，原因：【错误】：…` 多层前缀，归一化改为循环剥离，直到原因正文稳定。
- 回访决策增加恢复分支：格子已是“审核没过”，但带重交凭据且横幅就是旧原因时，回到“等审核”，不再永远卡住。

### Feat — 低发种站实测：hdtime、oshen、luckpt 各新发一条（2026-12-12）

- hdtime：[249923](https://hdtime.org/details.php?id=249923)《弥留之国的爱丽丝 S01》，目标 hash `22710c91…`，qB 校验 100%，tracker 未回包，覆盖 `published_checking_seed`。
- oshen：[59045](http://www.oshen.win/details.php?id=59045) 同一条内容，目标 hash `695eed8f…`，qB 校验 100%，tracker 未回包，覆盖 `published_checking_seed`。
- luckpt：[62870](https://pt.luckpt.de/details.php?id=62870)《诈欺游戏 S01》，目标 hash `c7c883f0…`；官方预审 LuckAudit 100/100，7 张图，标签「中字」「完结」；qB 校验 100%，tracker 未回包，页面标“未审”，覆盖 `published_awaiting_review`。
- luckpt 的 `technical_info` 只认 MediaInfo：BD50 草稿如果源页给的是 BDInfo，提交前会先从本地视频生成 MediaInfo；生成失败时预检直接拦，不再等 LuckAudit 判“缺少 General/Video 区块、无法解析”（Coraline BD50 实测 68/100）。WEB-DL 草稿不受影响。
- 三条都从目标站下载种子、核对 pieces 和文件清单后挂回，没有只凭上传回包记成功。

### Fix — 做种核验不再覆盖站点审核状态（2026-12-12）

- 等审核、候选待审、审核没过、站上已找不到这四种状态，做种确认或本轮没看到自己时都保留原状态；做种证据只写进 note。
- 之前 LongPT 51992 这类“改完等审核”的格子，tracker 一回包就会被改写成「已转种」或「做种待确认」，回访就看不到审核标记了。
- `confirmed_status` / `unconfirmed_status` 增加保留分支，补了四种审核状态的断言。

## [0.2.2] - 2026-12-12

### Fix — UBits「原生原盘」不再误勾 DIY（2026-12-12）

- UBits 的「原生原盘」标签会走 2x 上传 + 免费 24 小时促销，和「DIY」互斥；《绝世天劫》是二次 DIY 原盘，旧规则只看 BDMV/BDInfo，错误勾了原生原盘。
- `is_bluray_disk` 现在排除标题/副标题里的 `diy`，另加 `is_bluray_diy` 供「原盘DIY」标签判断；DIY 完整目录只勾「DIY」，不再拿原生原盘促销。
- 新增 1 条单测：带 BDInfo 的 DIY 原盘既不能算原生原盘，又必须命中原盘 DIY。

### Fix — railgun 超过 24,576 片、北洋园超过 16 MiB 分块时自动重建（2026-12-12）

- railgun 真实上传《迷失 S01-S06》被回 `Too many pieces`：源种 27,728 片，按 24,576 片上限用 8 MiB 重建为 13,864 片后发布 [61834](https://bilibili.download/details.php?id=61834)。
- 北洋园真实上传 BD50《鬼妈妈》的 32 MiB 分片源种，被站点明确拒绝“不接收分块大于 16MiB 的种子”；`piece_size_limit_for_site` 给 `tjupt` 配 16 MiB，重建为 2,798 片后提交候选 [656835](https://www.tjupt.org/details.php?id=656835)。
- 新增 railgun 片数上限、北洋园单片上限和重建大小的单测断言。

### Fix — 北洋园动画电影不再误分类动漫，英文名去掉重复地区（2026-12-12）

- 《鬼妈妈 Coraline》简介写“类型：动画”，旧逻辑直接判成动漫；北洋园已有两条 Coraline 都是“电影”。动画题材现在只有片名带 Anime/OVA/剧场版或产地是日本时才按动漫，否则让年份推断落到电影。
- `cname` 改为先取副标题里的中文名，再取方括号；`[英|评论音轨]` 这类语言标签不会再被当成中文片名。
- 北洋园英文名去掉 `USA`/`UK` 等明确地区标记，避免和 `district` 字段重复；`Us` 这类可能本身是片名的短词保留。

### Fix — 候选种子已挂回 qB 时不再提示“未挂 qB”（2026-12-12）

- 北洋园候选种实际已经下载并挂回 qB，CLI 末尾仍写“不是正式发布，未挂 qB”，和事实相反。
- `ReseedOutcome::display()` 现在按 `mounted` 分开写：已挂回就写“候选种子已挂回 qB 做种，审核通过后回访确认”，没挂才写“未挂 qB”。

### Fix — LongPT 的 HDTV 重编码选 Encode，水管副标题补中文名（2026-12-11）

- longpt 实测：[51992](https://longpt.org/details.php?id=51992)《伪装者》被站点自动审核退回“标题检测媒介为 Encode，选择媒介为 HDTV；标签错误：英字未选择”。`fill_longpt_quality_fields` 在标题明确带 `HDTV`、且表单有 `Encode` 选项时，把 `medium_sel` 从 HDTV 改成 Encode；站点对 HDTV 重编码的口径就是 Encode。
- 水管 shuioudao 实测：[75027](https://sewerpt.com/details.php?id=75027)《广告狂人 S01-S07》被 AI 审种退回“副标题缺少中文名”。`fill_shuioudao_subtitle` 在副标题完全没有汉字时，从简介的译名/片名行取中文名，前缀成“中文名 / 原副标题”；已有中文名不重复加。
- 门禁同步加 `G4 副标题中文名`：shuioudao 最终副标题没有汉字直接 Block，不再等站点退审才发现。
- 三条单测覆盖：LongPT 的 HDTV→Encode、水管缺中文名时补、已有中文名时保持原样。
- 两条已发种子已按同一规则手工修正：51992 补英字并把媒介改成 Encode，75027 补中文名后站点复查写“已修复，审核通过”。

### Fix — IMDb 判重纳入站点节奏并认出限流页（2026-12-11）

- hdtime 实测：IMDb 区判重单独抓页面、不领检索预算，紧接的片名搜索被站点回“访问过于频繁”，预检永远停在判重。
- `target_has_imdb` 现在先按目标站 `Search` 预算领号并等待站点间隔，和片名检索共用同一份节奏；`bsend preflight` 以前把 `throttle` 传成 `None`，两条搜索等于完全不等，现在改为按配置构造节流器。
- HTTP 200 的限流/人机提示页会明确报“IMDb 区判重被拦”，不再当成“IMDb 区没有”。
- 新增 3 条单测：预算为 0 时一个请求都不发、预算足够时仍能命中详情页、限流提示页必须报错。

### Fix — 拉回目标种时补详情页，已做种无 URL 仍算已发布（2026-12-11）

- hdtime 实测：本地同名格子是“已做种”但没有详情页 URL，属于历史记录没存链接，不是站上没发布。真正上传后站点回 `existed=1` 并给出 [60448](https://hdtime.org/details.php?id=60448)，确认站上本来就有。
- **判断口径保持“qB 里挂着该站 tracker 就算站上已发布”**：`same_name_site_coverage` 继续用这类格子挡住重复上传，不因为缺 URL 就重投；详情页链接靠回填补齐。
- `pull` 命中“下载器已有同 info hash、此前只按 tracker 确认做种”时，保留原状态同时补写详情页 URL 和 verify hash，不再丢掉这次拿到的真实链接。
- 单测固定这个边界：没有详情页 URL 的 `seeding` 也必须认领旧种。

### Fix — 上传回包没确认时不再说“上传已成功”（2026-12-11）

- xdy 实测：`takeupload.php` 在请求体发送阶段回 `receiver is gone`，程序按规则不重投；发后等待站点种子的日志却仍写“上传已成功，站点种子还拿不到”，和实际状态不符。
- 改成按有没有拿到详情页分开写：拿到了写“上传已返回详情页”，没拿到写“上传回包还没确认”。
- 单测固定两种文案，避免未确认的上传被日志说成已经发成功。

### Fix — Windows 中文断连错误也进重试（2026-12-11）

- hdtime 抓上传表单时系统只回“远程主机强迫关闭了一个现有的连接（os error 10054）”，原来的重试只看英文 `connection reset`，预检直接放弃。
- `retryable_page_error` 补上 Windows 中文断连原文，仍只对超时/断连重试，不把 403、登录墙或站点限流当网络抖动。
- 单测补一条真实错误文本断言。

### Fix — lemonhd 超过 24,576 片时按 8 MiB 重建（2026-12-11）

- lemonhd 真实上传《迷失 S01-S06》时回 `Too many pieces`：源种 27,728 片，站点没有公开具体上限。
- `piece_limit_for_site` 把 `lemonhd` 加进 24,576 片名单，按 8 MiB 重读本地文件、重算 pieces 后一次提交；实际重建 13,864 片、297,357 字节，发布 [50946](https://lemonhd.net/details.php?id=50946)。
- 新增 1 条单测断言 lemonhd 的上限，避免下次又原样提交撞同一堵墙。

### Fix — baozi 超过 24,576 片时按 8 MiB 重建（2026-12-11）

- baozi 真实上传《迷失 S01-S06》时回 `Too many pieces`：源种 27,728 片、574,634 字节，超过站点上限，上传没有成功。
- `piece_limit_for_site` 把 `baozi` 加进 24,576 片上限名单；和 lajidui、tangpt 一样走 `rewrite_for_target_with_piece_rebuild`，按 8 MiB 重读本地文件、重算 pieces 后一次提交，不追加第二次 POST。
- 新增 1 条单测断言 baozi 的上限；站点没公开具体数字，先按同类站保守值处理，重建后约 13,864 片，再用真实上传验证。

### Fix — audiences 判重先走 curl 直连，浏览器只做兜底（2026-12-11）

- 保存的 Cookie 直连 `torrents.php?search=...` 能直接拿到结果页，不需要 Turnstile；此前所有搜索都强制走 Kimi，浏览器窗口一失焦就报“标签页在后台”，只读预检直接卡死。
- 直连用系统 curl（reqwest/rustls 会被 audiences 的 Cloudflare 挡成挑战页），拿到页面后校验标题是“搜索结果”且带结果表或“没有种子”提示；挑战页、登录页、非结果页才启动 Kimi。
- 零结果有两种版式：带 `torrenttable` 表头，或只写“没有种子”没有表；两种都算“查过了、站内没有”，不再误报“判重未完成”。
- 新增 2 条单测覆盖两种零结果版式和验证码/登录页拒绝；实机把 Edge 最小化后跑 `preflight --site audiences --draft 2`，判重完成并给出“没有命中”，不再依赖浏览器前台。

### Fix — audiences 判重改直接导航搜索页，不再被整页列表撑爆（2026-12-11）

- 页面内 `fetch` 在没有 Turnstile token 时不会执行 `search`，站点返回整页种子列表（实测 1.26 MB、303 行）；Kimi WebBridge 把超长回包截断成“未知错误”，判重直接失败，还可能把列表误当搜索结果。
- 改成用真实浏览器直接导航到带 `search=` 的结果页，再读 DOM；导航报 30 秒超时先按 `location.href` 和页面状态确认，不直接判失败。
- 结果只保留含 `details.php?id=` 的行，最多 120 行/120000 字符；标题不含“搜索结果”且行数过多时明确报“没有进入结果页，先完成人机验证”，不再拿列表页当“没有命中”。
- 新增 4 条单测覆盖列表页、验证码页、后台标签页、导航超时但结果页已打开；`cargo test -p bsend kimi` 9 条通过。

### Fix — doctor 把当前 tracker 状态和旧备注分开（2026-12-11）

- 终端输出改成“当前 tracker 状态；旧备注：……”，不再出现“tracker 已回包”后面直接跟着旧备注“tracker 还没回包”的矛盾句；旧备注里的换行压成空格。
- `--json` 的 `pendingChecks` 把 `trackerState` 和 `note` 拆成两个字段，消费方不用再从一段拼接文本里猜哪句是旧的。
- 新增 1 条单测覆盖空备注、旧备注和换行；`cargo test -p bsend-cli` 57 条通过。

### Fix — seed-images 只给 `--for-name` 也能用（2026-12-11）

- 以前只传 `--for-name` 会先被“必须给 `--content` 或 `--find-url`”挡住，和 `--help` 写的不一致；现在按名字匹配到内容键后，用第一个匹配键查 qB 视频，其余匹配键一起写截图清单。
- 把目标键合并抽成纯函数 `resolve_target_contents`，`--content`、`--also-content`、`--for-name` 混合使用时保持原有顺序并去重。
- 新增 4 条单测；用 `--for-name 周星驰 --dry-run` 实测匹配到 `m:179bdc3e84597937` 并抽出 1 张图，上传前 10 MB 检查通过。

## [0.2.1] - 2026-12-10

### Fix — 按站点上限重建的种子能补挂，普通挂回仍拒绝分片不同（2026-12-10）

- 上传阶段因片数或 `.torrent` 文件大小超限、确实重建过 pieces 时，挂回允许“分片不同但文件清单一致”，作为独立种子加入 qB 重新校验；没重建过的普通挂回仍要求分片一致，避免把不同版本误当同一内容。
- 修掉只覆盖片数超限、漏掉 `.torrent` 大小超限分支的问题：itzmx《周星驰 1988-2017 合集》按 16 MiB 重建后上传成功，自动挂回仍被“分片不一致”拒绝；补 `bsend pull --force` 后挂回 qB，校验 100%。
- `bsend pull --force` 只给已确认重建过 pieces 的目标种用；普通补挂不带 `--force`，仍然拒绝分片不一致。
- 北洋园候选种子挂回 qB 后，外层把状态改回 `candidate_pending` 时会清掉刚记下的 `verify_hash`；现在写回时保留目标种 hash，下一轮做种核验有凭据，不会把“qB 里已有种子”误判成没挂回。
- 本机 `cargo test --workspace --exclude bsend-gui` 969 条通过；`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all -- --check` 通过。GUI 测试仍因本机 GNU 工具链缺 `-lktmw32` 不链接，由 CI 的 Windows 全 workspace 覆盖。

### Test — 低发种站续测：panda、muxuege、fenghuang、itzmx（2026-12-10）

- panda [143621](https://pandapt.net/details.php?id=143621)《伪装者》：原截图清单 3 张，站点最低 4 张；从本地 41 集抽 4 张 pixhost 图后最终 7 张，预检通过，站点改写标题/hash，按 pieces + 文件清单挂回，覆盖 `published_awaiting_review`。
- muxuege [61294](https://pt.muxuege.org/details.php?id=61294)《大侦探波洛 S01-S13》294.27GB、17,540 片、371,620 字节，和 [61295](https://pt.muxuege.org/details.php?id=61295)《广告狂人 S01-S07》116.30GB、27,728 片、504,190 字节都被站点接受，不再按“大合集必须换小种”处理；两条覆盖 `published_awaiting_review`。Poirot 发完后列表序号前移，第二次按 `--draft 2` 实际发成 Mad Men，后续真实发种只用 `--only <名称片段>`。
- fenghuang [40235](https://pt.521.best/details.php?id=40235)《知否知否应是绿肥红瘦》128.40GB、15,307 片、316,482 字节，站点改写标题/hash，挂回校验 100%，覆盖 `published_checking_seed`。
- itzmx [13222](https://pt.itzmx.com/details.php?id=13222)《周星驰 1988-2017 合集》按 16 MiB 重建为 11,754 片、251,635 字节，低于站点 266,240 字节上限；`pull --force` 挂回，校验 100%，覆盖 `published_checking_seed`。

### Fix — 对齐原项目 1.6：音频制式与杜比视界识别（2026-12-10）

- 音频：接受 `DPP` 这种拼写，按 `DD+` / `E-AC3` 处理；裸 `DD` 归 `AC3`，`DD+` 仍归 `E-AC3`；站点没有对应档位时继续走 `Other` 兜底。
- MediaInfo 音频编码补 APE、Opus、ALAC/M4A、AAC、PCM/WAV、MP3、Vorbis/OGG；仍以第一条 Audio 轨为准，后续音轨不覆盖主音轨。
- 杜比视界：标题里的独立 `DV` 词元和 `dvhe.`、`dvh1.`、`dvav.`、`dva1.` profile 会勾 `dovi`；`DVD`、`DVDRip` 不会误命中，中文“杜比视界”也认。
- 新增 5 条回归测试；`cargo test --workspace` 990 条、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all -- --check` 全通过。

## [0.2.0] - 2026-12-09

Rust 版首个 GitHub Release 出包：`bsend.exe`、`bsend-gui.exe` 和 `SHA256SUMS.txt`。

### Fix — 上传前认领本地同站旧种，不再等站点回 existed（2026-12-09）

- 真发前先查索引：同名内容如果已经用另一个内容键在目标站有 `seeding` / `assisted` / `reseeded` / `published_checking_seed` / `published_awaiting_review` / `candidate_pending` / `published_review_rejected` 的格子，直接按“本地已有同站种子”跳过上传，写 `manual_check_pending`，note 带旧内容键和旧详情页；不再把同一内容重投一遍。
- 只认同名；名称不同不认领，避免同名不同版本互相覆盖。当前内容键自己不算旧种。
- 现场来源：pthome《伪装者》预检只查站内，没看本地旧覆盖；真发回“该种子已存在”。覆盖记录里 `m:6670…` 早就是 pthome `seeding`，草稿却用 `h:0ff0…`，两条内容键没并到一起。新增 1 条索引单测覆盖命中、站不匹配、名称不同、当前键四种情况。
- 实机回放：重建 release CLI 后对 pthome 草稿再跑 `reseed --draft 52 --yes`，上传前直接拦下，输出“本地同名内容已在 pthome 有旧记录（已做种，内容键 m:6670…，旧记录没有详情页 URL）；不重复上传”，没有再 POST。`cargo test --workspace` 985 条、`cargo clippy --workspace --all-targets -- -D warnings` 全通过。

### Performance — qB 快照拆基础 + 补丁，有变更也不再重写 17 MB（2026-12-09）

- `dataDir/qb-sync/` 从“一份 17 MB 快照”改成“基础快照 + 补丁日志”：`qb-sync-*.torrents.json` 存全量，`qb-sync-*.patches.json` 存自快照以来的变更/删除。日常扫描有变更只写补丁（KB 级），补丁累计超过 4 MB 才压实成新基础快照。
- 回包只改了 BoxSend 不关心的字段（如上传量、分享率）时，补丁为空，只推进 rid，不写补丁文件；qB `full_update` 时整体替换并重建基础快照。
- 基础快照和补丁日志带同一代次号；代次不匹配、补丁损坏、补丁缺失都回退全量，不拼残缺缓存。缓存版本升到 2，升级后第一次扫描全量重建一次。
- 实机基准（43,294 条种子）：第一轮全量建缓存 20.2 秒、写约 16.5 MiB；第二轮 439 ms、写盘 0 KB；第三轮 3.0 秒（qB 回包慢）、写盘 0 KB。写入路径的 16.5 MiB → 0/几十 KB 是这一轮的主要收益。
- 新版 CLI 实机 `scan` 复验：第一次从 v1 缓存全量重建，13 秒、基础快照 17,344,023 字节；第二次 0 秒、只有补丁从 94 字节增到 1,382 字节，基础快照 mtime 不变，确认真实变更路径只写 KB 级补丁。
- 新增 2 条单测：基础快照 + 补丁合并（更新/新增/删除）后内容正确、代次一致；补丁压实阈值边界。`cargo test -p bsend qb` 39 条、`cargo test --workspace` 983 条、pytest 99 条 + 14 subtests、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 全通过。

### New — `bsend doctor` 只读体检 qB 日志与 tracker（2026-12-09）

- 新增 `bsend doctor [--json]`：读 qB 版本、缓存种子数、执行日志（最多 2 万条），统计警告/严重条数、“系统唤醒后重新广播”次数（最近 60 分钟单独计数），列出最近 5 条告警；再按覆盖记录里 `published_checking_seed` / `candidate_pending` 的格子逐 hash 查 tracker，最多列 10 条。全程只读，不改 qB 设置、不发站内信。
- 新增 `QBittorrent::log_entries`（`/api/v2/log/main`）和 `doctor` 模块（日志汇总、唤醒判读）。5 条单测：级别统计、旧唤醒不计入窗口、英文唤醒文案、告警只留最近 5 条、无唤醒不出判读。
- 实机 2026-12-09 13:20 左右：qB 43,294 条种子，日志 20,000 条里警告 6、系统唤醒重播 15 次（最近 60 分钟 0 次）。这与当天早上 tracker 长时间 `status=1` 的时间段吻合：qB 每次系统唤醒都会向全库重播，四万多条种子的 announce 排队时，单条种子看起来就像“没联系上”。命令只摆日志事实，不替站点下“被封/未封”的结论。
- 唤醒判读明确不建议反复重启 qB：每次重启又会重播一轮，只会让队列更长。
- 待核验清单补了 `published_awaiting_review`：已发布但站点还在审、种子已经挂回 qB（有 `verify_hash`）的格子也会检查 tracker；没挂回的不查，避免拿同内容的别的种冒充目标种。新增 1 条筛选单测。

### Performance — 空跑扫描不再重写 22 MiB 索引（2026-12-09）

- `last_seen` 是历史字段，全仓库没有读取点，之前却每次扫描都刷新 4 万多条成员，逼着 `scan` / GUI 扫描每轮把 22 MiB 的 `coverage.json` 整份重写。现在成员元数据只有路径/分类/tracker/hash v2/added_on 真的变化才更新，`last_seen` 每天最多刷一次。
- `merge_scan` 返回 `ScanDelta.changed`：只有新内容、新成员、成员消失、归档、元数据变化才算索引变了；空跑只读不写，终端显示“索引无变化，跳过重写”。
- 真实索引 `coverage-bench`：43,275 条成员、23.6 MB（22.5 MiB），加载 85 ms、保存 125 ms、空跑合并 73 ms，`idle_changed=false`。空跑省掉 125 ms 保存和 22 MiB 写盘；按每天多次扫描算，磁盘写放大基本归零。
- `scan` 实机回归：qB 正在持续下载新种，49 条新内容时 5.7 秒、2 条时 1.1 秒、1 条时 1.15 秒；这些都是真实变更路径。索引没变时走短路径，不再写文件。
- 新增 2 条索引单测：空跑不标脏、元数据变化必标脏；`cargo test -p bsend` 900 条、`cargo test --workspace` 975 条、pytest 99 条、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 全通过。

### Performance — qB 种子清单改增量同步缓存（2026-12-09）

- `scan` / `run` / `autopost` / GUI 扫描不再每次都拉 92 MB 的 `/torrents/info`，改走 `dataDir/qb-sync/` 里的 `sync/maindata` 增量缓存。快照只存 BoxSend 要用的种子字段（17.3 MB），游标单独存 SID + rid；第一次冷启动全量，之后只取变更。
- 实机 43,163 条种子实测：冷启动 13.5 秒（约 98 MB）；有几百条变更时 0.4–0.9 秒（约 100–200 KB）；完全空跑 0.12 秒（9 字节），相对冷启动约 110 倍，传输量降到约 0.00001%。
- 增量对象只带变化字段，合并时保留旧 `name` / `save_path` / `tags` 等字段；qB 回 `full_update: true` 时整体替换快照，避免已删种子残留；`torrents_removed` 会同步删除。
- 缓存损坏、SID 失效、qB 不支持 `sync`、新种缺 `name/size` 时都自动回退 `all_torrents()` 全量列表，失败关闭，不返回残缺清单。新增 `qb-sync-bench` 示例和 6 条单测（字段保留、增删合并、残缺增量拒绝、残缺全量拒绝、full_update 替换、快照写失败不推进游标）。
- 实机 `bsend scan` 回归：缓存预热后第一次 2 秒（新增 164 条内容），紧接着第二次 1 秒；同一台机冷启动光拉 qB 清单就要 13.5 秒。`cargo test -p bsend` 898 条、`cargo test --workspace` 973 条、pytest 99 条、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 全通过。

### Performance — 上传前冲突检查改单 hash 查询（2026-12-09）

- `reseed` 上传前查“新种 hash 是否已在 qB”不再拉全量 `torrents/info`。现役 43,163 条种子时，全量回包 92,082,669 字节，实测 7.0–18.7 秒；改成 `/torrents/info?hashes=<新hash>` 后回包 2,173 字节，实测 0.014–0.019 秒，约 460 倍，单次少传约 92 MB，流量降到约 0.002%。
- 新增 `QBittorrent::torrent_exists`：只把回包里 hash 与目标一致的记录算命中；HTTP 非 200、回包不是数组都直接返回错误，上传继续 fail-closed，不会把“查不到”当成“下载器里没有”。
- 新增 `torrent_exists_checks_only_requested_hash` 和 `torrent_exists_fails_closed_on_http_error`；`cargo test -p bsend` 892 条、`cargo test --workspace` 967 条、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 全通过。

### Fixed — 北洋园候选链路补三处字段/门禁问题（2026-12-09）

- **简介 `[mediainfo]` 不再被独立栏规则剪掉**：北洋园上传页有 `technical_info` 独立栏时，通用“有独立栏就剪简介 MediaInfo”会把站规要求的 `[mediainfo]` 整段替换成只剩图片，门禁再判“没有 [mediainfo]”形成死循环。`apply_site_rules_tail` 对 `mediainfo_before_images` 站点跳过这一步。
- **第一张图位置改成绝对偏移**：`first_image_pos` 第二次及以后查找时用的是切片内相对位置，第二张图的偏移 0 会冒充“第一张图在开头”，把前面的 `[mediainfo]` 判成在图后。已按 `from + p` 计算，并新增多图回归。
- **剧集 `cname` 不再取版本说明方括号**：`国产剧--伪装者[无台标完整版 全41集1080P]` 旧逻辑把方括号里的版本说明当中文名；现在跳过版本/画质类方括号，并从 `--` 后、`[` 前取真正片名，落 `cname=伪装者`。维护脚本 `scripts/edit-seed.py` 的 `chinese_name_from_subtitle` 同步这条规则。
- 2026-12-09 北洋园真发《伪装者》落候选 [656010](https://www.tjupt.org/details.php?id=656010)：`The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`，`cname=伪装者`、`specificcat=大陆`、3 张图、MediaInfo 在截图前；候选种已下回 qB，但 tracker 未回包、站点仍 0 做种者，状态 `candidate_pending`，不是正式发布。
- 全量 Rust 测试 965 条（核心库 827、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），维护脚本 Python 测试 99 条；`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。

### Fixed — 北洋园错误页按明确拒绝记失败（2026-12-09）

- `extract_upload_error` 新增 `<h2>错误！</h2>` 错误页识别：正文出现“系统检测到以下禁止发布的内容”或“规则编号”时直接返回 `站点拒绝：…`，不再落到 `HTTP 200 未识别的返回` 和 `posted_unresolved`。
- 2026-12-09 真发北洋园《周星驰作品合集》时站点按规则 47 拒绝（原因：MNHD码率过低禁止发布）。旧逻辑把这条记成“待人工确认”；已改为明确拒绝，未重投、未挂 qB。
- 新增 `h2_error_page_is_site_rejection_not_unknown`；全量 Rust 测试 962 条（核心库 824、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。

### Fixed — 人工 pull 的 Seeding 格子能用 verifyHash 找回详情页（2026-12-08）

- `seeding_candidate_kind` 不再只让 `Verifying + verify_hash` 走找回：人工 `bsend pull` 留下的 `Seeding` 格子只要带 `verify_hash`，没有详情 URL 也按名称+总大小检索、下载站点种核对 info hash，找到就写回 URL，不再直接归“需人工补记录”。
- 找回没命中、额度不足或普通失败时按原状态保留并写日志，不会把 `Seeding` 误写成 `Verifying`；找回时详情页明确 404 才落 `gone_from_site`。
- 新增 `manual_pull_seeding_with_hash_is_recoverable_not_manual` 和更新 `seeding_candidate_kind_separates_url_recover_and_manual`；全量 Rust 测试 961 条（核心库 823、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。

### Fixed — 北洋园评论要求进入发种流程、脚本和门禁（2026-12-08）

- `finalize_tjupt_fields` 的主标题中文名改为先取副标题名称区第一段（与 tjupt `cname` 同源），不再先拿简介 `◎片名`。实际 654512 的 `◎片名 坠入` 在 `◎译名 坠落` 前面，先拿 `◎片名` 会把该留的 `坠入` 删掉。
- `gates.rs` 新增两条 tjupt 代码硬规则：`mediainfo_before_images`（`[mediainfo]` 块必须在第一张图之前）和 `subtitle_no_main_names`（副标题名称区不得重复主标题中英文名）；配置写 false 也关不掉。`evaluate_publish_gates` 改看最终提交的 `small_descr` / `descr`，不再拿源页旧值误判。
- `scripts/edit-seed.py` 新增 `--tjupt-finalize` 和 `--mediainfo-file`：清理旧 MediaInfo 块、把新块插到第一张图前、去掉副标题重复片名；北洋园编辑页动态加载的 `cname`/`ename`/`district` 会先拉 `showcategorydetail.php?torid=<id>` 回填，漏了 `takeedit.php` 会报“有项目没有填写”。
- 新增回归 `tjupt_gate_sees_finalized_subtitle_and_mediainfo`、门禁单测和 15 条 Python 纯函数测试；全量 Rust 测试 960 条（核心库 822、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 2026-12-08 晚已实际修改北洋园 [654512](https://www.tjupt.org/details.php?id=654512)：副标题去掉 `坠落` / `The Fall`，简介只留 1 个 `[mediainfo]` 块并放在首图前；详情页仍 `@待审核`，站点显示 1 个做种者，同伴表看到 `Schalkiii`。没有发评论、没有给管理发 PM。

### Fixed — 未知站点不再逐格刷日志和虚增 errors（2026-12-08）

- 做种核验收集候选时，配置里没有的站点按站点聚合：多个内容、多个残留格子只打一行汇总日志（形如 `跳过 1 个未知站点（ghost×2），共 2 个格子`）。
- `summary.errors` 改为每个未知站点只加 1，不再随格子数增长；可正常核验的站点不受影响，仍会进入候选。
- 新增 `unknown_sites_are_logged_once_per_site_and_keep_checkable_cells`：同一未知站点两个格子、另一个未知站点一个格子、再带一个可查的 tjupt 格子，断言只打一行、`errors=2`、可查格子仍在。
- 全量 Rust 测试 958 条（核心库 820、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22）；`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。

### Fixed — 北洋园副标题去重覆盖无尾部和数字片名（2026-12-08）

- `tjupt_subtitle_without_main_names` 不再要求副标题里必须有 `|` 尾部：没有尾部时整段都是名称区，重复的中英文主标题照样删；名称区全是重复名时只保留尾部，不再把原文放回去。
- 名称分隔同时接受 `/` 和全角 `／`。
- `main_english_name` 改为按点、下划线、空格切词，跳过开头的中文词，四位年份只在已经收集到字母词后截断；`1917.2019.2160p`、`2012.1080p` 这类数字片名能正确得到 `1917` / `2012`，空格分隔的 `The Fall 2006` 也能得到 `The Fall`。
- 新增 `tjupt_subtitle_dedupes_without_tail_and_full_duplicate`：覆盖无尾部、全重复只留尾部、数字片名、全角斜杠四种情况。
- 新增 `tjupt_mediainfo_replaces_old_blocks_and_handles_html_images`：真正构造旧 `[mediainfo]` 和 `[quote][b]MediaInfo[/b]` 块，断言只留一份、旧内容清掉、图片保留；同时覆盖 HTML `<img>` 和无图片追加两种分支。
- 全量 Rust 测试 957 条（核心库 819、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22）；`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。

### Fixed — 详情接口 200 解析失败不再误判为 404（2026-12-08）

- `PeergoClient::torrent_info` 现在只在 HTTP 404 时返回 `None`；200 但回包缺 `id` 或标题时直接报“详情接口回包缺少 id 或标题”，不再把解析失败当成“站上已删除”。
- `seeding_page_for_id` 保持“`None` 才是 404”的语义；解析错误走 `errors`，格子不动，不会误写 `gone_from_site`。
- 新增 `detail_200_parse_failure_is_not_no_such_torrent`：本地 mock 依次回 200 `{}` 和 200 缺标题，断言都不是 `NoSuchTorrent`；原 404 用例继续保留。
- 全量 Rust 测试 955 条（核心库 817、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22）；`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- `doc/OPERATIONS.md`、`doc/SITES.md` 补明“200 但回包缺 id/标题算这轮没结论，不落 gone”。

### Fixed — 北洋园候选简介把 MediaInfo 放截图前并清掉副标题重复名（2026-12-08）

- 新增 tjupt 专用收尾 `finalize_tjupt_fields`：简介里的 MediaInfo 改成 `[mediainfo]...[/mediainfo]`，插到第一张 `[img]` / `<img` 之前；已有的 `[mediainfo]` 或通用 `[quote][b]MediaInfo[/b]` 块先移除，避免重复。
- 副标题名称区按简介 `◎译名/中文名` 行和发布名年份前的英文名去掉同名主标题；`| 4K | 类型 | 导演` 等尾部信息保留，别名保留。
- 新增 `tjupt_candidate_puts_mediainfo_before_images_and_dedupes_subtitle`，锁定 MediaInfo 在首图前、副标题不含 `坠落` / `The Fall`、别名和 4K 仍在。
- 全量 Rust 测试 954 条（核心库 816、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22）；`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 北洋园 654512 当时只做只读核对；评论要求的站上修改已在 2026-12-08 晚的后续条目完成，没有发评论或 PM。

### Fixed — 配置里没有的站点不再计入 `needs_manual`（2026-12-08）

- `check_seeding` 先把配置里的站点建成 `known` 集合，候选筛选出结果后先查站点是否还在配置里；配置里已删除的旧站点只记“跳过，配置里没有这个站点”并计入 `errors`，不再被算进 `needs_manual`，也不会先打一条“需人工补记录”的误导日志。
- 只读回放：临时副本给 10571 加一个 `ghost` 站点的 `Verifying` 格子（无 URL、无 `verifyHash`），`followup --sites ghost --limit 0 --seeding-limit 1 --dry-run` 输出“跳过 ghost：配置里没有这个站点”，做种核验显示“打不开 1、需人工补记录 0”；回放后临时副本已还原。
- 补单测 `unknown_site_does_not_count_as_needs_manual`：未知站点 + `Verifying` 无 URL 无 hash，断言 `needs_manual == 0`、`errors == 1`，日志含“跳过 ghost”。
- 全量 Rust 测试 953 条（核心库 815、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22）；`doc/OPERATIONS.md`、`doc/SITES.md` 同步补一句未知站点不进 `needs_manual`。

### Changed — 缺 URL 的应查格子统一进 `needs_manual`（2026-12-08）

- `seeding_candidate_kind` 不再只对 `Verifying` 报“需人工补记录”：只要 `should_check_seeding_cell` 为真、没有非空详情 URL，又不是 `Verifying + verifyHash` 可走接口找回的，统一返回 `NeedsManual`。覆盖 `Seeding` 人工 `pull` 带 `verifyHash`、`Reseeded` / `Assisted` 缺详情 URL 两类以前会静默消失的格子。
- `needs_manual` 日志改成“缺详情 URL，<状态>，需人工补记录”，不再一律写“保留 Verifying”；状态用现有 `CoverageStatus::label()`。
- `review::tests::seeding_candidate_kind_separates_url_recover_and_manual` 的期望同步改成 `NeedsManual`，并补 `Reseeded` 无 URL、`Reseeded/Assisted` 带 hash 无 URL 的断言；全量 Rust 测试仍 952 条（核心库 814、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- `doc/OPERATIONS.md`、`doc/SITES.md` 的 `needs_manual` 说明同步补上这两类；只读回放：临时副本把 10571 改成 `Seeding`、清空 URL、保留 `verifyHash`，`followup --sites rousi --limit 0 --seeding-limit 1 --dry-run` 输出“缺详情 URL，已在做种，需人工补记录”，做种核验显示“选出 0 条，需人工补记录 1”；回放后临时副本已还原。

### Fixed — 肉丝接口找回遇到详情 404 也落 `gone_from_site`（2026-12-08）

- 第 5 轮只覆盖了 `state=deleted` 的删除分支：接口找回时 `seeding_page_for_id` 把详情 404 当成 `Ok(None)`，调用方只记“还没找回”，`Verifying` 会每轮重复检索、下载、请求详情，`summary.gone` 少计。现在 `seeding_page_for_id` 直接把 404 转成 `NoSuchTorrent`，普通做种核验和缺 URL 找回走同一条映射，调用方按既有 `gone_note_from_recovery` 落 `gone_from_site`。
- 新增 `reseed::spa::tests::recovery_detail_404_maps_to_no_such_torrent`，用本地 mock 会话和详情接口断言 404 被识别为 `NoSuchTorrent`；全量 Rust 测试 952 条（核心库 814、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 只读回放：临时副本把 10571 的详情 URL 改成不存在的 `999999999`、状态改 `verifying`，`followup --sites rousi --limit 0 --seeding-limit 1 --dry-run` 输出“站上已找不到（Bitter Moon … → rousi）”，做种核验显示“站上没有 1”；回放后临时副本已还原。
- `doc/OPERATIONS.md`、`doc/SITES.md` 原本就承诺“找回时详情接口明确 404 或 `state` 已删除都落 `gone_from_site`”，本轮只让代码与文案一致，没有改承诺。

### Changed — 做种核验单列“需人工补记录”（2026-12-08）

- `SeedingCheckSummary` 新增 `needs_manual`；既没详情 URL、也没 `verify_hash` 的 `Verifying` 格子不再混进 `selected` / `pending`，单独计数，CLI 输出“需人工补记录 N 条”。
- 自动发种日志同步加这一项；只有这类格子时也会输出汇总，不再被 `selected == 0` 直接吞掉。
- 全量 Rust 测试 951 条（核心库 813、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 只读回放：无 URL、无 `verifyHash` 的 rousi 格子 dry-run 输出“选出 0 条，查了 0 条；…需人工补记录 1”，日志仍点名 Bitter Moon 和 rousi。回放后临时副本已还原。

### Changed — 做种核验候选筛选抽成可测函数（2026-12-08）

- `check_seeding` 开头“要不要查、查 URL、走找回、还是需人工补记录”的判断抽成 `seeding_candidate_kind`；有 URL 走详情页，校验中只有 hash 走接口找回，校验中既没 URL 也没 hash 报“需人工补记录”，其他状态不进候选。
- 新增 `review::tests::seeding_candidate_kind_separates_url_recover_and_manual`，覆盖四种去重和两个跳过分支；第 6 轮的可见性行为不再只靠 dry-run。
- 全量 Rust 测试 951 条（核心库 813、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 只读回放与第 6 轮一致：无 URL、无 `verifyHash` 的 rousi 格子仍输出“需人工补记录”，做种核验显示“选出 1 条，查了 0 条；还在等 1”。

### Fixed — 做种核验不再静默跳过缺 URL 且缺 verify_hash 的格子（2026-12-08）

- `followup` 的做种核验以前在筛选阶段就把“没有详情 URL、也没有 `verify_hash`”的 `Verifying` 格子丢掉，输出里看不到；现在会记一条“缺详情 URL 也缺 verify_hash，保留 Verifying，需人工补记录”，并计入 `selected` 和 `pending`，不再无声消失。
- 行为不变：这种格子不发请求、不改覆盖记录，仍保留 `Verifying`；只是从看不见变成能看见，方便人工补 URL 或 hash。
- 验证：全量 Rust 测试 950 条（核心库 812、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 只读回放：把临时数据副本里 10571 的 rousi 格子改成 `verifying`、清空 URL 和 `verifyHash`，`followup --sites rousi --dry-run --limit 1 --seeding-limit 1` 输出“缺详情 URL 也缺 verify_hash，保留 Verifying，需人工补记录（Bitter Moon … → rousi）”，做种核验显示“选出 1 条，查了 0 条；还在等 1”。回放后临时副本已还原。

### Fixed — 肉丝缺 URL 找回遇到站上已删除时落 `gone_from_site`（2026-12-08）

- `followup` 对只剩 `verifyHash` 的肉丝格子做接口找回时，如果详情接口明确返回 404 或 `state` 已是删除/移除，不再只记本轮错误、把状态留在 `Verifying` 无限重试；现在写 `gone_from_site`，note 说明“站上已找不到这条种子（做种核验找回：…）；qB 里的残留由人决定删不删”。
- 只有 `NoSuchTorrent` 才算站上删除；HTTP 500、超时这类普通错误仍记本轮失败，状态不动，下一轮再试。
- 新增 `review::tests::only_no_such_torrent_counts_as_gone_on_recovery`；全量 Rust 测试 950 条（核心库 812、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。

### Fixed — 肉丝缺详情 URL 的做种核验找回走接口（2026-12-08）

- `followup` 对 `apiKeyStyle=peergo` 且只剩 `verifyHash`、没有详情 URL 的做种核验格子，不再用 NexusPHP 的搜索和 HTML 详情页：先按内容名+总大小调 `GET /api/v1/torrents?query=...` 检索，命中后下载 `/api/v1/torrents/{id}/download` 核对 info hash，只有 hash 一致才把详情 URL 写回账本，再读详情和同伴接口。
- 搜索无命中、hash 不一致都返回 `None`，保持 `Verifying` 下一轮再试；下载或接口错误才记本轮失败。检索、命中、hash 不一致和详情 404 都有日志，排错不用猜。
- 新增 `reseed::spa::tests::torrent_page_from_info_builds_api_download_and_current_user`；全量 Rust 测试 949 条（核心库 811、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 只读回放：把临时数据副本里 10571 的 rousi 格子改成 `verifying`、清空 URL、保留 `verifyHash`，`followup --sites rousi --dry-run` 能从接口检索到同名同大小条目、下载核对 hash 后写回 `https://rousi.pro/torrents/10571`，随后照常给出“站点同伴表 0 个做种者，待复核”，没有走 SPA HTML。回放后临时副本已还原。

### Fixed — 肉丝 SPA 做种核验改走接口（2026-12-08）

- `followup` 的发布后做种核验对 `apiKeyStyle=peergo` 的 SPA 站不再抓外壳 HTML：详情读 `GET /api/v1/torrents/{id}` 的 `title`、`total_size_bytes`、`state`、`uploader_display_name`，同伴表读 `GET /api/v1/torrents/{id}/peers` 的 `seeding_connections`、`username` / `display_name`，按会话用户名核对当前账号。
- 详情接口 404 转成 `NoSuchTorrent`，落“站上已没有”；接口 500、空 `items`、同伴表暂时没刷新都只算“这轮没结论”，不把已确认的 `reseeded` / `assisted` 降级。普通 NexusPHP 站仍走详情页和 `viewpeerlist.php`。
- 新增 `sites::peergo::tests::torrent_info_and_peer_summary_parse_detail_api`、`reseed::spa::tests::peergo_state_maps_to_review_marks_and_missing` 两条回归；全量 Rust 测试 948 条（核心库 810、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 只读回放用临时数据副本跑 `followup --sites rousi --dry-run`：10571《Bitter Moon》标题从接口正常读出，同伴接口返回 0 个做种者，结论留在待复核，不再出现“打不开详情页”。原数据目录当时被每 6 小时的定时回访锁占用，没有打断它。

### Fixed — 站内判重漏掉技术参数换序（2026-12-07）

- 目标站标题把 `1080p Bluray` 换成 `Bluray 1080p` 时，严格归一化互含会漏判。`check_target_duplicate` 的站内检索改为同大小下的词元容忍匹配；大小仍卡 0.01 个显示单位，关键编码、分辨率、季集字元对不上仍不命中。
- `S01E01-E41`、`S01-S13` 这类连写季集/季范围现在按季集形状识别，relaxed 模式不能把不同集数范围误判成同一条。
- 新增 3 条回归（GTK 7696 换序标题、不同集数范围同大小反例、CSAUTO/工具签名清洗），全量 Rust 测试 941 条（核心库 805、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- `CSAUTO`、`工具自动发布` 这类源站工具签名引用块也按跨站残留清掉；pthome《黑夜告白》预检简介不再带 `By CSAUTO`，pthome 上传页没有候选提示。
- 修复后 GTK《大侦探波洛》预检从 `ready=true` 变为 `ready=false`，阻断指向 https://pt.gtkpw.xyz/details.php?id=7696&hit=1；未上传、未写覆盖。
- 真实发布：麒麟《Aquarela》https://www.hdkyl.in/details.php?id=486911 ，1080p Blu-ray AVC TrueHD 7.1-DIY@TTG，28.26 GB，4 张图，标签 DIY/中字/Blu-ray；站点页面仍“未审”，种子已挂回 qB 校验 100%，tracker 还没回包，覆盖记 `published_awaiting_review`。

### Fixed — 大青虫电视剧标题与 pthome 禁发组（2026-12-07）

- 大青虫的电视剧标题规范是“名称 [年份] S**E**”。`title_for_site` 对 `cyanbug` 补发行年份；副标题写“全 N 集/共 N 集”时再补 `S01E01-EN`，已有 `SxxExx` 不重复补。`fill_cyanbug_quality_fields` 在 `team_sel[4]` 为空/0 且选项有 `Other` 时回填，不能把“请选择一项”直接提交。
- `has_episode_marker` 现在能识别 `S01E01` 这类连写季集标记；旧逻辑只认 `S01` 后面不是字母，遇到 E 会漏判，可能重复补季集。
- pthome 的 `rules.php` 明写禁发 FGT、HDHome 任一官组、Mp4Ba、RARBG 的资源。`rules_for("pthome")` 把 `fgt`、`hdhome`、`mp4ba`、`rarbg` 加进 `banned_keywords`，`G4 禁发词` 在预检和真发前直接拦。2026-12-07《怪宴》`DiY@HDHome` 被站点退回后已按这条收口，不再重试。
- 新增 4 条回归用例（大青虫年份+季集、已有 SxxExx 不重复、大青虫 Other、pthome 禁发组门禁），并在现有配置测试里补 pthome 禁发词断言；该次提交时全量 Rust 测试 938 条（核心库 802、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 真实发布：大青虫《伪装者》全 41 集 https://cyanbug.net/details.php?id=109308 ，标题 `The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`、3 张截图、制作组 Other；站点页面仍“未审”，种子已挂回 qB 校验 100%，tracker 还没回包，覆盖记 `published_awaiting_review`。

### Fixed — 城市 13 标题地区顺序与制作组 Other（2026-12-06）

- 城市 13 的实站标题把地区放在片源前（`1080p USA Blu-ray AVC ...`），`normalize_title_for_site` 里的 `longpt_region_before_source` 改名为 `region_before_source`，对 `longpt` 和 `city13` 都执行；通用“分辨率 → 片源 → 地区”顺序不再套到这两站。
- 城市 13 上传页的 `team_sel[4]` 默认是 `0`（请选择一项）；`fill_city13_quality_fields` 在字段为空或 0、选项里有 `Other` 时回填，不再把制作组留空。
- 新增 `city13_fills_other_team_when_group_not_listed`，原 LongPT 标题测试扩成 `longpt_and_city13_move_region_before_source`；全量 Rust 测试 934 条（核心库 798、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 真实发布：城市 13 连发五条（《鬼妈妈》BD50 88900、《苦月亮》原盘 88901、《下一个素熙》法国版原盘 88902、《Liar Game》S01 4K 88903、《怪宴》DIY 原盘 88904），青蛙《Liar Game》S01 4K 209982，HDVideo《广告狂人》S01-S07 79604；七条都挂回 qB 校验 100%，站点页面仍“未审”，覆盖记 `published_awaiting_review`。

### Fixed — UBits 简介缺海报被退（2026-12-06）

- UBits 383138《天才瑞普利》只放 3 张截图，被管理员退“保持做种到完成出种；缺海报图，帮你改了，后续可以参考这个格式”。UBits 的海报是简介里的 `[ptgen]https://movie.douban.com/subject/<id>/[/ptgen]` 在详情页渲染出来的，不是独立的 `<img>` 字段；管理员改后的编辑页就是 `[quote] + [ptgen] + 3 张 pixhost 截图`。
- 源页有豆瓣 id 时，`reseed/form.rs` 的 `rewrite_ubits_ptgen_descr` 会把简介整理成“转载/制作声明 + `[ptgen]` + 截图”，保留已有 ptgen，删掉重复的 `◎` 字段和剧情；`image_split_counts` 把 ptgen 记 1 张海报，简介里的 `[img]` 全算截图。
- `SiteRules` 新增 `require_ptgen`，`rules_for("ubits")` 默认打开；`G3 豆瓣海报` 只在源页有豆瓣 id 时要求 ptgen，没有豆瓣条目的内容仍按“海报 + 3 张截图”的图片下限判断。UBits 图片下限改为 3 张截图 + 1 张海报。
- 删图后遗留的连续空行会压成一个空行，不再把一张死图剪掉后留一长串空白。
- 383138 覆盖记录补上“缺海报图，管理员已帮改成 ptgen 格式”，状态仍是 `published_review_rejected`，qB 继续做种等完成/复审，不重发、不私信。
- 全量 Rust 测试 933 条（核心库 797、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。

### Fixed — 候选/待审状态挂回时被覆盖（2026-12-05）

- `bsend pull` 现在读详情页的审核标记：候选种、未审种、被拒种挂回 qB 后仍分别记 `candidate_pending` / `published_awaiting_review` / `published_review_rejected`，不再被挂回结果的 `Verifying` 改写成“做种待确认”；做种是否确认只写进 note，原来的 `verifyHash` 保留，下一轮还能继续核对 tracker。
- `bsend reseed` 的挂回分支同样按页面审核结论写格子，候选/待审/拒绝在“校验到 100%、tracker 未回包”时也不会丢掉审核状态。北洋园 655183/655185、hdfans 288748 是现场。
- 按站列草稿时，CLI 提示改为 `bsend reseed --site <site> --draft N`；不带 `--site` 的 `--draft N` 会落到全局列表第 N 条，2026-12-05 已因此把 Mad Men 辅种到 tjupt 356456。真实发种优先用 `--only <名称片段>`。
- 全量 Rust 测试 927 条（核心库 791、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 19、GUI 22），`cargo fmt` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。

### Fixed — 源种禁转/限转门禁（2026-12-04）

- 解析源页时新增种子级转载权限判定：标题/副标题的 `[禁转]`、`[限转]`、`禁止转载` 等字样，详情表「禁止转载/禁转/限转 = 是」、NexusPHP「标签」行里的整词、pter 的 `tag_exclusive=yes` 标签链接，以及简介开头单独一行的声明，都会记成禁转或限转。
- `G4 转载权限` 对禁转和限转都 Block；真实发种在目标站判重前就停下，禁转还会把内容索引的 `forbid_reseed` 置 true，后续自动发种不再尝试这条内容。站点页脚的“转载本站禁转资源…”和 PTSbao 的“带限转标签的种子…”是通用提示，不参与判定，避免把所有种子误拦。
- 46 个自动发种站重新扫描规则/FAQ，45 个能读到页面（hdbao 整站 500，暂时读不到）；hdvideo、ptcafe、panda、pthome、ubits、tjupt、city13、nanyang、audiences 都写明带禁转标签或未允禁转的资源不能转载。扫描结果在 `%LOCALAPPDATA%\BoxSend\evidence\site-rules-scan-20261204.json`，奥申补扫结果在同目录 `site-rules-scan-20261204-oshen.json`（规则和 FAQ 都没有禁转/限转条款）。
- 新增 4 条回归测试（标签链接、详情行、标签行、真实 pter/monika 页面，以及门禁对禁转/限转/无标记的三态）。全量 Rust 测试 918 条，核心库 782 条。

### Fixed — 观众站合集门禁（2026-12-04）

- audiences 的 `rules.php` 明确只允许 Untouched 原盘合集，原盘 DIY/Remux/Encode/WEB-DL 合集一律不收；《大侦探波洛》`S01-S13 Collection 1080p Bluray x265 10bit` 是多季 Encode 合集，2026-12-04 被管理员按“禁转合集”删除，详情页已提示没有该 ID，覆盖记录改 `gone_from_site`。
- `SiteRules` 新增 `collection_untouched_only`，`rules_for("audiences")` 默认打开；`gates.rs` 新增 `G4 合集规则`，标题含 Collection/合集/套装/多季范围时，若不是 Untouched 原盘/BDMV/ISO 或带 x264/x265/HEVC/REMUX/DIY/WEB-DL 痕迹，直接 Block。单季和非合集不受影响。
- 新增 3 条门禁测试和 1 组 `rules_for` 断言，覆盖 Encode 多季合集阻断、单季放行、Untouched 原盘合集放行、未配置站点不加这道门禁。

### Fixed — 长路径 MediaInfo、自动候选与地区下拉（2026-12-04）

- MediaInfo.dll 在 Windows 上打不开超过 MAX_PATH 的代表文件：打开前给绝对路径加 `\\?\`、UNC 加 `\\?\UNC\`，相对路径和已有前缀不动；itzmx 的周星驰合集代表文件 267 字符，修复后同一草稿能生成 8324 字节 MediaInfo 并自动截 4 张图。
- 普通上传不再把“站点按账号等级/候选积分自动放进候选区”误判成正式发布：回包出现候选页跳转、候选提示页或详情页“候选种子”结构时，统一返回 `candidate: true`、不下载、不挂 qB，等站点审核。UBits 这类不要求 `waitcheck` 的站也能兜住。
- 地区下拉优先用简介里的“产地/国家/地区”元数据，不再被片名别名“绝世天劫(港)”和 MPAA 分级“IIA(香港)”带偏；UBits 的《绝世天劫》草案 `source_sel[4]` 从 2 中国香港修正为 4 欧美。
- 新增 6 条回归测试（长路径前缀、自动候选、地区元数据，以及 `reseed`/`preflight`/`upload-api`/`followup`/`autopost`/`pull` 的入口分派、cookie 备份恢复和 CookieCloud 失败降级），全量 Rust 测试 911 条；`cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。CI 行覆盖 82.00%，`post.rs` 68.90%、`commands.rs` 63.76%、`main.rs` 95.24%。
- 低发种站真实提交：藏宝阁《大侦探波洛》全集 https://cangbao.ge/details.php?id=44554 （未审，qB 校验 100%）；龙之家《金枝欲孽》4K https://www.dragonhd.xyz/details.php?id=49427 （页面正常，qB 校验 100%，tracker 尚未回包）。同轮继续发藏宝阁《伪装者》全 41 集 https://cangbao.ge/details.php?id=44556 （未审，qB 校验 100%，回访确认仍在做种）、龙之家《诈欺游戏》全一季 4K https://www.dragonhd.xyz/details.php?id=49428 （页面正常，qB 校验 100%，tracker 尚未回包）。UBits《绝世天劫》因目标站规则明确黑名单 CMCT 放弃。

### Added — 候选提交受控入口与真实候选（2026-12-04）

- `bsend reseed --candidate --yes` 现在可以走受控候选提交：候选模式要求上传页明写“只能进候选区”，并且确有 `waitcheck` 复选框；已有 `waitcheck=0` 时强制改成 `1`。提交成功后落 `candidate_pending`（候选待审），不下载、不挂 qB、不占正式发种额度；普通模式遇到只能进候选区的上传页仍由 `G1 发布入口` 拦住。
- 候选模式只认候选证据：回包没有候选页跳转、没有详情表“候选种子”标记时，按“候选提交结果未确认”落候选待审，绝不掉进正式发布分支去下载挂 qB；候选详情页也认 `rowhead` 里的“候选种子”，导航/侧边栏的同名字样不算。
- 候选回包识别补了 `details.php` 详情页：页面写“候选种子 / 种子状态为候选 / 種子狀態為候選”时按候选处理，不再把候选误判成正式发布；上传结果新增 `candidate` 标记，CLI/GUI 文案同步。
- 候选状态进入回访：`followup` 会打开候选详情页，页面仍标候选就继续等；候选放行后走同一条 `settle` 路径把站点种子挂回 qB。`CandidatePending` 现在和等审核/审核没过/站上已没有一起算审核相关状态。
- 2026-12-04 用 audiences 的 Poirot 草稿做了一次真实候选提交：候选详情页 https://audiences.me/details.php?id=753959 ，候选列表 https://audiences.me/offers.php ，覆盖先记 `candidate_pending`；随后管理员以“禁转合集”删除，现记 `gone_from_site`。这次违规已落成 `G4 合集规则` 门禁，见上面的“观众站合集门禁”。
- Kimi WebBridge 搜索页整页 HTML 约 936 KB 时会被桥截断并报“未知错误”；`fetch_search_html` 改为页面内只保留含 `details.php?id=` 的结果行，再附正文摘要，判重恢复。
- `bsend stats` 不再把候选算成正式发种：同一站点 + 内容键只要出现过 `candidate_pending`，整条按候选排除；并给 audiences 的 Poirot 候选补了一条纠正记录，旧 `posted_unresolved` 不会再抬高发种数。当前统计 45 站 205 条，候选只出现在 `bsend status` 的“候选待审”。
- `bsend audit` 把候选待审单列，不再归进“其他”；同一站点 + 内容键出现 `candidate_pending` 后，更早的 `posted` / `posted_verifying` / `pending_review` / `posted_unresolved` 行会被压掉，audiences 的旧误判不再显示成“待补挂”。
- `bsend sites`、`bsend stats`、`bsend cookies`、`bsend report` 补了真实二进制冒烟：`sites` 覆盖 JSON/Markdown/人读三种输出和竖线转义，`stats` 确认候选不算正式发种，`cookies` 覆盖过期、鉴权和缺失站点，`report` 覆盖空索引提示和单条内容报表/JSON 落盘。`cli_smoke` 从 10 条增至 14 条。
- 肉丝 SPA 的判重命中、发后定位、外部 id 提取、临时种子文件名和临时目录补了 5 条纯函数测试，覆盖同名不同大小、缺大小、URL 取 id、非法字符、120 字截断和空标题兜底；`spa.rs` 行覆盖从 47.5% 升到 61.5%，总行覆盖从 80.02% 升到 80.32%。
- 肉丝 SPA 的 IMDb id 提取支持完整 IMDb URL（不再被 `https` 里的 `tt` 带偏）；临时种子文件名避开 Windows 保留名和结尾点；临时目录名加进程 id 和进程内序号，同标题同秒不会互相覆盖。`spa.rs` 行覆盖升到 63.0%，总行覆盖 80.35%。
- 杏坛图床的纯函数边界补测：CSRF/登录页标签大小写与引号写法、`strategy_id` 的 hidden/select/禁用项/属性边界、回包相对地址与 `key` 兜底、文件名/MIME 兜底、简介字段优先级。测试总数不变（894 条，只扩展现有 9 条测试）；`imagebed.rs` 行覆盖从 51.9% 升到 66.2%，总行覆盖从 80.35% 升到 81.15%。
- 标签判据补测：全部 `TagKey` 的 `rule_for`/`auto_reason`、`Never` 分支、`normalize_label` 的零宽/全角加号/站点附注、标签字段和站点字段组都有直接断言；新增 4 条测试，`tags.rs` 行覆盖从 55.5% 升到 76.1%，总行覆盖从 81.15% 升到 81.45%。
- Rust 全量测试 918 条（核心库 782、`cli_smoke` 19），Python 83 条。

### Fixed — 只读预览与 audiences 技术块（2026-12-04）

- 上传页带 `upload-preview.js` 时，正式提交前先把同一份字段和种子文件交给站点的 `upload_preview.php` 只读预览：`ok=true` 下预览明确报 `error` 或明说“会进入候选区等待审核”就不提交正式种子；预览服务自己没跑通只记警告，不挡发布。新增 `reseed/upload_preview.rs` 和四条回归测试（候选区、error、端点解析、预览服务失败仍继续提交）。
- `audiences` 的简介技术块改用 `[mediainfo]` 标签；通用内嵌用的 `[code]` 会被站点预览判“必须放入 [Mediainfo] 代码内”。只改 audiences，其他站保持 `[code]`，新增回归测试。
- 在 audiences 真实上传页用只读预览端点回放 Poirot 草稿：预览返回 `ok=true`，唯一检查是“按当前规则，这个种子会进入候选区等待审核”，没有提交正式种子；证据在 `%LOCALAPPDATA%\BoxSend\evidence\audiences-preview-20261204.json`。
- `cli_smoke` 新增本地假上传页跑完整 `gatecheck --json`：真实加载临时配置、构造字段、输出 JSON 并落 `gatecheck.json`，把 CLI 入口到门禁结果的链路固定下来。

### Changed — CI 手动触发（2026-12-04）

- Rust 和 scripts 两条 GitHub Actions 工作流增加 `workflow_dispatch`；推送事件没有自动排上队时，可以在 Actions 页面或 `gh workflow run` 手动复跑，不必为空提交制造新事件。

### Fixed — 自定义下拉小部件（2026-12-04）

- 上传页不再只认 `<select>`：`ui-dropdown` 小部件把真实选项放在 `<ul><li><a data-value="…">` 里、提交值放在同名 hidden input，解析器现在会把两者配对，分类/媒介/编码/音频/分辨率能正常选中。`audiences` 的 `formcheck` 从“17 字段、0 下拉”变成“17 字段、8 下拉”，Poirot 草稿的 `autopost --dry-run` 能构造出完整字段，但会被下面的候选区门禁拦住，不会提交。
- 上传页明写“当前账号不能直接发布、提交会进入候选区”时，`formcheck` 会给出提示；`gatecheck` 另加 `G1 发布入口` 直接 Block，真实发种不会把候选回包当成正式发布。提示检测覆盖表单内和表单外两种页面结构，不替站点勾 `waitcheck`。
- 候选区提示补了繁体/简繁混排词（“進入候選區 / 候選區等待審核 / 不支援直接發布”），避免繁体站点漏拦；`gatecheck` 新增 CLI 级回归测试，证明演练结果同样会出现 `G1 发布入口`。
- `ui-dropdown` 解析收窄到上传表单块，导航栏的筛选下拉不再被算成提交字段；新增一条“导航下拉不进字段”的回归测试。
- 新增五条回归测试：自定义下拉解析与回填、导航下拉隔离、候选区提示识别、候选区页面发布门禁、`gatecheck` 候选门禁；Rust 全量测试 857 条。

### Fixed — 脚本跨平台导入（2026-12-04）

- `scripts/seed-images.py` 不再在导入时硬读 `LOCALAPPDATA`；Linux CI 没有这个变量时退回用户目录，`test_seed_images` 能正常导入并运行，新增一条缺失环境变量的回归测试。

### Changed — 文档收尾（2026-12-04）

- 把按日期的审计、测试、洁癖、软件改进和站点复盘统一移入 `doc/archive/`，只在 `doc/archive/README.md` 留索引；`doc/` 根目录只保留现役文档。
- `ROADMAP.md` 改成只记未完成项和风险，删掉已完成的历史流水和过时站点矩阵；`TESTING.md` 只保留当前基线和按行为归类的覆盖说明，不再逐日追加测试条数。
- 12-01 的隐私核查整理成现役 `doc/PRIVACY.md`，只留还需要用户处理的凭据风险和复核命令。
- `CHANGELOG.md` 压缩成用户可见变化；详细历史移入 `doc/archive/CHANGELOG-DETAIL-2026-12-04.md`，避免同一件事在“待做/已做/审核中”之间留下互相打架的旧说法。

### Fixed — 肉丝 SPA 真实提交与审核回访（2026-12-03）

- **真实提交打通**：电影分类的 `requirement_group=source` 必选组是此前 HTTP 400 `invalid_torrent_submission` 的根因；`source-medium` 和 `release-type` 单个都不是必选，但整组必须选一个。补来源组推断后，Bitter Moon 一次返回 HTTP 201，站点 id [10571](https://rousi.pro/torrents/10571)，`state=pending_review`。
- **提交字段收窄**：只保留 `announce`、`announce-list` 和 `info`；补 HTTPS + WSS 两级 announce-list，删外站 `entropy` / `ttg_tag` / `x_cross_seed`，标题直接取 `info.name`；截图第一张当封面、最多 6 张；4xx 除 408/429 外按硬失败处理。
- **审核回访走接口**：`followup` 遇到 `apiKeyStyle=peergo` 读 `/api/v1/torrents/{id}` 的 `state`，不再解析 SPA 空壳 HTML；`pending_review` 记等审核，`published` 才下载接口种子挂回 qB，`rejected` 记审核没过，`deleted` 记站上已没有。
- **409 不重投**：Coraline、Kim Sohee、Poirot 返回 `409 torrent_already_exists`，公开搜索和当前账号提交列表都没有，目标站没有详情页；覆盖记 `manual_check_pending`，不重投、不伪造详情页。
- **做种边界**：10571 已挂回 qB，`progress=1`、`stalledUP`、`uploaded=0`；HTTPS tracker `status=1`，WSS tracker `status=4 unsupported URL protocol`。只能写“已挂回、等站点确认”，不能写已做种。

### Fixed — 站点标签、账号识别和图片（2026-12-03）

- **上传页标签逐项判定**：`reseed/tags.rs` 把每个 `tags...` 复选框映射成“按内容判据自动勾”或“明确不勾 + 理由”；页面出现未知标签时 `formcheck` 输出 `tagUnknown`，真发写进 `required_gaps` 并硬拦，不再静默留空。多标签组只勾当前分类组。
- **HDR 和原盘不再误判**：MediaInfo 的 `no-hdr`、`no-hdr-opt`、`no-hdr10`、`no-dhdr10` 是“没有 HDR”；原盘只认 BD25/BD50/BD66/BD100/BDMV/ISO/原盘或 MediaInfo BDMV，`Bluray x265` 是重编码。
- **熊猫 DIY 和横竖屏**：标题或副标题明写 `DIY` 时补勾 DIY；只有标题/副标题明写横屏/竖屏才勾横竖屏，普通 16:9 影片不再按 MediaInfo 硬套。142727《侠女》已复审通过并挂回 qB，覆盖 `reseeded`。
- **账号识别**：NexusPHP 页眉认 `<span id="userlink">` 和 `<span id="curuser">`；同伴表当前账号只有纯文本显示名也能精确匹配。
- **图片和缓存**：自动截图首图支持 AVIF/HEIC 的 ISO BMFF 宽高；上传缓存按天清理并用 `.lock` 串行，重跑不重复上传；手工超限图默认报错，显式 `--shrink-oversize` 才转 JPG 降宽。

### Changed — 超片数种子和大种子（2026-12-03）

- lajidui 上传页上限 24,576 片；源种超过时按 8 MiB 重读本地文件重算 pieces，正常站和正常片数仍原样保留源 pieces，不把这个例外推广到其他站。
- 《迷失 S01-S06》134 文件、116,299,551,478 字节、13,864 片，hash `5954dc4eaa5025e84208bd23a2da6ba452f8baf3`，详情页 https://pt.lajidui.top/details.php?id=86634 ；qB 校验 100%、`stalledUP`，tracker 未回包、页面未审，覆盖 `published_awaiting_review`。
- 验证边界：Python/libtorrent 全量生成 8 MiB 种并被站点接受；`bsend` 对这条 116GB 内容只回放到约 60GB 就因工具超时中断，没有在 bsend 内完成整条 hash 自检。

### Changed — 发种链路和回访（2026-12-02 至 2026-12-03）

- **结构化预检**：新增 `bsend preflight`，复用审阅字段和官方预审，再补目标站判重、同片其他版本提示、G1–G5 门禁和五项人工核对；只读，不写覆盖记录、不上传、不自动挂回。判重按 IMDb、发布名和简介译名补查，大小只接受 0.01 个显示单位以内，特征一致才阻断。
- **上传只发一次 POST**：302/303 转 GET，307/308 不跟随；网络中断不重投，按名称 + 总大小站内核对，找不到落 `posted_unresolved`。HTTP 200 但回包认不出来时先核对，不直接记失败。
- **覆盖状态改名**：`published_awaiting_review`（等站点审核）、`published_checking_seed`（做种待确认）、`manual_check_pending`（待人工核对）、`published_review_rejected`（站点审核没过）分开；旧名保留反序列化兼容。
- **收件箱巡检**：自动发种每轮开头只读扫本轮白名单站的 `messages.php` 列表页，不点消息、不回信；打不开只记日志，不挡发种。
- **后台回访总超时**：`scripts/bsend-followup.ps1` 默认 45 分钟，超时杀进程并记 exit=124，避免网络卡住占着运行锁。
- **qB 双实例**：5.3.0 承担全量库；4.6.7 只放 star-space 那 4 条“5.3.0 被 tracker 拒、4.6.7 可用”的种子。tracker 的 `Banned Client` / `Anti-Cheater` 只按种子/入口处理，不按站点整体迁移客户端。

### Added — 自动截图、图床和站点接入（2026-11-30 至 2026-12-01）

- 自动截图按最终简介图片缺口补图，只覆盖 `"auto": true` 的自动清单；首图先读宽高，竖版/方图才当海报；本地视频逐成员种子查找，支持 `.m2ts` / `.mts`。
- 截图上传按“图床 + 文件内容指纹”缓存，原子落盘，重跑可续；pixhost 失败可切 gifyu，gifyu 被 Cloudflare 挡时走 `assist.imageProxy`。
- 豆影剧情和海报兜底：带 Key 接口把 Key 放 `X-API-KEY` 请求头，失败自动退回免 Key 网页接口；已有剧情不重复补。
- 好学（haoxue）Flux/Next.js 详情页可从 `h1.td-head__name` 取标题、按 `/api/v1/torrents/<id>/download` 拼下载地址，审核角标从可见主体读。
- hdwing 这类 Cloudflare 站点按站点 UA + 系统 curl 抓搜索、详情和种子；`cf-turnstile` 小组件不等于挑战页。

### Changed — 代码拆分和工程门禁（2026-11-27 至 2026-11-30）

- `reseed.rs` 拆出 `reseed/{form,audit,upload,post,tests,title}.rs`；`sites/nexusphp.rs` 拆出 `sites/nexusphp/{text,search,detail,upload}.rs`；CLI 参数和命令处理拆到 `cli.rs`、`commands.rs`。
- 新增本地上传 POST 前的发布门禁、损坏索引请求前阻断、同清单不同 pieces 不自动推送、上传结果统一计日限额、qB 409 不误记已辅种、锁 token 丢失停止 worker、Cookie 损坏保护。
- 覆盖率接入 CI，行覆盖率门槛 77%；Windows GNU 本地不能跑 `cargo llvm-cov`，以 CI 为准。
- 仓库卫生测试直接查 Git 索引：带 shebang 的脚本必须是 100755，防止 Linux CI 的 Ruff `EXE001` 在 Windows 本地看不出来。

### Fixed — 早期核心能力（2026-11-22 至 2026-11-26）

- Rust 引擎 + CLI + GUI 首个可运行版本；qB 内容组和 tracker 扫描、目标站缺口生成、审阅/门禁/上传/挂回、覆盖记录和发种统计打通。
- 判重以 `info hash` 和 pieces 指纹为准，名称相同且总大小相等才进人工核对；一个种子只挂一个站点，禁止 `addTrackers`，上传写目标站专属 `info.source`。
- 发布成功不等于做种成功：`uploaded`、`pending_seed`、`seeded_confirmed` 分层，只有“只挂目标站 tracker + `progress=1` + qB 上传态 + tracker `status=2` + 站点同伴表看到自己”才确认做种。
- 简介以源站文字为底稿，跨站复制先洗源站免责声明和死图；有图数硬底线的站按站点要求补海报和截图。

## [0.1.0] - 2026-11-22

首个 Rust 版可运行版本（引擎 + CLI + GUI）。能力与配置见 `rust/README.md`，站点规则和审计结论见 `doc/`。
