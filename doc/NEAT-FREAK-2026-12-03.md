# 洁癖收尾报告（2026-12-03）

> 2026-12-03 后续：lajidui 8 MiB 重建把全量测试从 814 加到 817；本文的 ban client 结论已按种子修正。只有 star-space 4 条明确是 5.3.0 / 4.6.7 版本差异，其他站按种子/入口记录。本文数字保留为当时快照，当前基线见 `doc/TESTING.md`。

## 结论

本轮做了五遍知识收尾：第一遍在标签判据改动后，第二遍在 Project Audit、修复和软件改进之后，第三遍在低发种站真发和凌晨卡死回访排查之后，第四遍在 A18 回访降级修复和 40 条回访之后，第五遍在 A18 提交、814 条门禁和第二次 40/40 回访之后。第五遍结束时基线是 **814 条测试全绿**，`bsend stats` 为 **44 个站、去重后 202 条**，`manual_check_pending` 已归 0；代码、运行态、文档、规则和记忆已经对过一遍。当天晚些时候的 qB 双实例和 lajidui 8 MiB 补记见文末。

当前运行态：`reseeded=176`、`published_awaiting_review=68`、`published_checking_seed=5`、`pending_offers=1`、`failed=6`、`gone_from_site=2`。这些是站点审核、tracker 回包或人工决定项，不能靠代码清零，下面逐条列明。

## 事实矩阵

| 事实面 | 状态 | 依据 |
| --- | --- | --- |
| 代码 | verified-current | 代码提交 `801cc2c`，已推送；`cname`、回访总超时、hdfans 地区档、账号识别失败不降级都在提交里；814 条测试、格式检查、Clippy 全部通过 |
| 运行态 | verified-current | 配置 148 个源站、46 个自动发种站；`bsend stats` 44 个站、202 条；`reseeded=176`、`published_awaiting_review=68`、`published_checking_seed=5`、`pending_offers=1`、`manual_check_pending=0`、`failed=6`、`gone_from_site=2` |
| 文档 | 已同步，已提交 | `README.md`、`AGENTS.md`、`doc/README.md`、`ROADMAP.md`、`TESTING.md`、`SITES.md`、`ARCHITECTURE.md`、`CHANGELOG.md` 已同步 814 条、202 条、五条新发、`cname`、回访超时和 hdfans 地区档 |
| 规则 | verified-current | `AGENTS.md` 已补后台回访总超时、北洋园 `cname` 取法、hdfans 只按产地行取地区、账号识别、同伴表纯文本、已确认做种不降级、HDR 否定词、原盘结构、`existed` 候选区等规则；与 `form.rs`、`tags.rs`、`nexusphp/detail.rs`、`review.rs`、`bsend-followup.ps1` 的实际行为一致 |
| 记忆 | verified-current（只读） | 现有偏好仍准确；本轮没有新增或修改长期记忆 |
| 工作区 | clean | `master...origin/master` 同步；无 `bsend-state.lock` |

## 这轮经验

