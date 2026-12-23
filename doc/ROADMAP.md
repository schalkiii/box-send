# BoxSend 还要做什么

这份文档只记**现在还没收口的事、下一步和风险**。已经做完的历史看 `CHANGELOG.md`，按日期的审计和复盘看 `archive/README.md`；站点现状看 `SITES.md`，运行态以 `bsend status` / `bsend stats` 为准。

## 1. 当前基线

截至 2026-12-23：

- 分支 `master`，最新提交以 `git log -1 --oneline` 为准，推送状态以 `git status -sb` 为准。
- 本机 Rust 门禁跑 `cargo test --workspace`，1112 条通过（2026-12-23 核对）；GUI 26 条也能直接编译运行，不再因 `-lktmw32` 排除。Python 201 条；`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。测试分层见 `TESTING.md`。
- 配置 148 个站、自动发种白名单 45 个（2026-12-17 用户确认加入 rousi；2026-12-05 移除 cspt/iloli）；发种统计以 `bsend status` 和 `bsend stats` 为准，不在文档里写死。
- 肉丝（rousi）已从 `assist.reseedPausedSites` 移出并加入 `assist.autoReseedSites`，不再暂停；10571 等已有做种记录不变。

## 2. 站点侧待处理

### 2.1 肉丝 10571：已确认做种，已移入自动白名单（2026-12-17 收口）

- Bitter Moon 1992 已真实提交，站点 id `10571`，详情页 https://rousi.pro/torrents/10571 。
- 2026-12-13 深夜回访确认：qB 校验 100%，tracker 已回包（做种 1 / 下载 0），站点同伴表看到当前账号在做种，覆盖已升 `reseeded`。
- 2026-12-17 用户确认移入自动发种白名单：本机 `boxsend.json` 已将 `rousi` 从 `assist.reseedPausedSites` 移出、加入 `assist.autoReseedSites`（白名单 45 个、转种暂停 34 个），`bsend status` 正常读取；备份 `boxsend.json.bak-20261217-before-rousi-whitelist`。

### 2.2 肉丝三条 409：仍待人工核对（2026-12-20 复核）

- Coraline、Kim Sohee、Poirot 都返回 `409 torrent_already_exists`，站点说法是“相同 swarm 或相同原始对象已存在”。
- 公开搜索和当前账号 `/me/torrent-submissions` 都没有，目标站没有生成详情页；覆盖统一 `manual_check_pending`，不伪造详情页。
- 2026-12-20 三条都再试过：Coraline 11:13 仍回 409（request_id `f3f922f4-4eb9-4ba6-8d41-74e90aa2fa34`）；用 CookieCloud 刷新登录态后，Poirot 回 409（request_id `6fc335dd-0832-491d-950c-fccb6cd7ff0d`），Kim Sohee 回 409（request_id `4c815878-7fd4-4273-84b0-b568c86cbc12`）。不刷新 cookie 时本机 `rousi.pro` cookie 已过期，`/api/v1/session` 返回 204 空正文，程序会明确报“会话接口返回不是 JSON”，不会误当 409。
- 下一步：人工在站点提交列表、候选区或待审队列确认归属；当前接口看不到对应条目，程序侧不再重投，确认不是已有条目后再单独决定是否另开新对象提交。这里“确认归属”就是本人登录肉丝，在提交记录、候选区或待审队列里核对这条 409 挡住的对象是不是自己的（或站上其实已存在同对象），因为公开搜索和账号提交接口都查不到它。

### 2.3 lajidui 86634：等审核、tracker 未确认

- 《迷失 S01-S06》按 8 MiB 重建后上传，134 文件、116,299,551,478 字节、13,864 片，hash `5954dc4eaa5025e84208bd23a2da6ba452f8baf3`，详情页 https://pt.lajidui.top/details.php?id=86634 。
- qB 校验 100%、`stalledUP`、只挂目标站 tracker；tracker 仍 `status=1`，页面仍“未审”，覆盖 `published_awaiting_review`。
- 验证边界：Python/libtorrent 全量生成 8 MiB 种并被站点接受；`bsend` 没有在 bsend 内对这条 116GB 内容完成整条 hash 自检（回放到约 60GB 因工具超时中断），不能写成“bsend 全量验证通过”。2026-12-18 用户明确不做这种 116GB 级整条回放自检；`.pad` 重建规则由单测覆盖，8 MiB 重建已由站点接受作为实际链路证据。

### 2.4 青蛙 Poirot 合集：候选已被站点拒绝（2026-12-23 更新）

- 站点回 `torrent_too_large`，要求走 `offers.php` 候选。程序现在支持青蛙的 `offers.php?add_offer=1` → `?new_offer=1` 候选表单：预检不要求 MediaInfo/BDInfo，提交只填标题、海报、简介，不上传种子文件。
- 2026-12-20 已用 `reseed --site qingwa --only Poirot --candidate --yes` 真提交，候选详情页 https://qingwapt.com/offers.php?id=1119&off_details=1 ；2026-12-23 复核：候选 72 小时过期（12-23 12:42），站点状态栏红字「拒绝」。回访代码已补「候选被拒 → 审核不通过」映射（`candidate_offer_detail_status` 识别「拒绝」终态，2026-12-23 提交 `190076e`），下一轮正式回访会把格子从 `candidate_pending` 落到 `published_review_rejected`，不再每轮报解析失败。是否重走候选或放弃由人工决定；不自动重发。
- 回包没有跳候选页时，程序会只读回查 `offers.php` 列表，按标题精确匹配 `off_details=1` 链接补回候选地址；找不到才落未确认，避免重复提交。2026-12-22 回访补丁能识别候选详情页状态「待定」并保持 `candidate_pending`；2026-12-23 再补「拒绝」终态映射。

### 2.5 tracker 按种子/入口拒绝当前客户端（2026-12-20 复核）

历史报错只影响某条种子、某个入口、某一次请求，不等于站点整体封了 qBittorrent 5.3.0，也不按站点整体迁移客户端。当前覆盖记录复核：

- ptzone [198693](https://ptzone.xyz/details.php?id=198693)、[198707](https://ptzone.xyz/details.php?id=198707)：均已 `reseeded`，tracker 已回包，站点同伴表看到当前账号在做种。
- 凤凰 [39719](https://pt.521.best/details.php?id=39719)：已 `reseeded`，tracker 已回包，站点同伴表看到当前账号在做种。
- pthome [285413](https://www.pthome.net/details.php?id=285413)：候选待审（`candidate_pending`），页面仍标“候选种子”；历史 tracker 回 `Anti-Cheater: You may use Aria2`，当前不算已做种、不重发。
- itzmx [13159](https://pt.itzmx.com/details.php?id=13159)：校验 100%，tracker 已回包，站点同伴表看到当前账号在做种，已确认。

处理口径：已确认做种的保持 `reseeded`；候选待审的等审核通过后由 `followup` 继续做种核验；只有 star-space 的 4 条已确认是 5.3.0 被拒、4.6.7 可用，不因为一个入口被拒就把整站种子搬到另一个客户端。

### 2.6 动态上传界面和站点侧限制

- `audiences`：2026-12-04 已能静态解析上传页，`formcheck` 看到 17 个字段、8 个下拉，分类/媒介/编码/音频/分辨率都能选中（`ui-dropdown` 小部件已接进解析器，并且只在上传表单块里找，导航筛选下拉不算）。判重默认走站点直连，Cloudflare Turnstile 拦下时才用真实浏览器前台兜底；当前账号是 User 等级，上传页明写“提交会进入候选区等待审核”。
  - 现在 `gatecheck` 和普通真实发种共用 `evaluate_publish_gates`，`G1 发布入口` 会直接拦住候选区页面，简体和繁体/简繁混排都认；`reseed --candidate --yes` 是唯一受控候选入口，会检查 `waitcheck` 并按候选落账。
  - 站点自带 `upload_preview.php` 只读预览已经接进真实提交路径；2026-12-04 用 Poirot 草稿真实回放，预览只返回“会进入候选区等待审核”。同一天已用 `--candidate --yes` 真提交一次，候选详情页 https://audiences.me/details.php?id=753959 ，候选列表 https://audiences.me/offers.php ，覆盖 `candidate_pending`。候选审核通过后由 `bsend followup` 走同一条收尾路径挂回 qB；没有批准前不改自动发种白名单。
  - 责任边界：GUI 和 CLI 都可以发起候选提交。GUI 的「候选审阅」按候选表单构造字段，门禁复用 `review_gate_results_candidate`，只有站点明写只能进候选区的页面才能通过；核对后点「确认候选」，复用同一份字段走 `run_reseed_reviewed_candidate`，只落候选待审、不挂 qB、不冒充正式发布。正式审阅和候选审阅互相覆盖，同一张草稿只保留一份凭据；CLI 的 `reseed --candidate --yes` 仍是脚本入口。
- `haoxue`：Next.js/Flux 单页应用，静态上传页拿不到；2026-11-27 走站点接口真发 [23943](https://www.hxpt.org/torrent/23943)，审核回访已能读“审核中”。2026-12-20 复核：详情页返回 200、无静态审核文字；qB 里本来就有站点种子（info hash `85edbcb1…`），本地校验 100%、只挂本站两个 tracker，tracker 尚未回包。此前 `bsend pull` 把“同 hash 且只挂目标站但 tracker 未确认”误写成 `same_hash_skip`，现已改为 `published_checking_seed`（做种待确认）并保留 verifyHash，下一轮由回访继续确认做种。
- `gtk`：已配按站代理，链路可达；账号是 User 等级，站规限周六 12:00–周日 23:59 发布。2026-12-20 窗口内波洛合集（[7696](https://pt.gtkpw.xyz/details.php?id=7696&hit=1)）与本地分片一致，已用 `bsend pull` 把站上已有种子下回来挂进 qB，校验 100%，覆盖改为 `published_checking_seed`（等 tracker 回包和站点同伴表确认做种）。《广告狂人 S01-S07》（[4183](https://pt.gtkpw.xyz/details.php?id=4183&hit=1)）2026-12-21 更正：站点 105.15 GB/101 个文件，本地 95.10 GiB/107 个文件，不是同一份文件；按“同名不同总大小算其他版本”可以转，不能辅种。预检此前把 IMDb 命中直接当重复，已改为核对目标详情页总大小，大小不同继续排；窗口外，下一窗口再发。
- 樱花（2026-12-20 晚窗口复查，站点已恢复）：上传页下拉实测只有分辨率 1080p / 1080i / 720p / SD，编码只有 H.264 / VC-1 / Xvid / MPEG-2 / Other，**没有 4K 和 H.265 选项**；《知否》4K 被 G2 质量档硬拦是正确的，不能谎选 1080p 提交。波洛合集 274.06 GiB 在窗口内真发 [129113](https://pt.yinghuapt.top/details.php?id=129113)：程序按站点 24,576 片上限自动从 8 MiB 升到 16 MiB 重建分片，提交 17,540 片（371,622 字节）一次通过，站点改写标题/元信息后的目标种实测 `piece length=16,777,216`；已挂回 qB 校验 100%，tracker 尚未回包，覆盖 `published_checking_seed`，等下一轮回访确认做种。
- `hdbao` 多条详情页 HTTP 500、`oshen` 详情页 HTTP 500、`ptzone` 知否详情页 HTTP 500：保持原格子，等下轮，不写成“站上没有”。2026-12-15 做种核验再试，hdbao 四条（[54402](https://hdbao.cc/details.php?id=54402)、[54403](https://hdbao.cc/details.php?id=54403)、[54656](https://hdbao.cc/details.php?id=54656)、[54876](https://hdbao.cc/details.php?id=54876)）和 oshen 三条（[57208](http://www.oshen.win/details.php?id=57208)、[57273](http://www.oshen.win/details.php?id=57273)、[57274](http://www.oshen.win/details.php?id=57274)）仍是 HTTP 500，按“打不开不算结论”保留原状态。

### 2.7 低发种站续测：状态已刷新（2026-12-20）

2026-12-10 已发布并挂 qB，下一页只需要回访核审核和做种，不要重发：

- 熊猫 [143621](https://pandapt.net/details.php?id=143621)《伪装者》：已升 `reseeded`，做种确认完成。
- 慕雪阁 [61294](https://pt.muxuege.org/details.php?id=61294)《大侦探波洛 S01-S13》、[61295](https://pt.muxuege.org/details.php?id=61295)《广告狂人 S01-S07》：两条都 `published_awaiting_review`；迷失合集仍是该站缺口。
- 凤凰 [40235](https://pt.521.best/details.php?id=40235)《知否知否应是绿肥红瘦》：已升 `reseeded`，做种确认完成。
- ITZMX [13222](https://pt.itzmx.com/details.php?id=13222)《周星驰 1988-2017 合集》：已升 `assisted`，tracker 回包并看到当前账号在做种。
- 北洋园 [656479](https://www.tjupt.org/details.php?id=656479&uploaded=1)《弥留之国的爱丽丝 S01》：2026-12-17 回访详情页写“没有该ID的种子”，覆盖同步为 `gone_from_site`（站上已找不到）；不再等待审核、不重投。
- LongPT [52054](https://longpt.org/details.php?id=52054)《弥留之国的爱丽丝 S01》：2026-12-13 窗口内新发，qB 校验 100%；回访确认 tracker 已回包、站点同伴表看到当前账号在做种，覆盖已升 `reseeded`。
- 樱花 [126721](https://pt.yinghuapt.top/details.php?id=126721)《周星驰作品合集》：2026-12-13 窗口内新发；源种 47,014 片被 `Too many pieces` 拒绝，按 24,576 片上限 / 8 MiB 重建为 23,507 片后通过；qB 校验 100%，回访确认做种，覆盖已升 `reseeded`。
- LongPT [52449](https://longpt.org/details.php?id=52449)《下一个素熙》：2026-12-20 窗口内新发，源 carpt 48561，目标 hash `21c36020…`；5 张图、标签「高码、高分」，挂回 qB 校验 100%。当日上午被站内自动审核退审：消息 [80948](https://longpt.org/messages.php?action=viewmessage&id=80948) 写“标题检测媒介为【Encode】，选择媒介为【Blu-ray】”；已用 `scripts/edit-seed.py` 把 `medium_sel[4]` 改成 Encode（7）并保存成功。下午回访确认页面不再有审核标记、审核已结束，但站点同伴表暂未看到当前账号，覆盖 `published_checking_seed`（已挂回、待站点确认做种）。代码已补规则：LongPT 标题含 `Blu-ray/BluRay` 且含 `AVC/HEVC/x264/x265`、又不含 Remux/DIY/原盘时自动选 Encode。
- LongPT [52451](https://longpt.org/details.php?id=52451)《女权之声 / Suffragette》：2026-12-20 窗口内新发，源 UBits 202105；人工核对发现初始预检缺站规要求的海报，补豆瓣海报后最终 4 张图；站内 [5459](https://longpt.org/details.php?id=5459) 是 4K WEB-DL 其他版本，按“不按画质判重”继续提交；目标 hash `a03443cd…`，下午回访确认审核已结束、站点同伴表看到当前账号在做种，覆盖已升 `reseeded`。
- LongPT [52476](https://longpt.org/details.php?id=52476)《Murder by Death 1976》：《怪宴》草稿 2026-12-20 下午窗口内再发一条，源 UBits 31668；4 张图（首图竖版海报），标签 DIY/中字/高码/高分；站点改写目标 hash `c7267609…`，pieces 和文件清单一致后挂回 qB，校验 100%。下午回访确认审核已结束，tracker 暂未回包，覆盖 `published_checking_seed`。
- gtk [57036](https://pt.gtkpw.xyz/details.php?id=57036)《伪装者 The Disguiser》：2026-12-20 晚窗口新发，源 cyanbug 109308，82.83 GB，TV Series / HDTV / H.264 / 1080p / Other，标签「国语、中字」；站点改写目标 hash `981e3845…`，pieces 和文件清单一致后挂回 qB，校验 100%，覆盖 `published_checking_seed`（qB 重启后 tracker 回报排队）。
- LongPT [52516](https://longpt.org/details.php?id=52516)《侠女 A Touch of Zen》：2026-12-20 晚窗口新发，源 ptba 9321，29.09 GB，Blu-ray Remux / H.264 / 1080p / LPCM，4 张图，标签「英字、国语、中字、高码、高分」；目标 hash `7b000aa1…`，已挂回 qB 校验 100%，页面仍标“未审”，覆盖 `published_awaiting_review`。
- LongPT [52521](https://longpt.org/details.php?id=52521)《土拨鼠之日》：2026-12-20 晚窗口新发，2026-12-21 后台回访读到自动审核退审“检测音频为 TrueHD Atmos、选择 TrueHD”；源 MediaInfo 的 Commercial name 是 `Dolby TrueHD with Dolby Atmos`，但标题只写 `TrueHD.7.1`。已用脚本把 `audiocodec_sel[4]` 改成 TrueHD Atmos（9）并保存；23:45 复查编辑页已选中且无退审标记，详情页旧退审横幅也消失；代码已补 MediaInfo Atmos 自动升档，见 `SITES.md` 2.50。2026-12-22 05:28 后台回访确认校验 100%、tracker 已回包（做种 1 / 下载 1）、站点同伴表看到当前账号在做种，覆盖已升 `reseeded`。
- 樱花 [129134](https://pt.yinghuapt.top/details.php?id=129134)《迷失 S01-S06 Lost》：2026-12-20 晚窗口新发，源 carpt 1328，108.31 GB；源种 27,728 片超过 24,576 片上限，按 8 MiB 重建为 13,864 片后一次提交成功；目标 hash `981957b3…`，已挂回 qB 校验 100%，覆盖 `published_checking_seed`（qB 重启后 tracker 回报排队）。

站点细节和当轮现场见 `SITES.md` 2.37、2.46、2.47 和 2.48。

### 2.8 2026-12-15 凌晨回访批次（20 审 + 20 做种）

- 审核：查了 20 个等待中的格子，`still_pending` 19 个、`still_gone` 1 个（北洋园 [655183](https://www.tjupt.org/details.php?id=655183)《Bitter Moon》详情页仍是“没有该ID的种子”），0 个打不开、0 个新通过。tangpt 两条（[77679](https://www.tangpt.top/details.php?id=77679)、[77836](https://www.tangpt.top/details.php?id=77836)）和 pthome 五条候选仍标“未审/候选种子”。
- 做种：20 条里 9 条确认在站点同伴表看到当前账号（qilin 4 条、sbpt 2 条、railgun 2 条、pthome 金枝欲孽 1 条）；4 条本轮同伴表没看到自己（railgun 3 条、pthome [285413](https://www.pthome.net/details.php?id=285413)），按“保留此前已确认状态、下一轮复核”处理；7 条站点 500 打不开（hdbao 4、oshen 3），不算结论。
- 这批跑的是修好 exe 查找后的 release；后台计划任务下一次 05:08 会按同一脚本继续。
- 收件箱只读扫了 48 个有发种记录的站：45 站正常，gtk 和 haoxue 跳登录页/首页、hdbao 回 HTTP 500（都是旧问题）。332 条消息里 25 条“审核不通过”全是已读历史消息，没有新的拒绝或删种；未读 11 条都是站点活动通知（转盘中奖、认领结算等），没有需要回填覆盖记录的结论。

### 2.10 2026-12-15 修好 qB 登录重试后的回访批次（20 审 + 20 做种）

- 审核：查了 20 个格子，18 个仍在等审核，0 个新通过、0 个新不通过；2 个打不开不算结论：杏坛书籍 [456304](https://xingtan.one/details.php?id=456304) 详情页解析不出标题/下载链接（书籍是手动发种，不进自动链路），好学校 [23943](https://www.hxpt.org/torrent/23943) 被跳到登录页/首页（登录态可能失效或站内有考核公告）。
- 做种：20 条查完，确认在做种 17 条；3 条本轮同伴表没看到当前账号（railgun [61140](https://bilibili.download/details.php?id=61140)、藏宝阁 [44556](https://cangbao.ge/details.php?id=44556)、ptcafe [137339](https://ptcafe.club/details.php?id=137339)），保留此前已确认状态、下一轮复核；没有站上找不到或下载器里缺种的。
- 回访结束后 `doctor`：qB 里 40,421 条种子；等审核 109 条、其中 3 条还没挂回 qB；7 条等人工；后台回访最近一次 `exit=0`。
- qB 登录重试在这次真实回访里没有被触发（qB 应答正常），只证明正常路径没被重试逻辑拖慢。

### 2.11 2026-12-15 收件箱只列未读

- `bsend inbox` 加 `--unread`：先筛已读再列、再读正文；实站跑青蛙/熊猫/观众站共忽略 28 条已读、0 条未读，`exit=0`。不再需要先翻几十条历史消息才能找到新的拒绝原因。
- 筛消息只改报告里的消息列表，不改站点状态、分类统计和标题；`--json` 同样只输出未读。
- 默认不加 `--unread` 的行为不变，历史消息仍会全部列出。

### 2.12 2026-12-15 体检跳过空跑的回访日志

- 05:34 手工跑 `followup --limit 0 --seeding-limit 0` 只验证连接，旧体检会把它当“后台回访正常”；计划任务 05:08 的失败被盖住。
- `followup_status` 改为解析日志里的“开始回访 limit=… seeding-limit=… / 回访结束 exit=…”成对记录，从新到旧找带实际额度的轮次；空跑跳过，只有空跑时明确标记 `empty_run`。
- `doctor --json` 增加 `followupEmptyRun`；单测覆盖“跳过空跑选前一天真实记录”和“只有空跑时标记”两种现场。

### 2.13 2026-12-15 体检直接读计划任务状态

- 第 140 轮只解决了“空跑不算正常”，仍分不清手工带额度的回访和计划任务，也看不到任务被禁用或上次结果非 0。
- `bsend doctor` 调 `Get-ScheduledTaskInfo` 读 `BoxSend Followup` 的上次运行时间、上次结果、下次运行时间；结果非 0、从未运行、没有下一次或超过 12 小时没跑都会单独提示，日志正常也不会盖住计划任务本身的失败。
- `doctor --json` 增加 `scheduledLastRun`、`scheduledLastResult`、`scheduledNextRun`、`scheduledAdvice`；非 Windows 或任务没装时只写“读不到状态”，不影响体检其余部分。
- 本机实测：上次 2026-12-15 05:08、结果 1、下次 11:08，体检直接指出任务上次失败；读不到任务状态时退回日志判读。
- 终端文案补了空白状态：任务从未运行写“从未运行”，没有下一次运行时间写“没有下一次”，不再显示“两万天前/已到期”误导读者；单测覆盖这四种文案。
- 计划任务正在运行时 Windows 返回 267009（0x41301），体检写“正在运行、等这一轮结束”，不会把正常执行中的任务报成失败；从未运行的 267011（0x41303）也归到“从来没跑过”。

### 2.9 2026-12-15 收件箱按需读正文

- `bsend inbox --bodies N` 只打开“审核不通过 / 删种 / 警告 / 下载受限”消息的详情页，未读优先，每站最多 N 条；正文抽成一行纯文本、截到 400 字，`--json` 放在 `body` 字段。仍然不点“标记已读”、不回信。
- 青蛙 [645062](https://qingwapt.com/messages.php?action=viewmessage&id=645062) 读出“标题检测到 DTS-HD MA 却勾了 Other、Blu-ray 类型没选原生或 DIY”，[645061](https://qingwapt.com/messages.php?action=viewmessage&id=645061) 读出“剧集标题缺 S**E**、简介感谢说明没用 quote 开头”；熊猫 [494097](https://pandapt.net/messages.php?action=viewmessage&id=494097) 读出“去除横屏BOR标签”，[494004](https://pandapt.net/messages.php?action=viewmessage&id=494004) 读出“勾选DIY标签”。
- 同一批还读出：麒麟 [354164](https://www.hdkyl.in/messages.php?action=viewmessage&id=354164)“#479362 图片少于 2 张”、[354778](https://www.hdkyl.in/messages.php?action=viewmessage&id=354778)“Cinderella Man 因断种过久被系统自动删除”；财神 [232910](https://cspt.top/messages.php?action=viewmessage&id=232910)“《知否》超过七天未做种且未出种被清理”、[211128](https://cspt.top/messages.php?action=viewmessage&id=211128)“MediaInfo 栏为空”；UBits [1609438](https://ubits.club/messages.php?action=viewmessage&id=1609438)“当前无人做种，请先做种再等审核”、[1609357](https://ubits.club/messages.php?action=viewmessage&id=1609357)“保持做种到出种；缺海报图已帮改”；观众站 [5203132](https://audiences.me/messages.php?action=viewmessage&id=5203132)“Poirot S01-S13 合集被删，原因：禁转合集”。
- 青蛙主题把整页包在 `td#nav_block.text` 里，第一次实测把整页菜单当成了正文；已改成先按 `#outer`/`#nav_block`/`#footer` 和导航词排除页面外壳，再取最长正文单元格，并补了对应单测。观众站列表用 `div.pm-item-row` 而不是 `tr`，原来按最近的 `tr` 取行文字会把整张列表算进每条消息，把“种子认领结算通知”误判成删种；现在按 `pm-item-row` 取本行，正文读 `div.pm-view__body`，实测两条删种原因分别是“禁转合集”和“web 二压”。

