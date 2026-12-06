# AGENTS.md — BoxSend（本仓库）

## 这是什么

PT 站自动发种/跨站辅种工具：读 qB 里的内容组和 tracker，找出目标站缺口 → 审阅 + 发布前检查 → 上传 → 从目标站下载种子挂回 qB 做种。Rust workspace 在 `rust/`，桌面界面用 GPUI；另有 Swift 原版（`Sources/`）与 Windows 打包脚本（`windows/`）。

## 常用命令

```powershell
Set-Location rust
cargo fmt --all -- --check                           # 提交前必跑；CI 第一条就是它，格式不对直接红
cargo test --workspace                              # 全量门禁：当前 934 条（2026-12-06 城市 13 修复后核对）；提交前必跑（数量以 doc/TESTING.md 为准）
cargo clippy --workspace --all-targets -- -D warnings  # 全量门禁：提交前必跑
cargo test -p bsend                                  # 单测 + e2e（快速回路）
cargo test -p bsend --lib reseed::tests::exist_marker # 跑单条用例
cargo build --release -p bsend-cli                   # 产物 rust/target/release/bsend.exe
cargo build --profile gui-release -p bsend-gui       # 无 Windows SDK 也能出 exe：rust/target/gui-release/bsend-gui.exe

# 推送：直连 GitHub 现在会超时/连接重置；本机 7890 代理可用。代理不通时再试直连
git -c http.proxy=http://127.0.0.1:7890 -c http.sslBackend=openssl push origin master
# 直连（代理挂掉时）
git -c http.proxy= -c http.sslBackend=openssl push origin master

# 试运行：拉上传页构造字段 + 跑发布前检查，不上传
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" --cookiecloud autopost --dry-run --sites sbpt --limit 5
# 真发前结构化预检：只读，输出字段、目标站判重、门禁和人工核对项
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" preflight --site luckpt --draft 1 --json
# 真实发布（白名单 + 日限额 + 失败冷却 + 发布前检查）
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" --cookiecloud autopost --sites luckpt --limit 2
# 按站点汇总已发种数量和最后发种时间（只读本地日志；--json 给脚本）
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" stats
```

## 运行数据

配置与数据目录：`%LOCALAPPDATA%\BoxSend`（Windows 下通常是 `C:\Users\<用户名>\AppData\Local\BoxSend`；`boxsend.json` 是真实配置；`coverage.json` 是覆盖记录；`auto-audit.jsonl` 是发种审计；`reseed-log.jsonl` 是转种动作日志）。字段格式与手改边界见 `doc/OPERATIONS.md`，改 `coverage.json` 前必读。

## 技术栈

Rust 2021；crate：`bsend`（引擎）、`bsend-cli`、`bsend-gui`。错误用 `anyhow`，HTTP 用 `reqwest`；普通请求跟随重定向，上传请求单独限制为 302/303 转 GET、禁止 307/308 重放。种子文件格式（Bencode）自实现于 `bencode.rs`。

## 目录与约定

- `rust/crates/bsend/src/`：`reseed.rs`（审阅/上传/挂回主流程；表单解析、预审、上传、发后写回、测试已拆到 `reseed/{form,audit,upload,post,tests,title}.rs`）、`autopost.rs`（自动发种编排）、`coverage.rs` / `report.rs`（覆盖记录与统计）、`matcher.rs`（判重）、`sites/nexusphp.rs`（站点适配模块根；文本工具、检索、详情页解析、请求重试已拆到 `sites/nexusphp/{text,search,detail,upload}.rs`）、`config.rs`、`gates.rs`；CLI 参数定义在 `bsend-cli/src/cli.rs`，命令处理在 `bsend-cli/src/commands.rs`。MSRV 1.88（`rust/Cargo.toml` 声明，CI 有 `MSRV 1.88` job）。
- 注释语言跟随所在文件既有习惯（现状以中文为主）；日志与文档用中文。

## 不能违反的规则