1. **“想勾列表”不能当完整规则。** 匹配不到就静默留空，会把站点要求的标签漏掉；标签必须逐个给出“自动判断”或“明确不勾 + 理由”，没映射就阻断。
2. **解析页面文案要按控件边界，不要按固定字符数截。** 麒麟的 `input + <img>`、文字在控件前的 `<label>`、换行说明和密集网格都会把半截 HTML 或空文案带进来。
3. **演练报表和真实提交必须共用同一个判定结果。** 报表再按原始文案二次匹配，会出现“判定有、报表显示 unknown”的假象；现在 `formcheck` 直接输出 `tag_decisions`。
4. **多标签组只能按站点当前分类组勾。** 页面上同时出现有声书、网文、影视等组时，猜错组等于给种子打错标签；没有配置当前组就落未知并阻断。
5. **全量只读演练是发现结构差异的手段，不是发布证据。** 46 站里当次取不到上传页的，只能记为未覆盖；不能因为其余站通过就推断这几站没有标签问题。
6. **“没有 HDR”也可能带 `hdr` 字样。** x265 的 `Encoding settings` 会写 `no-hdr`、`no-dhdr10-opt`；判断 HDR 前要先剔除否定声明，不能做全字符串包含。
7. **带 `Bluray` 不等于原盘。** `Bluray x265` 是重编码；原盘要有 BD25/BD50/BDMV/ISO/原盘等结构标记，或 MediaInfo 的 BDMV/Blu-ray Video。
8. **当前账号不一定在“欢迎回来”后面。** NexusPHP 的 `#userlink`、`#curuser` 都可能包当前账号；同伴表里自己也可能没有主页链接，只剩纯文本显示名。
9. **`existed` 不一定是正式种子。** pthome 的候选区也会回“该种子已存在”；先查 `offers.php` 和 `details.php`，候选也要下载、核对 pieces、挂回 qB，不能停在 `manual_check_pending`。
10. **“本轮没看到”不等于“已经掉种”。** 站点同伴表有统计延迟，回访不能把上一轮已确认的 `reseeded` / `assisted` 无条件改回 `Verifying`；状态收尾要保留已有证据。sbpt 21667 就是被旧逻辑误降级的现场，已按备份恢复。
11. **tracker `status=1` 不一定是没回包，可能是客户端被拒。** qB 5.3.0 在 ptzone、凤凰回 `Banned Client`，在 pthome 回 `Anti-Cheater: You may use Aria2`；种子已挂回、校验 100% 也不能写已做种。先直接请求 announce，确认原因后再决定换客户端，不能反复重投。
12. **图床规则要落到站点边界。** UBits 只认 pixhost，`blu-ray.com` 热链海报即使本机能打开也要剪；这条只在 UBits 生效，不能扩大到所有站，否则会误删正常海报。
13. **中文名字段不能从简介里随便扫一行。** 北洋园《坠入》副标题没有 `【】`，旧逻辑扫到简介第一段含汉字的行，把 `ARDTU工具自动发布` 的引用块当 `cname`。应先取副标题 `|` 前的名称段，再只认 `◎译名/◎中文名/◎片名` 行；这条已修并补两条回归。
14. **后台任务必须有总超时。** 计划任务凌晨 5:08 启动的 `followup` 卡在一个网络请求上 16 小时，占着运行锁；只靠“进程还活着”判断陈旧锁不会接管。现在脚本默认 45 分钟超时，超时杀进程并记 exit=124。
15. **候选池按体积排序时，小站点会被大合集挡住。** `reseed` 的草稿按体积优先，且每站只取 `dailyLimit` 条；低发种站默认只看得到 200GB+ 合集。临时配置放大 `dailyLimit` 只用于找候选，真实配置没有改。
16. **上传回包认不出来不等于失败。** hdfans《暗花》回的是“服务器未跳转到详情页”，程序按名称 + 总大小站内找到 288564，下载目标种、核对 pieces 后挂回；不能直接记 `failed` 或重投。
17. **地区字段只能认产地行，不能让分级行抢答。** hdfans《最佳出价》整段简介里有 `III(香港)`，旧逻辑把意大利片选成 HK/香港。先取 `region_from_metadata`，再把欧洲国家归到 `EU/欧洲`；认不出产地才退回全文。
18. **“认不出账号”也是证据缺口，不是掉种。** 同伴表没看到自己、页面认不出账号、同伴表打不开，都只能算本轮没结论；已确认的 `reseeded / assisted` 要保留。爱萝莉 56513 就是账号识别分支把已确认做种打回的现场，已按备份恢复。

## 改动

