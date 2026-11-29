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

**2026-11-29 当前基线**：`cargo test --workspace` 共 **620 条**全绿（核心库 535、`coverage_e2e` 39、`other_version` 2、`skip_keywords` 2、CLI 26、`cli_smoke` 3、GUI 13）；`cargo fmt --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 都通过。GUI 不再需要排除，直接跑 workspace 测试；其中 GUI 的 13 条是不依赖窗口的纯状态测试；CLI 参数定义在 `cli.rs`，命令处理拆到 `commands.rs`，CLI 单测 26 + 冒烟 3。新增的 `inbox` 4 条覆盖行解析/未读标记、条数上限与重复 id、删种/警告分类、空页面；CLI 1 条覆盖 `inbox --sites/--limit/--concurrency/--json` 参数解析。做种核验新增 9 条：`review` 3 条覆盖可核状态范围、确认状态映射和 qB 在做什么状态才算正在做种，`sites::nexusphp::detail` 6 条覆盖当前账号识别（欢迎语 / 用户信息图标，且不把发布者当自己）、同伴表只选做种者表、跳过带当前账号链接的导航表、下载者里的自己不算做种、0 做种者不确认。本轮财神/LuckPT/藏宝阁新增 4 条：`gates::tests::cspt_structure_gates_block_mediainfo_in_descr_and_linked_images` 覆盖 MediaInfo 内嵌简介、图片外包 URL、没有独立 MediaInfo 栏三项全拦和干净输入全过；`reseed::tests::cspt_structure_gaps_cover_mediainfo_and_linked_images` 覆盖 `enforce_structural_rules` 写 `required_gaps`；`reseed::tests::luckpt_chinese_subs_requires_picked_chinese_tag` 覆盖最终标签没勾「中字」时硬拦；`reseed::tests::cangbao_posted_page_reports_dead_images_after_post` 用注入探测覆盖新种页两张死图点名 2 张、两张都活不警告，单测不联网。2026-11-29 LongPT 再加 3 条：`reseed::tests::longpt_moves_region_before_source` 锁标题地区在片源前，`reseed::tests::carpt_boilerplate_is_stripped_for_longpt` 锁 CarPT 两段无括号免责声明被清洗，`reseed::tests::longpt_high_douban_score_adds_high_score_tag` 锁豆瓣 8 分以上自动补「高分」、低于 8 分不补、其他站不跟着变；同 hash 手工挂回再补 2 条：`reseed::tests::same_hash_pull_keeps_verify_hash_for_next_seed_check` 锁同 hash `seeding` 格子保留 `verifyHash`，`review::tests::manual_pull_seeding_cell_gets_one_site_check` 锁带凭据的 `Seeding` 会补一次站点同伴表核验。同日上午 LongPT 退审后再补 3 条标签推导：`longpt_auto_audit_tags_english_subs_effect_and_high_bitrate` 锁 1080p 36 Mb/s + `Text English` + “6条特效字幕”会勾英字/特效/高码，`longpt_low_bitrate_1080p_does_not_get_high_bitrate` 锁 8 Mb/s 不误勾高码，`longpt_high_bitrate_thresholds_follow_resolution` 锁 4K 15.5 Mb/s 勾、1080p 8.9 Mb/s 不勾；`coverage::tests::done_cell_keeps_verify_hash_across_reseeded_status` 锁确认做种时保留 `verifyHash`，`e2e_review_followup_marks_pending_rejected_and_gone` 增加“审核退回后 `verifyHash` 仍在”的断言；审核结束收尾再补 2 条 e2e：`e2e_review_settle_already_seeded_keeps_verify_hash` 锁审核结束时 qB 里已有目标种也要保留 hash，`e2e_review_settle_unconfirmed_tracker_stays_verifying` 锁 tracker `status=1` 时不能把 100% 校验写成 `reseeded`、要留 `verifying` 和 hash。并发写保护补 1 条 `lock::tests::coverage_lock_uses_state_lock_in_data_dir`，锁住覆盖记录锁在数据目录、和自动发种共用 `bsend-state.lock`。锁心跳与预演再补 3 条：`lock::tests::heartbeat_refreshes_lock_file_while_held` 锁住持锁期间会刷新锁文件时间，`lock::tests::stale_lock_is_taken_over` 锁住 3 小时未刷新的残留锁会被接管，`coverage::tests::dry_run_never_writes_index_even_if_persist_requested` 锁住 `dry_run=true` 时即使 `persist=true` 也不落盘；`e2e_plan_dry_run` 改成故意传 `persist=true`，确认整轮跑完磁盘上仍没有 `coverage.json`；CLI 再加 `commands::tests::round_takes_lock_before_reading_or_connecting`，锁被占时 `run` 必须先报“已有长任务在跑”而不是先去连下载器，锁住“读索引在锁外”的回退。锁归属再补 1 条 `lock::tests::drop_does_not_remove_a_lock_replaced_by_another_owner`：锁文件换成别人的 token 后，旧持有者释放不能删掉新锁。并发接管再补 1 条 `lock::tests::concurrent_stale_takeover_leaves_one_lock`：两个线程同时接管同一把 3 小时前的陈旧锁，只允许一个成功；同时给 `stale_lock_is_taken_over` 加了“接管后不留 `.stale-*` 临时文件”的断言。本轮收件箱/熊猫修复再补 3 条：`inbox::tests::sender_rank_span_is_not_used_as_time` 锁住发件人等级 `span title="种审员"` 不会被当成时间；`reseed::tests::descr_section_body_stops_at_next_section` 锁住源简介 `【info】` 遇到下一个段标题就截断；`reseed::tests::compact_mediainfo_keeps_key_fields_not_whole_block` 锁住完整 MediaInfo 只保留关键字段、不整段塞进简介。本轮简介纯文本再补 6 条：`reseed::tests::descr_plain_text_drops_non_intro_section_bodies` 锁住完整分段时只保留【简介】正文、丢掉转载出处/制作说明/info/截图正文；`reseed::tests::descr_plain_text_handles_partial_sections_without_duplicating_info` 锁住源里只有部分段标题时自由文本保留、info 不混入简介；`reseed::tests::descr_plain_text_without_sections_keeps_all_text` 锁住无段标题时全文保留、只删图；`reseed::tests::descr_plain_text_finds_labels_wrapped_in_html` 锁住段标题被 HTML 包着也能识别；`reseed::tests::strip_html_tags_keeps_block_tag_line_breaks` 锁住 `<br>`、`<p>`、`<div>` 等块级标签会换成换行、不会把多行挤成一行；`reseed::tests::descr_plain_text_keeps_multiline_html_intro` 锁住 HTML 源简介的【简介】正文保留原有分行。`reseed::tests::descr_order_partial_source_sections_do_not_duplicate_info` 再从装配入口锁一遍：源简介只有【info】【截图】时，【简介】段只留自由文本，【info】段保留自己的内容。段标题识别再补 2 条：`reseed::tests::descr_plain_text_ignores_inline_section_mention` 锁住正文里提到【info】不会被当段标题截断；`reseed::tests::section_header_accepts_bbcode_formatting_prefix` 锁住 `[b][color=…]` 包着的段标题仍能识别。回访轮转再补 1 条 `coverage_e2e.rs::e2e_review_followup_limit_rotates_pending_cells`：两条待审格子、`limit=1` 连跑两次，第一次只回访第一条并写 `lastReviewCheck`，第二次轮到第二条，且审核回访不写 `lastSeedCheck`。定向用例和全量 617 条都通过。覆盖记录读取保护补 2 条：`index::tests::unreadable_index_is_not_overwritten_by_empty_save` 用目录冒充索引文件，确认非 `NotFound` 的读取错误会留下 `load_error`、`save` 拒绝空写、原路径仍是目录；`index::tests::corrupt_index_without_backup_is_not_overwritten` 让 `.corrupt` 备份目标变成目录，确认坏文件连备份都做不成时也拒绝覆盖、原内容原样保留。陈旧锁接管再补 1 条 `lock::tests::takeover_rechecks_staleness_and_keeps_fresh_lock`：确认陈旧后把同一路径换成新锁，再调用接管，新锁必须原样保留，边车锁也要清掉；原有 `concurrent_stale_takeover_leaves_one_lock` 连跑 30 次 0 失败。维护脚本另有 4 条 Python 行为测试（`scripts/tests/test_coverage_lock.py`）：建锁写 pid 和 token、跨进程第二个进程被拦、3 小时前的陈旧锁能接管且不留临时文件、旧持有者不能删别人换上的锁；scripts CI 现在跑 `py_compile` 后接着跑 `unittest`。

**MSRV**：`rust/Cargo.toml` 声明 `rust-version = "1.88"`，CI 的 `MSRV 1.88` job 跑 `cargo check -p bsend -p bsend-cli`。本地已用 `cargo +1.88.0-x86_64-pc-windows-gnu check -p bsend` 验证通过；1.88 是当前依赖（`cookie_store`、`icu_*`、`time`）的真实下限，1.82/1.85 已证实不够。

## 6. 当前缺口

- `qbittorrent.rs`：全量列表已走 `all_torrents()` 分页，50,001 条假服务端用例覆盖；tracker `status` 已能读，但扫描 4 万条种子的批量路径还没逐条核对 status。
- `bsend-cli`：`cmd_status`、`cmd_report`、`cmd_audit`、`cmd_autopost`、`cmd_pull`、`cmd_inbox`、`cmd_followup` 的命令处理已拆到 `commands.rs`；CLI 单测 25 + `cli_smoke.rs` 3 条。集成冒烟仍只覆盖版本号、缺配置、坏配置三条退出路径，真实配置加载和网络命令仍缺。
- `bsend-gui`：状态文案、审核三态配色、状态计数、配置路径和短路径已有 13 条纯状态测试；`jobs.rs`、`views/*` 的按钮可用性和真实窗口渲染仍没有自动化。
- `kimi.rs`：`prepare_search_page` 的 40 轮等待、后台标签 `visibilityState=hidden` 分支仍缺。
- `coverage_e2e.rs`：审核状态链路已覆盖上传被拦截、候选入口、回访的“未审 / 审核不通过 / 站上已找不到”，以及审核通过后下载站点种子并挂回 qB；仍缺的是其他业务分支，不是审核状态本身。
- `review.rs` 的发布后做种核验目前只有解析和状态映射单测，没有假站点端到端：同伴表请求、三项证据不全时降回“校验中”、详情页审核标记覆盖做种结论，这些分支靠真站演练核对；下一轮应给 `coverage_e2e` 的假站点补 `viewpeerlist.php` 和同伴表页面。
- `scripts/`：参数解析、坏输入、原子写、dry-run；现在只有 `scripts.yml` 的语法门禁。

详细缺口和新增用例记录见 `TEST-REPORT-2026-11-27.md`；旧 `TEST-REPORT-2026-11-25.md` 只作历史基线，结论以新报告为准。审计结论见 `AUDIT-REPORT-2026-11-27.md`。

