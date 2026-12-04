# Changelog

版本以 git tag 为准（Rust workspace 当前 `0.1.0`）。只记录用户可见/行为变化；
逐条技术细节见 `doc/ARCHITECTURE.md`、`doc/OPERATIONS.md`、`doc/ROADMAP.md` 与 git 历史。

> 历史条目里的“当前/现在”指该条日期。运行态数字、站点审核状态和测试数会变，以 `README.md`、`doc/TESTING.md`、`doc/OPERATIONS.md` 和 `bsend status` 为准；不要把旧条目里的时点结论当成今天的现状。

## [Unreleased]

### Added — 肉丝 SPA 上传接口客户端与 CLI（2026-12-03）

- **肉丝接口从“只读检查”推进到 Rust 客户端**：新增 `sites/peergo.rs`，只接受 `apiKeyStyle=peergo`，会拉 `GET /api/v1/session` 取 CSRF、查 `GET /api/v1/me/capabilities` 的 `torrent.submit`、拉分类和 facet，并在本地核对私有纯 v1、≤16 MiB、截图 1–6 张、文本上限。multipart 字段按前端真实写法发：`facet_selections` 是重复分片，每片 `{"facet_id":"genre","option_keys":["科幻"]}`；请求头带 `X-CSRF-Token` 和 `Idempotency-Key`。
- **新增 `bsend upload-api`**：默认只检查，`--apply` 才 POST；`--facet key=value` 可重复，`--screenshot` 可重复。用 `lajidui-86634.torrent`、临时 1×1 PNG 和 `genre=科幻` / `region=usa` / `resolution=1080p` 对真实肉丝做过只读演练，会话、权限、分类、facet 和本地种子检查通过。独立入口没有执行 `--apply`；真实 POST 走的是转种流水线。
- **已接进转种流水线**：`reseed`/`preflight` 遇到 `apiKeyStyle=peergo` 的站不再落 `[spa_api]`，而是走 `reseed/spa.rs` 的准备/提交流程。准备阶段会按标题/简介推断分类（电影/电视剧/纪录片/综艺）、必填 facet（类型/地区/分辨率），把最终简介里的图片按“第一张封面、其余截图”落成本地文件；提交阶段写临时 `.torrent`、下载截图、跑本地硬校验，再 POST，并在发后按接口 id 定位详情和下载站点种。`preflight` 已用真实肉丝草稿（Poirot）只读跑通：分类=电视剧、类型=剧情/悬疑/犯罪、地区=英国、分辨率=1080p，给出 8 个接口字段。
- **真实提交已打通，400 的根因是电影来源组**：2026-12-03 用 Bitter Moon 草稿真实提交返回 HTTP 201，站点 id [10571](https://rousi.pro/torrents/10571)，state=`pending_review`，4 张截图、29 文件、40.3 GB；qB 已加入并校验 100%，tracker 还没回包。此前一直按 `invalid_torrent_submission` 当成种子结构问题，实际是电影分类的 `requirement_group=source` 必选组没选：`source-medium` / `release-type` 各自 `required=false`，但整组必须选一个。补 `infer_source_requirement` 后同一条种子一次通过；`info.source` 大小写、`entropy` / `ttg_tag`、`announce-list`、16 MiB 分片和标题都不是根因。Coraline、Kim Sohee、Poirot 的 409 `torrent_already_exists` 是站内已有同 swarm/原始对象，公开搜索和当前账号 `/me/torrent-submissions` 都找不到，程序落待人工核对，不重投、不伪造详情页。
- **审核回访按 SPA 接口读状态**：`followup` 遇到 `apiKeyStyle=peergo` 不再解析前端壳 HTML，而是读 `/api/v1/torrents/{id}` 的 `state`；`pending_review` 记等审核，`published` 才下载接口种子挂回 qB，`rejected` 记审核没过，`deleted` 记站上已没有。2026-12-03 只读演练 `followup --dry-run --sites rousi` 正确识别 10571 仍在等审核。
- **测试基线**：Rust 全 workspace **852 条**（核心库 732），Python 80 条；格式和 Clippy 通过。

### Fixed — 熊猫 142727 复审通过并挂回（2026-12-03）

- **142727《侠女》的“审核不通过”已经收口**：2026-12-03 下午只读复核详情页，标题旁已是 `title="通过"`，页面没有“审核不通过”字样；`bsend followup --sites panda --limit 5` 把站点种子挂回 qB，覆盖从 `published_review_rejected` 改成 `reseeded`，`verifyHash=d95f0b7f27e105b870c2dcb004bbc642f4b52e61`，note 记“校验到 100%，tracker 已回包（做种 1 / 下载 11）；站点同伴表看到当前账号在做种（1 个做种者）”。qB 侧 `progress=1`、`state=uploading`、tracker `status=1`。详情页 https://pandapt.net/details.php?id=142727 。
- 这条只说明“标签去掉后站点复审通过”；此前 `e440d99` 的标签规则仍然有效，不能把 142727 的通过当成“横屏标签可以随便勾”。

### Added — 肉丝 SPA 上传接口只读检查（2026-12-03）

- **肉丝（rousi）的建种接口不再靠猜（2026-12-03）**：从 `upload-h0eAAgWu.js` 和 `torrent-upload-form-CE16o--Q.js` 确认真正接口是 `POST /api/v1/torrents`，multipart 字段包括 `category_id`、`title`、`subtitle`、`description`、`media_info`、`anonymous`、可选的 `imdb_id` / `tmdb_id` / `douban_id`、`facet_selections`、`screenshots`（多文件）、`torrent_file`；请求头要 `X-CSRF-Token` 和 `Idempotency-Key`，CSRF 来自 `GET /api/v1/session`。账号 `Schalkiii` 的 `GET /api/v1/me/capabilities` 确认有 `torrent.submit`，邮箱已验证；分类接口返回 11 类，电影必填 `genre` / `region` / `resolution`。前端限制：种子 ≤16 MiB、私有纯 v1，截图 1–6 张 JPEG/PNG/WebP/GIF，`description` ≤4 MiB，`media_info` ≤16 MiB。
- **只读检查脚本落地**：新增 `scripts/rousi-upload-check.py`，只做 GET 和本地文件检查，不发 POST，也不把 CSRF 写进输出。它会核对会话、`torrent.submit`、分类/facet，并用本地 bencode 检查 `info.private=1`、纯 v1、片数和 16 MiB 上限；截图按存在性、后缀、数量检查。用本地 `panda.torrent` 实测：15,235 字节、741 片、`private=True`、纯 v1 通过；临时 1×1 PNG 作为截图、`genre=科幻` / `region=usa` / `resolution=1080p` 时输出 `post=False`、无待处理项。
- **测试基线**：新增 9 条 Python 测试，覆盖私有 v1、非私有 v2、info hash 原始区间、截图后缀与空清单、文本字段空值和超限；Python **80 条**、Ruff 通过，Rust 819 条不变。自动提交代码还没接，任务 #204 仍是 pending；这次只是把接口、权限和边界从“未知”变成“可核对”。

### Changed — 手工超限图可选降级（2026-12-03）

- **手工 4K PNG 超限不再只有“改参数”一条路（2026-12-03）**：`seed-images.py` 新增 `--shrink-oversize`。手工运行默认仍在超过 Pixhost/imgbox 10,000,000 字节或 gifyu 100,000,000 字节上限时直接报错，不悄悄改人工挑的图；显式加该参数后，才按自动模式同一套逻辑转 JPG、按 3840→640 逐级降宽，仍超限才失败。超限报错文案会直接提示这个参数。用一张 17,888,719 字节的 4K PNG 实测，转成 2,415,407 字节 JPG，低于 Pixhost 10,000,000 字节上限。新增 1 条 Python 测试，Python **71 条**、Ruff 通过；Rust 819 条不变。

### Fixed — 熊猫横竖屏标签（2026-12-03）

- **熊猫普通影片不再自动勾「横屏HOR」（2026-12-03）**：142727《A Touch of Zen》被熊猫退审，页面保留 `横屏HOR` 标签，审核文字写“去除横屏BOR标签”（按笔误理解）。`tags.rs` 的 `Landscape` / `Portrait` 对熊猫改为只在标题或副标题明写“横屏/横版”或“竖屏/竖版”时才勾；其他站仍按 MediaInfo 宽高判断，正常 16:9 影片不再因为宽大于高被误勾横屏。原熊猫横屏用例改成“没有标题标记不勾”，另加 1 条“ptba 仍按 MediaInfo 勾横屏”的回归；全 workspace **819 条**测试、格式和 Clippy 通过，发布版 `bsend.exe` 已重建。
- **142727 已去掉 `横屏HOR`，但审核横幅还在（2026-12-03）**：`edit-seed.py --site panda --id 142727 --remove-tag 2 --apply` 返回 HTTP 200，编辑页复核 `tags[4][]` 的 `2`（横屏HOR）已不再勾选；详情页仍显示“审核不通过，原因：去除横屏BOR标签”。按用户约束没有给站点管理发站内信/PM，也没有重发种子；覆盖记录保持 `published_review_rejected`，等站点侧复审，不能写成审核通过。

### Fixed — 上传缓存按天清理并串行化（2026-12-03）

- **上传缓存不再无限长、并发不再重复传（2026-12-03）**：`screenshot-uploads.json` 从纯 `key → URL` 升到带 `uploaded_at` 的版本 2，旧文件读时自动迁移；旧格式没有每张图的时间，用文件修改时间近似，长期没动的缓存会过期。默认保留 30 天，`--upload-cache-days` 可改，`0` 表示不按时间清理。查缓存、上传、写缓存现在在同一把 `screenshot-uploads.json.lock` 里串行，两个进程同时看到未命中时，后一个会等前一个写完再判断，不再重复上传同一张图。进程在上传成功和写缓存之间崩溃仍可能留一张图床孤儿图，外部图床没有事务接口，这条边界不能假装消除。新增 3 条 Python 测试；Python **70 条**测试、Ruff 通过。

### Fixed — AVIF/HEIC 首图宽高（2026-12-03）

- **自动截图首图判断补 AVIF/HEIC（2026-12-03）**：自动截图保留源简介第一张图前会下载读宽高，以前只认 PNG/JPEG/GIF/WebP；AVIF/HEIC 读不出尺寸会走“保留”分支，横版截图可能占着海报位。现在 `iso_bmff_dimensions` 按 ISO BMFF 的 `ftyp` → `meta/iprp/ipco/ispe` 读真实宽高，只认 HEIF/AVIF 品牌，裸 `ispe` 不靠关键词猜，截断盒返回空。新增 AVIF、HEIC、`mif1` 和截断/裸 `ispe` 测试；全 workspace **818 条**测试、格式和 Clippy 通过。

### Changed — qB 双实例与 ban client 口径（2026-12-03）

- **5.3.0 保留全量库，4.6.7 只做版本例外（2026-12-03）**：5.3.0 继续承担约 42,799 条种子（WebUI `127.0.0.1:9091`、BT `44091`）；4.6.7 只放 star-space 那 4 条“5.3.0 被 tracker 拒、4.6.7 可用”的种子（WebUI `127.0.0.1:9092`、BT `49823`）。4.6.7 原来的 41,005 条全量 `BT_backup` 改名保留为 `BT_backup.full-20261203-082527`，不复制回新库，避免 4 万条重复加载拖慢启动。配置细节见 `doc/OPERATIONS.md` 4.0.2。
- **`ban client` 标签和 tracker 的 `Banned Client` 分开看（2026-12-03）**：`ban client` 是 qB 手动标签，2026-12-03 核对 5.3.0 里正好 4 条、全是 star-space；tracker 回包里的 `Banned Client` / `Anti-Cheater` 只说明这条种子、这个入口、这一次请求被拒，不等于站点整体封了 5.3.0。控制对比只有 star-space 4 条明确是版本差异；hdvideo、ptzone、sbpt、凤凰没有复现，pthome 对两个客户端都回 `Anti-Cheater`。覆盖仍按种子记 `published_checking_seed`，不按站点整体迁移客户端。

### Added — lajidui 超片数按 8 MiB 重建（2026-12-03）

- **超过 24,576 片才重建，正常转种保留源 pieces（2026-12-03）**：lajidui 实测片数上限 24,576，超过会回 `Too many pieces`。`torrent_rewrite.rs` 新增 `REBUILD_PIECE_SIZE=8 MiB`、`piece_limit_for_site("lajidui")=24_576` 和 `rewrite_for_target_with_piece_rebuild`；`reseed.rs` 只在该站源片数超限时走重建，并把 `info.source` 写成完整 `[pt.lajidui.top] lajidui`。正常转种仍逐字节保留源 pieces，不把 lajidui 的例外推广到所有站。
- **实机《迷失 S01-S06》已上传（2026-12-03）**：134 文件、`116,299,551,478` 字节，8 MiB 新种 13,864 片，hash `5954dc4eaa5025e84208bd23a2da6ba452f8baf3`，详情页 [86634](https://pt.lajidui.top/details.php?id=86634)。目标种已挂回 qB 5.3.0，`progress=1`、`pieces_have=13864/13864`、`stalledUP`，覆盖记 `published_awaiting_review`；tracker 还没回包，不能写成站点已确认做种。
- **验证边界**：Python/libtorrent 已全量生成 8 MiB 种并被 lajidui 接受；`bsend` 对这条 116GB 内容的真实回放只跑到约 60GB 就因 30 分钟工具超时中断，没有在 bsend 内完成整条 hash 自检。新增 3 条单测，全 workspace **817 条**测试、格式、Clippy 和 markdownlint 通过；发布版 `rust\target\release\bsend.exe` 已重建。

### Added — 上传页标签判据（2026-12-03）

- **每个标签都要有结论，未知标签硬拦（2026-12-03）**：新增 `reseed/tags.rs`，把上传页 `tags...` 复选框逐项映射成“按内容判据自动勾”或“明确不自动勾 + 理由”；页面出现没映射的标签时，`formcheck` 输出 `tagUnknown`，真发把缺口写进 `required_gaps` 并在 POST 前拦下，不再像旧逻辑那样匹配不到就静默留空。判据覆盖中字/国语/粤语/英语/中英双语、完结/连载/分集、Remux/DIY/原盘/UHD Blu-ray/WEB-DL/mUHD/3D、4K/1080p/8K、横竖屏、HDR10/HDR10+/杜比视界/HLG/菁彩 HDR/SDR、10bit、60fps/高帧、高码、高分、特效/特效字幕、Atmos/杜比、Hi-Res、多音轨、国英双语；声明类、题材/分类、制作组/平台、站点运营类明确不勾。多标签组只勾当前分类字段组（`crabpt`/`panda`/`ptba`/`iloli`/`ptfans` 用 `tags[4][]`，`ptsbao` 用 `tags[1][]`）。
- **全量盘点结果**：2026-12-03 对 46 个自动发种站跑只读 `formcheck`，43 个取到上传页，39 个有标签复选框，共 730 个选项、去重 217 个文案（62 个有内容判据，155 个明确不自动勾），`tagUnknown` 为 0；cspt（无发布权限）、hdbao（HTTP 500）、gtk（隧道失败）当次没取到上传页。标签文案解析同时修了 `input + <img>`（麒麟）和文字在控件前（`<label>中字 <input>`）两种结构，避免把半截 HTML 或空文案当成标签。`formcheck` 的标签结果改为直接来自逐项判定，pthome 那种一格塞两行（`演唱会` + `音乐标签`）的文案不会再因为显示文本和判定文本不一致被误报 `unknown`；新增 10 条标签测试，其中 1 条直接走 `prepare_upload` 验证 DIY 会勾上、没见过的标签会进必填缺口。
- **标签字段只认逐项判据（2026-12-03）**：`multiPicks.tags` 不再直接往提交字段里塞标签，只记提示；`requiredTags` 保留站点级显式必勾，但页面没有对应控件时记缺口。`apply_tag_plan` 写之前先清掉标签组旧值，防止上一次构造或旧配置残留。`wanted_tags*` 加 `#[cfg(test)]` 退出生产，`preflight` 不再接收标签列表，LuckPT 中字硬拦改由 `enforce_chinese_sub_tag` 按最终 `picked_tags` 执行；新增 `tag_plan_replaces_stale_tag_fields`、`multi_picks_do_not_override_tag_policy` 和 `wait_timeout_error_distinguishes_hidden_tab` 三条回归。另修做种回访把已确认状态误打回“做种待确认”的降级问题，新增 `peerlist_miss_does_not_downgrade_confirmed_seeding_status`。全 workspace **810 条**测试。

### Fixed — 账号识别与标签误判（2026-12-03）

- **NexusPHP 当前账号识别补齐 `#userlink` / `#curuser`（2026-12-03）**：`page_current_user` 原来只认“欢迎回来”后的链接或带“用户信息/个人资料”标题的链接；南洋 PT 的页眉没有欢迎语，左侧账号在 `<span id="userlink">`，点赞区在 `<span id="curuser">`，麒麟也有同类结构。新增容器选择器后，南洋 5 条、麒麟 3 条、pthome 7 条都核到“校验 100% + tracker 回包 + 同伴表看到当前账号”。
- **同伴表里自己只有纯文本也能认（2026-12-03）**：`parse_peerlist` 原来只遍历每行第一个 `<a>`；UBits 给当前账号 `Schalkiii` 不挂主页链接，只有纯文本，导致一直“没看到自己”。改为先找主页链接，再读第一列 `td` 纯文本按当前显示名精确匹配；UBits 3 条全部确认做种。
- **`no-hdr` 不再判成 HDR，`Bluray x265` 不再判成原盘（2026-12-03）**：Poirot 1080p Blu-ray x265 的 MediaInfo 带 `no-hdr`/`no-dhdr10-opt`，旧逻辑看到 `hdr` 就勾「HDR 真彩」；标题带 `Bluray` 但实际是重编码，旧逻辑也勾「原盘」。新增 `hdr_hay` 先剔除否定声明，新增 `is_bluray_disk` 要求 BD25/BD50/BDMV/ISO/原盘或 MediaInfo BDMV；重建发布版复查 `preflight --site muxuege --only Poirot` 已不再出现这两个标签。
- **`existed` 可能是候选区条目（2026-12-03）**：pthome 285413 的“该种子已存在”不是正式种子，而是 `offers.php` 候选；已下载目标种、核对 pieces 后挂回 qB，覆盖从 `manual_check_pending` 改为 `published_checking_seed`。pthome 候选规则：没发布过的用户先走候选，成功 5 个后可直接发布，候选 72 小时未通过会删，发布候选后要立即做种。
- **UBits 不再带 `blu-ray.com` 热链海报（2026-12-03）**：`blocked_image_host` 对 UBits 把 `blu-ray.com` 也判为不可用图床，只保留 pixhost 等可用图；只影响 UBits，其他站仍按原规则。新增 `prune_bluray_hotlink_on_ubits_but_keep_pixhost_poster`；全量 810 条测试、格式检查通过。

### Fixed — 转种字段与后台回访超时（2026-12-03 晚）

- **北洋园 `cname` 不再取到简介引用块（2026-12-03）**：tjupt《坠入》副标题没有 `【】`，旧逻辑扫简介里第一段含汉字的行，把 `[quote]` 里的 `ARDTU工具自动发布` HTML 当成中文名。现在先取副标题 `|` 前的名称段，再只认简介 `◎译名/◎中文名/◎片名` 行；无括号副标题也能得到 `坠落`。新增 `category_rule_cname_uses_plain_subtitle_before_descr_quote`、`category_rule_cname_reads_only_labeled_descr_line` 两条回归。
- **后台回访默认 45 分钟总超时（2026-12-03）**：`scripts/bsend-followup.ps1` 原来直接同步调用 bsend，网络请求卡住时会一直占着运行锁；凌晨 5:08 的计划任务就卡了 16 小时。现在用 `Start-Process` + `WaitForExit` 限时，超时杀进程并记 exit=124，下一轮按陈旧锁接管。
- **低发种站真发 5 条（2026-12-03）**：muxuege [60659](https://pt.muxuege.org/details.php?id=60659)、tey [628](https://pt.tey.cc/details.php?id=628)、tjupt [654512](https://www.tjupt.org/details.php?id=654512)、itzmx [13159](https://pt.itzmx.com/details.php?id=13159)、hdfans [288564](http://hdfans.org/details.php?id=288564)；均按 pieces + 文件清单核对后挂回 qB，校验 100%，当前等审核或 tracker 回包。当时全 workspace **814 条**测试、格式和 Clippy 通过。
- **hdfans 地区档只按产地行取（2026-12-03）**：`processing_sel` 原来拿整段简介匹配，《最佳出价》被 MPAA 行里的 `III(香港)` 抢先选成 `HK/香港`，实际产地是意大利。现在先取 `region_from_metadata`，意大利、西班牙等欧洲国家归到 `EU/欧洲`；产地行认不出才退回标题+简介。新增 `hdfans_region_uses_production_country_not_mpaa_line`。
- **认不出账号不再把已确认做种降级（2026-12-03）**：`check_seeding` 的“页面上认不出当前账号”分支原来无条件写“做种待确认”；爱萝莉 [56513](https://mua.xloli.cc/details.php?id=56513) 在 qB 校验 100%、tracker 已回包的情况下被从 `reseeded` 打回。现在和同伴表打不开的分支一样用 `unconfirmed_status(current)`，已有 `reseeded / assisted` 保持原状态；按备份恢复爱萝莉 56513 的 `reseeded`，`bsend status` 回到 `reseeded=176 / published_checking_seed=5`。

### Changed — 覆盖状态改名（2026-12-02）

- **把“等审核”和“等做种确认”从名字上分开（2026-12-02）**：`pending_review` 改叫 `published_awaiting_review`，`verifying` 改叫 `published_checking_seed`；前者是站点还没放行，后者是本地还没确认做种，两者不是前后阶段，可以同时成立。`review_pending` 改叫 `manual_check_pending`（站内命中但清单/hash 对不上，要人核对），`review_rejected` 改叫 `published_review_rejected`。旧名全部保留反序列化别名，历史 `coverage.json` 不用手改也能读；新写入和 GUI 图例用新名字。CLI/GUI 文案同步为“做种待确认”“等站点审核”“待人工核对”“站点审核没过”。新增 `scripts/migrate-coverage-status-names.py`，默认演练、`--apply` 才备份并原子写回，和 bsend 共用写锁；`scripts/set-cell-status.py` 继续接受旧名并归一成新名。
- **后台每 6 小时自动回访（2026-12-02）**：新增 `scripts/bsend-followup.ps1` 和 `.cmd`，Windows 计划任务 `BoxSend Followup` 每 6 小时跑一次，默认回访 80 条待审、核验 40 条做种，日志写 `%LOCALAPPDATA%\BoxSend\logs\followup-YYYYMMDD.log`，保留 30 天。qB 种子多时 tracker `status` 更新慢，回访没看到就留 `published_checking_seed` 等下一轮，不短时间反复强制 announce。全 workspace **783 条**测试、格式、Clippy、发布版 CLI 和 GUI 构建通过。

### Added — 发种前结构化预检（2026-12-02）

- **新增 `bsend preflight` 只读检查（2026-12-02）**：真发前除了人工翻审阅字段，现在可以跑 `bsend preflight --draft N [--site <id>] [--only <文字>] [--auto-images] [--json]`。它复用现有审阅的源页解析、上传表单构造和 LuckAudit 官方预审，再补目标站判重（先按 IMDb 区，再按片名 + 大小检索）和 G1–G5 发布门禁；文本报告直接列出判重结果、逐条门禁、结论和五项人工核对，`--json` 输出同样内容给脚本/GUI，字段值按字段名脱敏。判重检索失败或预算用完会写 `checked=false` 和原因，不冒充“站内没有”。只读边界：不写覆盖记录、不上传、不自动挂回；`--auto-images` 仍按既有审阅截图流程写截图清单。真实 LuckPT 草稿回放：`About.Kim.Sohee` 判重没有命中，`ready=false` 只因官方预审“未选择任何标签”；字段、5 张图片和门禁输出正常。新增 1 条 CLI 参数测试；全 workspace **758 条**测试、格式、Clippy、发布版 CLI 构建通过。
- **preflight 补“同片其他版本”提示，按特征严格判重（2026-12-02）**：判重没命中时，再按发布名和简介里的译名（`◎译名/又名/别名`，最多 2 个）各查一次结果页：名字相同或中文短名整段命中的列成“同片其他版本”（最多 5 条，不算重复、不阻断）。译名命中不再只看“大小接近”：大小只接受 **0.01 个显示单位**以内（如 0.01 GB），还要比对制作组、分辨率、片源、视频编码、音频编码、声道、字幕；只有制作组、视频、音频都已知且一致、其他已知项不冲突，才按判重命中阻断并写“判重方式：译名”，制作组/编码不同或信息不足的只列其他版本。LuckPT 卡片式结果页的大小列在标题 `</tr>` 之后，解析改为先认 `data-col="size"`，并在 `</td>` 之间补空格，避免把 `5.1` 和 `2.00 GB` 粘成 `5.12.00`。真实 LuckPT 草稿回放 `About.Kim.Sohee`：按译名 `Next Sohee` 查到 41.46 GB 的 [2139](https://pt.luckpt.de/details.php?id=2139)、8.88 GB 的 WiKi 重编码版 [12598](https://pt.luckpt.de/details.php?id=12598)，两条都只列其他版本，不再误判重复；LuckPT 的 `team_sel[4]` 在源组不是驻站组时回填「Other」=5。新增 9 条单测；全 workspace **774 条**测试、格式、Clippy 通过。

### Added — 收件箱巡检

- **自动发种每轮开头自动扫收件箱（2026-12-01）**：自动发种原先每轮开头只回访详情页审核标记和做种状态，收件箱里的审核拒绝、删种、管理员警告要等人工跑 `bsend inbox` 才看得到。现在每轮真实发种前会先取本轮自动发种白名单里的站（`--sites` 会再收窄），对这些站做一次只读 `messages.php` 列表扫描，把打不开的站、未读数、审核不通过/删种/警告条数和最多 5 条未读消息写进发种日志。只 GET 列表页，不点消息、不回信、不改覆盖记录；扫描失败只记日志，不挡发种。全量站清单仍用 `bsend inbox`。新增 1 条站点选择测试；全 workspace **754 条**测试、格式、Clippy 通过。

### Added — 发种链路加固（2026-12-02）

- **豆影带 Key 接口改为请求头传参，失败自动退回免 Key（2026-12-02）**：`assist.doubaninfoKey` 现在放在 `X-API-KEY` 请求头，不再拼进 URL；带 Key 的 JSON 接口失效、额度用完或没返回剧情时，自动退回免 Key 网页接口，不再一次失败就放弃补剧情。JSON 解析补了 IMDb 条目的 `plot` 字段，英文 BBCode 的 `◎ Description` 段也能取剧情；海报接口同样按这个顺序回退。实测 Key 对豆瓣、IMDb、剧集三类条目均返回 200，海报 dry-run 能取到《碟中谍8》海报并正常抽帧。
- **超大种子在提交前按已知站点上限拦截（2026-12-02）**：itzmx 实测 `torrent_too_large` 上限 266,240 字节，现在构造完提交字段、POST 之前就按长度拦截，落 `pending_offers`（待走候选入口），不再把种子发上去才等站点回跳候选页。
- **审阅报告补最终简介图片数（2026-12-02）**：`reseed` 审阅在标签勾选后直接给出“简介图片：N 张（按最终提交的简介统计）”，人工核对时不用再翻 `descr` 长字段数图。
- **LuckPT 中字标签映射修正（2026-12-02）**：内置默认配置的 `chinese_sub` 从 23 改成 6（23 是「原创」，6 才是「中字」），与站表实测值对齐；当前代码仍按表单标签文案匹配，配置映射同步纠正。
- **gifyu 备用图床走本机代理可用（2026-12-02）**：gifyu 直连被 Cloudflare 403 challenge 挡住，但走本机 `127.0.0.1:7890` 代理时首页返回 200 且能拿到上传令牌，已真实上传一张 1920×1080 JPG 得到 `https://s15.gifyu.com/images/bcJTu.jpg`。`seed-images.py` 新增 `--fallback-uploader gifyu`，pixhost 失败时自动换 gifyu；配置新增 `assist.imageProxy`，自动截图会把它传给脚本。新增 1 条配置解析测试；全 workspace **757 条**测试、格式、Clippy、Python 66 条测试和 Ruff 通过。

### Fixed

- **星云阁制作组默认值补 Other（2026-12-02）**：`team_sel[4]` 默认「请选择一项」=0，源组不在站内列表时提交 0 会被站点视为未选；现在空/0 时选 `Other=5`，预检和审阅都显示 `team_sel[4]=5`。当天真发仍被站点 WAF 回 HTTP 403，未建种、未重投。
- **熊猫 DIY 发布自动补勾 DIY 标签（2026-12-02）**：标题或副标题明写 `DIY` 时，`wanted_tags_for_site` 对熊猫补 `DIY` 标签；142607《怪宴》因漏勾被 NoCaps 退审，编辑页补勾后拒绝标记消失，标签变为 `DIY` + `中字`。其他站和普通发布不跟着变，新增 `panda_diy_release_adds_diy_tag` 回归测试。
- **上传成功但回包仍是上传表单时按未确认处理（2026-12-02）**：站点已经建种、回包却不跳详情页也不给成功提示时，旧逻辑会当成“必填字段缺失”直接记失败；现在按未确认发布处理，再用发布名 + 总大小站内核对，红豆饭 288554 的现场不会再被误判。
- **站点没有 DDP/E-AC-3 档时音频回退 Other（2026-12-02）**：咖啡、劳改所的音频下拉只有 AAC/AC3/Other，DDP 标题原来会卡在 `audiocodec_sel` 未选；现在有 `Other/其他/其它` 就选它，并在审阅提示“不冒充 AC3”，普通 DD 不触发。

- **tracker 拒绝客户端不再写成普通报错（2026-12-02）**：`tracker_status_note` 以前只按 status=4 输出“tracker 报错：Banned Client”，看不出是站点拒绝当前客户端。现在先认 `Banned Client` / `Anti-Cheater` / “客户端被禁用/禁止”，直接写“tracker 拒绝当前客户端（原因），按这条种子/入口处理，换该入口允许的客户端后再试”；status=2 仍优先，避免别站 tracker 的拒绝字样盖过目标站已回包。只改提示文案和判定复用，不把这类格子记成已做种，也不触发重投。扩展原有 tracker 快照单测；全 workspace 当时 758 条。

- **GitHub Actions 的 EXE001 失败收口（2026-12-02）**：`2fe505a` 的 scripts 任务在 Linux 上把 16 个带 shebang 的 Python 脚本判成 `EXE001`（shebang 存在但文件在 Git 索引里不是可执行），当时 Windows 本地 Ruff 看不出来。批量补过可执行位后又清出剩余两处：`scripts/ci-check.sh` 和 `windows/make_icon.py` 现在是 100755。新增 `scripts/tests/test_script_modes.py`，直接查 `git ls-files -s` 和 `git grep`，带 shebang 的文件不是 100755 就在本地和 CI 一起失败，不再等 Linux 任务才发现。Python 行为测试 **67 条**全绿，Ruff `EXE001` 单独复跑通过。
- **自动截图上传可续跑、超限自动降级、豆影重试与 WebP 宽高（2026-12-01）**：自动截图原先按顺序上传，某张失败时前面已传的图没有记录，重跑会重复上传并留下图床孤儿图。现在每张上传成功后按「图床 + 文件内容指纹」记进截图清单同目录的 `screenshot-uploads.json`，立即原子落盘；重跑会沿用已上传的直链，`--refresh-uploads` 才强制重传。`--auto` 模式下超过图床上限的图会自动转 JPG，并按 3840→640 逐级降宽，仍超限才报错；手工运行保持原来的“超限直接报错”，不会悄悄改图。用一张 24,920,704 字节的 4K PNG 实测：自动转成 6,261,013 字节 JPG，低于 Pixhost 10,000,000 字节上限。豆影免 Key 接口补了 429/5xx 的有限重试和退避，403/404 等明确拒绝不重试。首图宽高判断补了 WebP 有损（VP8）、无损（VP8L）和扩展（VP8X）三种格式，横版 WebP 不再因为读不出尺寸被当海报保留。新增 1 条 Rust 测试、4 条 Python 测试；全 workspace **753 条**测试、格式、Clippy、Python 66 条测试和 Ruff 通过。
- **自动截图按最终图片缺口补图、首图宽高判断与清单原子写入（2026-12-01）**：自动截图原先只在没有截图清单时触发，源图被剪死图后只剩 1–2 张时不会补。现在审阅构造完提交字段后会数最终简介图片，低于站点硬性底线或自动截图目标 3 张就重抽一次并重建字段；只覆盖带 `"auto": true` 的自动清单，手工清单永远保留。自动截图写清单时加 `auto` 标记，重抽后用新简介重建段序上下文，避免段序/海报前置规则按旧简介把新图重排掉。源简介第一张图会下载读宽高，竖版/方图才保留作海报，16:9 横版截图不再占着封面位置。本地视频发现改为逐成员种子尝试，第一条路径失效不再误报“没有完整视频”；`seed-images.py` 的 qB 路径补认 `.m2ts`/`.mts`，截图清单改成临时文件 + 原子替换。隔离回放 `Murder.by.Death`：日志显示首图是竖版/方图、保留海报并抽 3 张，LuckAudit 100/100；把自动清单压到 1 张后回放，日志报“最终 2 张（自动补图目标 3 张）”，重抽 3 张并重建字段，预审仍 100/100。全 workspace **752 条**测试、格式、Clippy、Python 62 条测试和 Ruff 通过。
- **好学（haoxue）详情页与审核角标可解析（2026-11-30）**：好学是 FluxTorrent/Next.js 单页站，详情页没有 `download.php?id=` 锚点，旧解析器找不到下载链接就直接返回 `None`，`followup` 一直把 23943 记成“打不开”。现在详情页兜底从 `h1.td-head__name` 取标题，下载地址按 `/api/v1/torrents/<id>/download` 拼；审核角标改从 `article.td-page` / `.td-head` 可见主体里找，不再被 `<script>` 里的转义副本带偏。真实页面演练从“打不开 1”变为“仍在等审核 1”，没有改覆盖记录。新增 3 条解析/审核测试；全 workspace **713 条**测试、格式、Clippy、MSRV 1.88 通过。
- **上传测试偶发失败定位（2026-11-30）**：Windows 上测试服务器从非阻塞监听 socket accept 出来的连接会继承非阻塞标志，请求还没到时读成 `WouldBlock`，服务器直接丢连接，客户端把明确的 403/404 截断回包误看成“发到一半断连”，偶发落进“未确认”。测试服务器现在 accept 后显式改回阻塞模式，并给上传失败用例补了可读的诊断输出；四个上传用例各连跑 15 次 0 失败。
- **Cookie 恢复入口与 Python 锁心跳（2026-11-30）**：新增 `bsend cookies --restore`，`cookies.json` 缺失或损坏时从 `.bak` 恢复，当前文件还能解析则拒绝覆盖，损坏文件改名 `cookies.json.corrupt-<时间戳>` 留证；GUI/CLI 不会再因为一个坏 Cookie 文件只剩手工修复一条路。`scripts/coverage_lock.py` 持锁期间每 60 秒刷新锁文件时间，超过 2 小时的长任务不会被当成崩溃残留；刷新前复核 token，锁被接管后旧进程不再续命。新增 2 条配置恢复测试、1 条 CLI 参数测试和 1 条 Python 心跳测试；全 workspace **710 条**测试、格式、Clippy、MSRV 1.88 通过。
- **审计提交复核补漏（2026-11-30）**：上传请求的本地构造错误（multipart、HTTP 客户端）和 DNS/连接失败不再算“站点可能已收下”，避免明确失败被记成 `posted_unresolved` 并占发布额度；只有超时、断连和正文写一半仍按未确认。multipart 测试服务器补读 chunked、`Expect: 100-continue` 和 trailer，消除了 307/308、零字节回包等用例的偶发失败。Cookie 保存前先校验当前 `cookies.json`，当前文件损坏时拒绝备份和覆盖，上一份 `.bak` 不会被坏字节替换。常驻 Markdown 文档接入 `markdownlint-cli 0.50.0`，CI 新增 `markdown` job；本地提交/推送钩子修正密钥扫描的 `true` 拼写和 CRLF 下的 Shell 语法检查。全 workspace **707 条**测试、格式、Clippy、MSRV 1.88、发布版 CLI 和 GUI 重建通过。
- **全仓审计修复数据安全与误发布风险（2026-11-30）**：损坏索引即使备份成功也禁止空写，并在 qB/站点请求前中止；同清单不同 pieces 不再自动推送；`posted_unresolved` 和新发 `pending_review` 计入日限额；qB 409 不再误记已辅种；做种确认统一要求活动上传态、目标 tracker `status=2` 和同伴表看到自己；锁丢失后 worker 停止，坏账本和失锁都在外部动作前拦截。全 workspace **705 条**测试、格式、Clippy、MSRV 1.88 通过。
- **上传与 GUI 发布路径收口（2026-11-30）**：一次发布任务最多一次 multipart POST，302/303 只转 GET、307/308 不跟随；2xx 正文截断归“未确认”，403/404/5xx 截断仍明确失败；手动、GUI 和自动发布共用完整门禁，GUI 确认复用当前审阅字段，配置或草稿变化即失效；Cookie 文件损坏和备份失败不再被静默覆盖。
- **工程门禁与凭据卫生（2026-11-30）**：Rust 发布工作流补格式和 Clippy；Windows 本地彩排默认包含 GUI；Python 锁边车存在即失败关闭；Swift/.NET 遗留包补齐 `boxsend_set_ssh_exec` 导出；12 份旧夹具中的 7 个 passkey 形态值已换成确定性假值。若历史值曾有效，仍需在各站点轮换，删除当前值不等于消除公开历史风险。

- **陈旧锁接管不再抢走刚建的新锁（2026-11-29）**：旧接管逻辑是“看到锁陈旧 → 改名 → 重建”，但这两步之间不是原子的。A 进程把旧锁改名、建好新锁后，B 进程仍可能拿着刚才的陈旧判断去改名，把 A 刚建的新锁抢走，结果两个进程都返回成功。现在每次接管先抢同一目录下的 `.takeover` 边车锁，拿到后再确认一次主锁仍然陈旧才改名；边车锁用 RAII 删除，超过 60 秒的残留边车会在下一次接管时清掉。新增确定性单测 `takeover_rechecks_staleness_and_keeps_fresh_lock`：确认陈旧后把同一路径换成新锁，再调用接管，新锁必须原样保留；原有的双线程竞态测试连跑 30 次 0 失败。全量 **620 条**测试、fmt、clippy 全绿。

- **覆盖记录读取失败不再被空索引覆盖（2026-11-29）**：`ContentIndex::load` 旧逻辑把所有 `read_to_string` 错误都当成“文件不存在”，文件明明在、只是权限/磁盘暂时读不了时返回空索引，下一次 `save` 会把 23 MB 的 `coverage.json` 整份写成空。现在只把 `NotFound` 当初次运行；其他错误把原文记进 `load_error`，`save` 见到它直接拒绝覆盖，路径是目录或不可读时也不会被空文件替换。解析失败时仍先把坏文件改名成 `.corrupt` 留证；如果改名和复制都失败，也记 `load_error` 并拒绝覆盖，坏文件原样保留。新增两条单测：`unreadable_index_is_not_overwritten_by_empty_save` 用目录冒充索引文件，`corrupt_index_without_backup_is_not_overwritten` 让 `.corrupt` 备份目标变成目录，确认两种情况下保存都被拒绝。只读的 `status`、`report`、`layoutcheck` 加载失败时会先打警告，避免把空覆盖当成真实统计。全量 **619 条**测试、fmt、clippy 全绿。

### Changed

- **截图链路补真格式、HDR、自动选帧、中文字幕和本地 BDInfo（2026-12-01）**：`scripts/seed-images.py` 增加 `--format png|jpg`，PNG 用 `-c:v png`、JPG 用 `-c:v mjpeg`，不再靠改后缀冒充；默认先抽 2–3 倍候选帧，按亮度、对比度、锐度和色彩打分并保持时间间隔，剧集包优先 `S01E01` 这类正片，没有剧集号才按体积取最大；`--burn-subtitles` 自动挑中文文本字幕，烧录时用 `setpts` 补回 `-ss` 归零的时间戳，PGS/VobSub 图形字幕跳过；HDR/杜比视界按 `smpte2084`/`arib-std-b67`/DOVI 判断，优先 libplacebo、失败回退 zscale、再回退普通缩放。`scripts/rehost-descr-images.py` 和 `seed-images.py` 共用新增 `scripts/bsend_media.py`：按文件头认真实图片类型，Pixhost 直链节点从接口 `th_url` 的 `tN` 推 `imgN`，不再写死 `img3`，接口给错后缀时按真实格式纠正。新增 `scripts/bdinfo.py`，输入含 `BDMV` 的目录或 `.iso`，调外部 `BDInfo.exe` 扫全盘并取最长播放列表，`--playlist`、`--out`、`--json`、`--dry-run` 可用；BDInfoCLI 只作为外部 LGPL-2.1 exe 调用，不打包。`seed-images.py --sheet` 生成本地 HTML 素材预览页；新增 `scripts/preflight-pressure.py`，批量前只读检查内存和 qB 响应，给出 `scanConcurrency` 建议，不改配置或 qB 全局参数。新增 41 条 Python 单测；本地用合成视频验证了真 PNG/真 JPG、中文烧录、HDR（libplacebo）、真实 Pixhost 上传和 BDInfo 命令演练，Python 全量 51 条测试、Ruff 全绿；CI 测试环境补装 `requests`，避免新模块导入失败。
- **维护脚本证据目录移出仓库、Ruff 进 CI（2026-12-01）**：`scan-site-messages.py`、`browser-inbox-check.py`、`clean-live-descr.py`、`live-smoke.ps1` 的输出统一改到 `%LOCALAPPDATA%\BoxSend\evidence`，写前自动建目录；`sync-snap.ps1` 不再写死仓库和截图目录。`scripts/` 的 53 条 Ruff 告警清零，`.github/workflows/scripts.yml` 增加 `ruff==0.16.10` 门禁。`artifacts/` 已按用户确认整目录删除。

- **待审种子回访按时间轮转（2026-11-29）**：`bsend followup --limit` 旧排序只看“等审核优先 + 内容键”，结论没变（仍在审、详情页打不开）不写任何回访时间，54 条 `pending_review` 的 `lastSeedCheck` 全是 0，每次 `--limit 20` 都重新看队首同一批，后面的条目永远轮不到。覆盖记录新增 `lastReviewCheck` 单独记审核回访时间，选条目改成 `(lastReviewCheck, 状态优先级, at, key, site)`；结论没变、站点配置错误、详情页打不开也写回访时间，`no_budget` 不写。`mark_cell`、`settle` 同步写这个字段；做种核验继续用 `lastSeedCheck`，`followup --all` 不会把审核回访冒充成做种核验。真实分三批、每批 20 条覆盖全部 54 条待审种子，每条都有了独立回访时间；muxuege [59990](https://pt.muxuege.org/details.php?id=59990) HTTP 500、haoxue [23943](https://www.hxpt.org/torrent/23943) 解析不出标题/下载链接，仍按“打不开不算结论”，不写成站点没有。新增 e2e `e2e_review_followup_limit_rotates_pending_cells`：两条待审格子、`limit=1` 连跑两次，第二次轮到第二条，且审核回访不写 `lastSeedCheck`。全量 **617 条**测试、fmt、clippy 全绿。

- **LongPT 再发 51425、51424 补标签后审核通过（2026-11-29 上午）**：新发《Liar Game S01 2007 2160p WEB-DL》[51425](https://longpt.org/details.php?id=51425)，37.31 GB、7 张图（pixhost 海报 + 3 张源站截图 + 3 张本机抽帧），标签「中字 高分 完结」；qB 目标种 `28ca9d48…` 已校验 100%，但站点 tracker 仍 `status=1`，覆盖记 `verifying`。另一条《Armageddon 1998 1080p BluRay》[51424](https://longpt.org/details.php?id=51424) 被 LongPT 自动审核退回，原因是缺「英字」「特效」「高码」；已用 `scripts/edit-seed.py --add-tag 9 --add-tag 11 --add-tag 15 --apply` 补齐，页面标签变为「英字 国语 中字 高码 特效」。随后复核两条详情页都已无“审核不通过 / 未审 / 待审 / 禁止”任何标记，说明自动重审已过；qB 两条都只挂 LongPT tracker、progress=1、state=`stalledUP`，但 tracker 仍 `status=1`，覆盖都记 `verifying`，没有写成已做种。按项目规则没有给站点管理发站内信/申请复审。

- **LongPT 自动标签、审核收尾状态与 verifyHash 保留修复（2026-11-29 上午）**：`wanted_tags_for_site` 补 LongPT 三条自动推导——MediaInfo 有 `Text ... English` 时勾「英字」、副标题出现“特效字幕”时勾「特效」、按分辨率阈值（4K ≥15 Mb/s、1080p ≥9 Mb/s、720p ≥4 Mb/s）勾「高码」；`Menu #1` 里的 `Language: English` 不再被当成英文字幕。修掉三个会丢 `verifyHash` 的路径：`coverage::insert_done_cell` 在确认做种时保留调用方给的 hash，`review::mark_cell` 改审核结论时不再清 hash，`review::settle` 在审核结束、qB 里本来就有目标种时保留 hash；`check_seeding` 的审核分支先取已有 hash 再从成员种子回填，51416 的“下载器里找不到挂着该站 tracker 的种子”误报因此消失。`review::settle` 同时改为只有目标站 tracker `status=2` 才写 `reseeded`，否则写 `verifying`，不再把“本地校验 100%”直接当成“已在做种”。新增 3 条标签单测、1 条 verifyHash 保留单测、2 条审核收尾 e2e，并加强审核回访 e2e 的断言；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 和全量 **591 条**测试全绿。

- **LongPT 51416 审核与做种收口（2026-11-29 早）**：补「高分」标签后站点自动重审，[51416](https://longpt.org/details.php?id=51416) 详情页已无“审核不通过 / 未审 / 待审 / 禁止”任何标记，显示 `1 个做种者 | 2 个下载者`、完成 1 次；`viewpeerlist.php` 的做种者表出现 `Schalkiii`、`qBittorrent/5.3.0`。qB 同 hash 种子 `c70ce0e0…` 校验 100%、state=`uploading`、累计上传约 4.75 GB，tracker 明细 endpoint 已 `status=2`；`bsend followup --sites longpt --all` 按“progress 100% + 目标 tracker 回包 + 同伴表看到自己”确认做种，覆盖记录从 `review_rejected` 改为 `reseeded`，note 写“校验到 100%，tracker 已回包（做种 1 / 下载 2）；站点同伴表看到当前账号在做种（1 个做种者），已确认”。同时修掉同 hash 手工挂回丢校验凭据的 bug：`bsend pull` 遇到“下载器里已有同 hash、只挂目标站 tracker”时补写 `verifyHash`，带凭据的 `Seeding` 格子下一轮也会做站点同伴表核验；新增 2 条单测，全量 **583 条**测试、fmt、clippy 全绿。`doc/SITES.md`、`doc/ROADMAP.md`、`doc/SITE-REVIEW-2026-11-28.md`、`doc/OPERATIONS.md`、`doc/TESTING.md` 已同步；旧“等自动重审 / 覆盖 review_rejected / tracker status=1”的时点结论作废。

- **AGSVPT 546963 审核标记消失、确认做种（2026-11-29）**：`bsend followup --sites agsvpt --all` 回访 [546963](https://www.agsvpt.com/details.php?id=546963) 时页面已无 `( 禁止 )` 或审核横幅，详情页显示 `2 个做种者 | 0 个下载者`；程序判“页面正常没有审核标记”，qB tracker 已回包，同伴表看到 `Schalkiii` 在做种，覆盖记录从旧的审核拒绝改成 `reseeded`。此前按站规把海报移到 `kdescr` 最前、补方舟标签 52、把简介从 11 张图剪到 4 张 pixhost 活图（1 海报 + 3 截图），旧“等管理重审”状态作废；没有重发、没有给管理发站内信。`doc/SITES.md`、`doc/SITE-DEBUG.md`、`doc/ROADMAP.md`、`doc/SITE-REVIEW-2026-11-28.md` 已同步。

- **LongPT 入口确认并新发 51416（2026-11-29）**：LongPT 的 `upload.php` 旧结论“只有 `bonusrain.php` 捐款表单、程序按 `no-form` 中止”作废。带有效登录态时页面同时有捐款表单和 `takeupload.php` 真上传表单（file input、textarea、23 个 input、11 个 select）；没有登录态才会落到登录页。程序已按真表单发布《Coraline 2009 1080p BD50》[51416](https://longpt.org/details.php?id=51416)，作者 `Schalkiii`、43.71 GB、5 张图；上传构造 hash `cfa97ef0…`，站点改写后 `c70ce0e0…`，pieces 和 178 个文件清单一致。已从站点下载种子挂回 qB、只挂 LongPT tracker、progress=1，tracker 仍 `status=1`；2026-11-29 01:27 站点同伴表已看到 `Schalkiii` 做种 100%、客户端 qBittorrent/5.3.0，但 tracker 没到 `status=2`，不写成已确认做种。站点自动审核随后退审：源页豆瓣 8.5/10，未勾「高分」；`wanted_tags_for_site` 已补 LongPT 规则（豆瓣评分 ≥ 8.0 自动加「高分」），并用 `scripts/edit-seed.py --add-tag 13 --proxy` 给 51416 补上标签，编辑页回 302、复核标签已勾选；页面仍挂旧退审文案，等自动重审，覆盖记 `review_rejected`。新增 `longpt_region_before_source`，只对 LongPT 把地区放回片源前（`1080p USA Blu-ray …`）；`strip_cross_site_boilerplate` 扩展识别 CarPT 的“本站所有资源均为网友上传”“您的保种是PT站”两段声明，LongPT 51416 的简介从 11,780 字节降到 11,139 字节。三条新单测通过；全量 **581 条**测试、fmt、clippy 绿。为让 LongPT tracker 走代理，qB 已重启并恢复 WebUI，加载 42,499 条成员种子；带 passkey/info_hash 和 qBittorrent UA 的 announce 经代理能回 200 成功 bencode，但 qB 抽样 300 条做种中的种子只有 2 个 tracker `status=2`，说明 4 万多条的 announce 队列还没跑完；qB 代理已恢复原来的 `None`，避免影响其他种子。发种统计 44 站、158 条。（以上为 2026-11-29 01:27 时点；同日 08:15 已收口，见上一条。）

- **财神结构门禁、幸运中字硬拦、藏宝阁发后图片复探（2026-11-28 晚）**：财神（`cspt`）新增三条结构硬规则：MediaInfo 必须落在独立栏、简介里不能出现 MediaInfo/BDInfo 块、图片外面不能包 `[url]`/`<a>`；图数底线改成 4 张 = 1 张海报 + 3 张截图。三条规则同时进 `gates` 的发布检查和 `reseed::form::enforce_structural_rules` 的最终字段检查，手动 `reseed` 和自动发种都会在提交前写 `required_gaps` 并中止。幸运站（`luckpt`）把「有中文字幕但没勾中字」在 `preflight` 里改成硬错误，`enforce_chinese_sub_tag` 再按最终 `picked_tags` 查一次；官方 LuckAudit 仍是最终证据，只读回放《人民的名义》草稿时就是 LuckAudit 报「中文字幕未选择中字标签」后中止。藏宝阁发后自检在抓到新种详情页后，会再解析页面简介并逐图探测，有打不开的图就警告数量，不改覆盖状态、不自动换图，也没有 10 分钟定时器。财神真站回放被站侧挡住：带登录态访问 `upload.php` 仍明确回“你没有发布种子的权限，普通会员请到候选区提交”，收件箱 211299/211298 只是两条种子审核通过，不等于上传权限恢复；没有构造提交字段，也没有硬发。全量 **578 条**测试、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 全绿。

- **发布后做种核验接上站点同伴表（2026-11-28）**：`bsend followup` 现在会在审核回访后，对“已转种 / 已辅种 / 校验中”的格子继续核对做种状态。顺序是 qB progress 和状态（只认 `uploading / stalledUP / forcedUP`，暂停、排队、重新校验都不算）→ 目标站 tracker `status=2` → 站点详情页和 `viewpeerlist.php` 同伴表；只有“progress 100% + 正在做种 + 目标站 tracker 回包 + 同伴表看到当前账号”才确认做种，同伴表打不开、认不出当前账号、只看到别人都留在“校验中”，不硬写已做种。详情页解析新增当前登录账号识别（页眉“欢迎回来”或“用户信息”图标），同伴表只认做种者表，避开带当前账号链接的页眉表，也避免把下载者当成做种者。新增 `coverage.lastSeedCheck` 按最久没核过的顺序轮转，`--seeding-limit` 默认每轮 20 条、`0` 可关；自动发种每轮开头也核 20 条。真站验证：熊猫 [141840](https://pandapt.net/details.php?id=141840) 演练和正式各一次，tracker 回包、同伴表 8 个做种者并看到 `Schalkiii`，结论落 `reseeded`；AGSVPT [546963](https://www.agsvpt.com/details.php?id=546963) 演练通过，页眉图标认出当前 uid、同伴表 2 个做种者看到自己。全量 **574 条**测试、fmt、clippy 全绿。

- **新增 `bsend inbox` 只读收件箱巡检（2026-11-28）**：打开各站 `messages.php` 列表页，列出消息标题、发件人、时间、已读/未读，并粗分为「审核不通过 / 删种断种 / 警告违规 / 其他」；只 GET 列表页，不点消息正文、不发站内信、不回信、不改覆盖记录。默认站点与 `bsend stats` 同源（发种统计里有记录的站，当前 44 个），`--sites` 可指定站，`--limit` 控每站条数，`--concurrency` 控并发（1–12），`--json` 给脚本。真站只读扫 44 站：41 站成功，hdbao 仍 HTTP 500，hdtime、ptcafe 连接被重置；列出 19 条审核不通过历史消息和 1 条断种提醒。列表分类只是线索，历史消息不代表当前覆盖状态，改覆盖仍以详情页审核标记为准。新增 4 条解析/分类单测和 1 条 CLI 参数单测；当时全量 **565 条**测试、fmt、clippy 全绿。

- **遗留项收口：审核拒绝清零、8 条“校验中”查明是 tracker 拒绝客户端（2026-11-28 晚）**：cspt [259870](https://cspt.top/details.php?id=259870)、qingwa [208692](https://qingwapt.com/details.php?id=208692) 和 [208575](https://qingwapt.com/details.php?id=208575) 三条原 `review_rejected` 已按站规改完并重新保存：删掉源站 1PTBA `[quote]`、拆掉图片外 `[url]`、删简介里的技术参数块、用 pixhost 换 3 张截图、补 676 字节 BDInfo；cspt 已审核结束，qingwa 两条页面仍显示历史拒绝文案，按“改完自动进待审队列”记 `pending_review`。city13 [88464](https://13city.org/details.php?id=88464)、[88256](https://13city.org/details.php?id=88256) 和 hdvideo [79086](https://hdvideo.top/details.php?id=79086) 页面已无审核标记，qB 分别上传 5.6GB / 1.4GB / 227MB，改 `reseeded`。8 条 `verifying` 逐条直连 announce，特定种子/入口回 `Banned Client`（hdvideo、ptzone、sbpt）和 `Anti-Cheater`（pthome），不是没挂回；这只说明那一次、那个种子/入口被拒，不能写成这些站整体禁用 qBittorrent 5.3.0。2026-12-03 用 5.3.0 / 4.6.7 控制对比后，只有 star-space 4 条明确是 5.3.0 被拒、4.6.7 可用；hdvideo、ptzone、sbpt、凤凰没有复现成版本差异，pthome 对两个客户端都回 `Anti-Cheater`。覆盖按种子记 `published_checking_seed`，不按站点整体迁移客户端。新增 `scripts/clean-live-descr.py`（已发种子简介清理演练/提交）和 `scripts/reclassify-old-drafts.py`（22 条旧草稿从 `failed` 改 `skipped`）；cangbao Coraline 和 ptzone 白色巨塔按站上不同版本改 `other_version`，`failed` 47→23。全量 **560 条**测试、fmt、clippy 全绿。

- **ptzone 自动补标题年份/制作组并真发、itzmx 超大种子给结论（2026-11-28 下午）**：ptzone 上传前会从副标题/简介/MediaInfo 抽四位年份补进标题，`team_sel` 为空或 `0` 时按站内选项选 `Other`（值 5）；发后定位、自检和审阅统一按站点标题比对，不再拿没有年份的原始标题误判。真实新发 [194730](https://ptzone.xyz/details.php?id=194730)，详情页作者 `Schalkiii`、创建时间 `2026-11-28 13:59:41`，回包 `existed=1` 但确认是本次新发；已挂回 qB、校验 100%，tracker 仍 `status=1`，覆盖记 `verifying`。itzmx 的 294GB / 155 文件波洛合集，16MB 分片导出的 `.torrent` 371,586 bytes，超过站点 266,240 bytes；8/4/2MB 分片更大，压进上限约需 32MB 分片并重哈希 294GB。当前只做单 tracker 字节级改写，不支持按站上限重新分片；这条按站点规则记 `skipped`，不重发。2026-12-03 已为 lajidui 增加 8 MiB 重建兜底，其他站仍没有通用重分片。17 条 `review_pending` 逐条分类：8 条 luckpt 和 ptba、sbpt 的已知不同版本改 `other_version`，hdvideo Dark City 已补挂；当前发种统计 **44 个站点、157 条**。全量 **557 条**测试、fmt、clippy 全绿。
- **四种发种结果有 GUI 说明、hdfans 新发纠错、上传重投修复、真发核对方法学（2026-11-28 下午）**：发种统计页和说明页逐条解释 `posted` / `posted_verifying` / `pending_review` / `posted_unresolved`。当前统计基线 **44 个站点、156 条**，最近一条是 gtk [56069](https://pt.gtkpw.xyz/details.php?id=56069)。hdfans 的 `medium_sel` 只有「1080P/i压制」「720P压制」时，旧逻辑会留 `0` 但预检仍显示通过；新增 `pick_encode_option`，按标题分辨率选对应中文压制档，补回归测试 `reencoded_disc_picks_chinese_encode_option_by_resolution`。**上传 POST 网络中断不再原样重投**：第一次 POST 可能已建种，重投会回 `existed=1`，把新发误判成旧种；改为交回“未确认”，按名称+总大小站内核对。hdfans [288175](http://hdfans.org/details.php?id=288175)、[288180](http://hdfans.org/details.php?id=288180) 就是现场：详情页作者 `Schalkiii`、目标种内嵌源文件名，复核后按新发 `posted_verifying` 纠正，qB 校验 100%，tracker 仍 `status=1`。真发前“站规 → 门禁 → AI 判断”三层核对写进 `AGENTS.md` 和 `doc/OPERATIONS.md` 5.6。全量 **554 条**测试、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 全绿；GUI 已用 `gui-release` 重建。
- **杏坛图床自动转存 + 站点发种统计（2026-11-28）**：杏坛正式提交前自动把简介第一张图转存到官方图床 `img.xingtan.one`，用 `cookies.json` 的登录态取 CSRF、上传、替换简介和相关字段；登录失效会明确中止，dry-run 不触发外部上传。只解决封面，杏坛仍不支持影视类目。2026-11-28 真实上传烟测 `id=91773`（`https://img.xingtan.one/i/2026/11/28/6b0a5427366f4.png`，HTTP 200 `image/png`）已跑通；正式 456304 封面仍是 `id=91772`。新增 `bsend stats`（`--json` 可选）按站点统计已发种数量和最后发种时间，数据只读 `auto-audit.jsonl` / `reseed-log.jsonl`，按“站点 + 内容键”去重，只算 `posted` / `posted_verifying` / `pending_review` / `posted_unresolved`，URL 带 `existed=1` 的历史记录不算；当时统计 42 个站点、153 条，现为 **44 个站点、156 条**。GUI 增加「发种统计」Tab，和 CLI 用同一份数据；无 Windows SDK 时用 `cargo build --profile gui-release -p bsend-gui` 出 exe（`rust/target/gui-release/bsend-gui.exe`），走运行时着色器编译，不依赖 `fxc.exe`。全量 **551 条**测试、fmt、clippy 绿。
- **站内信复核、凤凰旧种修复与跨站免责声明清洗**（2026-11-28）：复核 48 个曾发种站点，读到 **47 个收件箱**；只有 `hdbao` 仍 `ERR_CONNECTION_TIMED_OUT`/HTTP 500，保留错误证据。此前被挡的 kufei、ptba、ptzone、xdy、dubhe、fenghuang、gtk 已全部补读。凤凰消息 1557“种子被编辑”指向 [39168](https://pt.521.best/details.php?id=39168)：简介开头是 1PTBA 免责声明/保种提示，11 张图全失效（9 张 `t1.picb.cc`、1 张 `i.loli.net`、1 张 `pt.keepfrds.com` 表情图）；已用 `seed-images.py` 从本地海报和 S01E01 抽帧，上传 4 张 pixhost 图，删掉两段含 1PTBA 的 `[quote]` 和全部死图后 `edit-seed.py --apply`，复查 `1PTBA` 计数 0、新图各出现 2 次。代码新增 `strip_cross_site_boilerplate`（只删源站引用，保留目标站自己的 `[quote]`）和 `posterFirst`、`wanted_tags_for_site`；本轮补 3 条单测，全量 **539 条**测试通过。结论同步到 `doc/SITES.md` 2.12、`doc/SITE-REVIEW-2026-11-28.md` 和 `doc/ROADMAP.md` 7.10。
- **qB 全量种子列表支持分页**（2026-11-27）：`qbittorrent.rs` 新增 `all_torrents()`，按 `limit=50000&offset=` 满页继续取，并按 hash 去重；`list_torrents`、`existing_hashes`、`announce_for_hosts`、`all_tracker_urls` 全部改走它。现役 42,470 条时真实 `bsend status` 跑通；假服务端 50,001 条用例 `existing_hashes_pages_past_the_50000_item_limit` 通过。全量 536 条、fmt/clippy 绿；推送后 CI run #115 四 job success，覆盖率 17,058/21,235 = 80.33%。
- **生产路径的 `unwrap/expect` 清理**（2026-11-27）：覆盖记录缓存的锁改成 `lock_unpoisoned`，`coverage` 分页裁剪改用 `let-else`，`reseed` 的 UTF-8 取字符和标签栈弹出不再直接 `unwrap`，NexusPHP 的固定选择器补了明确 `expect` 文案，详情链接判断改用 `Option::is_none_or`。行为不变，poison 后不再连锁 panic；全量 535 条、fmt/clippy 全绿。
- **新发种收尾不再算成“补挂种子”**（2026-11-27）：`collect_verifying` 现在按格子的备注区分来源，备注里带“本站新发种”的收尾落 `Reseeded`，只有“补挂种子”才落 `Assisted`；`push_target_torrent` 在 tracker 未确认时按 `expectedHash` 是否为空写对应前缀，保证下一轮还能分辨。否则本站新发种（如 hdvideo [79168](https://hdvideo.top/details.php?id=79168)）会在校验 100%、tracker 回包后被错误计进“已辅种”。新增单测 `verifying_origin_is_new_post_only_for_new_post_notes` 和 e2e `e2e_verifying_collect_reseeded_for_new_post`；全量 535 条（核心 457、coverage_e2e 35）、fmt/clippy 全绿。
- **“校验中”格子不再永久卡住**（2026-11-27）：修了 `push_target_torrent` 在“progress=1 但 tracker 未确认”分支只写 `Verifying`、不写 `verifyHash` 的缺陷，下一轮 `collect_verifying` 不再因为凭据为空跳过。既有旧格子也加了回填：按成员种子里唯一挂目标站 tracker 的那条 hash 恢复凭据；多条同时命中时不猜、继续跳过。新增 e2e `e2e_full_progress_without_tracker_keeps_verify_hash` 和单测 `verify_hash_backfill_uses_unique_target_tracker_only`；全量 533 条、`coverage_e2e` 34 条全绿。hdvideo [79168](https://hdvideo.top/details.php?id=79168) 的旧格已用 `run --sites hdvideo --limit 0` 自动补回凭据；后按新发种语义人工纠正为 `reseeded`。
- **校验到 100% 不会再自动写成“已转种/已辅种”**（2026-11-27）：`push_target_torrent` 和 `collect_verifying` 现在共用 `qbittorrent::tracker_confirms_seeding`，只有目标 tracker 明确 `status=2` 才落 `Reseeded/Assisted`；`status=1/4` 或读不到时落 `Verifying`，note 写明“已发布并挂回 100%，但 tracker 还没确认，下一轮复核”。旧行为在 city13 [88464](https://13city.org/details.php?id=88464) 上曾把 progress=1 写成已转种，17:20 站点页实际 0 做种者；17:50 站点页出现自己 1 个做种者、上传 70.08 MB，人工按站点页证据改成 `reseeded`，note 保留 tracker 仍为 `status=4 stream truncated`。回归测试 `coverage_e2e` 33 条全绿，全量 527 条。
- **GUI 状态文案补了 10 条纯状态测试**（2026-11-27）：`bsend-gui` 从 3 条测试增到 13 条，覆盖全部 `CoverageStatus` 的文案唯一性、审核三态配色、状态计数、配置路径优先级和状态栏短路径；不依赖 GPUI 窗口，Windows CI 的 `cargo test --workspace` 会跑。
- **结构拆分完成 + CLI 命令级拆分**（2026-11-27）：`reseed.rs` 从 11,889 行降到 3,585 行，表单/预审/上传/发后写回/测试分别拆到 `reseed/{form,audit,upload,post,tests}.rs`（此前已拆 `title.rs`）；`bsend-cli/main.rs` 从 2,380 行降到 129 行，clap 参数留在 `cli.rs`，全部 `cmd_*` 和格式化辅助搬到 `commands.rs`（1,998 行）。只移动代码，不改行为；拆分后全量 527 条通过，fmt/clippy 全绿。CLI 单测 20 + 冒烟 3 = 23。
- **`sites/nexusphp.rs` 也拆成子模块**（2026-11-27）：根文件 2,886 → 1,834 行，只留站点定义、`impl NexusPhp`、复审逻辑和测试；文本工具、查询词/名称判定、结果页/详情页解析、请求重试/限流提示分别拆到 `sites/nexusphp/{text,search,detail,upload}.rs`。只移动代码，不改行为；全量 533 条、fmt/clippy 全绿。
- **MSRV 定到 1.88 + CI 加 MSRV/覆盖率**（2026-11-27）：`rust/Cargo.toml` 的 `rust-version` 从 1.82 改为 1.88；1.82 会撞依赖的 edition 2024，1.85 不够 `cookie_store`/`icu_*`/`time` 的 1.86/1.88 要求。`rust.yml` 新增 `MSRV 1.88`（`cargo check -p bsend -p bsend-cli`）和 `coverage`（Ubuntu + `cargo-llvm-cov`，上传 `lcov.info`）两个 job。本地 Windows GNU 缺 profiler runtime，`cargo llvm-cov` 仍不能跑，不伪造覆盖率数字。
- **远端 CI 四个 job 全绿**（2026-11-27）：`025b712` 推送后 run [45993230747](https://github.com/schalkiii/box-send/actions/runs/45993230747) 的 `MSRV 1.88`、覆盖率、Ubuntu、Windows 全部 success；覆盖率 artifact 为 `coverage-lcov`。
- **city13 新种 tracker 转好并产生上传，hdvideo 主 tracker 也回包**（2026-11-27 20:00）：[88467](https://13city.org/details.php?id=88467)《伪装者》在 19:52 tracker 变 `status=2`，qB 上传 71.1 MB、2 个下载者，实际做种确认；站点页面仍标“未审”。同一晚 [79168](https://hdvideo.top/details.php?id=79168) 强制 reannounce 后主 announce 也转 `status=2`，但 `tracker.hdvideo.top` 仍 `status=1`、0 peers/0 上传，不写成有流量的做种。证据见 `SITES.md` 2.11。
- **生产路径互斥锁不再因 poison 连锁 panic**（2026-11-27）：新增 `bsend::lock_unpoisoned`，`coverage.rs`、`throttle.rs`、`qbittorrent.rs` 的计数器/队列/缓存锁改为取回 poison 内部值继续，不让一个持锁线程的 panic 拖垮整轮扫描或发种。新增 `lock_unpoisoned_recovers_after_holder_panics` 用例；全量从 527 增到 **528 条**，核心库 455，fmt/clippy 通过。

- **“qB 校验 100%”和“站点已看见做种”拆成两件事**（2026-11-27）：`qbittorrent::tracker_info()` 现在读 qB `torrents/trackers` 的 `url/status/msg/num_seeds/num_leeches/num_downloaded`；reseed 和 coverage 的 100% 收尾会把 `status=2` 写成“tracker 已回包”、`status=1` 写成“tracker 还没回包”、`status=4` 带报错原文。`same_hash_on_target` 也要求 `status=2` 才算已做种，tracker 没回包只能落“同 hash 跳过/已挂回待确认”。2026-11-27 下午三条实测：iloli [56513](https://mua.xloli.cc/details.php?id=56513) tracker `status=2`、上传 131,072 字节、站点页 3 做种 / 14 下载；pthome [285040](https://www.pthome.net/details.php?id=285040) tracker 16:32 变 `status=2`；17:19 用真实浏览器详情页确认 `1 做种者`（自己，100%，qBittorrent/5.3.0）、`0 下载者`、完成 0 次，站点已登记做种但没有流量；city13 [88464](https://13city.org/details.php?id=88464) 长时间 `status=1`，恢复诊断配置后变 `status=4`（stream truncated），手动 announce 被 TLS reset，17:20 站点页 0 做种者；17:50 站点页出现自己 1 个做种者、上传 70.08 MB、45.33 KB/s、连接 30:24，按人工证据判已做种，覆盖格改成 `reseeded`，但 qB tracker 仍是 `status=4`，自动判定会保守留在 verifying。新增单测 `tracker_info_keeps_status_and_turns_it_into_an_honest_note`。
- **调试证据目录不再进 Git**（2026-11-27）：`.gitignore` 增加 `/artifacts/`，实测目录里 7 个 `.torrent` 含 passkey；以后 `git add -A` 不会把它们带进公开仓库。
- **文档同步当前基线**（2026-11-27）：白名单 45→46、`reseed.rs` 11,889→3,585 行（完整拆分）、手动 `reseed --yes` 写 `auto-audit.jsonl` 的 `manual=true` 记录并计额度、测试基线 507→523→527、GUI 不再从 workspace 测试排除（GUI 13 条状态测试（当时）已纳入）；qB 4 万条种子的 announce 队列和处置写进 `OPERATIONS.md` 4.0。

- **“上传失败”后面的真实原因不再被标题吞掉**（2026-11-27）：UBits 把原因放在 `<h1>上传失败！</h1>` 后面的 `<p>` 里，页面 `<title>` 也含“上传失败”，旧逻辑按关键词截取只拿到标题，审计里只剩“上传失败！ - Powered by NexusPHP”。现在先读 h1 后面的正文，UBits 的真实回包会记成“站点拒绝：检测到种子简介中包含黑名单图床…”，不再需要人工翻 `upload-debug` 才知道原因。新增单测 `upload_failure_reason_after_h1_is_preserved`。
- **重复上传回包里的“该种子已存在！”不再记成失败**（2026-11-27）：站点把这句话放在重填页的普通提示区（页面仍带上传表单）或超过 8KB 的长页面时，现在都按精确完整句判重复；只写“已存在！”的长页面也认。错误框里的“已存在”仍按原逻辑先认，帮助文案里的泛化“提示种子已存在”有反例测试，不会被误判。pthome、qingwa 的历史审计仍是 `failed`，尚未用真实回包重跑，先补单测覆盖。
- **HTTP 200 但回包认不出来时先核对、不直接判失败**（2026-11-27）：上传接口回 `HTTP 200 未识别的返回`（含“回包已存 …”变体）时，程序不再抛“上传失败”，而是先按发布名 + 本地总大小做站内检索；找到就继续下载站点种子并挂回 qB，找不到落 `posted_unresolved` 待人工确认。403/404、空回包和站点明确的拒绝文案仍走原失败口径。city13、hdvideo 这类“站点可能已收下、页面结构认不出”的条目因此不会白丢一次发布额度；真实回包尚未复测。
- **Remux 选档先精确命中 Remux 档**（2026-11-27）：标题/副标题含 REMUX 时，`medium_sel` 先找 `UHD Remux`（4K）或 `BD Remux` / `Blu-ray Remux` / `Remux`（非 4K），站点没有 Remux 档才回退 `BluRay` / `Blu-ray`。修的是 hdfans、kufei 的 `BD Remux` 被 `BD原盘` / `BD DIY` 同名候选卡成歧义而留空，以及 ptsbao 只有 `BluRay` 档时选不上。hdfans 草稿 78 落 `23`、kufei 79 落 `6`、ptsbao 82 落 `1`（processing=Remux、source=电影-Remux）。
- **上传页没有上传控件时不再拿捐款/导航表单顶替**（2026-11-27）：`form_action` 找不到上传表单就返回空，不再退回整页取第一个 `<form>`；静态表单判定只认 file input 或 textarea，只有 hidden/number 的捐款、搜索、登录表单归 `NoForm`。当时记录“longpt 的 `upload.php` 实测只有 `bonusrain.php` 捐款表单（0 个 file input）”，**2026-11-29 已更正：带有效登录态时另有 `takeupload.php` 真表单，旧结论是抓页没带登录态；程序不会把种子 POST 到捐款接口这条规则不变。**
- **检索和详情页超时自动重试**（2026-11-27）：HTTP 检索、详情页、上传页抓取遇到明确的超时/连接重置/连接关闭/管道断开时，最多再试 2 次（共 3 次，间隔 0.5 秒、1 秒）；403、登录墙、站点限流不重试。单测覆盖“第一次超时、第二次命中”的检索路径；dragonhd、ptzone 的真实超时尚未复测。
- **2026-11-27 实发五条**：熊猫 [141840](https://pandapt.net/details.php?id=141840)（《Liar Game S01 2007 2160p WEB-DL》，源 ubits 187730，40,063,028,807 字节 / 13 文件，7 图逐张 200、简介六段齐全，qB hash `d60643d0b6eb0d1759ae0f6c318d72e3647a1ada`，本地构造 hash `2d562e251808618560714b9955986951cf407605`，页面角标 `title="未审"`，单 tracker `tracker.pandapt.net`）；慕雪阁 [59990](https://pt.muxuege.org/details.php?id=59990)（《知否知否》4K WEB-DL H265 60fps，源 soulvoice 54682，128,401,739,986 字节 / 73 文件，源简介只剩 1 张豆瓣海报、抽帧补 3 张 pixhost 截图，qB hash `76692871e8c0ed233f0d7828e1f6d56a7566ae54`，页面角标 `title="未审"`，单 tracker `pt.muxuege.org`）；凤凰 [39168](https://pt.521.best/details.php?id=39168)（《广告狂人 Mad Men S01-S07》，源 ptba 5565，95.10GB / 107 文件，简介 10 图，qB hash 前缀 `f8a8abe66511`）；星潭 [456304](https://xingtan.one/details.php?id=456304)（「初中英语八年级上册【电子课本】」，书籍/PDF 类目，7,830,090 字节 / 1 文件，上传 info hash `7e028f0e3eaf9daf5ee0ea8db4888ed17cf182cf`，pieces 指纹 `608379ab68ae0c441483c264a30f37934f57783f`，候选区待审核）。熊猫、慕雪阁、星潭已挂回 qB 校验 100%、只挂目标站一个 tracker；熊猫、慕雪阁当前 `pending_review` 等审核；凤凰已挂回 qB 做种（`reseeded`）。望雪 [23943](https://www.hxpt.org/torrent/23943)（《知否知否》）走站点接口真发，不是引擎发的；站点 info_hash `85edbcb1738078e8e9b71c7fe9728e3b53d6be5a`，pieces 指纹 `5804349c90ee57d3886f0c01d7b27f96bb6c9001`（与本地一致），73 个 mp4 / 128,401,739,986 字节，5 张图（海报 1、九宫格 1、截图 3）全部 206 存活；上午两次复查仍 `approval_status=0`、收件箱无驳回留言，待审期下载接口回 404，当次没挂回 qB，审核通过后由回访挂回。
- **发种前按 `descrOrder` 自动装配简介分段**：只在站点规则配了 `descrOrder` 时触发，没配的站简介一字不动。源简介六段齐全且顺序正确时原样保留；否则按规则顺序拼段（转载出处 / 制作说明 / 海报 / 简介 / info / 截图），装配后自查段序、图数下限、MediaInfo，缺任一项阻断不提交。熊猫 141840 是首条实测；历史 141276 那版是发到站上之后手工重排的。
- **按站代理**：`sourceSites[].overrides.proxy` 填了代理地址后，只有这一个站的 HTTP 客户端走代理；空/缺省维持直连，行为不变。qB 下载器、CookieCloud、其他站仍直连；日志只记代理 host:port。gtk 已配 `http://127.0.0.1:7890`，走代理链路可达，临时加进白名单等站点发布窗口。
- **站侧阻塞四类从失败口径拆出**：`no_permission` / `two_fa` / `challenge_gate` / `spa_api` 独立审计分类，不进失败冷却，覆盖记录落 `skipped` 中性终态并在备注写“站侧阻塞 + 分类”，`bsend audit` 合计单列“站侧阻塞”行；老的 `review_failed` / `failed` 路径不变、仍进冷却。
- **`announceURL` 主机自动并入允许清单**：配置填了 `overrides.announceURL` 后，该地址主机和页面域名、内置别名、手写 `announceHosts` 合并去重；识别已有做种和上传守卫两处消费同一份清单，没填 announceURL 的站行为不变。修的是 iloli 这类 announce 用独立域（`a.x-anime.cc`）的站：旧逻辑按站点域名匹配，既认不出已有做种，上传守卫又把配置主机当别站拦下。
- **iloli 拒因查清：账号发布记录的二次元浓度门槛，不是同剧重复**：《知否》两次提交都被拒、未建种；回包留档抓到错误框原文——`发布者二次元浓度不足，无法发布该类型资源。当前数量浓度 0.00%（须不低于 50%），体积浓度 0.00%（须不低于 40%）。` 站点上传页规则原文写明：在种子区发非二次元时，二次元条数须 ≥50%、体积须 ≥40%，二次元只算漫画/CG杂图/动漫杂志和动画，非二次元算电视剧/综艺/纪录片/电影，来源写日本（JPN）的不计入。这个号当前做种 163 条（其中动画 15 条、232.94GB），但发布记录 0 条，所以数量/体积都是 0.00%——比例按发布记录算，不是按做种算。回包留档 `artifacts\iloli-upload-1795736380253.html`；在发布记录养到门槛以上前不再试发非动画条目。
- **上传被拒又解析不出原因时，回包正文落临时目录**（已落地，单测覆盖；2026-11-27 iloli 真实拒绝回包已留档实测）：写到系统临时目录 `bsend-upload-<站点id>-<时间戳>.html`，错误信息带路径和剥标签后的可见文字；能解析出具体原因的失败不写临时文件。
- **配置名单更新（2026-11-27）**：自动发种白名单 46 站（新进 panda、iloli、muxuege、fenghuang；gtk 复核后临时加入等窗口；hdu、aling、xingtan、haoxue 复核后移出）；只停发种 35 站，熊猫已撤销发种暂停并留在白名单；整站暂停 8 站（hudbt、freefarm、hdclone、u2、shadow、sunny、piggo、tu88）。freefarm 的 `pt.0ff.cc` 与 `farmm.cc` 是同一站点的镜像，配置维持 `pt.0ff.cc`，不切 `farmm.cc`。

- **上传页先分类，再谈缺什么字段**：新增上传页类型分类器，把抓到的页面归成七类——静态表单 / 无权限 / 登录失效 / 2FA 中间页 / 人机验证拦截 / 单页应用走接口 / 无表单；判定顺序是登录墙 → 权限 → 静态表单 → 2FA → 验证拦截 → 单页应用 → 兜底，**静态表单优先**（页面挂了 WAF 探测脚本但真有表单的站不会被误判）。演练结果落盘到 `formcheck.json` 的 `errorKind`，中止报错带前缀并点名阻塞原因，人机验证/2FA 明确要求"前台真实浏览器、标签页不能最小化"，不再统一糊成"没有可解析的静态上传表单"。2026-11-26 实测 6 站：hddolby 静态表单（17 字段 / 9 下拉，只是要过 2FA）、hdcity 两段式、mypt 时段禁传 + Cloudflare、rousi 单页应用、ptt 与 ttg 是无发布权限。
- **`formcheck` 和 `gatecheck` 用同一套逐站规则**：原先只有 `gatecheck` 加载 `reseedRules` 并跑 `selectPicks`，`formcheck` 不加载，同一个站两边结论打架（演练说 team 没选、门禁说已选）。现在两条链路共用一套规则，单测锁住结论一致。
- **地区下拉、年代档、同名候选都有通用处理**：`source_sel` 在部分站是**地区**不是画质，通用填充按标题/副标题/简介里的地区词配对，配不上落其它；ubits、lajidui 原来写死在站点函数里的地区映射迁到这一层（行为不变）。`processing_sel` 遇到年份语义（如 2015=19）从标题→副标题→简介→MediaInfo 抽发行年份，抽不到留空不硬填。同名全等选项（muxuege 两个 AAC）按页面文档顺序取首个，不再一律判歧义留空。
- **分类联动行不再误报缺口**：xingtan 这类按分类渲染 `mode_<分类id>` 隐藏行的站，隐藏行的空下拉不记缺口（实测 326 条不再误报）；但页面带 `type` 分类下拉的站（iloli、muxuege）不启用这条排除，分支行照常校验。
- **启用 agsvpt（末日）**：`sourceSites.enabled=true` + 进 `autoReseedSites` + `team_sel` 兜底 Other=22。2026-11-26 浏览器实测上传页 200、登录身份 Schalkiii、表单完整无权限拒绝字样，`gatecheck` 全绿（17 字段 / 9 下拉 / 7 项检查）；qB 里 806 条该站 tracker 种子可抄 passkey，不用手填 announce。
- **整站暂停从 13 站降到 8 站**：摘掉 gtk（实测可恢复：登录态有效、上传页 37 字段、共享 tracker `t.myaltbox.com` 有 170 条可抄 passkey，`overrides.announceURL` 已填）和四个已关站 momentpt、movie52、ptlao、yinghua。gtk 2026-11-27 配了按站代理后链路可达，临时加进白名单等发布窗口（见上“按站代理”一条）。
- **3 个表单缺口站配置落地**：iloli `team_sel`=Other 5、muxuege `team_sel`=Other 52 + 普通 AAC=6、fenghuang `team_sel`=other 1；xingtan 隐藏行修掉后不再报缺口；haoxue、hdu 确认是单页应用，aling 是源站自己回 500（不是 WAF），都只记形态不填假字段。

- **站点可以声明“上传必须勾的标签”，没勾上就在提交前拦下**：原先标签只做能填就填、不检查必填；现在站点配置可以写必须勾选的标签（字段名、标签值、说明文案），构造完成后缺哪个就提交前拦下并点名缺哪个；代码层不预设任何站点“一律勾某标签”，AGSVPT 要用就在配置里声明 `tags[4][]` + `52`。2026-11-26 AGSVPT [546963](https://www.agsvpt.com/details.php?id=546963) 因“方舟计划种子未选方舟标签、缺少海报或截图”被拒，按此口径修复。标签值同时纠正：方舟是 **52**；**13 是杜比、51 是合并**，之前代码注释和记录把 13 当方舟，已改正。
- **海报和截图分开算图数底线**：原先只有“总图数”一条底线（藏宝阁、优堡、太乙、麒麟、熊猫、ptlgs 仍是总图数口径，不变）；新增两条独立口径：AGSVPT 至少 1 张海报 + 1 张截图，北洋园（tjupt）至少 1 张图。有独立海报/截图字段的站按字段算，没有独立字段的按“首图算海报、其余算截图”。2026-11-26 实测：AGSVPT [546963](https://www.agsvpt.com/details.php?id=546963) 修到 1 张海报 + 3 张截图；北洋园 [652794](https://www.tjupt.org/details.php?id=652794) 补 1 张海报 + 1 张截图。
- **审核被拒的标记补上 `(禁止)` / `（禁止）` 字样**：原先只认明写“审核不通过”的横幅；现在详情页标题旁标禁止、或写“审核不通过”，一律判审核被拒、落“站点审核没过”，不能再记成“已在做种”。2026-11-26 AGSVPT [546963](https://www.agsvpt.com/details.php?id=546963) 页面标题旁带 `(禁止)`，按此口径记 `review_rejected`。
- **覆盖记录里的详情页链接必须属于目标站**：写入前校验域名，把源站链接写进目标站格子会被拒绝写入并报“链接与站点不符”；草稿阶段存源种链接不受影响。2026-11-26 纠正内容键 `m:5826983b00126e58` 的 agsvpt 格子：原来错写成 `seeding` + 源站 `cyanbug.net` 链接，已改为 `review_rejected` + `https://www.agsvpt.com/details.php?id=546963`。
- **青蛙 Remux 标题片源归一覆盖更多写法**：原先只把 `Blu-ray` 改成 `BluRay`；现在 `Blu-ray`、`Blu-Ray`、`BLU-RAY`、`Blu-RAY`、`blu-Ray`、`Blu ray`、`BLURAY`、`bluray` 都归一到 `BluRay`；`Remux`、`REMUX`、`remux` 都能识别并勾“Remux”标签。2026-11-26 复核青蛙 [208804](https://qingwapt.com/details.php?id=208804)：标题已是 `BluRay`、Remux 标签已勾、页面无审核标记，回访判定干净，覆盖记录 `reseeded`，没有重复提交。
- **回访只回访配置里有的站**：原先 `bsend followup` 的覆盖范围没写清；现在明确只回访配置里有的站，不在配置里的站直接跳过。AGSVPT 不在发布目标里所以一直被跳过——这是它被拒后没人管、覆盖记录还能错写成 `seeding` 的原因之一。2026-11-26 核实。
- **上传失败按回包特征分六类报**：原先所有失败都笼统显示“上传失败”；现在请求层超时/断连报“上传请求没通”（同一字节重投一次），后端空回包明确写“HTTP 200 空回包，通常是站点后端处理超时或崩溃，本次未确认发布”，缺必填项拒绝带片段，种子过大落“待走候选入口”不自动重试，其他站点拒绝取错误框原文、兜底“站点拒绝（回包未展开具体原因）”，登录失效/回表单/未识别各保留原判定。2026-11-26 北洋园两条非空正文“上传失败！”因未留快照记原因待查；跑批前设 `BSEND_DUMP_UPLOAD=1` 才存回包快照，不设事后查不出拒在哪个字段。

- 麒麟（qilin）下载种子的 tracker 实际是 `www.hdkylin.top`，程序原先只认 `tracker.hdkyl.in`，挂回时把本站种子判成“非目标站 tracker”后中止。两个 host 都加入别名；`480763` 重跑挂回后返回“下载器里已有同 hash、只挂目标站 tracker”，覆盖状态从 `review_pending` 变 `seeding`。
- 站点审核标记改为“硬拒绝优先”：页面同时写“审核不通过”和“修改后自动进入待审队列”时，先判拒绝，不再把已拒绝的种子误记成待审。`bsend followup --sites qingwa` 已把 `208692`、`208575` 正确写回 `review_rejected`。
- 青蛙（qingwa）蓝光原盘/DIY 资源改用源页 BDInfo，不再拿本地 MediaInfo 顶替；音频下拉按页面选项选“Other/其他”，真原盘补“原生原盘”标签，Remux 不补。`208692` 的技术栏已换成 692 字节 BDInfo，简介去掉 MediaInfo 参数块。
- 简介图片硬规则补最后一道：剪前有图、剪后 0 张时写入本地阻断缺口，审阅预检显示阻断，`--yes`/自动发种在提交前直接拒绝；白色巨塔、伪装者的“图片全剪光仍能发”路径已堵住。
- 合集标题保留季范围：中文前缀里的 `S01-S07`/`E01-E21` 不再被裁掉，Mad Men 合集审阅标题从 `S07` 恢复为 `S01-S07`。

- 垃圾堆（lajidui）转种自动填三个下拉：`processing_sel` 按容器填 MP4/MKV，`source_sel` 按简介地区填大陆/香港/台湾/日本/韩国/欧美/Other，`team_sel` 先按名尾制作组匹配，匹配不到选 Other。2026-11-26 已发 [85084](https://pt.lajidui.top/details.php?id=85084)、[85085](https://pt.lajidui.top/details.php?id=85085)、[84999](https://pt.lajidui.top/details.php?id=84999)、[85000](https://pt.lajidui.top/details.php?id=85000) 用 `edit-seed.py` 先演练后提交：85084/85085 补到 4 图，84999 填 MP4/大陆/Other，85000 标题改为 `Mad Men S01-S07` 并填 MKV/欧美/FRDS；四条仍等站点审核。

- 青蛙（qingwa）Remux 资源标题按站点规范把 `Blu-ray` 写成 `BluRay`，并在表单有「Remux」复选框时自动勾选；2026-11-26 `208804` 已按此改好，站内信 `643794` 确认审核通过，qB 本来就在做种。

- 源标题清洗修正两处：中文名后面直接跟 `1080p`/`HDTV`/`x265` 这类技术词时，不再把中文名裁掉；`[50%] (通过)` 这类“促销角标 + 审核提示”会一起从标题尾部剥掉，不再把角标带进发布名。白色巨塔、Liar Game 的转种审阅实测由错误标题恢复为正常标题。

- 图片检查覆盖 BBCode（`[img]` / `[img=尺寸]`）和 HTML 两种写法；`hdsky.me`、`img.hdsky.me`、`imgur.com` 源站热链即使本机 200 也按死图剪掉，UBits 另把 `imgbox.com` 按死图处理。新增 `scripts/rehost-descr-images.py` 把简介图片统一转存 pixhost。2026-11-25 藏宝阁 44189 因 3 张 hdsky 图被拒，已换 pixhost 等复审。

- 上传超时可按站点配置：`assist.reseedRules.<site>.uploadTimeoutSec`（缺省 120 秒）。2026-11-25 tjupt 真发《我们的父辈》25GB 成功并挂回 qB（`652794`，校验 100%，等站点审核）；同一批 274GB《波洛全季》合集上传 5 分钟仍回 HTTP 200 空正文、站上无条目，属于站点后端处理超时，重试仍会空回包，要发得先拆小或换内容。

- 挂回校验不再要求 `info hash` 或标题与上传构造一致：只核对 pieces 指纹和文件清单（比较时忽略首段根目录名），对得上就挂回；站点改写 hash/标题时白名单只用于日志标注“已实测改写”，不再参与放行或拦截。pieces 或文件清单对不上仍拒绝挂回。
- 发布标题按站点规范重排：完结剧集去掉 `Complete`，技术参数固定“分辨率 → 帧率/HDR → 片源 → 地区 → 视频编码 → 位深 → 音频 → 音频细节 → 压制组”；带 `USA`、`MA`、`5.1` 的标题不再被塞到音频后面。站点改写标题时也按同一顺序生成。
- 4K 60fps 选档不再留空：`standard_sel` 同时有 `2160p/4K` 和 `2160p/4K 60Fps` 时，标题写 60fps 就选 60Fps 档，没写就选普通档（NovaHD 实测）。
- 新增覆盖状态 `pending_offers`（待走候选入口）与审计词 `pending_offers`：站点要求改走候选页（`offers.php`）时不再落 `skipped`，也不当失败反复重试；`bsend status` 单列“待跟进（等站点侧动作，程序不自动重试）”，`bsend audit` 合计带“待走候选”。
- 发种失败冷却默认关闭：`assist.backoffHours` 不填或填 0 时，被拦或失败的条目下一轮直接重试；只有显式配小时数才在窗口内跳过。GUI 诊断页与日志改成“冷却”口径。
- 文档与规则改用白话：不再把命令名当动词/术语，正文先讲做什么再给命令；AGENTS.md 已加这条规则。
- 命令 `bsend reattach` 改名为 `bsend pull`（把站点上已发布的种子下回来挂进 qB）；旧名保留为隐藏别名，老脚本仍可运行，`--help` 里只显示新名。
- `bsend status` 的“待跟进”按类点名：等走候选入口 / 等站点审核 / 站点审核没过 / 站上已找不到 / 站上已发但 qB 未挂回，每类列出条目和站点当时说的话（原来只有数量，或只有候选入口一类点名）。
- `bsend audit` 每天小计和合计都带“待跟进”一行（待走候选 / 等站点审核 / 站点审核没过）。
- GUI 覆盖概览的状态图例补齐：“等走候选”“等站点审核”“审核没过”“站上已没有”各用自己的颜色和名字，不再落进“已跳过”的兜底；图例改为穷举全部状态，以后新增状态编译会报错。
- **audiences 判重改走 Kimi WebBridge**：`NexusPhp` 对 audiences 不再用无头 HTTP 检索，改在用户已登录的真实浏览器里先打开种子列表页、等 Cloudflare Turnstile token，再同源 `fetch` 搜索 URL；token 未就绪时明确报“需要人工完成一次人机验证”，不把验证页当“站内没有”。2026-11-25 实测补上后台标签页诊断：`visibilityState=hidden` 时 Turnstile 不生成 iframe，程序单独报“标签页在后台”，提示切到前台后重试。
- **源站简介没有图时自动补图**：新增 `scripts/seed-images.py`，用本机 ffmpeg 从视频抽帧，也可按豆瓣条目自动取海报（`--douban`）或传海报 URL，上传到 pixhost（imgbox 仅历史兼容），写入 `screenshot-overrides.json`；发布时程序自动把这些图追加到简介。波洛候选 carpt 532 已补 3 张，tey 预检从“0 图”变为“3 张 ≥ 3”；tey 仍未上传，是站点 `medium_sel` 没有 Bluray 选项，不是图床。
- **图片门禁改成代码硬规则**：剪死图不再读配置，所有站点上传前无条件逐图探测、剪掉死图；要图的站有硬性最低图数（`gates::image_floor`：藏宝阁/优堡/太乙/麒麟 3 张，熊猫 4 张，ptlgs 4 张 = 1 张海报 + 3 张截图），配置里的 `pruneDeadImages` / `requireImages` 已删除、写了也会被覆盖。
- **上传成功就立刻挂回 qB 改成硬步骤**：上传后立即下载站点 `.torrent`、核对分片并加入 qB；站点刚建种时的 `torrent not registered` 固定重试 4 轮、每轮 15 秒，仍拿不到才落待人工。所有站点、所有发种入口都走这条，没有配置开关。
- **熊猫暂停发种**：`panda` 从 `assist.autoReseedSites` 摘掉并列入 `assist.reseedPausedSites`；站上 141276 是候选种子 24 小时没做种被系统删的，重发需先“上传→立刻挂回 qB 做种”。
- 2026-11-24 晚把《伪装者》同一内容的另外四站简介死图换掉：crabpt 240242、hdfans 287791、qingwa 208575、luckpt 61102 的 9 张 `i13.tietuku.com` 全部换成 imgbox，复查 0 张旧图 / 9 张新图；sbpt 21684 本来没有图片，不需要换。

### Added

- **`bsend reseed` 新增 `--site <目标站>` 和 `--only <名称/内容键子串>`**（2026-11-27）：`--site` 先按目标站筛草稿，解决同一内容在多个站有缺口时 `--only` 先命中别站的问题；`--only` 不再靠草稿编号选条，编号漂移不会发错。iloli 已定为二次元站：`selectPicks.type=405` 只在自动分类落“动漫”含糊分支时纠正，电影/电视剧不套用；`allowedTypes=["动画"]` 落成硬缺口，手动 `reseed` 也拦。首条动画《Ghiblies Episode 2》真发 https://mua.xloli.cc/details.php?id=56513 ，`type=405 动画 (Animation)`、4 张 pixhost 图、qB 校验 100%；非动画《知否》复测被白名单阻断，未提交。

- `scripts/replay-reseed.py`：按草稿号跑 `bsend reseed --draft <N>` 且不提交，用 `--expect` 断言提交字段/图片数/标题，用 `--reject` 挡住旧问题回归；修完问题先回放，再执行提交。
- `scripts/edit-seed.py` 新增 `--processing`（改 MP4/MKV 容器下拉）、`--team`（改制作组下拉）和 `--append-image`（按 `[img]` 追加图片，已有同链接就跳过）。
- `scripts/seed-images.py` 新增 `--also-content`（同一剧多个内容键逐个补图）和 `--for-name`（按覆盖记录里的内容名子串找齐所有键）；仍默认上传 pixhost、默认 `--dry-run` 只抽帧不上传。
- 上传页独立海报/截图字段：`sourceSites[].overrides.posterField` / `screenshotField` 指定字段名后，程序从最终简介（剪死图、转 BBCode 之后）按出现顺序抽图，第一张填海报，其余一行一个填截图；表单没有该字段不硬塞，简介没图时清空，避免提交死链。ptlgs 的 `cover` / `screenshots` 是首个实测站，总图数按 4 张进 `image_floor`；2026-11-25 真发《苦月亮》`115350`，详情页海报和截图区块都有图，qB 校验 100%。

- `scripts/edit-seed.py --clear-technical-info`：清空 `technical_info` 字段，配合 `--descr-file` 处理不收 MediaInfo 的站点（财神 260049/260050 实测）。
- `scripts/edit-seed.py` 扩展：`--technical-info-file`（别名 `--bdinfo-file`）写技术栏，空文件拒绝提交；`--add-tag`/`--remove-tag` 按页面真实字段（`tags[]`/`tags[4][]`）增删标签并保留原有勾选；音频/片源/编码/分辨率按字段前缀定位，写入前校验 option value 存在；只改简介/技术信息时不会再清空标签。
- `scripts/seed-images.py`：源站简介没有图时，按内容键从本地视频抽帧（默认 3 张，可多条视频各取一帧），可选 `--douban` 自动取豆瓣条目海报或 `--poster-url` 传图，上传 pixhost/imgbox 后写 `screenshot-overrides.json`；发布时自动追加进简介。
- `scripts/seed-images.py` 默认用 pixhost，避免 UBITS 的 imgbox 黑名单；`--dry-run` 只抽帧不上传。
- “等站点审核”做成机器可跟踪：新增覆盖状态 `pending_review`（等站点审核）、`review_rejected`（站点审核没过）、`gone_from_site`（站上已找不到）和审计词 `pending_review` / `review_rejected`。发种时站点收下了但不给下载（“尚未通过审核”等）或页面标着未审 / 不通过，就落对应的格子，不算失败、不重发；自动发种每轮开头和新命令 `bsend followup` 会回访详情页，审完了自动把站点种子下回来挂进 qB。页面标记只认明写的字样（tey `title="未审"`、麒麟“审核不通过，原因：…”、藏宝阁 `title="通过"`、熊猫“没有该ID的种子”都是实测样本）。
- 发布前门禁新增 `titleNoCjk`、`requireImages`、`descrOrder`：主标题含汉字、最终简介图片不足、简介段落乱序都会在上传前拦下；门禁改为读 `apply_site_rules` 之后真正要提交的简介，不再看源页原文。藏宝阁配 2 张图 + 剪死图，熊猫高清配 4 张图和【转载出处-制作说明-海报-简介-info-截图】顺序。
- `scripts/imgbox-upload.py`：匿名上传 imgbox，返回原图直链；无需 API key，单图 10MB，实测带藏宝阁/熊猫 Referer 均 200。
- `scripts/edit-seed.py`：只改已发布种子的标题/简介，默认演练，`--apply` 才提交；其余表单原样回填。
- `scripts/fetch-descr.py`：读已发布种子的编辑页，把简介字段原样落盘，给换图/改简介做准备；只读不提交。
- `scripts/swap-descr-images.py`：按出现顺序把简介里的图片链接 1:1 换成新直链，BBCode 与 HTML 都支持，张数对不上报错不写文件。
- `scripts/set-cell-note.py`：按内容键 + 站点改覆盖记录里那一格的说明（区间替换、保持原换行、先备份）。
- 2026-11-24 修三条图片类审核退回：ubits 379266 的 9 张图全在已失效的 `i13.tietuku.com`，换成 1 海报 + 8 张截图；tey 623 是同一条内容，同样换掉；麒麟 479362 被判“缺少海报或截图”，7 张图全不可达（豆瓣海报裸请求 418、`img.pterclub.com` TLS 失败），换成 1 海报 + 6 张截图。三条都只改简介、不重发；页面仍挂着“不通过 / 未审”，等管理复审，`bsend followup` 接着盯。
- 2026-11-24 查清熊猫 141276：是《星球大战9：天行者崛起》UHD BluRay 1080p 单文件（11.56 GB，https://pandapt.net/details.php?id=141276 ）。站内信两条：第一次被 NoCaps 判主标题含中文、简介顺序不合规；重提的那版被系统当“候选种子”，24 小时内没做种自动删除。不是审核没过被删。qB 里还挂着那条（tracker 报 `torrent not registered`），删还是重发待定。
- 2026-11-23 修复藏宝阁 43994：豆瓣海报 418/HTML、`imgs.loukky.com` TLS 失败，重传 imgbox 后详情页两张图正常；修复熊猫 141276：主标题去掉 `[50%] 剩余时间` 中文尾巴，简介重排为六段并补海报 + 3 张截图。
- 辅种：pieces-hash 批量通道 + 名字检索（严格 / 宽松 / 最大成员种名兜底）。
- 转种：预检 → 官方预审 → 上传 → 发后自检 → 推种校验全流程；`autopost`
  白名单 + 日限额（北京时间）+ 失败冷却（默认关闭）+ 审计（`auto-audit.jsonl`）。
- GUI（GPUI）：概览 / 转种草稿 / 自动发种 / 配置 / 诊断 / 帮助。
- 引擎新加入下载器的种子统一带 `Boxsend` 标签；已存在的同 hash 种子不改动（不补挂 tracker、不改标签）。
- Rust release 工作流（`v*` tag 触发，CLI + GUI + SHA256SUMS）。
- 搜索结果多候选择优：同片多版本时优先取名称最接近发布名的条目。
- `reseed-log.jsonl`：CLI/GUI/autopost 每次转种落一行动作日志，含 `seeded`
  （是否已确认在 qB 做种），便于排查「站点发了、qB 没辅上」。
- `scripts/seeding-audit.ps1` + `doc/OPERATIONS.md`：只读巡检覆盖率异常记录、
  未成种记录与下载器卡种；不打印 cookie/passkey。
- `scripts/site-matrix.ps1` + `doc/SITES.md`：只读生成 147 站适配矩阵
  （启用/暂停/停转种/实测/formcheck/pieces/cookie 数）。
- `formcheck` 落盘记录补充提交地址（`action`）与每个下拉的全量选项表（`selectOptions`）；
  旧字段保持不变，站点矩阵脚本兼容。
- 覆盖报表新增按 qB 统计的“已有 / 缺口 / 覆盖率”：`qbCovered`、`qbMissing`、`qbRatio`；
  `bsend status` 单站表改为这三列，`bsend report` 同时保留旧列作历史对比。
- 自动发种的待发清单改为每轮从 qB 实时种子列表派生：白名单站点没有 tracker、源种子已定位、
  内容还在 qB、没有禁止转载才生成；同名内容对同站只出一条，按体积排序并按每站额度截断。
- 文档收敛（2026-11-23）：17 份 `doc/` 文档合并为 5 份（`ARCHITECTURE` / `OPERATIONS` /
  `SITES` / `SITE-DEBUG` / `ROADMAP`），批次报告与历史实机记录并入后退役；正文改写为白话，
  先讲原因再讲做法，技术字段首次出现时附一句解释。
- 站点配置新增 `overrides.announceURL`：填写该站含个人 passkey 的完整 tracker 地址。
  第一次向 qB 里还没有该站种子的站点发种时，靠它构造只带目标站 tracker 的上传种子；
  不填则继续从 qB 现有 tracker 里找，两边都没有时中止并提示配置。
- 转种链路改为单种子单站点：从 qB 导出源种后字节级改写 tracker、删 `announce-list`、
  写目标站专属 `info.source` 生成新 hash；上传后从目标站下载 `.torrent` 独立挂回 qB，
  不再调用 `addTrackers`，也不把多个站的 announce 合并进同一个种子。
- 新增 `bsend pull --site <id> --url <详情页>`（当时叫 `reattach`）：把站上已发布、qB 未挂回的种子下回来挂进 qB；
  `--key` 指定内容，`--file` 在站点拒绝下载时给本地构造的 `.torrent`。
- 2026-11-23 继续首次向 `railgun`、`lemonhd` 发种并挂回：两站都发布 `carpt` 的 Poirot 合集，
  站上详情分别为 `60632`、`48970`，站上 hash 与构造 hash 不同（railgun `72889498…` vs 构造 `6debbce8…`，
  lemonhd `3c00cbb2…` vs 构造 `d50dfa19…`）；两站上传回包都没给详情链接，先落 `posted_unresolved`，
  加入 hash 改写白名单后挂回，qB 校验 100%，tracker 分别只有 `bilibili.download`、
  `tracker.lemonhd.net`。两站目标站都已有其他版本，按“同名其他版本照样发”策略继续发布。
  累计首次实发 12 站、13 颗目标种。挂回后读 tracker 列表增加 3 次短重试，
  避免刚 add 的种子在 qB 里还没建好 tracker 列表时被误跳过单站点核对（railgun 实发时出现过一次）。
- 2026-11-23 首次向 `ptba`、`cspt`、`dubhe`、`ptsbao`、`crabpt`、`hdbao`、`tey`、`oshen`、`ptfans`、`itzmx` 发种（hdbao 2 条，其余各 1 条）并挂回：十站都出现站上 hash 与上传构造 hash 不同（ptba 已确认是 `info.source` 被改写，
  cspt/dubhe/ptsbao/crabpt/hdbao/tey/oshen/ptfans/itzmx 具体字段未逐字节核对）；按 pieces + `info.name`
  校验后补挂成功，qB 校验 100%。hdbao 的 `autopost --limit 1` 曾连发两条，已修：
  `posted_unresolved` 也是一次上传，必须计入 limit。tey 的 qB 老种走 `tracker.tey.cc`，
  已补 announce 别名，qB 已有从 0 变 5，新种挂回后为 6；该站 `medium_sel` 没有 Blu-ray 档，
  蓝光/Remux 会被选档门禁拦，HDTV/WEB-DL 可发，新种当前状态“未审”。oshen 前两次站点抖动，
  第三次恢复并发布，详情 `57082`，qB 校验 100%；ptfans 上传页/判重回稳后一次通过，
  详情 `11111`，qB 校验 100%。itzmx 的 torrent 文件上限为 `266,240 bytes`，大合集候选会被拒；
  改用 `ubits` 源的《Liar Game》小种（源种 96,934 bytes）首次发布 `13134` 并挂回，
  qB 校验 100%，详情页无“完结/中字”标签，需人工补。
- 2026-11-24 凌晨向 `pthome`、`nanyang`、`ubits` 发种：三站上传成功、站上 hash 与构造 hash 不同，
  分别是 pthome `284701`（源 hdfans 133877《人民的名义》）、nanyang `226159`（源 soulvoice 54682《知否知否应是绿肥红瘦》）、
  ubits `379266`（源 hdsky 27637《伪装者》）。三站已加入 hash 改写白名单（连同此前十二站共十五站），
  并用 `bsend pull` 把站上的种子下回来挂进 qB：qB 校验 100%、只挂单站 tracker、状态 `seeding`（补挂后覆盖记录一度被写成
  `same_hash_skip`，已用 `bsend prime` 按 qB 真值改回）。同一批的 `hdfans` 回包带 `existed=1` 已核实：
  `287791` 就是同一条《伪装者》，qB 里 11-23 23:49 就在做种、校验 100%，覆盖记录 `reseeded`，没有重发。
- 2026-11-24 `tjupt`：announce 地址改为以站点下载的种子为准（`tracker-public.tjupt.org`，https + passkey），
  写进 `overrides.announceURL`；上传仍撞 `takeupload.php` 超时，上传单步超时已放宽到 120s。
  站上已有 `416154`（FLAC/DDP5.1 版本）与 `236519`（同名 FRDS 合集、pieces 与本地不同），属实不同内容。
- 2026-11-24 `qingwa`：Poirot 合集的“未识别回包”已定性——回包是 `torrent_too_large` 表单自动 submit 到
  `offers.php?add_offer=1`，站点要求改走候选入口；代码已识别并落 `pending_offers`（待走候选入口、不自动重试，后续在 `status` 里跟进）。
  同站《伪装者》发布 `208575`，自动挂回因站上 hash（`d1eeec5c…`）与构造 hash（`c78e9cb2…`）不同被拒，
  改用挂回命令，qB 校验 100%。`audiences` 判重检索被人机验证拦住，且无头 HTTP 复用不了浏览器会话
  （cookie 里没有 `uid/pass` 类鉴权字段、直连被跳 `login.php`），该站只能人工发。

### Changed（续）

- 发后定位优先使用 `takeupload.php` 回包/跳转里的详情 id，再下载站点生成的 `.torrent`；回包没有链接时按发布名 + 本地总大小做站内检索，结果行和详情页大小都要对得上，找不到就落 `posted_unresolved`，不猜。
- 挂回命令只接受站点详情页下载的目标种，移除 `--file` 本地构造种入口：站点审核没通过时，本地构造种挂进 qB 只会得到一条没有 tracker 响应的废种。
- 站内检索新增大小初筛：`/api/pieces-hash` 不支持或按名称检索时，同名不同大小的候选会被跳过；列表里解析不到大小的，仍用详情页大小 + pieces 兜底。

- 发布口径（2026-11-22）：目标站已有同名其他版本（分集/全集、不同压制组）时**照样发布**，
  画质高低交给站点规则裁决，工具不再自行比较 2160p/1080p（`assist.allowOtherVersion`）。
- 自动发种新增标题级内容黑名单 `assist.skipKeywords`：教育/成人等命中即跳过，不占上传预算。
  匹配规则：ASCII 关键词按整词命中（`Adult` 不误伤 `Adulthood`），中文关键词按子串；
  名称先归一小写、非字母数字折成空格再比。
- `existed` 判定收紧为结构性证据（`existed=1` 跳转 / `errorbox` 重复措辞），上传表单原样返回
  不再算重复；定位兜底去掉 IMDb 区，未验证的回包 id 不再写进覆盖表 `url`。
- `other_version` 从「待人工」改为明确的「不同内容，可另行发布」；总大小不同不再进人工队列。
- `bsend status` 新增单站视图（已有 / 缺口 / 覆盖率 / 草稿 / 已跳过）与「白名单站点暂无待发」提示；待找源清单按内容名去重。
- `bsend status` 在覆盖分布下单独显示「其中发后未解决 N」：上传可能成功但 qB 没挂回，提醒按详情页核对、勿重发。
- 自动发种白名单为空时的口径固定：真实发布不发任何站，避免漏填后全站开火；`--dry-run` 才用全部站点做发布检查预演。

- 自动发种审计区分 `posted / skipped_duplicate / other_version / existed_pending / failed`。
- `otherVersion` 纳入终态，不再每 7 天重复入队。
- 限流地板按轮次保留（一次成功不再回到 8 秒节奏）。
- `requireLinks` / `requireMediaInfo` 放宽同时作用于发布检查与预检。
- 同 `info hash` 的目标种不再一律记「同 hash 跳过」：qB 不允许同 hash 两条，
  遇到同 hash 先读原种 tracker 和 progress；只挂目标站 tracker 且 `progress=1` 就是已在该站做种，记 `seeding`，
  不改原种子、也不 add 第二条；挂别站、没有 tracker 或还没下完才记「同 hash 跳过」。
  `info hash` 是 `info` 字典的 SHA1，tracker 不在 `info` 里；pieces 指纹是对整串 `pieces` 再算的 SHA1，
  两者都不等于「站上已有」。hdfans 287874、ptcafe 137241、kufei 142202、sbpt 21764、xdy 8043 已按这条修正。

### Fixed（续）

- 上传成功但校验没跑完时不再写“转种完成”：新增 `posted_verifying` 审计词（界面写“已发布，种子已加入下载器，校验还没跑完，不能算已在做种”），日限额照常算一次上传；旧版和普通发布共用 `Posted`，用户会以为已经在做种。
- 上传请求网络层超时或断连时同一字节重投一次，第二次仍不通才报失败；旧版第一次超时就直接退出，tjupt 这类慢站没有第二次机会。
- HTTP 200 但正文 0 字节不再混成“未识别的返回”，明确写“站点后端没有返回内容，通常是处理超时或崩溃；本次未确认发布”。tjupt 274GB 合集 5 分钟空回包是首个现场。
- 审核待定/审核不通过但 note 明写“已挂回 qB”的，转种日志 `seeded` 记为 true；不再因为格子状态不是 `reseeded` 就写成没做种（tjupt `652794` 已挂回、校验 100%，旧逻辑会写 `seeded=false`）。
- 发后挂回返回 `same_hash_skipped` 时不再包成 `posted`：站上发布成功，但下载器里同 `info hash` 的种子没有只挂目标站 tracker，qB 不允许同 hash 存两条，按策略不改原种，当前并没有做种。旧版把任何非 `Reseeded` 的结果都写成 `posted`，日志出现 `posted + same_hash_skip`、`seeded=false`（2026-11-22 熊猫 10265 现场）；现在按 `same_hash_skipped` 落账，note 明确写“当前没做种，待人工处理”，日限额也不把这条算成已发布。
- 发后定位的大小初筛增加站点显示精度余量：页面写 `274.04 GiB` 时容忍 `0.01` 个显示单位（约 10.7 MiB），小体积按自己的单位缩放；仍只用于「名字 + 大小」挑候选，最终以 pieces 精确比对。
- 详情页大小解析纠偏（`4e3a8b1` 的遗留问题，`21e7589` 修复）：那一版把大小解析放宽成“任意位置的数字都试”，
  又保留了缺单位按 B 算的旧逻辑，结果把“上传于 2026.11.23”“做种 12”这类计数当成字节数，发后定位和源站检索
  会把正确候选以“大小不符”跳过；那一版 changelog 写的“已跳过‘大小：’前缀”也不成立（数字和标签粘成一个词，
  仍然解析失败），该句已撤回。现在只认“数字 + 显式单位”，详情页优先取以“大小 / Size”开头的单元格
  （标准 NexusPHP 把大小和类型、媒介挤在同一格），取不到再退回“整格只有一个带单位大小”的短单元格；
  MediaInfo 的 `Size : 7.99 GiB`、文件列表每行的体积、页眉的“上传量：1.35 TB”都不再被当成种子大小。
  用 7 张真实详情页（crabpt/qilin/hdclone/ubits/hdsky/pter/zmpt）按页面标注的大小做了断言，
  并要求全部已存详情页不得报出小于 1 MiB 的字节数。
- tjupt 剧集分类的三个动态字段补齐：剧集上传页的 `cname` / `ename` / `specificcat` 是
  `showcategorydetail.php?catid=402` 动态插进来的，静态 HTML 里没有；只提交通用字段会被
  `takeupload.php` 以“上传失败！”拒绝。现在中文名取副标题方括号里的名字，英文名用发布名，
  剧集类型按地区推断，推不出就填“其他”。
- ubits 的 `source_sel[4]`（地区）和 `team_sel[4]`（制作组）没有默认值，不补会被 `takeupload.php`
  以“一个或多个质量区域未选择”拒绝；现在按地区选 source，制作组固定填 `Other(5)`，不冒充驻站组。
- 详情页标题比对前先裁掉站点追加的角标（如 `[免费] 剩余时间：23时59分钟`）：这些后缀不是标题正文，
  不裁会把真重复判成“标题不符”。正常标题不会被误裁。
- 上面这条裁角标的实现原来按内置角标表的顺序裁，标题是 `X [2X] [Free]` 时会先裁 `[Free]`，留下 `X [2X]`
  仍带角标；现在裁在标题里最早出现的那个角标上，和表的顺序无关。
- 选目标站 announce 和校验 `overrides.announceURL` 的 host 判断，统一成“已在做种预筛”的口径（`host_matches`）：
  原来是“相等或以 `.host` 结尾”，站点地址带 `www.` 时（如 `www.pthome.net`）永远匹配不上 `t.pthome.net`
  这类 tracker，只能靠内置别名兜底，没别名时会报“不在 announceHosts 里，拒绝上传到错误 tracker”。
  现在 `www.` 不算站点身份、站点自己任意子域都算本站；别的站的子域仍然不算。
- qingwa 补 announce 别名 `tracker.qingwapt.org`：页面在 `qingwapt.com`、qB 里的 tracker 在子域，
  不补会把已在做种的青蛙种子当成缺口，重复走发种。
- CI：修复 `cargo fmt --check` 的格式失败，工作流统一跑 `cargo fmt --all -- --check`；打包流水线固定到 `macos-15` arm64 并加同 ref 并发取消，避免 macOS runner 排队 15 分钟导致整条 run 变红。
- 藏宝阁 43994 审核驳回修复：BDRip+x264 归 `Encode(3)`，标题无分辨率时按 MediaInfo 长边归档
  （1290x696 → `720p(3)`）；源站 HTML 简介提交前默认转 BBCode，避免站点把 `<fieldset>`/`<img>`
  转义成字面标签。已在线编辑 43994，未新发种；2026-11-23 复审又因图片全失效拒绝，
  豆瓣海报和图床截图改用 imgbox 直链后重新提交，等复审。
- 历史已发布种子简介批量转 BBCode：29 条（sbpt/luckpt/lajidui/ptcafe/tangpt/xdy 等）逐个编辑复查，
  只改简介、不换种子文件；`scripts/fix-bbcode-descr.py` 保留为可重复执行的维护脚本。
- GUI 概览页 clippy：`sort_by` 改 `sort_by_key(Reverse(...))`，图例查找去掉多余借用。

- 发后挂回不再把“站上已发、qB 没挂上”记成发种失败：下载目标种失败、hash/pieces 校验
  不过或挂回 qB 失败时，格子落 `review_pending`，note 前缀 `posted_unresolved` /
  `existed_unresolved`，不进失败冷却、不占发布额度。
- 挂回后 tracker 校验从“数量必须 == 1”改为“每条 tracker 的 host 都必须属于目标站”：
  站点自己的种子带多条同站 announce（如 hdvideo 的 `tracker.hdvideo.top` + `hdvideo.top`）
  原样保留，出现别站 host 才中止。
- 挂回前新增目标种校验：新发种下载回来的 `.torrent` 必须等于上传构造的新 hash；
 目标种 pieces 必须与本地源种一致，否则拒绝加入 qB。
- hdvideo 78856、panda 141276、qilin 479362 三条历史“站上已发、qB 未挂回”已补挂，
  qB 校验 100%、tracker 正常（hdvideo 站点种自带双 announce，panda/qilin 各 1 条）；
  qilin 站点审核仍显示“缺图”，不影响做种。
- 发后定位不再取回包里的第一条详情链接：详情和下载必须按 id 配对，最终跳转是详情页时优先用它；
  详情和下载 id 对不上就留空转 `posted_unresolved`，避免把成功页里的相关旧种（hdvideo 14469）挂进 qB。
  `userdetails.php?id=` 也不再被当成种子详情。
- 辅种新加种带限速/异常 note 时不再误落 `assisted` 捷径（会继续校验并启动）。
- 源种预算耗尽不再落 7 天 `miss` 负缓存。
- 审核渲染脱敏 `passkey/token/secure/uid` 等字段值。
- CookieCloud 错误信息不再包含访问 KEY。
- GUI 跑一轮/基线结论落盘（`persist=true`）。
- 跨进程运行锁（`bsend-state.lock`），防 GUI + CLI 并发突破日限额/覆盖记录。
- `autopost --dry-run` 在空白名单时逐条跑发布检查演练（此前直接全部跳过，与提示文案不符）；
  `--limit` 在演练下限制审阅条数（此前不生效，会跑完全部草稿）。
- 站内判重命中（同分片）/ 上传回包 existed 时，下载目标种并推入下载器做种
  （此前只记「已覆盖/待确认」，qB 里没有目标站 tracker）。
- qB 真值匹配补 qilin 的 announce 别名 `tracker.hdkyl.in`：页面在 `www.hdkyl.in`，
  tracker 在子域，之前 664 条已有 qilin tracker 的内容被误算成缺口。
- qB 真值再补 7 个 announce 别名（baozi/novahd/xingyunge/ptlgs/pthome/agsvpt/cspt），
  并让 `host_matches` 把 `www.` 与裸域视为同一站（tjupt）；实机 qB 覆盖率从大面积 0
  恢复到真实值，避免把已有站点误当缺口去发重种。
- 站点改写种子元信息的 hash 例外：ptba、cspt、dubhe、ptsbao、crabpt、hdbao 实机确认会被站点重写，
  目标种 hash 与上传构造不同时，只有 pieces、`info.name` 都一致且站点在白名单内才放行；
  其他站仍严格拒绝，避免把别的版本塞进 qB。
- oshen 这类没 `WEB-DL` 媒介选项的站：标题是 WEB-DL/WEBRip、站点只有 Encode 时，
  `medium_sel` 自动归 `Encode`，不再留空被发布检查拦。
- ptsbao 这类把 `source_sel` 当二级分类的站：先识别「大类-子类」选项，不再按 WEB-DL/Blu-ray
  片源词错填成「电影-WEB-DL」；type 选完后再按父子关系填，实测《知否》选到「剧集-大陆」。
- 新站首次实发暴露的 cspt tracker 别名 `tracker.cspt.cc` 已补；不补时目标种加进 qB 后
  会被“非目标站 tracker”校验中止，补挂失败。
- 其余未打通站：`itzmx` 早期大合集上传被 Kangle 以 `input filter` 403 拒绝，后续确认真正门槛是
  torrent 文件超过 `266,240 bytes`，已换小种打通（见上）；`ptfans` 上传页和 IMDb 判重搜索此前都超时，
  站点恢复后已一次通过，两者都已补挂成功。
- 上传错误文本提取的 UTF-8 切片 panic：错误文本含中文时，`body[p..p+120]` 会切在字符中间导致进程
  崩溃；改为 `floor_char_boundary` 并新增回归测试 `error_extraction_does_not_split_utf8`。
- GUI 双击启动：配置文件默认回退到 `%LOCALAPPDATA%\BoxSend\boxsend.json`；
  加载失败弹可见错误框（此前无控制台，双击后静默退出）。
- **自动发种改为「审阅产物直发」**（BUG-M7）：发布检查通过后直接把 `ReviewReport`
  交给 `run_reseed_reviewed`，提交字段与发布检查结果同一份；不再二次抓源页/上传页、
  不重复调官方预审，消除「审阅字段 ≠ 真正上传字段」的漂移。单发 CLI/GUI 仍走现场构造。
- 新增站点写接口级 e2e：审阅产物直发（提交体字段一致、源页/表单零重抓）与
  `takeupload` 拒收（保留 errorbox 原文、不推种、不改覆盖记录）。
- 上传提交地址防误配：action 只在上传表单块内取；命中搜索/奖励/登录/详情等非上传端点时
  中止提交，不再 POST 到错误接口（站外绝对提交地址照常放行）。
- 部分站点提交后不发跳转：回包正文带唯一新种详情页链接时识别为发布成功；表单重填页
  （multipart）或正文挂多个详情链接不算成功。

## [0.1.0] - 2026-11-22

首个 Rust 版可运行版本（引擎 + CLI + GUI）。能力与配置见 `rust/README.md`，
站点规则/审计结论见 `doc/`。