- `rust/crates/bsend/src/reseed/form.rs`、`reseed/tests.rs`：北洋园 `cname` 先取无括号副标题的中文名段，再只读 `◎译名/◎中文名/◎片名` 行；hdfans 地区档只取产地行，意大利等欧洲国家归 `EU/欧洲`。新增 `category_rule_cname_uses_plain_subtitle_before_descr_quote`、`category_rule_cname_reads_only_labeled_descr_line`、`hdfans_region_uses_production_country_not_mpaa_line`。
- `rust/crates/bsend/src/review.rs`：`check_seeding` 的“页面上认不出当前账号”分支改用 `unconfirmed_status(current)`，和同伴表打不开分支一样保留已确认的 `reseeded / assisted`；爱萝莉 56513 从 `published_checking_seed` 恢复为 `reseeded`。
- `scripts/bsend-followup.ps1`：新增 `TimeoutMinutes=45`，用 `Start-Process` + `WaitForExit` 限时，超时杀 bsend 并记 exit=124；保留 stdout/stderr 到日志。
- 运行态：停掉凌晨 5:08 卡死的 `followup` 进程，释放运行锁；新脚本回访 20 条审核、20 条做种，确认在做种 8、还在等 5、打不开 7；A18 之后又跑 40 条审核、40 条做种，确认在做种 28、还在等 3、打不开 9；提交后再跑 40 条审核、40 条做种，确认在做种 28、还在等 1、打不开 11，审核结论仍是等审核 38、不通过或站上没有 2。`reseeded / published_checking_seed` 没有因为账号识别失败被打回。
- 低发种站真发 5 条，全部按 pieces + 文件清单核对后挂回 qB，校验 100%：
  - muxuege [60659](https://pt.muxuege.org/details.php?id=60659)《怪宴》，目标 hash `10bef80c…`，等审核。
  - tey [628](https://pt.tey.cc/details.php?id=628)《坠入》，目标 hash `17f759ab…`，等审核。
  - tjupt [654512](https://www.tjupt.org/details.php?id=654512)《坠入》，目标 hash `05b58ef9…`，等审核。
  - itzmx [13159](https://pt.itzmx.com/details.php?id=13159)《坠入》，目标 hash `6ed40fef…`，tracker 未回包，做种待确认。
  - hdfans [288564](http://hdfans.org/details.php?id=288564)《暗花》，目标 hash `b894e2e2…`，上传回包未识别但站内已找到，等审核。
- 文档：`README.md`、`AGENTS.md`、`ROADMAP.md`、`TESTING.md`、`SITES.md`、`CHANGELOG.md` 同步 814 条、202 条、五条新发和四条修复；`doc/SOFTWARE-IMPROVEMENT-2026-12-03.md` 追加本轮问题清零记录，`doc/AUDIT-REPORT-2026-12-03.md` 追加 A18。

## 遗留

- **提交状态**：代码改动在 `801cc2c` 提交并推送，本报告随后单独提交；`master...origin/master` 同步，无 `bsend-state.lock`。
- **`published_awaiting_review=68`**：等站点审核，不能用代码强制收口；本轮新增 muxuege、tey、tjupt、hdfans 四条，下一轮按站点回访。
- **`published_checking_seed=5`**：
  - ptzone [198693](https://ptzone.xyz/details.php?id=198693)：tracker 直接回 `Banned Client`；该入口拒绝当前客户端，控制对比没有复现成版本差异，4.6.7 也没有通过。
  - ptzone [198707](https://ptzone.xyz/details.php?id=198707)：同上，该入口拒绝当前客户端。
  - 凤凰 [39719](https://pt.521.best/details.php?id=39719)：该入口回 `Banned Client`；不能写成站点整体禁用 5.3.0。
  - pthome [285413](https://www.pthome.net/details.php?id=285413)：tracker 回 `Anti-Cheater: You may use Aria2`，候选补挂。
  - itzmx [13159](https://pt.itzmx.com/details.php?id=13159)：校验 100%，tracker 还没回包，下一轮复核。
- **`failed=6`**：lajidui《迷失》Too many pieces、haoxue 检索 404、sbpt《星战前传2》本地清单读不到、xingyunge《伪装者》上传 403、luckpt/ptba《脱罪大师》源站没有；xingyunge 复测仍 403，不继续重投。
- **`pending_offers=1`**：青蛙 Poirot 294GB 合集，站点要求走 `offers.php` 候选入口；程序没有自动提交候选页，青蛙 cookies 访问 `offers.php` 回登录页。
- **`gone_from_site=2`**：熊猫 [141276](https://pandapt.net/details.php?id=141276)、麒麟 [479362](https://www.hdkyl.in/details.php?id=479362)；qB 里仍挂该站 tracker，删不删由人决定。
- **hdfans 地区档**：预检《最佳出价》时，`processing_sel` 被整段简介里的 `III(香港)` 抢先匹配成 HK/香港，实际产地是意大利。已人工拦下，没有提交；代码已改为只按产地行取，意大利等欧洲国家归 `EU/欧洲`，并补了回归。
- **站点打不开**：`hdbao` 多条详情页 HTTP 500、`oshen` 详情页 HTTP 500、`ptzone` 知否详情页 HTTP 500；格子未动，等下轮。
- **公开 Git 历史 passkey**：haidan、hdsky、pter 的历史夹具仍有真实形态值，需要用户在三个站点轮换；历史重写要单独确认。
- **第三方夹具**：`Tests/BoxSendTests/Fixtures/` 下 76 个含 `userdetails.php?id=` 的页面快照未大规模脱敏；后续新增夹具先脱敏。
- **本地覆盖率**：Windows GNU 工具链跑不了 `cargo llvm-cov`，只能依赖 CI 的 77% 门槛。
- **GUI 真实窗口**：按钮可用性和真实渲染仍没有自动化，只保留纯状态测试。

## 2026-12-03 晚补记：qB 双实例与 lajidui 8 MiB

- qB 5.3.0 保留全量库，约 42,799 条种子，WebUI `127.0.0.1:9091`、BT `44091`；qB 4.6.7 只放 star-space 那 4 条“5.3.0 被拒、4.6.7 可用”的种子，WebUI `127.0.0.1:9092`、BT `49823`。
- 4.6.7 原来的 41,005 条全量 `BT_backup` 已改名保留为 `BT_backup.full-20261203-082527`，没有删除；当前 `BT_backup` 只有 4 个 `.torrent` + 4 个 `.fastresume`，不要再复制全量库进去。
- `ban client` 是 qB 手动标签，5.3.0 里正好 4 条、全是 star-space；tracker 回包里的 `Banned Client` / `Anti-Cheater` 只说明某条种子、某个入口、某一次请求被拒，不等于站点整体封 5.3.0。
- 5.3.0 / 4.6.7 控制对比：只有 star-space 4 条明确是版本差异；hdvideo、ptzone、sbpt、凤凰没有复现，pthome 对两个客户端都回 `Anti-Cheater`。覆盖仍按种子记 `published_checking_seed`。
- lajidui《迷失 S01-S06》已按 8 MiB 手动重建并上传：134 文件、`116,299,551,478` 字节、13,864 片，`info.source=[pt.lajidui.top] lajidui`，新种 hash `5954dc4eaa5025e84208bd23a2da6ba452f8baf3`，详情页 [86634](https://pt.lajidui.top/details.php?id=86634)。
- 目标种已挂回 qB 5.3.0，`save_path=J:\Download`，校验 100%，`pieces_have=13864/13864`，状态 `stalledUP`；tracker 仍 `status=1`、`msg` 为空，没有确认站点看到做种，覆盖记 `published_awaiting_review`，不能写成审核通过或已做种。
- 上面《遗留》里的 `failed=6` 包含当时的 lajidui `Too many pieces`，这条已被 8 MiB 重建替代，不再是失败项。
- 代码：`torrent_rewrite.rs` 增加 `REBUILD_PIECE_SIZE=8 MiB`、`piece_limit_for_site("lajidui")=24_576`、`rewrite_for_target_with_piece_rebuild`；`reseed.rs` 只在该站源片数超过 24,576 时重建，正常转种仍逐字节保留源 pieces。
- 验证边界：Python/libtorrent 全量生成 8 MiB 种并被 lajidui 接受；`bsend` 对这条 116GB 内容只回放到约 60GB 就被 30 分钟工具超时打断，没有在 bsend 内完成整条 hash 自检。新增 3 条单测，全 workspace **817 条**测试、格式、Clippy 和 markdownlint 通过；`rust\target\release\bsend.exe` 已重建。