## 3. 代码和工程待处理

- **同一清单拆成两个内容键时会重复排草稿**：2026-12-20 查清《伪装者》同时落在 `m:6670376785b4a878`（LongPT 51992）和 `h:0ff0f3d0c6adf41ea59a5eb1fa783c884b69f7ad`（gtk 57036），两键的 `manifestDigest` 相同但覆盖记录分开存，旧逻辑只查当前键导致已发过的站又出草稿。`report.rs` 的 `rebuild_qb_gap_drafts` 已按 `manifest_digest` 汇总同清单兄弟条目的 tracker 和覆盖状态，并加单测 `qb_gap_drafts_skip_sites_covered_on_same_manifest_twin`；2026-12-20 CI run `50645768233` 已全部通过；2026-12-23 已重编并替换本机 release 二进制（旧版备份 `bsend.exe.bak-20261223`，含 doctor 撞锁跳过解析修复）。
- **IMDb 判重把同名其他版本误拦**：`reseed/post.rs` 的预检命中 IMDb 后直接当重复，没有核对目标条目总大小，导致 gtk《广告狂人》这类“同片不同文件”被拦住。2026-12-21 已补目标详情页大小核对：大小不同列为其他版本继续，读不出大小仍保守阻断；新单测 `imdb_hit_compares_target_size_to_allow_other_versions` 随后端 CI 验证。
- **站点候选填表按站接入**：青蛙 `offers.php` 候选（2026-12-20）和北洋园 `isoffer=1`、`waitcheck`（audiences 等）已有受控候选路径；其他 NexusPHP 站如果也回 `torrent_too_large` 要求走 `offers.php`，还没有通用字段映射，需要逐站接入并用 CLI `--candidate --yes` 或 GUI「候选审阅 → 确认候选」验证。
- **发布窗口已代码级拦截，账号权限仍要人工看**：gtk、LongPT、樱花统一按北京时间周六 12:00–周日 23:59 进 `G1 发布窗口`，窗口外真发、预检和候选提交都阻断；账号等级、站点临时公告和窗口规则变更仍要 preflight 人工核对。
- **v2-only 已补 `file tree` 解析，hybrid `.pad` 重建按规则收口**：v2-only 现在能读出文件清单和总大小，不再只靠名字；v2-only 没有 v1 `pieces`，分片比对仍会转人工。hybrid 的 `.pad` 对齐文件在重建分片时按清单长度用全零补位，不再直接拒绝；2026-12-18 用户明确不再安排 116GB 级整条回放自检，改用单测覆盖 `.pad` 规则，加真实 8 MiB 重建被站点接受作为链路证据。
- **动态站点没有通用浏览器兜底**：audiences 遇 Cloudflare 挑战页时依赖 Kimi WebBridge/真实浏览器兜底，haoxue 是 Next.js/SPA，hdwing 要站点 UA + 系统 curl；新站遇到同类页面仍要写专用适配。
- **收件箱默认只读列表页**：`inbox` 只按标题/行文字分类，默认不读正文，也不把“审核通过/删种”对回覆盖记录；旧消息会一直列出，不能当当前状态。需要看拒绝原因时加 `--bodies N`，只打开审核不通过、删种、警告、下载受限这几类消息的正文，抽一行纯文本摘要；加 `--unread` 先筛掉已读再列、再读；仍然不回信、不点“标记已读”。
- **`coverage.json` 仍是单文件整份读写**：2026-12-22 Rust 落盘改紧凑 JSON 后约 15.4 MB（原缩进格式约 23.7 MB），三个整份重写覆盖记录的维护脚本也改输出紧凑格式，仍靠 `bsend-state.lock` 和原子写保护，Rust 与 Python 都会整份加载；拆分或增量存储还没做。改写前另存的 `coverage.json.bak-*` 只增不减，已有 `scripts/prune-coverage-backups.py`（默认演练，`--apply` 才删）和 `doctor` 的覆盖备份体检（只统计时间戳自动命名备份，30 份/512 MB 起提示），不自动删除。
- **站点规则仍是代码硬编码**：148 个站点的标题、标签、禁发组、分类、图片下限、候选规则分散在 Rust 和 `scripts/`；站点改版要改代码、补回归、回放。
- **大合集重分片已有自动升档，樱花实测通过**：樱花 24,576 片上限下，274 GiB 级合集按 8 MiB 重建会生成 35,080 片超限；2026-12-20 新增 `rebuild_piece_size_for_piece_limit`，按站点默认分片档位翻倍到不超片数上限（本例 8 MiB→16 MiB、17,540 片）。已真发 [129113](https://pt.yinghuapt.top/details.php?id=129113)，站点接受 16 MiB 分片并立即发布。其他站如果没有配置 `piece_limit_for_site` 或站点实际拒绝更大分片，仍需按站实测后再启用。
- **回访 Cookie 过期时间不能直接当凭证失效**：2026-12-22 查明 ptlgs 的 `c_secure_*` 已过浏览器侧过期时间，但服务器仍接受；`cookie_header_for` 已改为非空过期 cookie 照发，ptlgs 8 条待审格子演练全部读到“未审”详情页（`errors=0`）。xingyunge 的保存 cookie 发给服务器后仍跳登录页，需要用户重新登录该站刷新 `cookies.json`。覆盖层仍按 `bsend-state.lock` 和原子写保护；后续如果更多站出现过期凭证被拒，仍需区分“过期时间不可靠”和“会话真的失效”。
- **异步回访有积压**：按 2026-12-20 22:05 `bsend doctor --json` 口径（当前 release），待核验 120 条（`pendingTotal`，含已挂回 qB 的待审格与等确认格）、覆盖记录里等审核或候选 102 个站点格子（`reviewWaiting`），其中 0 个还没挂回 qB（`reviewWithoutSeed`；青蛙候选提交本来就不上传种子，已不再算漏挂）；站上已找不到或审核没过等人工决定的格子 0 条（`reviewNeedsHuman`，11 条历史格子已写明“人工已确认不重发”）；qB 里 40,418 条种子，另有 7 条种子被 qB 报文件读取句柄无效（体检已列出）。后台回访最近一次 `exit=0`；qB 5.3.0 晚间重启后 tracker 回报队列约 20.9 万条，新挂回种子的 tracker 回包和做种确认要等队列消化后复核；HTTP 500/502/522、tracker 未回包和站点限流仍会留下待复核项。
- **后台回访曾静默失败**：计划任务 `BoxSend Followup` 在编译目录迁到 `Z:\rust_target` 后一直 `exit=1`（脚本写死找 `rust\target`，且报错在建日志之前）。2026-12-14 已改成共用 `scripts/find-bsend.ps1` 并先建日志再找 exe。2026-12-15 05:08 计划任务首次按新脚本跑：日志开头是“开始回访 … exe=Z:\rust_target\release\bsend.exe”，找 exe 已正常；这次 `exit=1` 是 qB WebUI 当时不回包（9091 端口在听、TCP 能连，HTTP 请求挂住，`os error 10053`），05:18 恢复，手工空跑 0.6 秒 `exit=0`。已给 qB 登录加传输层重试（只对请求没通试 3 次，间隔 15 秒；超时、连不上、连接被重置；密码错和 HTTP 错误不重试），体检的失败建议也会写明“qB WebUI 暂时卡住”。下一次计划任务仍要确认“回访结束 exit=0”。
- **GUI 自动化仍偏少**：已有 26 条不依赖窗口的纯状态/配置/文件测试；真实窗口渲染和按钮可用性仍靠手工，不把纯状态测试当成窗口验证。
- **本机跑不了行覆盖率**：Windows GNU 工具链缺 profiler runtime，`cargo llvm-cov` 报 `can't find crate for profiler_builtins`；覆盖率以 CI 的 77% 门槛为准。
- **Swift/.NET 遗留包**：本机没有 Swift，`dotnet` 只有运行时没有 SDK；只做静态核对，真实链路未跑。
- **图床孤儿图**：Pixhost 没有删除接口，上传成功到写缓存之间崩溃仍可能留孤儿图；当前只能靠上传缓存和清单对账，不能假装消除。
- **第三方依赖警告**：`gpui 0.2.2` 依赖的 `stacksafe 0.1.x` 会带 `proc-macro-error2 2.0.1` 的未来兼容警告；上游 `stacksafe 1.0.3` 不能直接替换，等 gpui 升级，不自行给第三方打补丁。

## 4. 隐私与凭据

**公开 Git 历史已完成改写并强制推送。** haidan、hdsky、pter 三个站的真实 passkey 在 2026-12-12 用 `git filter-repo` 从提交、分支和标签里替换成占位值；当前树和本地可达历史已无真实值，`fixture_secrets` 测试会拦住新增夹具里的非占位 `passkey=`。

**用户已在 2026-12-20 明确决定不处理以下两项，均按已接受风险保留，不再当作待办追问：**

1. GitHub 强制推送只改引用，旧提交 `75d82287ea5ec616aced9562b75564a4938234a1` 仍能按 SHA 打开（2026-12-20 复核 HTTP 200）；普通搜索看不到，但旧对象没有清理。
2. haidan、hdsky、pter 三个站的历史 passkey 没有在站点侧轮换，本机配置和 qB tracker 保持现状。

`Tests/BoxSendTests/Fixtures/` 下仍有含 `userdetails.php?id=` 的第三方页面快照，能看到其他站点的用户名、用户 ID 和勋章；后续新增夹具先替换用户名和用户 ID。详见 `PRIVACY.md`。

## 5. 文档维护边界

- 按轮次开发记录继续写简短的 `archive/REVIEW-<日期>-rN.md`（Standards / Spec / Interrogate 三轴结论），并在 `archive/README.md` 加一行；不再新开独立的按日期全仓审计、测试和洁癖大报告，需要留证据的放 `archive/`。
- 同一事实只留一个权威位置：站点现状 `SITES.md`，发种机制 `ARCHITECTURE.md`，运行命令 `OPERATIONS.md`，测试基线 `TESTING.md`，未完成项本文件，长期经验 `.workbuddy/memory/README.md`。
- 改文档前先看代码和运行态；历史报告里的“当前”只代表报告日期。

## 6. 风险

- **qB 有 tracker 不代表站上一定还在**：站点删种、账号被禁都会出现，发布前再确认一次是兜底。
- **qB 没 tracker 不代表一定没发过**：站上可能有，只是本地没挂；命中后转人工核对，不能直接当失败。
- **上传成功、站点审核通过、qB 校验 100%、站点同伴表看到自己** 是四层证据，前一层不能替代后一层。
- **改写种子可能泄露 passkey**：tracker 只能取目标站配置里的地址，日志要脱敏。
- **并发改同一批发种逻辑会互相覆盖**：`reseed/` 和 `sites/nexusphp/` 同一时间只让一个执行者改；并行任务先按 `affected_files` 查交集，有交集就串行。
- **北洋园收尾规则仍分两处实现**：Rust 与 `edit-seed.py` 的副标题去重、MediaInfo 嵌入由 `rust/crates/bsend/tests/fixtures/tjupt_finalize_cases.json` 共享样例锁定输出；改任一侧规则都要同时更新 fixture，不能只改一边。