- **带 shebang 的脚本必须在 Git 索引里是 100755**：Linux CI 的 Ruff 会把 644 的 shebang 脚本判 `EXE001`，Windows 本地看不出来。新增或改名后用 `git update-index --chmod=+x <文件>` 补位；`scripts/tests/test_script_modes.py` 会直接查 `git ls-files -s` 拦住漏补。
- **判断目标站有没有，以 qB 为准（2026-11-22 起）**：qB 里有目标站 tracker 就视为站上已有，没有就视为大概率没有；不再逐站搜索。只有真要发某条之前，才对目标站再确认一次。
- **同 `info hash` 不等于已经给目标站做种，也不等于没做种**：qB 不允许同一个 `info hash` 存两份，遇到同 hash 时不能只看日志里的 `same_hash_skip`；必须查 qB 这条种子的 tracker 和 progress。`progress=1` 只代表本地校验完成；还要看目标站 tracker 的 qB 状态：`status=2` 才是 tracker 已回包，`status=1` 是还没联系上，`status=4` 是 tracker 报错。只有“只挂目标站 tracker + progress=1 + tracker status=2”才能记“站点已看见做种”；tracker 没回包只能写“已挂回、待站点确认”（2026-11-27 city13 88464 在 17:20 站点页 0 做种者时是反例；17:50 站点页出现自己 1 个做种者、上传 70.08 MB，才按人工证据改成 `reseeded`，tracker 仍 status=4）。只挂别站 tracker、没有 tracker，或 progress<1 都不能记“已做种”，也不能给原种补挂，更不能 add 第二条。**发后挂回返回 `SameHashSkip` 时不是发布成功**：审计要落 `same_hash_skipped`、note 写“当前没做种，待人工处理”，不能包成 `posted`；2026-11-22 熊猫 10265 就是旧版把这条报成 posted 的现场。
- **判重口径统一叫 `info hash` 和 pieces 指纹**：`info hash` 是整个 `info` 字典的 SHA1；`pieces` 是每个分片 SHA1 串；pieces 指纹（代码 `pieces_hash`）是对 `pieces` 整串再算的 SHA1，不是单个分片，也不是 `info hash`。分片长度不同会让 pieces 指纹不同，即使文件内容一样。
- **audiences 的站内检索固定走 Kimi WebBridge**：用用户已登录的真实浏览器打开种子列表页、等 Cloudflare Turnstile token，再同源 `fetch` 搜索 URL；IMDb 区判重也走这个入口，不退回无头 HTTP，也不把“人机验证”页面当成“站内没有”。token 为空时明确报需要人工点一次验证；如果页面 `visibilityState=hidden`（窗口最小化或不在前台），Turnstile 不会渲染 iframe，要明确报“标签页在后台”并提示切到前台，不能硬等或盲发。详见 `doc/ARCHITECTURE.md` 5.5.2。
- **观众站只允许 Untouched 原盘合集（2026-12-04）**：audiences 的 `rules.php` 写明“只允许发布 Untouched 原盘，原盘 DIY/Remux/Encode/WEB-DL 不再允许发布合集，无论其是否为官方发行合集”；整季电视剧/综艺/动漫和按套装售卖的高清电影合集可以发。`《大侦探波洛》S01-S13 Collection 1080p Bluray x265 10bit` 是多季 Encode 合集，2026-12-04 被管理员按“禁转合集”删除，覆盖记 `gone_from_site`。`gates.rs` 的 `collection_untouched_only` 已对 audiences 默认打开，合集且标题不是 Untouched 原盘/BDMV/ISO、或带 x264/x265/HEVC/REMUX/DIY/WEB-DL 痕迹时，`G4 合集规则` 直接 Block；单季和非合集不受影响。
- **源种禁转/限转必须先拦（2026-12-04）**：`ReleaseInfo.repost` 解析源页时判定，认标题/副标题里的 `[禁转]`、`[限转]`、`禁止转载` 等字样，详情表「禁止转载 / 禁转 / 限转」行值为“是”，NexusPHP「标签」行里的整词「禁转/限转」，pter 这类 `tag_exclusive=yes` 标签链接，以及简介开头单独一行的权限声明。`G4 转载权限` 对禁转/限转都 Block；真发在目标站判重前就停，禁转还会把内容索引的 `forbid_reseed` 置 true，后续自动发种直接跳过。**不能扫站点页脚的通用警告**：PTSbao 的“带限转标签的种子…”和 hdvideo 页脚的“转载本站禁转资源…”是站点级提示，扫全文会把所有种子误拦。46 个自动发种站重扫时 45 个能读到规则/FAQ（只有 hdbao 整站 500 读不到），hdvideo、ptcafe、panda、pthome、ubits、tjupt、city13、nanyang、audiences 都写明禁转标签/未允禁转不能转载；扫描证据在 `%LOCALAPPDATA%\BoxSend\evidence\site-rules-scan-20261204.json` 和 `site-rules-scan-20261204-oshen.json`。
- **一个种子只挂一个站点**：禁止 `addTrackers`，禁止把多个站的 announce 合并。上传种子时写目标站专属 `info.source`，让新 info hash 和源种子不同；发布后从目标站下载 `.torrent`，作为独立种子挂回 qB。
- **hdwing 这类 Cloudflare 站点按站点 UA + 系统 curl**：默认全局 UA 会被判 `cf-turnstile`，但正常页面本身也带 Turnstile 小组件，不能把 `cf-turnstile` 当挑战页。站点在 `overrides.userAgent` 配 Windows Chrome UA、`overrides.useCurl:true` 后，搜索/详情页/种子下载都走系统 curl；`reseed::adapter_for` 和 `sites::build_adapters` 两条构造路径都要透传，只改一条会出现“预演通、转种不通”。hdwing 详情页大小写在 `<li>` 中间，解析不能退回相关种子表格。
- **片数超限只对 lajidui 按 8 MiB 重建**：`lajidui` 上传页上限 24,576 片，源种超过时由 `torrent_rewrite::rewrite_for_target_with_piece_rebuild` 重读 qB 保存目录、重算 pieces；2026-12-03 已用《迷失》8 MiB / 13,864 片实测通过（[86634](https://pt.lajidui.top/details.php?id=86634)）。正常站和正常片数仍原样保留源 pieces；muxuege 没实测，不能类推启用。
- 发布不看画质：站上有同名其他版本照样发（`assist.allowOtherVersion`）；只有站点明确返回 `existed` 才不发。
- **HTTP 回包认不出来时不能直接记失败**：`HTTP 200 未识别的返回` 或 5xx 但正文仍是上传表单时，先按发布名 + 本地总大小站内核对；找到就继续下载站点种子、核对 pieces 并挂回 qB，找不到落 `posted_unresolved` 待人工。ptzone 2026-12-05 的《绝世天劫》就是 5xx 表单回包、站点实际已建 200341；403/404、空回包和明确的站点拒绝仍按失败处理，不要把这类回包写成 `failed`。
- **上传页没有 file input / textarea 就不算上传表单**：`form_action` 找不到上传表单时必须返回空，不能退回整页取第一个 `<form>`；只有 hidden/number 的捐款、搜索、登录表单归 `NoForm`。LongPT 的旧结论已纠正：带有效登录态时 `upload.php` 同时有 `bonusrain.php` 捐款表单和 `takeupload.php` 真表单（file input + textarea），没有登录态才会落到登录页；`takeupload.php` 单独 GET 回“上传失败！”不能当成没有入口。2026-11-29 已按 `takeupload.php` 真发 51416，不得再把 LongPT 报成 `no-form` 或 POST 到捐款接口。
- 标题含 REMUX 时，`medium_sel` 先精确找 `UHD Remux`（4K）或 `BD Remux`/`Blu-ray Remux`/`Remux`（非 4K），站点没有再回退 `BluRay`/`Blu-ray`；不能让 `Blu-ray` 泛匹配把 `BD原盘`/`BD DIY`/`BD Remux` 算成歧义留空。
- 标题按站点规范重排：完结剧集去掉 `Complete`，技术参数按“分辨率 → 片源 → 视频编码 → 音频编码”的顺序；站点改写标题时同样按这套顺序生成，不再把 `USA`、`MA`、`5.1` 塞到音频后面。**LongPT、城市 13 是例外：站点习惯把地区放在片源前（`1080p USA Blu-ray AVC …`），`region_before_source` 只对 `longpt` 和 `city13` 生效，别把通用顺序直接套上去；城市 13 的 `team_sel[4]` 留空/0 且选项里有 `Other` 时回填 `Other`，不能留“请选择一项”。** 青蛙的 Remux 标题片源必须写 `BluRay`（不要 `Blu-ray` 的横杠），并勾「Remux」标签。**青蛙、AGSVPT 的海报必须在简介文字之前**，程序用 `posterFirst` 自动把第一张图提到最前；LongPT 的 60fps 要「高帧」、HDR 要「HDR」、豆瓣评分 8 分以上要「高分」，MediaInfo 有 `Text ... English` 要「英字」、副标题出现“特效字幕”要「特效」、4K ≥15 Mb/s / 1080p ≥9 Mb/s / 720p ≥4 Mb/s 要「高码」，由 `tags.rs` 的上传页标签逐项判据推导（旧的 `wanted_tags_for_site` 只留在测试里做对照，不再参与生产），不能等站点退回再手补；`Menu` 段里的 `Language: English` 是章节菜单，不算英文字幕。LongPT 的 FAQ 写明只有授权用户能发布，`User` 等级只能在周六 12:00–周日 23:59 发布；带登录态 `upload.php` 有 `takeupload.php` 真表单，程序正常构造，不再按 `no-form` 中止。LongPT 表单没有「原生原盘」复选框，通用警告里“请发布后手动补”对这条没有可执行动作。
- **跨站整体复制的简介要先洗源站残留**：源站常把 `[quote] ... 本站(1PTBA) ... [/quote]` 的免责声明、保种提示和源站死图一起带过来。提交前用 `strip_cross_site_boilerplate` 删掉“引用块里有源站 bare host”的整段；CarPT 这类不带括号的“本站所有资源均为网友上传……”“您的保种是PT站……”也要按固定声明删掉，再逐图剪死图；不能只换图、留着源站广告。目标站自己的 `[quote]` 要保留。凤凰 39168 和 LongPT 51416 就是这条的真实回放。
- **简介以源站文字为底稿，豆影只补缺**：不改写、不重排源简介。只有正文没有像样剧情（去掉图片、`◎` 字段和 MediaInfo 行后不足 40 个汉字或没有句末标点）时，才用豆影在末尾补一段；已有剧情不重复补。默认走免 Key 网页接口 `https://doubaninfo.com/api.php`（POST `url` + `douban=1`），配了 `assist.doubaninfoKey` 就先走带 Key 的 JSON 接口（Key 放 `X-API-KEY` 请求头，不拼 URL）；Key 失效、额度用完或没返回剧情时自动退回免 Key 网页接口。海报先试豆影，失败再退回豆瓣。接口失败或返回空只记日志，不挡发布。
- **杏坛封面必须用官方图床**：`img.xingtan.one` 是站规要求的封面图床，`imgbox.com` 等外链不算合规。登录入口是 `https://img.xingtan.one/login`，没有账号先走 `https://img.xingtan.one/register`。2026-11-28 已把 456304 的封面转到官方图床（上传 id 91772，`https://img.xingtan.one/i/2026/11/28/6b0a2f2e597b3.png`，1080×1503）：编辑页没有独立的封面字段，封面就是简介 `descr` 的第一张 `[img]`；编辑后站点会问“是否需要添加确认标签?”，要选“是”，否则只留「修正」、没有「确认」。2026-12-01 复核详情页仍有 `title="未审"`，不是审核通过；封面已合规，审核状态另算。
- **杏坛封面已由程序自动转存**：正式提交前 `bsend::imagebed::rehost_xingtan_cover` 会取简介第一张图；不在 `img.xingtan.one` 就用 `cookies.json` 里的登录态打开上传页、带 CSRF 和策略 id 上传，再把简介及相关字段里的旧地址换掉。登录态失效会明确中止并提示重新登录，不会静默保留外链封面；审阅/dry-run 不触发外部上传。图床请求默认直连；本机直连被挡时可在 `xingtan` 的 `overrides.proxy` 配代理。图床自动化只解决封面，不等于杏坛影视发种；杏坛仍只支持书籍/PDF 等类目。
- **杏坛 456304 的书籍标题和专业以管理员改动为准**：现标题是 `义务教育教科书：英语，八年级上册`，保留全角冒号、逗号；专业是“人文教育”（编辑页分类显示“教育学”、勾选 `tags[40]=12`）。2026-11-28 按同系列七年级教材选“高等教育”（`type=947`）已被管理员否定，不能再按年级类推。页面仍标 `未审` 就记 `published_awaiting_review`，不能写成审核通过；书籍/PDF 是手动发种，不走影视自动链路。
- **北洋园分类字段按简介产地补齐**：剧集 `specificcat` 先认站点快捷标签（大陆/港台/美剧/日剧/韩剧/英剧/泰剧），再按简介里带“产地/国家/地区”字样的行取国家，最后才落“其他”；电影 `district` 只按简介产地行取，不用片名地名或剧集标签顶替。片名里的地名（如《美国往事》）不算产地。652794 源页写 `◎产　　地　德国`，旧逻辑发成 `[其他]`，管理员审核时改成 `[德国]`；2026-12-01 已修剧集并补电影 `401` 的 `district`，都有回归测试。`cname` 优先取 `【中文名/英文名/别名】` 里含汉字的那一段，没有汉字才取第一段；2026-12-03 又补了无括号副标题和 `◎译名/◎片名` 行的取法，绝不扫描简介里的 `[quote]` 或 `ARDTU工具自动发布` 广告行。
- **hdfans 地区档只按 `◎产地` 行取，不扫 MPAA 分级**：整段简介里的 `III(香港)` 会把意大利片选成 HK/香港；先取 `region_from_metadata`，意大利等欧洲国家映射 `EU/欧洲`，产地行认不出才退回标题+全文。2026-12-03《最佳出价》预检现场。
- **有自动审核的站按站规补结构字段**：LuckPT 标题/简介有中文字幕必须勾「中字」（LuckPT 表单值 6；23 是「原创」，不要混）；财神 MediaInfo 必须放独立栏、简介里不能带 MediaInfo、图片外不要包 `[url]`，至少 1 张海报 + 3 张有效截图；这三条已进门禁和 `required_gaps`，手动发、自动发都会硬拦。藏宝阁审核会在提交后再查一次图，发后自检会对新种页简介再探一次并警告。能确定判定的写进门禁，主观条件只记 `doc/SITES.md`，不硬编码成所有种子。
- 第一次向 qB 里还没有该站种子的站点发种时，抄不到该站 passkey，必须在 `sourceSites[].overrides.announceURL` 填该站完整 tracker 地址；没填会直接中止，不会伪造无 passkey 的种子。
- **判重以 info hash 和分片（pieces）为准；只有名称相同且总大小相等时才进人工核对，总大小不同就是不同内容。**
- **判重没命中时按简介译名再查一次**：`bsend preflight` 会按 `◎译名/又名/别名` 补查站内同片条目；别名命中后不能只看名字和“大小接近”，大小只接受 **0.01 个显示单位**以内（如 0.01 GB，不是 0.5%），还要比对制作组、分辨率、片源、视频编码、音频编码、声道、字幕。只有制作组、视频、音频都已知且一致，其他已知项也不冲突，才按判重命中阻断（判重方式写“译名”）；制作组不同（如 Psaro vs Fury@HDSky）、编码不同或信息不足的，只列成“同片其他版本”，不阻断。中文短名按整段包含匹配；LuckPT 卡片式结果页的大小在 `data-col="size"` 单元格，不在标题那一行。
- **站上 hash 与上传构造不同也能挂回，但只认 pieces 和文件清单**：站点常改写 `info.source` 或标题；挂回前必须核对 pieces 指纹一致、文件清单一致（比较时忽略首段根目录名），不看 hash、也不看标题是否一字不差。`allows_target_hash_rewrite` 白名单只用于日志标注“这个站已实测改写过”，不是放行条件；pieces 或文件清单对不上就拒绝挂回，宁可落人工。
- **重复判定**：只认最终跳转的 `existed=1`、错误框里的明确重复措辞，或重填页/超过 8KB 的长页面里的“该种子已存在！”/“该种子已经存在！”/“已存在！”精确提示；上传表单原样返回且没有精确提示不算重复，帮助文案里的泛化“提示种子已存在”也不能当重复。
- **页面抓取重试边界**：检索、详情页、上传表单页读取只在明确的超时/连接重置/连接关闭/管道断开时最多再试 2 次；403、登录墙、站点限流不重试，不能把 cookie 失效当成网络抖动。
- **`existed=1` 只证明站点有同 `info hash` 的条目，不能证明是谁先发的**：判断归属要看详情页“由 … 发布”和发布时间；不要因为 `existed` 就把自己的条目说成“别人发的可辅种”。sbpt 2026-11-25 核实的七条都是本站账号 `Schalkiiii`，详见 `doc/SITES.md` 2.5.1。
- **上传 POST 网络中断不重投（2026-11-28 起）**：第一次 POST 可能已经被站点收下，只是回包在链路上断了；原样重投会命中 `existed=1`，把刚发的新种误判成旧种。遇到超时/断连只交回“未确认”，由发后定位按名称+总大小站内核对：找到就下载目标种、核对 pieces 并挂回；找不到落 `posted_unresolved`，绝不靠重投去猜。缺必填项等明确拒绝也不重投；302/303 只能转 GET，307/308 禁止跟随，保证一次任务最多一次 multipart POST。hdfans 288175/288180 是现场：两条详情页作者都是 `Schalkiii`、目标种内嵌源文件名，旧版因重投误记成补挂，复核后按新发 `posted_verifying` 纠正。
- **上传页的独立海报/截图字段不能省**：站上把海报、截图放在 `posterField` / `screenshotField` 时，程序要从最终简介按顺序抽图填进去；表单没有这个字段就不硬塞，简介没图时清空，不能只把图塞在简介里就算完成。ptlgs 是 `cover` + `screenshots`，站规要求海报加至少 3 张截图。
- **面向人的文字一律说白话**：不用自造缩写或代号当术语。比如“把站点上的种子下回来挂进 qB”就写这句话，不要只丢一个命令名；命令名只出现在命令示例或“命令是 `bsend xxx`”这种明确指代里，正文先讲做什么，再给命令。日志、`status` / `audit` 输出、文档同样遵守。
- **等站点侧动作要留成待跟进**：站点要求改走候选入口（如 `torrent_too_large` → `offers.php`）记 `pending_offers`（待走候选入口）；已提交候选、站点还没批记 `candidate_pending`（候选待审）；站上已发布但站点还没审完记 `published_awaiting_review`（等站点审核，旧名 `pending_review`）；站点明写审核不通过记 `published_review_rejected`（旧名 `review_rejected`）；回访时详情页说没有这条记 `gone_from_site`。都不算失败、不自动重发、不进失败冷却，但必须能在 `bsend status` / `bsend audit` 里看到；不要写成 `skipped` 一了百了。这几类由回访收尾（`bsend followup`；自动发种每轮开头也会跑一次）：页面不再有审核/候选标记就把站点种子下回来挂进 qB。候选详情页也会跳 `details.php`，页面写“候选种子 / 种子状态为候选”时仍按候选待审，不能当正式发布；页面标记只认明写的字样，判定规则在 `sites/nexusphp.rs` 的 `review_mark_in` 和 `review_mark`。**候选种或待审种挂回 qB 时不能把状态改写成做种待确认**：挂回阶段先读详情页审核标记，候选写 `candidate_pending`、未审写 `published_awaiting_review`、拒绝写 `published_review_rejected`，做种确认只写在 note 里；`verifyHash` 必须保留，不能因为一次未确认做种被清空。hdfans 288747/288748、北洋园 655183/655185 是现场。
- **按站列出的草稿序号不能直接喂给全局 `--draft`**：`bsend reseed --site <site> --draft N` 的 N 是该站列表序号，不带 `--site` 会落到全局列表第 N 条，可能发到别的站；2026-12-05 已因此把 Mad Men 辅种到 tjupt 356456。真实发种优先用 `--only <名称片段>`，或复制 CLI 现在提示的完整命令。
- 失败冷却默认关闭：`assist.backoffHours` 不填或填 0 时，被拦或失败的条目下一轮直接重试；只有显式配小时数才在窗口内跳过（拦截与失败共用同一个窗口，`--dry-run` 同样受限），依据写在 `auto-audit.jsonl`。
- 待发条数从 qB 的实时缺口生成：`autopost` 读下载器种子列表，`--dry-run` 读索引里最后一次扫描结果。旧 `reseed_draft` 记录只作过渡期兼容。加白名单不会凭空产生待发条目。
- 内容范围由 `assist.skipKeywords` 拦教育/成人，命中不占上传额度。
- **未经用户明确允许，不得给站点管理发站内信/PM**（包括“问审核原因”“申请复审”）。审核被拒时只改种子、改代码、补证据；需要沟通先问用户。
- **真发前人工核对是硬步骤（2026-11-28 起）**：dry-run / 审阅显示“预检通过”不等于可以提交。每次真发前必须按顺序核对：目标站当前发布窗口和账号权限 → 站内同片/同剧版本和精确标题 → 标题技术参数顺序、分类、媒介、编码、分辨率、音频、制作组 → 源站广告是否洗净、死图是否剪掉、是否达到该站最低图数 → dry-run/审阅里的实际提交字段（不能只看通过字样）→ 再结合 AI 判断这条是否真是缺口、有没有会误判的角标/繁体/HTML 残留。任何一项异常都先改代码或仓库脚本并补回归测试，不手点站点表单硬发；三层都过才加 `--yes` / 点“确认转种”。
- **修复必须脚本化，人工只做只读检查和已发种子紧急纠错**：发现字段、图片、标题或挂回问题时，先改代码或仓库脚本；只有已经发到站上的种子才允许人工紧急纠错。任何修复都要先用 `scripts/replay-reseed.py`（内部跑 `bsend reseed --draft <N>`，不提交）或 `edit-seed.py` 的默认演练复现，核对提交字段、图片数和标题，再执行 `--apply` / `--yes`；不能用手点站点表单、手改 `screenshot-overrides.json` 当常规修复路径。修复后补单测或回放脚本，证明同一条问题不会再犯。
- **上传成功就立刻把站点种子挂回 qB 做种**（2026-11-24 起是硬步骤，没有开关）：上传后立即从站点下载 `.torrent`、按分片核对、作为独立种子加入 qB；站点刚建种时常先回 `torrent not registered`，程序固定重试 4 轮（每轮 15 秒），仍拿不到才落“待人工确认”，回访用 `bsend pull` 补。站点要先审才给下载的，落 `published_awaiting_review`，审完由 `bsend followup` 自动挂回。
- **发布成功不等于做种成功**：上传成功只代表站点收下种子，审核通过只代表站点放行；站点会把 0 做种者的种子按“候选超时”或“断种过久”清掉。状态至少分 `uploaded`（站点已收）、`pending_seed`（已挂回、tracker 未确认或站点未看到）、`seeded_confirmed`（只挂目标站 tracker + `progress=1` + qB 状态是 `uploading / stalledUP / forcedUP` + tracker `status=2` + 站点同伴表看到自己）；前两段不能写成“已做种”。`bsend followup` 和自动发种每轮开头都会对已发格子继续核：按 `lastSeedCheck` 从最久没核过的查起，默认每轮 20 条，`--seeding-limit 0` 关闭；qB 里同时挂着别站 tracker 时，别站的 `status=2` 不算目标站回包。同伴表打不开、认不出当前账号、只看到别人都留 `published_checking_seed`（做种待确认），不硬写已做种；**已经确认过做种的格子，某一轮同伴表没看到自己不能被打回“做种待确认”**，保留原 `reseeded` / `assisted` 状态并记“下一轮复核”。qilin 479362 审核通过后被“断种过久”删除、熊猫 141276 候选 24 小时没做种被删是现场。被删后不盲目重发；qB 里的失效残留交给外部清理工具，不手删。**tracker 一直 `status=1` 时，先直接请求 announce URL 看回包**：回 `Banned Client` 或 `Anti-Cheater` 只说明这条种子、这个 tracker 入口这一次被拒，不等于站点整体封了当前客户端，按种子记 `published_checking_seed`，不要反复重投，也不要把该站所有种子都搬到另一个客户端。2026-12-03 做 5.3.0 / 4.6.7 控制对比后，只有 star-space 的 4 条明确是 5.3.0 被拒、4.6.7 可用；hdvideo、ptzone、sbpt、凤凰等早期直接请求出现过 `Banned Client`，但控制对比没有复现成版本差异，pthome 对两个客户端都回 `Anti-Cheater`。qB tracker 快照的 message 已经带这些字样时，覆盖 note 直接写“tracker 拒绝当前客户端（原因），换站点允许的客户端后再试”，不写成普通 tracker 报错。
- 发种前门禁按站点配置执行：`titleNoCjk` 拦主标题汉字，`descrOrder` 校验简介标题顺序，`requireLinks` / `requireMediainfo` 校验必填。**剪死图是所有站点无条件执行的硬规则**（不再读 `assist.pruneDeadImages`）：提交前逐图探测，打不开的图直接剪掉；`hdsky.me` / `img.hdsky.me` / `imgur.com` 热链即使本机 200 也按死图处理，UBits 另把 `imgbox.com` 按死图处理。**要图的站有硬性最低图数**也是硬规则（藏宝阁/优堡/太乙/麒麟 3 张，熊猫 4 张 + 段序，财神 4 张 = 1 张海报 + 3 张截图，ptlgs 4 张 = 1 张海报 + 3 张截图；写在 `gates::image_floor`，配置里写多少都不算）。图床统一用 pixhost：先跑 `scripts/rehost-descr-images.py` 把简介里所有非 pixhost 图片转存，再用 `scripts/swap-descr-images.py` 按顺序换链接，最后改简介；不能靠关掉门禁绕过。pixhost 上传失败时自动改用 gifyu 备用；gifyu 直连会被 Cloudflare 挡，要在 `assist.imageProxy` 或 `BOX_SEND_IMAGE_PROXY` 配本机代理。源站简介本来就没有图时，用 `scripts/seed-images.py` 从本地视频抽帧，或按豆瓣条目自动取海报，上传 pixhost 后写入 `screenshot-overrides.json`；默认自动选帧、`--format png|jpg` 输出真实格式、HDR 自动映射 SDR，`--burn-subtitles` 可烧中文文本字幕。自动截图写出的清单带 `"auto": true`；审阅发现最终图片仍不足时会重抽，只覆盖这种自动清单，手工清单没有该字段、不能被自动覆盖。自动截图保留源简介第一张图前会下载读宽高：竖版/方图才当海报保留，横版截图或打不开就重抽 4 张，宽高读不出来时仍按可保留处理；PNG/JPEG/GIF/WebP/AVIF/HEIC 都能读，WebP 不会再因为读不出尺寸把横图当海报。自动截图上传成功后会把「图床 + 文件内容指纹 → 直链」记进截图清单同目录的 `screenshot-uploads.json`，每传一张立刻原子落盘；缓存默认保留 30 天，`--upload-cache-days` 可改（0 关闭），查缓存/上传/写缓存用同目录的 `.lock` 串行，两个进程不会在同一未命中窗口重复上传。中途失败重跑会沿用已经上传的图，不重复上传。`--auto` 模式下超过图床上限的图会自动转 JPG 并逐级降宽；手工运行默认仍然报错，加 `--shrink-oversize` 才会按同样方式改图，不悄悄改人工挑的图。`local_media_file` 按内容成员逐个找视频，不因第一条成员种子的路径失效就误报没有完整视频；手工跑 `seed-images.py` 不传 `--video` 时，qB 路径也认 `.m2ts`/`.mts`。同一部剧有 HDTV/WEB-DL 等多个内容键时，用 `seed-images.py --for-name` 或 `--also-content` 一次写齐，不能只补一个键；`screenshot-overrides.json` 不手改。发布时程序会自动追加，不许手工在简介里编图。蓝光原盘需要 BDInfo 时用 `scripts/bdinfo.py` 调本地 `BDInfo.exe`，扫描结果取最长播放列表；BDInfoCLI 是 LGPL-2.1，只作为外部程序调用，不打包进仓库。
- **每轮批量发种前先扫各站收件箱**：审核拒绝、删种、管理员留言都要在 `messages.php` 里看一遍，不能只看 `followup` 已经记录的种子状态；漏看的拒绝消息按站点逐条落 `published_review_rejected` 并修种子。批量只读扫描首选 `bsend inbox`（默认扫发种统计里的站，只 GET 列表页，不点消息、不回信、不改覆盖记录；`--json` 给脚本），需要旧脚本的固定 48 站清单时再用 `scripts/scan-site-messages.py`（只读，输出到 `%LOCALAPPDATA%\BoxSend\evidence\site-message-scan3-<日期>.json`）；两者都不点消息、不回信。**2026-12-01 起自动发种每轮开头会先对本轮自动发种白名单里的站做一次只读收件箱扫描**，结果写进发种日志；打不开只记日志，不阻断发种。全量站清单仍用 `bsend inbox`。打不开的站要保留错误证据，不能写成“没有消息”。
- **后台回访必须有总超时**：`scripts/bsend-followup.ps1` 默认 `TimeoutMinutes=45`，超时会杀掉 bsend 并记 exit=124；不要改成 0 或无限等待。凌晨那张 2026-12-03 的计划任务就是没有总超时，卡在一个网络请求上 16 小时并占着运行锁。
- **熊猫发种暂停已撤销（2026-11-27）**：`panda` 已从 `assist.reseedPausedSites` 移出并留在 `autoReseedSites`；141840 已真发并挂回 qB 校验 100%、等审核。历史 141276 是候选种子 24 小时没做种被系统删的，旧账残留 `3f8ed774…` 挂失效 tracker，由外部清理工具处理，不手删、不列本项目人工待办；重发仍必须先“上传→立刻挂回 qB 做种”。
- **熊猫 DIY 发布必须勾 DIY 标签（2026-12-02）**：标题或副标题明写 `DIY` 时，`tags.rs` 会对熊猫当前标签组补 `tags[4][]=4`；142607《怪宴》因漏勾被 NoCaps 退审，补勾后拒绝标记消失，标签变为 `DIY` + `中字`。其他站不跟着变，普通发布也不补。
- **上传页标签必须逐个有判据（2026-12-03）**：所有 `tags...` 复选框由 `reseed/tags.rs` 判定，能从标题/副标题/简介/MediaInfo 推的内容标签自动勾，声明/题材/制作组/站点运营类明确不勾并写理由；页面出现没映射的标签文案时，`formcheck` 记 `tagUnknown`，真发写进 `required_gaps` 并硬拦，不能静默留空。多标签组站点只按当前分类字段组勾（`crabpt`/`panda`/`ptba`/`iloli`/`ptfans` 用 `tags[4][]`，`ptsbao` 用 `tags[1][]`），其余组不猜。**熊猫的横竖屏标签是例外：只有标题/副标题明写“横屏/横版”或“竖屏/竖版”才勾，普通 16:9 影片即使 MediaInfo 是横版也不勾「横屏HOR」**；其他站仍按 MediaInfo 宽高判断。2026-12-03 全量演练 46 个自动发种站中 43 个取到表单、39 个有标签、730 个选项、去重 217 个文案（62 个内容判据、155 个明确不勾），未知 0；cspt/hdbao/gtk 当次没取到上传页。
- **HDR 要先看否定声明，原盘要认结构标记（2026-12-03）**：MediaInfo 的 x265 `Encoding settings` 会出现 `no-hdr`、`no-hdr-opt`、`no-hdr10`、`no-dhdr10`，这些是“没有 HDR”，不能因为字符串里有 `hdr` 就勾「HDR 真彩」。原盘只认 `BD25/BD50/BD66/BD100/BDMV/ISO/原盘` 或 MediaInfo 的 BDMV/Blu-ray Video，`Bluray x265` 是重编码，不能勾「原盘」。Poirot 1080p Blu-ray x265 是现场。
- **UBits 有豆瓣条目的简介必须用 `[ptgen]` 海报格式（2026-12-06）**：383138《天才瑞普利》只放 3 张截图，被管理员退“缺海报图，帮你改了，后续可以参考这个格式”。UBits 详情页的海报是 `[ptgen]https://movie.douban.com/subject/<id>/[/ptgen]` 渲染出来的，不是 `<img>` 字段。`reseed/form.rs` 的 `rewrite_ubits_ptgen_descr` 会把简介整理成“转载/制作声明 + `[ptgen]` + 截图”，保留已有 ptgen、删掉重复的 `◎` 字段和剧情；`image_split_counts` 把 ptgen 记 1 张海报，简介里的 `[img]` 全算截图。`gates.rs` 的 `G3 豆瓣海报` 只在源页有豆瓣 id 时要求 ptgen；没有豆瓣条目的内容仍按“海报 + 3 张截图”的图片下限判断，不能硬塞 ptgen。UBits 图片下限是 3 张截图 + 1 张海报，imgbox 仍按死图处理。管理员帮改过的 383138 仍是 `(拒绝)`，保持 qB 做种等完成/复审，不重发、不私信。
- **当前账号识别不能只认“欢迎回来”（2026-12-03）**：NexusPHP 页眉可能把账号放在 `<span id="userlink">` 或点赞区 `<span id="curuser">`，没有欢迎语；`page_current_user` 要认这两个容器。同伴表里“自己”可能没有主页链接，只剩第一列纯文本显示名；`parse_peerlist` 要按当前展示名精确匹配。南洋、麒麟、UBits 是现场。
- **`existed` 可能是候选区条目，不是已发布种子（2026-12-03）**：pthome 285413 的“该种子已存在”实际是 `offers.php` 候选，不是正式种子；遇到 `existed` 先查 `offers.php?search=` 和 `details.php?id=`，候选也要下载目标种、核对 pieces 后挂回 qB，不能停在 `manual_check_pending`。pthome 候选规则：没发布过的用户先走候选，成功 5 个后可直接发布，候选 72 小时未通过会删，发布候选后要立即做种。
- **上传页明写只能进候选区时，发布门禁默认拦；只有显式 `--candidate` 才走受控候选提交（2026-12-04）**：`analyze_form` 同时看表单内和整页，出现“进入候选区/候选区等待审核/不支持直接发布”及其繁体/简繁混排写法时记 `candidate_only`，`gatecheck` 和普通真实发种共用 `evaluate_publish_gates`，`G1 发布入口` 直接 Block。`bsend reseed --candidate` 必须同时带 `--yes`，并且只允许 `candidate_only=true` 的页面；普通页即使有 `waitcheck` 也不能强制降级。候选模式只在上传页确有 `waitcheck` 复选框时提交，已有 `waitcheck=0` 也强制改成 `1`；提交成功落 `candidate_pending`，不下载、不挂 qB、不占正式发种额度。候选回包跳 `details.php` 时还要看详情表 `rowhead` 是否写“候选种子”，不能只看 URL；没有候选证据就按“候选提交结果未确认”落候选待审，不能掉进正式发布分支。候选只能算候选待审，不能当正式发布。要验证候选流程优先走受控入口，不再让程序在普通模式里硬发。
- **上传页带只读预览时，正式 POST 前先让站点自己检查（2026-12-04）**：页面含 `upload-preview.js` 或 `.upload-preview-trigger` 时，`reseed/upload_preview.rs` 会把同一份字段和种子文件 POST 到 `upload_preview.php`（按钮 `data-preview-endpoint` 可覆盖），读 JSON `{ok, checks, file}`。预览在 `ok=true` 下明确 `level=error` 或明说“会进入候选区等待审核”就在正式提交前停，不能把候选回包当正式发种；预览服务自己没跑通（网络、非 JSON、HTTP 非 2xx 或 `ok=false`）只记警告，不挡发布。预览是只读端点，不算一次正式上传，也不能拿来替代 `existed` 判重。**audiences 的 MediaInfo 必须放 `[mediainfo]` 标签**，通用内嵌用的 `[code]` 会被预览端点判“必须放入 [Mediainfo] 代码内”；该站由 `rewrite_audiences_mediainfo_tag` 单独改写，其他站保持 `[code]`。
- 详细规则见 `doc/ARCHITECTURE.md`；运行数据与巡检见 `doc/OPERATIONS.md`；站点清单见 `doc/SITES.md`；未完成项见 `doc/ROADMAP.md`；凭据风险见 `doc/PRIVACY.md`。按日期的审计、测试和收尾报告统一放 `doc/archive/`，只作当时证据；结论以现役文档和当前代码/运行态为准。
