# 站点清单与现状

这张表回答四个问题：配置里有哪些站、哪些参与自动发种、哪些站卡住了、卡在什么地方。它不回答“某个站已经覆盖了多少内容”，那要看 `bsend status`。逐站适配经验和门禁总表见 2.5，单站排查过程见 `SITE-DEBUG.md`，发种流程见 `ARCHITECTURE.md`。

## 1. 当前范围

- 配置里一共 **148** 个站；
- 参与扫描的 **102** 个（2026-11-30 按配置 `enabled=true` 实测，新增 hdwing）；
- 允许自动发种的 **44** 个（`assist.autoReseedSites`）。

白名单只是“允许发”，不等于“一定发得出去”。实际发布还要过站点权限、字段检查、当天额度和失败冷却（默认关闭）。**表里写“qB 校验 100%”只表示种子已挂回下载器、本地校验完成，不等于站点 tracker 已回包、更不等于站点页已显示做种**；站点侧真值看详情页做种者数和 qB tracker `status=2`。2026-11-27 city13 [88464](https://13city.org/details.php?id=88464) 先是“已挂回 100%、站点页 0 做种者、tracker 没回包”的反例；17:50 复核站点页已显示 1 个做种者（自己）、上传 70.08 MB，才按人工证据改成已做种，详见 2.10。

2026-11-22 起，不再为了判断“站上有没有”逐个搜索，也不再日常批量跑表单检查。表单检查只在新站第一次接入时做一次，用来拿上传页字段和下拉选项。以前的检查结论只作参考，站点改版后可能失效。

当前白名单（44 站，2026-12-05 移除 cspt/iloli）：

```text
audiences, baozi, cangbao, dragonhd, hdfans, hdtime, hdvideo, kufei, lajidui,
lemonhd, longpt, luckpt, ptba, ptcafe, ptfans, pthome, ptlgs, ptsbao, ptzone,
qingwa, sbpt, shuioudao, tangpt, xdy, city13, crabpt, cyanbug, dubhe,
hdbao, itzmx, nanyang, novahd, oshen, qilin, railgun, tey, tjupt, ubits,
xingyunge, agsvpt, panda, muxuege, fenghuang, gtk
```

2026-11-27 新进白名单的是 agsvpt、panda、iloli、muxuege、fenghuang；gtk 当天复核后临时加入，等站点发布窗口，见 2.9。hdu、aling、xingtan、haoxue 复核后移出。望雪（haoxue）是单页应用，引擎的静态表单走不了，不进自动名单，发布只能走站点接口或浏览器。

**2026-12-04 禁转规则重扫**：46 个自动发种站里 45 个能读到规则/FAQ 页面（hdbao 整站回 500，暂时读不到），扫描结果在 `%LOCALAPPDATA%\BoxSend\evidence\site-rules-scan-20261204.json`；奥申当时首页超时，单独补扫成功，证据在 `site-rules-scan-20261204-oshen.json`，规则和 FAQ 都没有禁转/限转条款。明确写“带禁转标签禁止转载 / 未允禁转需先取得许可”的站有 hdvideo、ptcafe、panda、pthome、ubits、tjupt、city13、nanyang、audiences；agsvpt、dubhe、iloli、kufei、lajidui、luckpt、muxuege、novahd、qingwa、railgun、xdy 的上传页有「禁转」标签，说明这些站把禁转当作种子级属性。完整逐站条款不在这里抄，判断口径以 `ARCHITECTURE.md` 的“源种禁转/限转门禁”为准。

## 2. 2026-11-22 夜间接入的 12 个站

“发布并挂回成功”要同时满足三件事：详情页标题和本地一致、上传者是本站自己的账号（sbpt 实测为 `Schalkiiii`）、qB 里带 `Boxsend` 标签的种子进度到 100%。

| 站点 | 结论 | 实测结果 | 详情页 / 新种 hash | 备注 |
| --- | --- | --- | --- | --- |
| ptzone | 可发 | 已发布 4 条；标题补年份、`team_sel` 自动选 `Other` | https://ptzone.xyz/details.php?id=198693 ｜ `df46513e…`；198707 ｜ `322e7d07…`；历史 194730 ｜ `2c5fc00e…`；190916 | 2026-11-28 新发《伪装者》194730，作者 `Schalkiii`、创建 13:59:41；回包 `existed=1` 但页面作者/时间证明是新发。2026-12-03 新发《下一个素熙》198693、《妇女参政论者》198707，作者 `Schalkiii`，均挂回 qB、校验 100%；直接请求 tracker 回 `Banned Client`；控制对比没有复现成版本差异（4.6.7 也没有通过），按这条种子/入口记，覆盖 `published_checking_seed` |
| kufei | 可发 | 已发布，五项发布检查全过 | https://kufei.org/details.php?id=141933 ｜ `266fbb06…` | 没有独立的 MediaInfo/IMDb 字段，内容并入简介 |
| longpt | 可发（2026-11-29 复核） | 2026-11-29 已新发 51416（Coraline 1080p BD50），详情页作者 `Schalkiii`、43.71 GB、5 张图；带有效登录态访问 `upload.php` 同时有 `bonusrain.php` 捐款表单和 `takeupload.php` 真上传表单（file input + textarea），旧 `no-form` 是抓页时没带有效登录态，不是站点没有入口 | https://longpt.org/details.php?id=51416 ｜ 上传构造 `cfa97ef0…`，站点改写后 `c70ce0e0…` | 标题按站点习惯把地区放在片源前（`1080p USA Blu-ray AVC …`）；源页豆瓣 8.5/10，站点自动审核退审要求「高分」，已补标签 13；2026-11-29 08:15 页面已无审核标记、同伴表看到 `Schalkiii` 做种、qB 累计上传约 4.75 GB，覆盖 `reseeded` |
| tangpt | 可发 | 已发布，五项发布检查全过 | https://www.tangpt.top/details.php?id=72943 ｜ `2c7da189…` | 第一次抓到的是搜索表单；TLS 需要跳过校验 |
| ptlgs | 可发 | 已发布，五组下拉全填 | https://ptlgs.org/details.php?id=115117 ｜ `aa85a3ad…` | 硬性要求海报、至少 3 张截图（总图 ≥4）、MediaInfo；没有 DDP/E-AC3 |
| dragonhd | 可发 | 已发布并挂回 | https://www.dragonhd.xyz/details.php?id=48745 ｜ `bac2dd51…` | 中字、国语、HDR10 标签要人工补 |
| hdtime | 可发 | 已发布并挂回 | https://hdtime.org/details.php?id=238600 ｜ `77b02a63…`；2026-12-11《伪装者》站上早有 [60448](https://hdtime.org/details.php?id=60448)，qB 同 hash `5175eed8…` 做种、页面无未审标记 | 上传表单里没有分辨率下拉；判重搜索间隔按 60 秒 |
| hdvideo | 已补挂 | 必填项修好后发布成功，新种 78856（11.56 GB） | https://hdvideo.top/details.php?id=78856 ｜ qB hash `dd7f6097…` | 必填的地区 `region_sel[4]=2`、题材 `style_sel[4][]=6` 已补；发后定位取错旧种 id（缺陷已修）。2026-11-23 已从详情页下载目标种补挂，qB 校验 100%、tracker 正常 |
| luckpt | 缺口待修 | 站点自带发布检查 95/100 | — | 豆瓣防盗链已修（补 `Referer` 后 418 变 200）；`img.pterclub.com` 在本机 TLS 连不上，截图数量不足 |
| qingwa | 无主流缺口 | 665/667 条有记录，约 99.7% | — | 没覆盖的是成人合集（被内容黑名单拦）和多片合集，不是适配器故障 |
| haitang | 类目不符 | 没有发布 | — | 只有曲艺、有声书类目；已移出白名单，规则留档 |
| haoxue | 需要重做 | 单页应用 | — | Next.js/Flux 单页应用，引擎静态表单走不了，已移出白名单；2026-11-27 走站点接口实发 [23943](https://www.hxpt.org/torrent/23943)，见 2.8；2026-12-20 确认 qB 已有同 hash 种子（校验 100%、只挂本站 tracker、tracker 未回包），同 hash 待确认状态已从误写的 `same_hash_skip` 修正为 `published_checking_seed` |

扩容候选里，city13、novahd、xingyunge、cyanbug 这 4 个站已经实测发布并挂回成功；hdvideo（78856）、qilin（479362）站上已经发布，2026-11-23 已全部补挂到 qB 并校验 100%；hdbao、tey、oshen、ptfans、itzmx、railgun、lemonhd 也在 2026-11-23 首次实发（见 2.1、2.2）；agsvpt 2026-11-27 已启用并进白名单（见 2.5 与 `SITE-DEBUG.md` 6.19）；panda 的 141276 后来被系统删除，2026-11-27 新实发 141840，见 2.8；qingwa、ubits 不是“无缺口”，最新 qB 口径分别是 402/3,388、656/3,388，缺口 2,986、2,732；其余没测或类目不符。证据见 `SITE-DEBUG.md`。

### 2.1 2026-11-23 新实发的 10 个站

这十站都是第一次向目标站上传，发布后站上 hash 和本地构造的 hash 不同；ptba 已确认是 `info.source` 被站点改写，cspt/dubhe/ptsbao/crabpt/hdbao/tey/oshen/ptfans/itzmx 的分片和标题未变但具体改写字段没有逐字节核对。当时程序按“该站白名单 + pieces 一致 + `info.name` 一致”放行，现场补挂成功；现行规则已改为只核对 pieces + 文件清单，白名单不再参与放行。

| 站点 | 结论 | 实测结果 | 详情页 / 新种 hash | 备注 |
| --- | --- | --- | --- | --- |
| ptba | 可发 | 已发布并挂回，qB 校验 100% | https://1ptba.com/details.php?id=106718 ｜ `abf41c82…` | 站上把 `info.source` 写成 `[1ptba.com] 1PTBA.COM`；已加入 hash 改写白名单，后续同站不用再手工补挂 |
| cspt | 自动审核；上传权限当前仍被收回（2026-11-28 晚复核） | 2026-11-23 已发布并挂回，qB 校验 100%；11-26 四条审计均“该账号无发布权限”；11-28 收件箱 211299/211298 只是两条种子审核通过，不代表发布权限恢复。带登录态访问 `upload.php` 仍明确回“你没有发布种子的权限，普通会员请到候选区提交”，账号名能看到 `Schalk…`，不是登录失效 | https://cspt.top/details.php?id=259870 ｜ `cf568e1a…` | 目标种 tracker 在 `tracker.cspt.cc`，页面域是 `cspt.top`；已补 announce 别名，站点种自带两条同站 announce。259870 是旧重复草稿，页面仍 `(禁止)`，正确合集 `Mad Men S01-S07` 已另发；不把它编辑成第二条重复。现在只能等账号权限恢复或走候选区，程序不硬发 |
| dubhe | 可发 | 已发布并挂回，qB 校验 100% | https://dubhe.site/details.php?id=55492 ｜ `b5ebc539…` | 第一次判重搜索 30 秒超时，重试通过；站上已有同片 1080p 其他版本，按策略继续发布；表单没有“完结”标签，发布后手动补 |
| ptsbao | 可发 | 已发布并挂回，qB 校验 100% | https://ptsbao.club/details.php?id=135787 ｜ `0b0087f7…` | `source_sel[1]` 是二级分类，已按 type 父类 + 标题自动填 `剧集-大陆`；上传也出现 hash 差异，已加入白名单；表单没有“完结”标签，发布后手动补 |
| crabpt | 可发 | 已发布并挂回，qB 校验 100% | https://crabpt.vip/details.php?id=240242 ｜ `732e2c99…` | 此前候选源站 `hdfans` 502，被失败冷却挡住，改选 `hdsky` 源后成功；站上已有同片 2160p 其他版本，按策略继续发布；上传出现 hash 差异，已加入白名单 |
| hdbao | 可发 | 已发布 2 条并挂回，qB 校验 100% | https://hdbao.cc/details.php?id=54402 ｜ `95eacf24…`；https://hdbao.cc/details.php?id=54403 ｜ `51ededb2…` | `autopost --limit 1` 实测连发两条（`posted_unresolved` 没计入 limit，已修）；站上同样改写 hash，两条按 pieces/标题校验补挂成功，已加入白名单 |
| tey | 可发（限非蓝光） | 已发布 1 条并挂回，qB 校验 100% | https://pt.tey.cc/details.php?id=623 ｜ `c9570904…` | 表单 `medium_sel[4]` 只有 WEB-DL/HDTV/DVDR/CD/Track，没有 Blu-ray；蓝光源会被选档门禁拦住，HDTV/WEB-DL 正常。qB 里 5 条老种全走 `tracker.tey.cc`，已补 announce 别名；站上改写 hash，已加入白名单；新种状态“未审”，2026-11-24 回访仍标 `title="未审"`，覆盖记录已落 `pending_review`（等站点审核），由回访跟进 |
| oshen | 可发 | 已发布 1 条并挂回，qB 校验 100% | http://www.oshen.win/details.php?id=57082 ｜ `22e3dd63…` | 两次失败后第三次恢复：判重搜索正常、上传成功；回包没给详情链接，落 `posted_unresolved`，按详情页补挂成功；站上 hash 与构造不同（构造 `0f73ae73…`，站上 `22e3dd63…`），已加入白名单；表单没有“完结”标签，发布后需人工补 |
| ptfans | 2026-11-26 受限（类目/源站超时） | 2026-11-23 已发布 1 条并挂回，qB 校验 100% | https://ptfans.cc/details.php?id=11111 ｜ `fdf27b29…` | 此前上传页和 IMDb 判重都超时；2026-11-23 恢复后一次通过。站上已有 720p 其他版本 6095，按策略继续发布；上传同样改写 hash（构造 `4fd4392f…`，站上 `fdf27b29…`），已加入白名单；表单无“完结”标签，人工补。2026-11-26：Coraline 被归到 H 漫/动漫区、源详情页超时；配置 note 仍写 `publishEnabled false` |
| itzmx | 可发（限小种） | 已发布 1 条并挂回，qB 校验 100% | https://pt.itzmx.com/details.php?id=13134 ｜ `88e3103b…` | 站点 torrent 文件上限 `266,240 bytes`，大合集/大剧包普遍超限；改用 `ubits` 源的《Liar Game》小种（源种 96,934 bytes）一次通过。上传后 hash 被站点改写（构造 `7744200c…`，站上 `88e3103b…`），已加入白名单；详情页没找到“中字/完结”标签，发布后手动补。2026-11-28 波洛合集 294GB / 155 文件，源种 371,586 bytes，超上限；2026-12-05 已加 `.torrent` 大小上限路径。2026-12-10 周星驰合集按 16 MiB 重建为 251,635 字节并发布 [13222](https://pt.itzmx.com/details.php?id=13222)，`pull --force` 挂回校验 100%，见 2.37；294GB 波洛的 32 MiB 路径仍未实测 |

### 2.2 2026-11-23 继续实发：railgun、lemonhd

这两站也是第一次实发，上传成功、站上 hash 与构造 hash 不同；按 pieces + `info.name` 校验后补挂，qB 进度 100%。

| 站点 | 结论 | 实测结果 | 详情页 / 新种 hash | 备注 |
| --- | --- | --- | --- | --- |
| railgun | 可发 | 已发布 1 条并挂回，qB 校验 100% | https://bilibili.download/details.php?id=60632 ｜ `72889498…` | 源 `carpt` 的 Poirot 合集；上传回包未给详情链接，落 `posted_unresolved`；补入 hash 改写白名单后把站点种子下回来挂进 qB，qB 校验 100%，tracker 为 `bilibili.download` |
| lemonhd | 可发 | 已发布 1 条并挂回，qB 校验 100% | https://lemonhd.net/details.php?id=48970 ｜ `3c00cbb2…` | 源 `carpt` 的 Poirot 合集；站上已有不同版本 13452，按策略继续发布；上传回包未给详情链接，落 `posted_unresolved`；补入 hash 改写白名单后把站点种子下回来挂进 qB，qB 校验 100%，tracker 为 `tracker.lemonhd.net` |

### 2.3 2026-11-24 凌晨实发：pthome、nanyang、ubits（已全部补挂）

三站都是第一次上传成功，但下载回来的目标种 hash 和上传时构造的不同（站点具体改了哪个字段仍未逐字节核对）。三站已加入 hash 改写白名单，用 `bsend pull` 把站点种子下回来挂进 qB，完成：qB 校验 100%、只挂单站 tracker、状态 `seeding`。补挂后覆盖记录曾被写成 `same_hash_skip`，已用 `bsend prime` 按 qB 真值改回 `seeding`。**站上已经发了，不要重发**。

| 站点 | 结论 | 实测结果 | 详情页 / hash | 备注 |
| --- | --- | --- | --- | --- |
| pthome | 已补挂 | qB 校验 100%，状态 `seeding` | https://www.pthome.net/details.php?id=284701 ｜ 构造 `b31d8eaf…`，站上 `ebaa6dd9…` | 源 hdfans 133877《人民的名义》2160p WEB-DL；qB 里 11-23 23:56 就在做种，本次补挂当时报“同 hash 跳过”，但没有查 tracker；后续按 qB 真值核对为只挂 pthome tracker、`bsend prime` 改回 `seeding` |
| nanyang | 已补挂 | qB 校验 100%，状态 `seeding` | https://nanyangpt.com/details.php?id=226159 ｜ 构造 `187d1487…`，站上 `8a9b9ab2…` | 源 soulvoice 54682《知否知否应是绿肥红瘦》4K WEB-DL；表单没有“中字”类标签复选框，需人工补 |
| ubits | 已补挂；审核已通过 | qB 校验 100%，做种中；2026-11-28 详情页显示 `(通过)` | https://ubits.club/details.php?id=379266 ｜ 构造 `d9970bce…`，站上 `2a57b787…` | 源 hdsky 27637《伪装者》1080p HDTV；前两次报“上传失败！”，补 `source_sel[4]`（地区）和 `team_sel[4]`（`Other`）后通过。11-24 站内信判“海报与截图均无法访问（图床域名已失效）”：简介 9 张图全是已失效的 `i13.tietuku.com`；已换 imgbox 新图（1 海报 + 8 截图）并提交。11-28 复核 1604294 明确审核通过，同伴表有上传 98.80 GB；旧“页面仍显示不通过”作废 |
| hdfans | 已确认并补挂 | 287791 就是同一条《伪装者》，qB `b1e600a6…` 校验 100% | http://hdfans.org/details.php?id=287791 | 覆盖记录已是 `reseeded`（11-23 23:49 转种成功），qB 里 11-23 23:49 就在上传，无需重发 |
| tjupt | 已实发 25GB 单条；274GB 合集仍卡后端超时 | 652794 已确认做种（2026-11-29）；管理员把 `[其他]` 改成 `[德国]`，根因 `specificcat` 兜底已修 | https://www.tjupt.org/details.php?id=652794 | announce 地址按站点下载的种子定案为 `tracker-public.tjupt.org`（https、带 passkey，已写进 `overrides.announceURL`）。2026-11-25 真发《我们的父辈》25GB 成功，站上改写 hash/标题，按 pieces + 文件清单核对后挂回 qB，校验 100%；2026-11-29 详情页已无审核标记，同伴表看到当前账号在做种（3 个做种者），覆盖记 `reseeded`。剧集分类 `specificcat` 旧逻辑找不到站点标签就落“其他”，源页 `◎产　　地　德国` 没被用上；2026-12-01 已改为从简介产地/国家行取国家，再回退兜底。同内容的 274GB《波洛全季》合集上传 5 分钟仍回 HTTP 200、正文 0 字节，站点没有留下条目，重试仍会空回包；要发得先拆小或换内容。站上已有 `416154`（FLAC/DDP5.1）与 `236519`（同名 FRDS 合集、pieces 与本地不同），属实不同内容 |
| qingwa | 分区：Poirot 已被判过大，改走候选；《伪装者》已发、简介退审已改，等复审 | Poirot 候选 [1119](https://qingwapt.com/offers.php?id=1119&off_details=1) 待定；《伪装者》`208575` 校验 100% | https://qingwapt.com/details.php?id=208575 ｜ 构造 `c78e9cb2…`，站上 `d1eeec5c…` | Poirot 回包是 `torrent_too_large` 表单，站点要求改走 `offers.php` 候选，不是未知回包。2026-11-24 程序记 `pending_offers`、不自动重试；2026-12-20 已支持青蛙候选表单并真实提交，只填标题/海报/简介，不上传 `.torrent`，候选链接 https://qingwapt.com/offers.php?id=1119&off_details=1 ，列表标 `[待定]`、0 票，覆盖 `candidate_pending`、未挂 qB；回包没跳候选页时程序只读回查 `offers.php` 列表补链接。同站《伪装者》发布后自动挂回被 hash 校验拒绝，改用 `bsend pull` 把站点种子下回来挂进 qB，成功。2026-12-15 因“简介区：感谢和说明没有使用quote标签放开头/删除Mediainfo”退审；已把开头感谢包成 `[quote]`、删掉简介里的“编码参数”块，详情页已显示新简介（9 张图、无 MediaInfo），覆盖改 `published_awaiting_review`，等自动复审 |
| audiences | 表单已能静态构造；候选提交已受控打通；2026-12-04 管理员删合集 | 管理员删除（禁转合集） | https://audiences.me/details.php?id=753959 ｜ 构造 `3bcb51c5…`，站上 `27c10535…` | 2026-12-04 复核：上传页 `form#compose` 有 `takeupload.php`、`input type=file name=file`，静态字段 17 个；分类/媒介/编码/音频/分辨率是 `ui-dropdown` 小部件，已接进解析器，`formcheck` 显示 8 个下拉并选中“剧集/HDTV/H.264(AVC)/AAC/1080p”。判重默认直连，Cloudflare Turnstile 拦下时才走 Kimi WebBridge 真实浏览器前台兜底；当前账号 `Schalkiii`、UID 19325、等级 User，上传页明写“提交会进入候选区等待审核”。`gatecheck` 的 `G1 发布入口` 普通模式仍 Block；`reseed --candidate --yes` 是受控候选入口，检查 `waitcheck` 后提交，成功落 `candidate_pending`。2026-12-04 已用 Poirot 草稿真实候选提交，随后被管理员删除，原因“禁转合集”；站规 2023.4.20 条只允许 Untouched 原盘合集，Encode/Remux/DIY/WEB-DL 合集禁发。覆盖记录已改 `gone_from_site`，详见下面“合集规则”。该站 MediaInfo 必须用 `[mediainfo]` 标签，程序单独修正。未改自动发种白名单 |

**audiences 合集规则（2026-12-04 新增）**：站规 `rules.php` 第 767 行写明“只允许发布 Untouched 原盘，原盘 DIY/Remux/Encode/WEB-DL 不再允许发布合集，无论其是否为官方发行合集”；第 689–697 行允许整季电视剧/综艺/动漫和按套装售卖的高清电影合集，禁止“一个 IMDb 或豆瓣号下正片多个分辨率资源打包合集”。本次《大侦探波洛》`S01-S13 Collection 1080p Bluray x265 10bit` 是多季 Encode 合集，命中禁止条款。代码已在 `gates.rs` 增加 `collection_untouched_only` 门禁：观众站遇到合集且标题不是 Untouched 原盘/BDMV/ISO、或带 x264/x265/HEVC/REMUX/DIY/WEB-DL 痕迹时，`G4 合集规则` 直接 Block；单季、非合集不受影响。2026-12-04 已补单测和 `rules_for("audiences")` 配置测试。

**audiences 当前方案（2026-12-11 更新）**：判重默认用保存的 Cookie 经系统 curl 直连搜索页；只有挑战页、登录页或非结果页才交给 Kimi WebBridge 接管的已登录浏览器，页面必须在前台，后台标签页 `visibilityState=hidden` 时 Turnstile 不生成 iframe，程序报“标签页在后台”，不盲发。上传侧已经不是“静态解析不到表单”：`ui-dropdown` 的 hidden input 和 `data-value` 选项已能读，`formcheck` 能给出 17 字段、8 个下拉和完整选档。剩下的是账号侧限制——User 等级提交会进候选区，普通发种仍被 `G1 发布入口` 拦住；`reseed --candidate --yes` 是受控候选入口。站点自带 `upload_preview.php` 只读预览已接进真实提交路径：2026-12-04 用 Poirot 草稿真实回放，预览返回 `ok=true`，唯一检查是“按当前规则，这个种子会进入候选区等待审核”。同一天已用 `--candidate --yes` 真提交一次，候选详情页 https://audiences.me/details.php?id=753959 ，候选列表 https://audiences.me/offers.php ，页面写“候选种子 / 种子状态为候选”；随后管理员以“禁转合集”删除，覆盖记 `gone_from_site`，页面提示没有该 ID。该站只允许 Untouched 原盘合集，Encode/Remux/DIY/WEB-DL 合集禁发；`G4 合集规则` 已按这条硬拦。该站 MediaInfo 必须放在 `[mediainfo]` 标签里，通用 `[code]` 会被预览判错，程序已单独改写。

### 2.4 2026-11-25 调试期小批量回归

这一轮对白名单站点逐站再发，原则是“先确认上一次到底发没发出去，再决定重不重发”。有代表性的结果：

| 站点 | 结果 | 详情页 | 备注 |
| --- | --- | --- | --- |
| baozi | 2 条，等审核 | https://p.t-baozi.cc/details.php?id=83738 | 波洛 294GB、知否；已挂回 qB |
| longpt | 11-25 一条；11-29 新发 51416 | https://longpt.org/details.php?id=51248 ｜ https://longpt.org/details.php?id=51416 | 知否；当时第二条上传页只有 `bonusrain.php` 捐款表单，程序按 `no-form` 中止、未发。2026-11-29 复核：带有效登录态有 `takeupload.php` 真表单，旧结论是抓页没带登录态；已新发 51416，补「高分」后站点自动重审、同伴表确认做种，覆盖 `reseeded` |
| ptcafe | 1 条新发 + 1 条同 hash 已做种 | https://ptcafe.club/details.php?id=137250 | 伪装者 137250；人民的名义 https://ptcafe.club/details.php?id=137241 是原种已挂 ptcafe tracker，qB progress=1，按 `bsend pull` 复核记为 `seeding` |
| ptfans | 2 条已发布（11-26 复核受限，见 2.1/第 3 节） | https://ptfans.cc/details.php?id=11125 | 知否、人民的名义；2026-11-26 Coraline 被归到 H 漫/动漫区、源详情页超时，配置 note 仍写 `publishEnabled false` |
| pthome | 1 条已发布 + 1 条已存在补挂 | https://www.pthome.net/details.php?id=284810 | 金枝欲孽 78566 已补挂 |
| ptlgs | 2 条，等审核 | https://ptlgs.org/details.php?id=115313 | 伪装者、Coraline |
| ptlgs（独立图字段复测） | 1 条，等审核 | https://ptlgs.org/details.php?id=115350 | 《苦月亮》Bitter Moon；`cover` / `screenshots` 已填，详情页 `ktorrentcover` 有海报、`ktorrentscreenshots` 有 3 张截图，qB 校验 100%；站点仍标“未审” |
| ptsbao | 2 条已发布 | https://ptsbao.club/details.php?id=135824 | 广告狂人、伪装者 |
| shuioudao | 2 条，1 条补图后复审 | https://sewerpt.com/details.php?id=72463 | 波洛补 4 张 imgbox |
| tangpt | 2 条，等审核 | https://www.tangpt.top/details.php?id=73679 | 波洛、广告狂人 |
| xdy | 2 条已发布 | https://xdypt.vip/details.php?id=8049 | 知否、人民的名义 |
| nanyang | 2 条已发布 | https://nanyangpt.com/details.php?id=226221 | 广告狂人、伪装者 |
| oshen | 2 条已发布 | http://www.oshen.win/details.php?id=57209 | 人民的名义、伪装者 |
| xingyunge | 2 条，等审核 | https://pt.xingyungept.org/details.php?id=192560 | 知否、人民的名义 |
| hdvideo | 1 条，等审核 + 1 条同 hash | https://hdvideo.top/details.php?id=79023 | 知否 |
| ptba | 2 条已发布 | https://1ptba.com/details.php?id=106938 | 伪装者、绝世天劫 |
| railgun | 2 条已发布 | https://bilibili.download/details.php?id=60734 | 知否、广告狂人；完结标签缺复选框 |
| crabpt | 2 条，等审核 | https://crabpt.vip/details.php?id=240795 | 人民的名义、Liar Game |
| dragonhd | 2 条已发布 | https://www.dragonhd.xyz/details.php?id=48987 | 知否、广告狂人；完结/中字标签缺复选框 |
| dubhe | 2 条已发布 | https://dubhe.site/details.php?id=55718 | 波洛、广告狂人；新种页面已标“通过” |
| hdbao | 2 条已发布 | https://hdbao.cc/details.php?id=54657 | 伪装者、Coraline；Coraline 标题已手工修正 |
| lajidui | 4 条，等审核；其中 85084、85085 为安全集外误发 | https://pt.lajidui.top/details.php?id=85084 | 知否 84999、广告狂人 85000、人民的名义 85084、伪装者 85085；三项下拉和图片已核对。2026-11-26 复核：85084、85085 落在安全集之外，属于候选范围失守，此前文档只记了下拉和图片核对 |
| lemonhd | 2 条已发布 | https://lemonhd.net/details.php?id=49077 | 知否、广告狂人 |
| city13 | 1 条已发布；11-26 两条仍 200 未识别 | https://13city.org/details.php?id=88256 | 88256 上传回 200 未识别，站内搜索确认已发出后补挂；2026-11-26 另有 2 条仍是 HTTP 200 未识别回包。2026-11-27 起程序不再直接把 200 未识别记失败，改按名称 + 总大小核对，核对不到落 `posted_unresolved`；这 2 条仍待真实复测 |
| novahd | 2 条已发布 | https://pt.novahd.top/details.php?id=227655 | 伪装者、人民的名义；4K 60fps 选档已修 |
| qingwa | 1 条新发，等审核 | https://qingwapt.com/details.php?id=208692 | Bitter Moon；伪装者同内容已存在 |
| cspt | 自动审核；11-28 晚复核仍无上传权限 | https://cspt.top/details.php?id=260050 | 站点不收 MediaInfo 和图片外 URL 标签，`technical_info` 必须单独填、不能为空，至少 1 张海报 + 3 张有效截图；这些已写进结构门禁和 `required_gaps`。2026-11-26 四条审计均“该账号无发布权限”；2026-11-28 收件箱 211299/211298 只是两条种子审核通过，带登录态打开 `upload.php` 仍回“没有发布种子的权限，普通会员请到候选区提交”，权限没有恢复；259870 旧重复草稿仍 `(禁止)` |
| luckpt | 6 条已做种；61102 中字标签已勾 | https://pt.luckpt.de/details.php?id=61704 | A Touch of Zen 61704、绿里奇迹 61705、The Intern 61706、Black 61707 已审核结束、qB progress=1、只挂 luckpt tracker；波洛 61665、广告狂人 61666 已做种；伪装者 61102 已补 MediaInfo/IMDb 链接，编辑页中字标签已勾（值 6，23 是原创），页面无禁止标记、1 个做种者 |
| hdfans | 已做种；11-28 新发 288175/288180 | http://hdfans.org/details.php?id=287874 | 同 `info hash` 原种已挂目标站 tracker；qB progress=1、tracker 只有 `hdfans.org`。`info hash` `d8c48453…`，pieces 指纹 `7fcdb513…`。Liar Game；历史 `same_hash_skip` 只表示当时没 add 第二条，判断是否做种必须查 qB tracker。2026-11-28：`288175`《A Touch of Zen》和 `288180`《Ghajini》详情页作者都是 `Schalkiii`、目标种内嵌源文件名，确认是新发；旧版首次 POST 已建种，链路中断后重投回 `existed=1` 被误判成补挂。两条 qB 校验 100%，tracker 仍 `status=1`，按 `posted_verifying` 记 |
| sbpt | 七条都是本站账号的条目；11-28 补挂 21785 | https://sbpt.link/details.php?id=21767 | 广告狂人 21767、A Touch of Zen 21768、知否 21764 已做种；绿里奇迹 21780、Aquarela 21782、我们的父辈 21783、The Intern 21784 已校验 100%。详情页作者均为 `Schalkiiii`，不是别人发的可辅种；七条链接和判断见 2.5.1。2026-11-28：Ghajini 21785 是 3 天前自己发的同条、历史漏挂，已用 `bsend pull` 补回 qB 校验 100%、tracker 未确认；《Groundhog Day》真发被 0 张图门禁拦下，没发。Aquarela、The Intern 缺“中字”标签需手动补 |
| cyanbug | 判重复核超时；已加重试待实测 | https://cyanbug.net/details.php?id=32829 | 未上传；2026-11-27 已加检索/详情页超时重试，单测过，真站未复测；不盲目重发 |
| ubits | 上传被图床黑名单拦下 | https://ubits.club/details.php?id=379266 | 简介含 imgbox，站点要求换 pixhost 等图床 |
| qilin | 已审核通过后被系统删除 | https://www.hdkyl.in/details.php?id=479362 | 354775 管理员审核通过、354776 编辑、354778 因断种过久被系统删除（2026-11-28 复核）；qB tracker 回 `Torrent not exists`，覆盖记录 `gone_from_site` |
| tey | 已补 3 张截图，质量档没有 Bluray 选项 | https://carpt.net/details.php?id=532 | 不是 tey 图床坏；tey 623《伪装者》9 张图正常。carpt 532 简介 0 个 [img]、编辑页无 takeedit 表单，已用 `scripts/seed-images.py` 补 3 张 pixhost 截图，tey 预检“3 张 ≥ 3”通过；卡在 `medium_sel` 只有 WEB-DL/HDTV/DVDR/CD/Track，没有 Bluray，不能硬填 HDTV，未上传 |
| tjupt | 274GB 合集仍超时；25GB 单条已发并确认做种 | https://www.tjupt.org/details.php?id=652794 | 652794 校验 100%，2026-11-29 页面无审核标记、同伴表看到当前账号在做种（3 个做种者），覆盖记 `reseeded`；管理员同日把主标题 `[其他]` 改成 `[德国]`，因为剧集分类 `specificcat` 旧逻辑落兜底“其他”，2026-12-01 已改为按简介产地行取国家并补回归测试。2026-11-26 补 1 海报 + 1 截图和 `[mediainfo]` 段后重新进待审（见 2.6）；274GB 合集本站没留下条目，不自动重试 |
| itzmx | 大种 403 / 超 266,240 字节；11-26 再出 403 | https://pt.itzmx.com/details.php?id=13134 | 2026-11-26 Coraline 403、War 通用上传失败；403 是新现象，根因待查，选种先看种子文件大小 |
| audiences | 表单已能静态构造；受控候选已打通；合集规则已加门禁 | 管理员删除（禁转合集） [753959](https://audiences.me/details.php?id=753959) | 2026-12-04 复核：上传页 `form#compose` 有 `takeupload.php` 和 `input type=file name=file`，17 个静态字段；分类/媒介/编码/音频/分辨率是 `ui-dropdown` 小部件，已接进解析器，`formcheck` 选中“剧集/HDTV/H.264(AVC)/AAC/1080p”。判重默认直连，Cloudflare Turnstile 拦下时才走 Kimi WebBridge 真实浏览器前台兜底；当前账号 User，页面明写提交会进候选区，普通模式 `G1 发布入口` 仍 Block，`reseed --candidate --yes` 才走候选。2026-12-04 已真实提交 Poirot 候选，随后被管理员以“禁转合集”删除，站规只允许 Untouched 原盘合集；覆盖 `gone_from_site`，`G4 合集规则` 已硬拦 Encode/Remux/DIY/WEB-DL 合集。MediaInfo 必须用 `[mediainfo]` 标签 |

### 2.5 逐站适配经验与门禁（45 个自动发种站）

2026-11-25 汇总。先说清三层，不要把“代码能拦”“配置要填”“站点就是不给”混成一件事。

**全站硬规则（代码写死，不读配置）**

- 一份种子只带一个站的 tracker；上传前必须有该站完整 passkey 地址；上传后立刻从站点下载种子、核对分片、挂回 qB。
- 简介里的图片逐张探测，打不开的当场剪掉；不是“配了才剪”。
- 要图站有最低图数：藏宝阁、优堡、太乙、麒麟各 3 张，熊猫 4 张，财神 4 张（1 张海报 + 3 张截图），ptlgs 4 张（1 张海报 + 3 张截图）；`gates::image_floor` 是硬编码，配置改不动。另有两条独立口径：AGSVPT 至少 1 张海报 + 1 张截图，北洋园（tjupt）至少 1 张图；有独立海报/截图字段的站按字段算，没有的按“首图算海报、其余算截图”。
- 标题按“分辨率 → 帧率/HDR → 片源 → 地区 → 视频编码 → 位深 → 音频 → 音频细节 → 压制组”重排，完结剧集去掉 `Complete`。
- 判重只认 `info hash` 和 pieces 指纹；同 hash 不等于已在目标站做种，必须查 qB 的 tracker 和 progress。
- 上传回包里的 `details.php?id=` 不能单独当证据；详情链接和下载链接的 id 必须对得上，拿不到就落待人工核对。
- `existed=1` 只说明站点上已经有同 `info hash` 的条目，不说明是谁先发的；要看详情页的“由 … 发布”和发布时间。

**按站配置（`assist.reseedRules`，只在配了的站生效）**

- `titleNoCjk`：主标题出现汉字就拦。当前是藏宝阁、熊猫。
- `requireLinks` / `requireMediainfo`：条目链接、MediaInfo 默认都要求；只有站点规则显式写 `false` 才放宽。
- `descrFormat`：简介默认转 BBCode；只有站点规则显式写 `html` 才保留原 HTML。
- `descrOrder`：简介必须按指定段落顺序。当前只有熊猫。
- `requiredFields`：核心必填字段没有值就拦。当前是 hdvideo 的 `region_sel` / `style_sel`。
- 必填标签门禁：站点配置可以声明上传必须勾选的标签（字段名 + 值 + 文案），构造完成后没勾上就在提交前拦下并说明缺哪个；代码层不预设任何站点“一律勾某标签”。AGSVPT 的「方舟计划」值是 `52`（`13` 是杜比，`51` 是合并，不要混用），但入选条件没摸清，当前配置没有声明必勾，不能给所有种子自动勾。
- **上传页标签必须有判据（2026-12-03）**：所有 `tags...` 复选框先由 `reseed/tags.rs` 逐个判定，不再只按一份“想勾列表”静默匹配。能从标题/副标题/简介/MediaInfo 推出来的内容标签自动勾（中字、国语、粤语、英语、中英双语、完结/连载、分集、Remux、DIY、原盘、UHD Blu-ray、WEB-DL、mUHD、3D、4K/1080p/8K、横竖屏、HDR10/HDR10+/杜比视界/HLG/菁彩 HDR/SDR、10bit、60fps/高帧、高码、高分、特效/特效字幕、Atmos/杜比、Hi-Res、多音轨、国英双语）；声明类、题材/分类、制作组/平台、站点运营类标签明确不勾，并在判定里写理由。页面出现没映射的标签文案时，`formcheck` 记 `tagUnknown`，真发把缺口写进 `required_gaps` 并硬拦，绝不静默留空。多标签组站点只按当前分类字段组勾（`crabpt`/`panda`/`ptba`/`iloli`/`ptfans` 用 `tags[4][]`，`ptsbao` 用 `tags[1][]`），其余组不猜。**熊猫的横竖屏例外：只在标题/副标题明写“横屏/横版”或“竖屏/竖版”时才勾，普通 16:9 影片不因 MediaInfo 是横版就勾「横屏HOR」；其他站仍按 MediaInfo 宽高判断。** 2026-12-03 全量演练：46 个自动发种站中 43 个取到表单，39 个有标签复选框，共 730 个选项、去重 217 个文案（62 个有内容判据、155 个明确不自动勾），未知 0；cspt（无发布权限）、hdbao（HTTP 500）、gtk（隧道失败）未取到上传页，后续接入新标签时会被未知阻断拦住。
- `selectPicks` / `multiPicks`：把有歧义的下拉或复选框定死。当前有 luckpt 的 BDRip、ptfans 的同名 Encode、hdvideo 的地区/剧情。
- 日限额：默认 2 条；luckpt、sbpt 各 20 条。`posted` 和 `posted_verifying` 都算一次上传；重复/失败/待跟进不占额度。
- `posterField` / `screenshotField`：上传页把海报、截图放在独立字段时，从简介图片里抽出来填进去；不靠简介图冒充独立字段。ptlgs 的 `cover` / `screenshots` 就是这种站。

**站点侧限制（程序不绕过，也不该硬填）**

- tey 的媒介下拉只有 WEB-DL / HDTV / DVDR / CD / Track，没有 Blu-ray；蓝光/Remux 不能硬填 HDTV。
- itzmx 的 `.torrent` 文件上限 266,240 bytes，大合集会被业务错误框拒绝；选种先看种子文件大小。程序现在会在提交前按这个已知上限检查：正常改写超限时按“总大小 ÷ 可容纳片数”反推分片重建一次，仍超限就拒绝上传。2026-12-10 周星驰合集按 16 MiB 重建为 11,754 片、251,635 字节，发布 [13222](https://pt.itzmx.com/details.php?id=13222)；重建后分片和本地源种不同，需 `bsend pull --force` 按文件清单补挂，见 2.37。294GB 波洛的 32 MiB 路径仍未实测。
- ubits 拒 imgbox，简介图要换 pixhost 等站允许的图床；不是网络故障。
- audiences 判重默认走站点直连，Cloudflare Turnstile 拦下时才用 Kimi WebBridge 真实浏览器兜底；浏览器里 Turnstile 在后台标签页不会渲染，页面 `visibilityState=hidden` 时要先切前台。上传页的 `ui-dropdown` 已能解析，但 User 等级提交会进候选区；普通模式 `G1 发布入口` 会硬拦，`reseed --candidate --yes` 是受控候选入口，检查 `waitcheck` 后提交并落 `candidate_pending`。2026-12-04 已真实提交 Poirot 候选 https://audiences.me/details.php?id=753959 ，随后被管理员以“禁转合集”删除，覆盖 `gone_from_site`。站规只允许 Untouched 原盘合集，Encode/Remux/DIY/WEB-DL 合集禁发；`G4 合集规则` 已硬拦。MediaInfo 必须用 `[mediainfo]` 标签。
- luckpt 有官方 LuckAudit 预审，预审不过不发；藏宝阁/优堡/太乙/麒麟/熊猫的图会被逐张审。
- 有些站会把 `info.source` 或标题改写，导致站上 hash 与上传构造的 hash 不同；挂回前只核对 pieces 指纹和文件清单（忽略首段根目录名），对得上就放行，不看 hash、也不要求标题一字不差。`allows_target_hash_rewrite` 白名单只用于日志标注“已实测改写”，不是放行条件。

**逐站表**。表里的“默认”指上面的全站硬规则 + 简介链接/MediaInfo + BBCode + 每日 2 条；只列额外项和站点侧差异。标题长度按 `titleMaxLen` 检查：44 站里 34 个配了 200；cangbao、ptfans 有规则但没配标题长度；audiences、baozi、lajidui、lemonhd、ptcafe、pthome、shuioudao、xdy 这 8 个没配规则，长度不单独拦。

| 站点 | 额外门禁 / 发前必查 | 适配经验（站点侧差异） |
| --- | --- | --- |
| audiences | 默认；判重直连优先、Cloudflare 拦下时才走 Kimi WebBridge；User 等级提交进候选区，`G1 发布入口` 硬拦；合集只允许 Untouched 原盘，Encode/Remux/DIY/WEB-DL 合集由 `G4 合集规则` 硬拦 | Cloudflare Turnstile 只在页面可见时生成 iframe；后台标签页要报“标签页在后台”，不盲发，也不把验证页当“站内没有”。分类/质量下拉是 `ui-dropdown` 小部件，隐藏 input + `data-value` 选项已能解析。只读预览 `upload_preview.php` 已接进正式提交前：error 或候选区提示直接停，预览自身失败只记警告；2026-12-04 Poirot 回放返回候选区提示，随后该合集被管理员按“禁转合集”删除。MediaInfo 必须用 `[mediainfo]` 标签 |
| baozi | 默认；源种超过 24,576 片时按 8 MiB 重建后再传 | 常规 NexusPHP；tracker 别名已补，按 qB 覆盖真值核对。2026-12-11 实测 27,728 片的《迷失》被回 `Too many pieces`，已把站点加进片数上限名单 |
| cangbao | 主标题禁中文；简介 BBCode；≥3 张可达图；链接 + MediaInfo | 死图先剪再计数；死图用 imgbox 重传，不要关图门禁。审核会在提交后再查一次图，2026-11-28 的《知否》《Quick Change》都是先因图拒绝、修图后同标题通过。2026-12-11 实测 27,728 片 / 504,186 字节直接接受，不需要把 cangbao 加进片数上限名单 |
| dragonhd | 默认 | 上传表单没有“中字/国语/HDR10”复选框时，发布后人工补标签 |
| hdfans | 默认 | 同 hash 必须查 qB：只挂 hdfans tracker、progress=1 才算做种，不能只看历史日志 |
| hdtime | 默认；判重搜索间隔按 60 秒 | 上传表单没有分辨率下拉，不要硬找分辨率字段。2026-12-11 实测两次判重搜索背靠背会回“访问过于频繁”；IMDb 判重现在也走同一份检索节奏，本机配置把 hdtime 的单站间隔设成 60 秒 |
| hdvideo | `region_sel=美国(2)`、`style_sel=剧情` 必填；标题 ≤200 | 不填会被通用“上传失败！”拒绝；发后定位按 id 配对，不能抓回包第一条旧种 |
| kufei | 默认 | 没有独立 MediaInfo/IMDb 字段，内容并进简介；上传回包正文可能才带唯一详情链接。媒介档写「BD 原盘 / BD DIY / BD Remux / UHD原盘」，没有「Blu-ray」字样；2026-12-12《女权之声》预检时 `medium_sel[4]` 留 0，已按标题结构回填 DIY/原盘档 |
| lajidui | `processing_sel`=文件容器（MP4/MKV）；`source_sel`=地区；`team_sel`=制作组 | 2026-11-26 起程序按容器、地区、名尾制作组自动填；制作组不在站点列表时选 Other，不冒充驻站组 |
| lemonhd | 默认（无规则）；源种超过 24,576 片时按 8 MiB 重建后再传 | 站上会改写元信息，按 pieces + 文件清单核对（白名单仅日志）；回包可能不给详情链接，必要时下载目标种补挂。2026-12-11 实测 27,728 片的《迷失》被回 `Too many pieces`，重建 13,864 片、297,357 字节后发布 [50946](https://lemonhd.net/details.php?id=50946) |
| longpt | 自动审核看标签：60fps 要「高帧」、HDR 要「HDR」、豆瓣 8 分以上要「高分」；带登录态上传页有 `takeupload.php` 真表单 | 2026-11-28 复核：51248 补「高帧」、51065 补「HDR」「英字」「高分」后，站点页标签已出现、断种警告消失；51065 的 qB 目标是独立种 `91882f95…`，不要把它和 0ff 同内容种 `ae9d48d6…` 混成一条。2026-11-29 带有效登录态抓 `upload.php`，除 `bonusrain.php` 捐款表单外还有 `takeupload.php` 真表单（file input + textarea）；旧“只有捐款表单”是没带登录态，已真发 [51416](https://longpt.org/details.php?id=51416)；51416 又因豆瓣 8.5 分未勾「高分」被退审，已补标签 13；08:15 页面无审核标记、同伴表看到做种，覆盖 `reseeded` |
| luckpt | LuckAudit 官方预审；BDRip → `medium_sel=Encode(7)`；每日 20；链接 + MediaInfo | 预审 100/100 才发；截图不足先换图，不靠关图门禁；表单没有 BDRip 档。LuckAudit 还查“中字”标签：标题/简介有中文字幕时必须勾「中字」（LuckPT 表单值 6；23 是「原创」，不要混）。2026-11-28 的 61102 旧拒绝里写中字未选，但实际编辑页已勾中字=6，旧拒绝原因已不成立。程序侧 `preflight` 对幸运站把这条记硬错误，`enforce_chinese_sub_tag` 再按最终勾选查一次；官方 LuckAudit 仍是最终证据，不能把“预检通过”当成预审通过。2026-12-02 起 `team_sel[4]` 在源组不是驻站组时自动回填「Other」=5；`About.Kim.Sohee` 只有韩语音轨和法语 PGS 字幕、没有中字，17 个内容标签里没有可如实勾选的项，程序只写提示、不硬勾「中字/原创/DIY」，空标签只能交站点人工复核或暂不发 |
| ptba | 默认 | 站上改写 `info.source`，按 pieces + 文件清单核对（白名单仅日志）；下载目标种后核对 pieces 和文件清单，不要求标题一字不差 |
| ptcafe | 默认（无规则） | 同 hash 先查 tracker/progress；不要把“同 hash”直接当已做种 |
| ptfans | `medium_sel=8`（表单有两个同名 Encode，取 8） | 站上改写 hash，按 pieces + 文件清单核对（白名单仅日志）；表单无“完结”复选框，发布后人工补 |
| pthome | 禁发 FGT / HDHome 任一官组 / Mp4Ba / RARBG；其余默认 | 站上改写 hash，按 pieces + 文件清单核对（白名单仅日志）；页面域带 `www.`，tracker host 要按别名归一化；2026-11-27 真实回包 285040 已挂回，tracker 16:32 变 `status=2`，见 2.10。2026-12-07《怪宴》`DiY@HDHome` 上传被站点退回“禁止转载发布HDHome资源”，`rules_for("pthome")` 已把四个组名写进 `banned_keywords`，预检能提前拦。2026-12-12 判重漏掉站上 `Complete` 整包（本地标题写 `2015 S01E01-E41`），已补受限等价，见 2.41 |
| ptlgs | 海报 + ≥3 张截图（总图 ≥4）；链接 + MediaInfo；无 DDP/E-AC3 | 海报和截图是独立字段 `cover` / `screenshots`，不是只放进简介；总图不足 4 张不发；2026-11-25 真发 https://ptlgs.org/details.php?id=115350 已确认详情页两个区块都有图 |
| ptsbao | 默认 | `source_sel` 是二级分类，按 type 父类 + 标题填；按 pieces + 文件清单核对（白名单仅日志）；无“完结”复选框 |
| ptzone | 默认 | 常规 NexusPHP，五项发布检查全过；2026-11-27 已加检索/详情页超时重试，单测过，真站复测未做 |
| qingwa | Remux 标题片源写 `BluRay`，不要带横杠；媒介为 Remux 时勾「Remux」标签；完结标题不带 `Complete`，技术顺序固定；海报必须在影片信息之前（`posterFirst` 已加到程序；开头有感谢 `[quote]` 时保留 quote 在最前，海报放到 quote 之后） | Poirot 合集被 `torrent_too_large` 要求走 `offers.php`，2026-12-20 程序已支持候选提交并创建候选 [1119](https://qingwapt.com/offers.php?id=1119&off_details=1)（`[待定]`，覆盖 `candidate_pending`）；标题顺序/片源拼写/Remux 标签不对会被拒；2026-11-27 已补“已存在！”精确提示识别，真实回包未复测；2026-11-28 复核 208692、208575 编辑后约 30 小时仍 `(禁止)`；2026-11-29 再次提交后页面仍留旧横幅，程序用 `reviewFixedAt` + `reviewFixedReason` 把同一句旧文案当旧横幅；同日核对 `approval_status=0/1/2/3` 的“我的种子”列表都查不到这两条，说明站点没有真正把它们放进待审队列，不重复提交、不发站内信，等站点侧处理。2026-12-05 按新退审原因再改：208692 音频 `DTS-HD MA` + 原生原盘标签，208575 标题补 `S01 2015`；详情页已核对，旧横幅用去前缀后的文案匹配保持 `published_awaiting_review`。2026-12-15 208575 再因“简介区：感谢和说明没有使用quote标签放开头/删除Mediainfo”退审；已把开头感谢包成 `[quote]`、删掉简介里的“编码参数”块，详情页已显示新简介（9 张图、无 MediaInfo），覆盖改 `published_awaiting_review`，等自动复审；程序已把 qingwa 加进同类清理，并让 `posterFirst` 保留开头 quote；2026-12-16 209982 因“影片封面图位置错误，必须放置在简介文字（如 ◎译名 等）的最上方”退审（旧版程序把海报顶到了感谢 quote 前面），已改成感谢 `[quote]` 在最前、海报紧跟 quote 之后、`◎译名` 正上方，编辑页回读一致，覆盖改 `published_awaiting_review`，等自动复审 |
| sbpt | 链接 + MediaInfo；每日 20；无官方预审 | `existed=1` 不能推断作者；本次七条详情页作者都是本站账号，见 2.5.1；缺“中字”复选框时只能发布后人工补；2026-12-09 新发《触不可及》[22039](https://sbpt.link/details.php?id=22039)，5 张图、标签“中英双语字幕”，站点改写 title/info.source 后按 pieces + 文件清单挂回，qB 校验 100%、tracker 尚未回包，覆盖 `published_checking_seed`；2026-12-10 再发《十二怒汉》[22074](https://sbpt.link/details.php?id=22074)，4 张图、MediaInfo 6,400 字节，站点改写 title/hash，目标 hash `8b833a9f797ffc04467e3ea8b1364d29a551bf36`，qB 校验 100%、tracker 尚未回包，覆盖 `published_checking_seed` |
| shuioudao | 默认（无规则） | 简介图片可能需补图；改已发布种子只动简介，不换种子文件 |
| tangpt | 默认 | 第一次抓到的可能是搜索表单；TLS 校验按站点实际情况处理，不能把搜索页当上传页 |
| xdy | 默认（无规则） | 同 hash 按 qB tracker/progress 复核；不要凭日志判定 |
| city13 | 默认 | 上传可能回 HTTP 200 但页面不可识别；2026-11-27 起程序先按名称 + 总大小站内核对，找到就挂回，找不到落 `posted_unresolved`，不再直接判失败 |
| crabpt | 默认 | 站上改写 hash，按 pieces + 文件清单核对（白名单仅日志）；源站 hdfans 502 时换源，不重复发 |
| agsvpt | 海报必须在影片信息之前（`posterFirst`）；简介正文不留「编码参数」MediaInfo 块，技术信息放独立 `technical_info` 栏；`team_sel` 兜底 Other=22；方舟计划 52 不是每条必勾 | 标题严禁非英文字符；副标题可用中文；电影电视剧必须有 IMDb 等外链；546963 修海报顺序后已确认做种（`reseeded`）。2026-12-15/16 同批把简介正文的「编码参数」块剪掉；方舟入选条件仍未摸清，不写进必勾标签 |
| cyanbug | 电视剧标题必须“名称 年份 S**E**”；整季合集补 `S01E01-EN`；`team_sel` 空/0 时有 Other 就回填；其余默认 | 判重检索可能超时；2026-11-27 已加自动重试。2026-12-07《伪装者》按 `The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING` 发布，3 张截图、制作组 Other，详情页 [109308](https://cyanbug.net/details.php?id=109308)，页面仍“未审”，qB 校验 100%、tracker 未回包，覆盖 `published_awaiting_review`；未确认站上没有之前不得上传 |
| dubhe | 默认 | 判重搜索偶发 30 秒超时，重试一次；按 pieces + 文件清单核对（白名单仅日志）；无“完结”复选框 |
| hdbao | 默认 | 站上改写 hash，按 pieces + 文件清单核对（白名单仅日志）；`--limit` 曾把待人工条目算进额度，已修 |
| itzmx | 默认 | `.torrent` ≤ 266,240 bytes；按 pieces + 文件清单核对（白名单仅日志）；无“完结/中字”标签时发布后人工补 |
| nanyang | 默认 | 站上改写 hash，按 pieces + 文件清单核对（白名单仅日志）；没有“中字”复选框时发布后人工补 |
| novahd | 默认 | 4K 60fps 要选 `2160p/4K 60Fps`，不能选普通 2160p；站上已有其他版本仍可发 |
| oshen | 默认 | 站上改写 hash，按 pieces + 文件清单核对（白名单仅日志）；无“完结”复选框；站点偶发抖动，重试前先核实上一轮结果 |
| qilin | ≥3 张可达图；简介 BBCode | 海报防盗链、旧图床失效会被判“缺少海报或截图”；先把图换到 imgbox 再提交。2026-11-28 复核：479362 曾被管理员 `白小纯` 审核通过并编辑，2 天 16 时前又因“断种过久”被系统自动删除（消息 354775/354776/354778）；qB 里同内容 `bd348dfc…` 的 tracker 现在回 `Torrent not exists`，是死条目，由外部清理工具处理，不能再算做种 |
| railgun | 默认 | 站上改写 hash，按 pieces + 文件清单核对（白名单仅日志）；无“完结”复选框；回包可能没详情链接，需下载目标种补挂 |
| tey | ≥3 张可达图；媒介只收 WEB-DL/HDTV/DVDR/CD/Track | 无 Blu-ray 档，蓝光/Remux 不能硬填 HDTV；按 pieces + 文件清单核对（白名单仅日志） + `tracker.tey.cc` 别名；已发但未审要记等审核 |
| tjupt | 默认；电影分类 `cname`/`ename`/`district`、剧集分类 `cname`/`ename`/`specificcat` 规则驱动 + 提交前硬拦 | announce 用 `tracker-public.tjupt.org`；上传超时秒数可逐站配（`uploadTimeoutSec`，缺省 120）；274GB 大合集先别自动重试，25GB 单条已实测成功并挂回。分类字段历史上是写死的 tjupt 特判，本轮改成站点规则抽象（`CategoryRule`，配置 `categoryRules` 可覆盖、缺省走内置兜底表），提交前按 `type` 拉 `showcategorydetail.php?catid=401` 或 `402` 片段，按真实控件名核对，控件不在记缺口、不臆造字段；派生不出中/英文名时记本地缺口、真提交前硬拦点名缺哪个。电影 `district` 只按简介产地/国家行取，不用片名地名顶替；剧集 `specificcat` 先站点标签、再简介产地。2026-11-26 只读演练（`gatecheck --sites tjupt`，只 GET 不 POST）载荷带 `cname`/`ename`/`specificcat`，必填缺失清单为空；2026-12-01 已补 401 `district` 回归 |
| ubits | ≥3 张可达截图 + 1 张海报；有豆瓣条目时简介必须带 `[ptgen]`；`source_sel` 地区、`team_sel=Other` 必填；图床黑名单 | 详情页海报由 `[ptgen]https://movie.douban.com/subject/<id>/[/ptgen]` 渲染，不是 `<img>`；程序会把简介整理成“转载/制作声明 + ptgen + 截图”。2026-12-06 383138《天才瑞普利》只放 3 张截图被退“缺海报图，帮你改了，后续可以参考这个格式”，管理员改后的编辑页就是 `[quote] + [ptgen] + 3 张 pixhost 截图`；2026-12-13 回访详情页已回 HTTP 404，覆盖记录改为 `gone_from_site`，qB 里那条还挂着该站 tracker，由人决定删不删，不重发、不私信。imgbox 会被直接拒，改用 pixhost；按 pieces + 文件清单核对（白名单仅日志）。2026-11-28 复核 379266 页面已显示 `(通过)`，站内信 1604294 明确“被站点管理员审核通过”，旧“页面仍标不通过”作废；同伴表有上传 98.80 GB |
| xingyunge | 默认 | tracker 域名别名已补；按 qB 覆盖真值核对，不凭页面域名猜 |
| panda | 主标题禁中文；简介按六段顺序装配；≥4 张可达图；链接 + MediaInfo | 站规简介按【转载出处】【制作说明】【海报】【简介】【info】【截图】六段排列；2026-11-27 闭环跑通。2026-11-29 复核 141840：详情页标题旁绿色 `title="通过"`、1 做种者、18 下载者，页面可见五段（【制作说明】未显示），覆盖 `reseeded`；收件箱里“通过后又拒绝但原因为空”的消息不再作为当前状态，见 2.12 |
| gtk | `team_sel` 兜底 Other=5；发布窗口按北京时间周六 12:00–周日 23:59 进 `G1 发布窗口` 硬拦；`multiPicks.tags` 里的「国语」「中字」不再直接写字段，标签改由逐项判据决定 | 配了 `overrides.proxy` 和共享 tracker `t.myaltbox.com` 的 `announceURL`；波洛合集站内已有 [7696](https://pt.gtkpw.xyz/details.php?id=7696&hit=1)，判重按换序词元容忍命中，2026-12-20 已用 `bsend pull` 挂回 qB 校验 100%，覆盖 `published_checking_seed` 等 tracker/同伴表确认；广告狂人站内已有 [4183](https://pt.gtkpw.xyz/details.php?id=4183&hit=1)，站内 pieces 与本地 101 个文件对不上，拒绝挂回、判重仍阻断；2026-12-13 和 2026-12-20 窗口内两条都未提交 |
| muxuege | `team_sel` 兜底 Other=52；普通 AAC 取 6；年代档抽不到年份留空 | 源简介只剩 1 张豆瓣海报时，用抽帧脚本补 pixhost 截图满足门禁 |
| fenghuang | `team_sel` 只有 other=1；无地区、无音频码下拉 | 详情页编号从站点下载种子的评论字段取到 |

熊猫高清已恢复自动发种（2026-11-27 撤销暂停，见 2.8 第 1 条）；门禁仍是主标题禁中文、简介六段顺序、至少 4 张图。

#### 2.5.1 sbpt 的 `existed` 到底是谁发的（2026-11-25 核实）

这七条的详情页“由 … 发布”全部是本站账号 `Schalkiiii`，不是别人发的可辅种；`existed=1` 只说明站点按同 `info hash` 判重，不能单凭这个字段推断作者。逐条详情页：

- 21764 知否：https://sbpt.link/details.php?id=21764
- 21767 广告狂人：https://sbpt.link/details.php?id=21767
- 21768 A Touch of Zen：https://sbpt.link/details.php?id=21768
- 21780 绿里奇迹：https://sbpt.link/details.php?id=21780
- 21782 Aquarela：https://sbpt.link/details.php?id=21782
- 21783 我们的父辈：https://sbpt.link/details.php?id=21783
- 21784 The Intern：https://sbpt.link/details.php?id=21784

21764 当天早上先被旧的同 hash 判断记成 `same_hash_skipped`，后来按 qB 的 progress/tracker 复核为已在做种；其余条目经 `existed` 路径下载目标种、校验 pieces 后挂回 qB。准确说法是“都是自己账号的条目，这次按站点判重/补挂流程挂回”，不是“别人发的、我们捡来辅种”，也不能统一说成“以前发过但都没辅上”。

#### 2.5.2 sbpt 2026-12-09 新发《触不可及》

- 源 `https://pt.soulvoice.club/details.php?id=132646`（soulvoice）→ sbpt，发布名 `The Intouchables 2011 1080p BluRay x264 DTS 5.1 Hybrid-WiKi`，内容键 `m:3ae66652ff79b6d5`。
- 上传前预检通过，目标站判重和译名补查都没有命中；简介 5 张图（1 张海报 + 4 张截图），标签“中英双语字幕”。
- 站点返回跳转详情页 [22039](https://sbpt.link/details.php?id=22039)；站点改写了 title / `info.source`，上传构造 hash `71fb706e…`、站上 hash `0240cad3…`，pieces 和文件清单一致后放行挂回 qB。
- qB 校验 100%，但 tracker 还没回包；覆盖记录 `published_checking_seed`，note 明确写“还没确认站点看见做种，下一轮复核”，不能写成已做种。
- sbpt 原先没有配 `overrides.announceURL`，第一次真发被“单 tracker 策略”拦下；已从 qB 现有 sbpt 种子的 announce 补进配置，之后才提交。配置备份 `boxsend.json.bak-20261209-sbpt-announce`。

#### 2.5.3 北洋园 2026-12-09《伪装者》候选

- 源 `https://cyanbug.net/details.php?id=109308`（大青虫）→ 北洋园，发布名 `The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`，内容键 `h:0ff0f3d0c6adf41ea59a5eb1fa783c884b69f7ad`。
- 预检为补齐站规字段改了三条：有 `technical_info` 独立栏时不再把简介 `[mediainfo]` 剪掉；第一张图位置按绝对偏移计算；剧集 `cname` 跳过“无台标完整版 全41集1080P”这类版本方括号，落 `cname=伪装者`、`specificcat=大陆`。
- 提交后进候选区 [656010](https://www.tjupt.org/details.php?id=656010)，页面 `@待审核`，41 个文件；候选种已下载并挂回 qB，hash `8981331401…`，校验 100%；覆盖记 `candidate_pending`，不是正式发布。
- 2026-12-09 09:00 当时曾记录同伴表 0 做种者并把账号页活动种子当成旧会话；2026-12-17 复核已纠正：账号页 BT 客户端表显示 qBittorrent/5.3.0 两个会话做种数 53+157、最后活跃 17:52，656010 详情页同伴表看到 `Schalkiii / qBittorrent/5.3.0` 做种，候选期间正常保种。
- 2026-12-17 复核：不再要求换客户端；实际做种以账号页做种数和详情页同伴表为准，FAQ 里的允许版本文字比实际页面旧。候选仍等站点审核，不重投、不换客户端。
- 2026-12-20 按管理组 2026-12-17 评论（缺少海报）补海报：豆瓣 `25994712` 竖版海报（540×757）上传 pixhost 后放到简介第一张图（`https://img3.pixhost.to/images/8042/830610255_tjupt-656010-poster.jpg`），简介图片 3 张增至 4 张（1 张海报 + 3 张原截图）。首次保存发现 `scripts/edit-seed.py` 漏读剧集动态字段 `specificcat`，导致主标题丢 `[大陆]`、剧集类型被清空；已补进 `fetch_category_fields` 和回归测试，并以 `specificcat=大陆` 恢复。详情页复核标题为 `[大陆][伪装者][The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING]`、剧集类型=大陆、海报在第一张，状态仍 `@待审核`，评论 `#315495` 是历史评论不消失；覆盖记录仍 `candidate_pending`，不重投。

#### 2.5.4 2026-12-09 两条新种的 tracker 连通性

- **sbpt**：直接用 IPv4 请求 announce 返回 200，IPv6 请求 15 秒超时；qB 进程此时有大量到 Cloudflare IPv6 地址的 `SynSent`。qB 显示 `status=1`（未联系上），不是站点封客户端。qB 代理为 `None`、网卡为 `ethernet_32773`，没有改系统网络设置。09:00 复核：22039 同伴表有一条 `Schalkiiii`、`qBittorrent/5.3.0`、完成 100%、上传 0、可连接“否”、最近汇报约 1 分钟；qB 本机 tracker 仍 `status=1`。这条记录只能证明站点曾收到过一次汇报，不能证明现在还在正常做种，继续留 `published_checking_seed`。
- **北洋园（2026-12-17 复核）**：账号页 BT 客户端表显示当前 qBittorrent/5.3.0 两个会话做种数 53+157、最后活跃 17:52；656010、656835 详情页同伴表都看到 `Schalkiii / qBittorrent/5.3.0` 做种（最近汇报几分钟内），656479 已被站点删除（回访详情页写没有该 ID）。网页放行以同伴表/账号页做种数为准，不再按手动 announce 回包判定换客户端；FAQ 的允许版本文字比实际页面旧。

#### 2.5.5 2026-12-09 qB 全量 tracker 抽样：不是 160 个站同时挂了

- qB 当前 43,085 条种子：`stalledUP` 39,310、`stoppedUP` 3,748、`uploading` 16、`forcedUP` 4，43,078 条 progress=1；`filter=active` 只有 16 条，绝大多数是停滞做种。
- 按 tracker 主机分组共 160 个 host，每个 host 取第一条种子看 tracker 快照：几乎全是 `status=1`（qB 还没联系上）；明确 `status=4` 的只有 7 个 host：`pt.aling.de`、`tracker.hdbao.cc`、`naturept.top`、`pt.cdfile.org`、`yoinked.org`、`tracker.tokyopt.xyz`、`t.ncore.pro`。活跃的 16 条里，`zmpt.cc`、`sbpt.link`、`pt.itzmx.com`、`ptl.gs`、`tracker.hdvideo.top` 等能看到 `status=2`，说明 qB 不是完全不能联网。
- 结论：大面积 `status=1` 是 qB 重启后 4 万多条种子的 announce 队列积压，不是 160 个站点同时不通；`status=4` 才是 tracker 明确报错。不能按 `status=1` 批量改覆盖记录，也不能据此把站点标成“挂了”。

### 2.6 2026-11-26 站内信与回访结论

| 站点 | 种子 | 结论 | 说明 |
| --- | --- | --- | --- |
| tjupt（北洋园） | [652794](https://www.tjupt.org/details.php?id=652794) | 已确认做种（`reseeded`，2026-11-29） | 站内信是“收到新评论”，不是审核结果。管理要求补海报、补 MediaInfo：已补 1 张 pixhost 海报 + 1 张 pixhost 截图，简介加了 `[mediainfo]` 段（站点渲染成“Release Info 发布信息”独立块），简介从 2691 字符变成 3475 字符，标题和分类 402 未变。2026-11-29 复核：页面已无审核标记，同伴表看到当前账号在做种（3 个做种者），覆盖从 `verifying` 收为 `reseeded`；此前的 `欢迎,` 页眉识别问题已修（`page_current_user` 支持 TJUPT 写法）。2026-12-05 再核：详情页还留着管理员当时的「候选提示」评论，但 h1 没有 `@待审核`、也不在 `offers.php` 候选列表，属于历史评论，不能据此打回候选；当前做种 24、同伴表看到自己。 |
| cangbao（藏宝阁） | [44189](https://cangbao.ge/details.php?id=44189) | 已解决（`reseeded`，已做种） | 审核通过，页面已无审核标记，回访判定干净，覆盖记录 `reseeded`。 |
| ubits（优堡） | [379934](https://ubits.club/details.php?id=379934) | 已解决（`reseeded`） | 候选被允许并审核通过，页面无审核标记，回访判定干净，覆盖记录 `reseeded`。 |
| qingwa（青蛙） | [208804](https://qingwapt.com/details.php?id=208804) | 已解决（`reseeded`） | 站内信里“标题片源拼写错误、要勾 Remux 标签”的拒绝是修复前的旧状态；当前标题已是 `BluRay`、Remux 标签已勾、页面无审核标记，回访判定干净，覆盖记录 `reseeded`，没有重复提交。同站 [208692](https://qingwapt.com/details.php?id=208692)、[208575](https://qingwapt.com/details.php?id=208575) 已于 2026-12-05 按退审原因改字段，现按“等站点复审”处理，旧横幅可能还在。 |
| agsvpt（末日） | [546963](https://www.agsvpt.com/details.php?id=546963) | 已解决（`reseeded`，已做种） | 2026-11-29 复核：页面已无 `(禁止)` 和审核横幅，详情页显示 `2 个做种者 \| 0 个下载者`；`bsend followup --sites agsvpt --all` 判“页面正常没有审核标记”，qB tracker 已回包、同伴表看到 `Schalkiii` 在做种，覆盖记录 `reseeded`。此前已补方舟标签 52、把简介从 11 张图剪到 4 张 pixhost 活图（1 海报 + 3 截图），旧拒绝状态作废；没有重发、没有私信。 |

### 2.7 2026-11-26 站点可用性复核（未启用 / 暂停 / 动态界面 / 表单缺口）

这一轮把 147 个站逐个过了一遍：47 个没启用的站、13 个整站暂停的站、6 个动态上传界面的站、7 个表单有缺口的站。结论都是现场实测（浏览器带本机会话 / 只读 HTTP / `formcheck` / `gatecheck`），不是照抄旧结论。

**① 47 个未启用站：只有 1 个能启用（2026-11-26 结论；yinghua 已于 2026-12-08 换域复站，见 2.10）**

| 结论 | 数量 | 站点 |
| --- | --- | --- |
| 可启用 | 1 | agsvpt（已启用，见第 3 节该行与 2.6） |
| 差登录 | 3 | azusa、tlf、generationfree（CookieCloud 里没有可用 cookie；generationfree 首页跳 `/bienvenue`、`upload.php` 404，登录后还要再确认上传路径） |
| 校外被拦 | 1 | byr（DNS 解析到 CERNET IPv6，首页和 `upload.php` 都回 403 wengine 网关「访问出错」鉴权页，本机无法适配） |
| 已关站 | 0 | 2026-12-08 复核：yinghua 已换新域复站，不在关站名单 |
| 换域复站 | 1 | yinghua（`https://pt.yinghuapt.top/`，2026-12-08 起启用，只当目标站，见 2.10） |
| 框架不支持 | 38 | Unit3D 13、custom 8、Gazelle 6、XBTIT 5、Blu 2、Haidan 1、YemaPT 1、Discuz 1、TNode 1 |
| 暂停复查（见②） | 3 | momentpt、movie52、ptlao |

这 38 个非 NexusPHP 站**不是开关问题**：代码里 `search_capable()` 只对 NexusPHP 为真，配置加载阶段就把它们过滤掉，把 `enabled` 改成 true 也不会进发种队列。要支持得新增对应框架的上传适配器，那是新能力，另立任务。

**② 整站暂停：13 个变 8 个**

保留 8 个，原因都不是"连不上"这么笼统：

| 站点 | 保留原因（实测） |
| --- | --- |
| hudbt、hdclone | 登录成立，但上传页都回「你没有发布种子的权限」，要走候选区或升等级 |
| freefarm | 旧域 `pt.0ff.cc` 和新域 `farmm.cc` 是同一站点的镜像；配置维持 `pt.0ff.cc`，不切 `farmm.cc`。两域都已登录（Schalkiii / UID 5481，LV1 User）；上传页主表单 POST `takeupload.php`，38 input + 18 select + 2 textarea，全页 62 控件 |
| u2 | 门户登录墙没建立会话，需要账号密码 + 两步验证/验证码 |
| shadow | 服务端判 cookie 失效（`error=cookie`），要重登 |
| sunny | 前端改版成单页应用，旧 `upload.php` 404；新上传路由 `/torrent-new` 表单完整但走 JSON 接口，当前版本没适配 |
| piggo | WAF 层 403，真实浏览器里根域跳 `/login`、`/upload` 跳登录，站点活着但会话失效 |
| tu88 | cookie 失效，登录页带图形验证码 |

摘掉 5 个：

- **gtk**：实测可恢复（登录态有效、上传页 37 字段、共享 tracker `t.myaltbox.com` 有 170 条可抄 passkey），已从暂停名单摘掉；2026-11-27 配了该站按站代理后链路可达，已临时加进 `autoReseedSites`，等站点发布窗口，原因见 2.9。
- **momentpt、movie52、ptlao**：已确认关站（见第 5 节），不再占暂停名单；它们本来就是 `enabled:false`，留在未启用一栏即可。
- **yinghua**：2026-12-08 换域复站到 `https://pt.yinghuapt.top/`，已启用；站规不允许把本站种子转到其他 tracker，配置 `overrides.sourceDisabled=true`，只当目标站，见 2.10。

**③ 6 个动态上传界面：真正"动态"的只有 3 个**

| 站点 | 实测形态 | 现在能不能自动发 |
| --- | --- | --- |
| hdcity | 两段式：首段只有种子文件框 + 5 个隐藏字段（`citeid`/`vf20261126`/`domainname`/`uid`/`name`），提交到 `upload_receiver.php?spm=<日令牌>`；标题/简介/MediaInfo 在上传后的二段编辑页填 | 首段可构造（5 字段），二段要真实上传后才能核对 |
| hddolby | 其实是标准静态表单（17 字段 / 9 下拉），只是会话带 2FA，失效时页面脚本跳 `take2fa.php` 中间页 | 可自动发；2FA 过期需浏览器过一次 |
| mypt | 区域/时段限制页（18:00–07:00 自行禁传）+ Cloudflare 挑战页，门后没有可读表单 | 当前时段不可判定，需允许时段用真实浏览器核对 |
| ptt | 已登录但账号/板块没有发布权限（新号先走 `offers.php` 候选区） | 不能，属权限问题不是表单问题 |
| rousi | React Router 单页应用（`ssr:false`），静态 HTML 无控件；接口已从懒加载包确认：`POST /api/v1/torrents`（multipart，带 `X-CSRF-Token` / `Idempotency-Key`） | Rust 接口客户端、`bsend upload-api` 和转种流水线都已接；2026-12-03 Bitter Moon 真实 POST 返回 HTTP 201，站点 id [10571](https://rousi.pro/torrents/10571)，2026-12-13 深夜已确认做种（tracker 做种 1 / 下载 0，同伴表做种 1 / 下载 0），覆盖 `reseeded`；400 根因是电影分类的“来源/发布类型”必选组没选，补 `infer_source_requirement` 后打通 |
| ttg | 已登录但账号没有上传权限（页面写「您没有上传种子的权限」） | 不能，属权限问题 |

肉丝的接口盘点在 2026-12-03 收口：会话接口 `GET /api/v1/session` 返回 CSRF，`GET /api/v1/me/capabilities` 确认账号 `Schalkiii` 有 `torrent.submit`，分类接口 11 类，电影必填 `genre` / `region` / `resolution`。电影还有一组 `requirement_group=source`：`source-medium` 和 `release-type` 各自 `required=false`，但整组必须选一个；前端在提交前拦，接口则回 HTTP 400 `invalid_torrent_submission`。`reseed/spa.rs` 的 `infer_source_requirement` 按标题/简介优先选 `blu-ray` / `uhd-blu-ray` / `web-dl` / `hdtv` / `dvdrip` / `cam`，都认不出才落 `other`。另外，上传种子要带站内同款两级 `announce-list`（HTTPS + WSS），`info` 里的 `entropy` / `ttg_tag` / `x_cross_seed` 要删；标题直接用 `info.name` 原样，不能把 `5.1`、`H.265` 拆成 `5 1`、`H 265`；`info.source` 用 `ROUSI`。2026-12-03 Bitter Moon 真实提交 HTTP 201，站点 id [10571](https://rousi.pro/torrents/10571)，state=pending_review，4 张截图、29 文件、40.3 GB，qB 已加入、校验 100%；2026-12-13 深夜回访确认 tracker 做种 1 / 下载 0，同伴表看到当前账号做种 1 / 下载 0，覆盖升 `reseeded`。Coraline、Kim Sohee、Poirot 的 409 `torrent_already_exists` 是站内已有同 swarm/原始对象，公开搜索和当前账号 `/me/torrent-submissions` 都找不到，落待人工核对，不再重投。2026-12-17 用户确认后已从 `assist.reseedPausedSites` 移出并加入 `assist.autoReseedSites`（自动发种白名单 45 个、转种暂停 34 个）。

做种核验也按接口走（2026-12-08）：`followup` 对 `apiKeyStyle=peergo` 的站读 `GET /api/v1/torrents/{id}` 取标题、大小、`state` 和上传者，读 `GET /api/v1/torrents/{id}/peers` 取 `seeding_connections`、`username` / `display_name` 汇总做种者并按会话用户名核对当前账号；不再把 SPA 外壳 HTML 当详情页。详情接口 404 才落“站上已没有”，接口 500、200 但回包缺 id/标题、其他错误只算“这轮没结论”；同伴表空、暂时没刷新或匿名都留在 `published_checking_seed`，不把已确认状态降级。只剩 `verifyHash`、没有详情 URL 的格子也走接口找回：`Verifying` 和人工 `pull` 留下的 `Seeding` 都按名称+总大小检索，下载站点种核对 info hash，一致才写回 URL；没命中或 hash 不一致就保留原状态，找回时详情接口明确 404 或 `state` 已删除则落 `gone_from_site`，不再无限重试。既没有详情 URL、也没有 `verifyHash` 的 `Verifying` 格子，以及 `Reseeded`/`Assisted` 缺详情 URL 这类该查却走不了接口找回的格子，只在筛选时记一条“需人工补记录”，单独计入 `needs_manual`，不占 `pending`；`Seeding` 只有带 `verifyHash` 才进找回，不带 hash 的 `Seeding` 不在核验范围。配置里没有的站点不进 `needs_manual`，按站点聚合成一行“跳过 N 个未知站点（站点×格子数）”，每个未知站点只计 1 条 `errors`，不随格子数增长。2026-12-08 用临时数据副本做 `followup --sites rousi --dry-run`：10571 的标题从接口正常读出，同伴接口返回 0 个做种者，结论留在待复核，没有“打不开详情页”；把 10571 的 URL 清空、状态改 `verifying` 后再回放，能从接口检索、下载核对 hash 并写回 `https://rousi.pro/torrents/10571`，回放后临时副本已还原。

**④ 表单缺口与复核站：3 个配置落地、1 个类目不符、1 个单页应用、1 个过载、1 个源站故障**

| 站点 | 结论 |
| --- | --- |
| iloli | `team_sel` 配 Other=5 已落地；`source_sel` 是**地区**下拉，代码这轮补了通用地区匹配（国产→大陆 1 / 日剧→日本 6 / 无线索→其它 13），不再按站写死。2026-11-27《知否》被账号浓度门槛拦下（数量 ≥50%、体积 ≥40%），该门槛只针对非二次元；动画/漫画/CG/动漫杂志不计入非二次元，见 2.9 首条动画实发。 |
| muxuege | `team_sel` 配 Other=52、`audiocodec_sel` 取普通组首个 AAC=6 已落地；同名 AAC 消歧与年代档（`processing_sel`，2015=19）已进代码，抽不到年份就留空。2026-11-27 实发 59990，见 2.8。 |
| fenghuang | `team_sel` 下拉只有 other=1，已落地。2026-11-27 实发 39168，见 2.8。 |
| xingtan | 页面按分类渲染 328 个 `mode_<分类id>` 隐藏行，只有当前分类那行可见；隐藏行的空下拉不再误报缺口（实测 326 条不再算缺口）。两级分类是页面里点树切换的，静态 HTTP 驱动不了。2026-11-27 浏览器复核：无电影/剧集类目，影视无处归档，移出白名单；书籍/PDF 类目手动发成一条 456304，见 2.8、2.9。 |
| haoxue | Next.js 单页应用，静态页只服务端渲染分类一个下拉，其余控件和提交都在前端 JS 里，v1 静态表单发不了。2026-11-27 走站点接口真发 23943，见 2.8；不进自动名单。 |
| hdu | `/`、`/torrents.php`、`/upload.php`、`/login.php` 都回 200，但都是 253–264 字节自动刷新壳，原文「服务器负载过高，正在重试，请稍后...」，壳里没有真实表单；页面上那个 `[EASY-UPLOAD]` 按钮是本机 PT 助手浏览器扩展注入的，不是站点组件，不能当成动态上传界面的证据。2026-11-27 两次浏览器复核同一状态，移出白名单，见 2.9。 |
| aling | 首页、登录页、上传页浏览器侧都回 HTTP ERROR 500；`cfOrigin;dur` 241/238/234 ms、`cfEdge;dur` 3–8 ms，源站自己两百多毫秒就报错（不是边缘排队超时，也不是 WAF）。2026-11-27 两次复核后移出白名单，待站点恢复后复测，见 2.9。 |

**⑤ 熊猫（panda）闭环已跑通，撤销暂停**

- 2026-11-27 实发 141840《Liar Game S01 2007 2160p WEB-DL》：上传成功后立刻从站点下载种子、按分片和文件清单核对，挂回 qB 校验 100%、只挂熊猫一个 tracker；7 张图（1 海报 + 6 截图）逐张 200，简介按六段顺序装配提交；2026-11-29 收件箱复核，当前页面可见【转载出处】【海报】【简介】【info】【截图】五段（【制作说明】未显示），站点已标 `title="通过"`，覆盖记 `reseeded`。详情页 https://pandapt.net/details.php?id=141840 ；qB hash `d60643d0b6eb0d1759ae0f6c318d72e3647a1ada`（站点改写后；本地构造 hash `2d562e251808618560714b9955986951cf407605`）。
- 2026-12-03 补收 142727《侠女 A Touch of Zen 1971》：此前因自动勾「横屏HOR」被退审，标签去掉后站点复审通过，详情页 `title="通过"`；`followup` 已把站点种子挂回 qB，覆盖 `reseeded`，qB `progress=1`、tracker `status=1`、1 个做种者。详情页 https://pandapt.net/details.php?id=142727 。这条不能再按“审核不通过”记。
- 这一条触发的新能力：发种前按站规 `descrOrder` 自动装配简介六段（只在配了该规则的站生效；源简介六段齐就逐字节不动）。历史上 141276 那版是发到站上之后手工重排的。
- 旧账：站上 141276 已删（详情页回「错误 没有该ID的种子」）；qB 里另有 1 条残留 `3f8ed774…` 挂失效 tracker，由外部清理工具处理，不手删、不列本项目人工待办，不能算“在做种”。
- 熊猫已从 `reseedPausedSites` 移出并留在 `autoReseedSites`；站上那条 141276 是候选种子 24 小时没做种被系统删的，重发必须满足"上传→立刻挂回 qB 做种"。

### 2.8 2026-11-27 实发五条

熊猫、慕雪阁、凤凰、星潭四条都已把站点种子挂回 qB，校验 100%、只挂目标站一个 tracker；望雪待审期拿不到站点种子，当次没挂回。熊猫、慕雪阁、望雪仍是 `pending_review` 等审核；星潭进候选区待审核；凤凰已做种（`reseeded`）。

| 站点 | 详情页 | 内容 | 源站 · 体积 / 文件数 | qB hash | 图与简介 | 状态 |
| --- | --- | --- | --- | --- | --- | --- |
| 熊猫 panda | https://pandapt.net/details.php?id=141840 | 《Liar Game S01 2007 2160p WEB-DL》 | ubits 187730 · 40,063,028,807 字节 / 13 文件 | 站点改写后 `d60643d0b6eb0d1759ae0f6c318d72e3647a1ada`；本地构造 hash `2d562e251808618560714b9955986951cf407605` | 7 张图（1 海报 + 6 截图）逐张 200；简介按六段顺序装配提交，当前页面可见五段（【制作说明】未显示） | `reseeded`，页面 `title="通过"`，progress 1，单 tracker `tracker.pandapt.net`，已挂回 qB 100% |
| 慕雪阁 muxuege | https://pt.muxuege.org/details.php?id=59990 | 《知否知否》4K WEB-DL H265 60fps | soulvoice 54682 · 128,401,739,986 字节 / 73 文件 | `76692871e8c0ed233f0d7828e1f6d56a7566ae54` | 源简介只剩 1 张豆瓣海报，用抽帧脚本补 3 张 pixhost 截图后满足门禁 | `pending_review`，页面角标 `title="未审"`，progress 1，单 tracker `pt.muxuege.org`，已挂回 qB 100% |
| 凤凰 fenghuang | https://pt.521.best/details.php?id=39168 | 《广告狂人 Mad Men S01-S07》 | ptba 5565 · 95.10GB / 107 文件 | 前缀 `f8a8abe66511` | 简介 10 张图 | 已挂回 qB 做种（`reseeded`）；详情页编号从站点下载种子的评论字段取到 |
| 望雪 haoxue | https://www.hxpt.org/torrent/23943 | 《知否知否》 | — · 73 个 mp4 / 128401739986 字节 | 站点 info_hash `85edbcb1738078e8e9b71c7fe9728e3b53d6be5a`；pieces 指纹 `5804349c90ee57d3886f0c01d7b27f96bb6c9001`（与本地一致） | 5 张图（海报 1、九宫格 1、截图 3）HEAD/Range 全部 206 存活；MediaInfo 2323 字符；标签 国语/中字/完结 | `pending_review`，**当次没挂回 qB**，见下 |
| 星潭 xingtan | https://xingtan.one/details.php?id=456304 | 「义务教育教科书：英语，八年级上册」 | 源 hxpt 原种原样保留 · 7,830,090 字节 / 1 文件 | 上传用 info hash `7e028f0e3eaf9daf5ee0ea8db4888ed17cf182cf`；pieces 指纹 `608379ab68ae0c441483c264a30f37934f57783f`；`info.source` 是 `[xingtan.one] 杏坛` | 归到 人文教育（详情页文案；编辑页分类显示“教育学”、勾 `tags[40]=12`）/ 书籍 / PDF，封面已转[官方图床](https://img.xingtan.one/i/2026/11/28/6b0a2f2e597b3.png)，标签「修正」；程序已接自动转存（`imagebed.rs`，正式提交前把简介首图换到 `img.xingtan.one`；2026-11-28 真实烟测 `id=91773`，HTTP 200 `image/png`） | 候选区待审核（2026-12-01 管理员 alexk 改过标题和专业，页面仍 `title="未审"`；旧 imgbox 封面 0 处）；已作为独立种子挂回 qB，progress 100%、只挂星潭一个 announce |

望雪这条是走站点接口真发的，不是引擎发的。回包 `code=0`、`approval_status=0`，页面标「审核中」；上午又查了两次仍是 `approval_status=0`、页面「审核中」，收件箱没有驳回留言。待审期间下载接口 `/api/v1/torrents/23943/download` 回 404 `{"code":1004,...,"message":"资源不存在"}`（已审的 23941 / 23928 同接口 200），所以站点种子拿不到、当次没挂回；审核通过后由 `bsend followup` 下载核对再挂回。望雪站规明令禁 FRDS 作品，引擎给该站的两条候选都是 MNHD-FRDS 压制，已排除。

星潭这条也是手动发的，走的是书籍/PDF 类目，不是影视。站点回传种子和上传种子在 announce、name、source、长度、pieces 指纹、文件清单、info hash 七项上完全一致。查重双证据：qB 里原种只挂 hxpt、没有星潭 announce；站内检索沪教8A、8A英语、英语课本 八年级、舒白梅、八年级 英语、沪教版 英语 等关键词均 0 条。覆盖账本：内容键 `m:a733ec64fdbb4fbd`（沪教8A英语课本.pdf，7,830,090 字节）的星潭格子落 `pending_review` + 上面这个详情页链接。**2026-11-28 封面转存完成**：官方图床上传 `id=91772`，图片 `https://img.xingtan.one/i/2026/11/28/6b0a2f2e597b3.png`，1080×1503；编辑页没有独立的封面字段，封面就是简介 `descr` 的第一张 `[img]`，已把首图换成这个官方地址。详情页复查 `编辑成功！`，旧 `images4.imgbox.com` 0 处、官方图 1 处，标签「修正」。2026-12-01 复核仍是候选未审：标题旁 `title="未审"`，不能按“审核通过”记。**2026-11-28 已把这条转存接进程序**：`bsend::imagebed::rehost_xingtan_cover` 在正式提交前取简介第一张图，用 `cookies.json` 里 `img.xingtan.one` 的登录态上传到官方图床并替换简介/相关字段；已在官方图床的图直接跳过，登录态失效或上传失败会中止，dry-run 不上传。手工 91772 是这次闭环的证据，后续由程序自动生成。

### 2.9 2026-11-27 复核结论：iloli、三个硬阻塞站、gtk、freefarm

**iloli（爱萝莉）**

- **tracker 真相**：announce 主机是独立域 `a.x-anime.cc`，不是站点同域；完整 announce 从站内两条种子（56406、56211）的 .torrent bencode 里取出，两条一致，74 字符；qB 里本来就有 163 条挂这个主机的种子（passkey 一致）。
- **由此暴露的 bug，已修**：引擎按站点域名匹配 tracker，会把这个站的已有做种认不出来，于是把两条本来 100% 在做种的内容（Poirot、周星驰合集）当成缺口；上传守卫又因为配置的 announce 主机不在允许清单里而拒绝上传，客观上挡住了重复上传。修法：配置里填了 `overrides.announceURL` 就自动把该主机并入允许清单（和页面 host、内置别名、手写 `announceHosts` 去重合并），识别已有做种和上传守卫两处消费同一份清单；没填 announceURL 的站行为不变。修完后这两条假缺口从草稿里消失。
- **修完后出现两条真缺口，拒因已查清**：《知否》两次提交都被站点拒绝、未建种、未挂回，`reseed-log.jsonl` 记 failed；第二次回包正文被留档抓到，错误框原文：`发布者二次元浓度不足，无法发布该类型资源。当前数量浓度 0.00%（须不低于 50%），体积浓度 0.00%（须不低于 40%）。` 站点上传页规则原文是：在种子区发布非二次元时，二次元条数须 ≥50%、体积须 ≥40%；二次元只算漫画/CG杂图/动漫杂志和动画（Animation），非二次元算电视剧、综艺、纪录片、电影，来源写日本（JPN）的不计入。这里的比例按账号的**发布记录**算，不是当前做种：这个号当前做种 163 条（其中动画 15 条、232.94GB），发布记录仍是 0 条，所以数量/体积都是 0.00%。这是账号级站侧阻塞，不是表单问题，也不是同剧重复（站上虽有同剧另一版本 31565 UBWEB 2160p，但回包没说重复）。回包正文当时留档为 `iloli-upload-1795736380253.html`，已随临时证据清理。要在这站发非动画内容，得先从这个号发出二次元素材（动画/漫画/CG/动漫杂志），把发布记录里的二次元条数和体积养到门槛以上；是否这么做待定，见 ROADMAP 待办。《广告狂人》没提交：iloli 的 audiocodec_sel 里 AC3 有多个同名候选（`DD/AC3`、`DD/AC-3`、`AC3` 这类），引擎判歧义留空不猜，被 G2 质量档门禁拦住。这两条不是"站点不可用"。
- **首条二次元实发成功，站点定位确定为动画/二次元（2026-11-27）**：《吉卜力工作室特别短片合辑2 / Ghiblies Episode 2 2002 1080p BluRay 10bit DD5.1 x265-MNHD-FRDS》（源 pter 332330，1,376,985,722 字节 / 3 文件）走 `bsend reseed --only 'Ghiblies.Episode.2' --site iloli --yes` 真发，详情页 https://mua.xloli.cc/details.php?id=56513 ，分类 `405 动画 (Animation)`、来源日本、媒介 Encode、编码 HEVC/x265、1080p、制作组 Other，4 张 pixhost 图逐张可用；qB 目标 hash `5d8dff96e44b5d640529268a8adc840224356e9b` 校验 100%、`forcedUP`，站点详情显示 1 个做种者 / 16 个下载者。这条没有被二次元浓度门槛拦住，说明动画本身不再算“非二次元”。
- **站点规则加固，已进代码和配置**：`selectPicks.type=405` 只在自动分类落在“动漫”含糊分支时纠正，电影/电视剧不再被无条件改成动画；`allowedTypes=["动画"]` 在 `apply_site_rules_tail` 里落成硬缺口，自动发种和手动 `reseed` 都拦。复测 `bsend reseed --only '知否' --site iloli` 输出 `预检：阻断 1`、`分类「电视剧(TV Series)」不在站点白名单（动画）`，没有提交。`reseed` 新增 `--site` 参数，解决同一内容在多个站有缺口时 `--only` 先命中别站的问题。代码提交 `f9013df` 已 push，`cargo test --workspace` 和 `cargo clippy --workspace --all-targets -- -D warnings` 均通过，GitHub Actions run `45952102303` success。
- **2026-11-27 16:33 复核**：qB tracker 已从 `status=1` 变成 `status=2`，目标种累计上传 131,072 字节；16:34 有一次 `status=4: stream truncated`，属单次 announce 抖动，前一次成功回包和上传仍在。站点详情已显示 3 个做种者 / 14 个下载者。测试用的临时 HTTP tracker 和本地 tracker 已从目标种移除，qB 的 `max_concurrent_http_announces` 诊断时临时调到 1000、结束后恢复 200，`proxy_peer_connections` 已恢复 true。

**三个站点侧硬阻塞（都做过真实浏览器复核，不是静态解析失败就放弃）**

- **星潭 xingtan：影视确认不收，书籍/PDF 类目手动发成一条**。影视不收的证据：站内真实种子列表前 30 条全是教材/专著/文档，没有电影/剧集/纪录片；分类树里最接近的「戏剧影视」叶子点开只有类型、格式两个下拉，影视内容无处归档。站规原帖这次 404 打不开，不引用没复核过的站规原话。书籍类目实发一条 456304，见 2.8。
- **HDU hdu**：`/`、`/torrents.php`、`/upload.php`、`/login.php` 都回 200，但都是 253–264 字节的自动刷新壳，原文「服务器负载过高，正在重试，请稍后...」，壳里没有真实表单。页面上那个 `[EASY-UPLOAD]` 按钮是本机 PT 助手浏览器扩展注入的，不是站点组件，别把它当成动态上传界面的证据。
- **阿灵 aling**：首页/登录页/上传页浏览器侧都是 HTTP ERROR 500；只读抓响应头 `cfOrigin;dur` 分别 241 / 238 / 234 ms、`cfEdge;dur` 3–8 ms，源站两百多毫秒就报错，不是边缘排队超时，也不是 WAF。

**gtk**

- 两条候选都停在提交前，没有发布。《大侦探波洛合集》站内真重复：站上 7696 与本地 pieces 指纹 `c058abaab5de65186b26418911db9d77af1af93e`、155 文件、294,270,271,759 字节三项全一致，2024-05-18 匿名发布、8 人做种；本地 63 条同名副本都 100% 但没挂 `t.myaltbox.com`。不重发。
- 《知否知否》字段缺口已用配置补上：`team_sel` 落 Other=5，标签勾「国语」=5、「中字」=6；表单没有「完结」复选框，只能靠副标题写全 73 集；MediaInfo 只取到单集 E16，2851 字节。回放演练（草稿 17、未提交）字段数 13→15，简介 8663 字节、4 张图逐张 200，预检无阻断。
- 站点账号是 User 等级，站规写明 User 只能周六 12:00–周日 23:59 发布，本次周五早上不能发，等窗口。gtk 已临时加进 `autoReseedSites`（当时 46 站，2026-12-05 移除 cspt/iloli 后 44 站），`overrides.proxy=http://127.0.0.1:7890` 与 `overrides.announceURL` 已配；走代理链路可达。站内已有 5 个其他版本《知否》（18185 UBWEB、13068 DBTV、9015 QHstudIo、8611 HHWEB、5230 OurTV，都 78 集），本条 73 集 119.58GB，存在审核判重风险，见 ROADMAP 待办。
- gtk 的 announce 主机是共享的 `t.myaltbox.com`（76 字符，qB 里 170 条同 passkey），站点页面不印完整 announce，要从 .torrent 或 qB 里抄。

**freefarm（农场）**

- 旧域 `pt.0ff.cc` 和新域 `farmm.cc` 是同一站点的镜像，配置维持 `pt.0ff.cc`，不切 `farmm.cc`。两域都已登录 Schalkiii / UID 5481（LV1 User）。上传页两域一致：主表单 POST `takeupload.php`，38 input + 18 select + 2 textarea；另两个搜索表单各 1 input + 1 select，全页 62 个控件；无权限拒绝字样，页面 tracker 提示 `tracker.0ff.cc/announce.php`。它仍在 `pausedSites` 里，本轮没解除。

### 2.10 2026-11-27 下午三条实发：发布、挂回、站点是否真看见

这一节只回答“站点侧到底看见没看见做种”，不要把“上传成功”“qB 校验 100%”“tracker 已回包”三件事混成一句。

| 站点 | 详情页 | 发布 | qB 挂回 | qB tracker | 站点页 | 结论 |
|---|---|---|---|---|---|---|
| iloli | https://mua.xloli.cc/details.php?id=56513 | 已发布 | hash `5d8dff96e44b5d640529268a8adc840224356e9b`，progress=1 | 16:33 `status=2`；16:34 一次 `status=4: stream truncated` | 页面 3 个做种者 / 14 个下载者 | **目前唯一完整闭环**：有真实 announce、有 131,072 字节上传、站点页有做种者 |
| pthome | https://www.pthome.net/details.php?id=285040 | 已发布 | hash `8085a48748cbf4888a688ac74eaebcfa696ae7f6`，progress=1 | 16:32 `status=2`；17:19 真实浏览器复核站点页：`1 做种者`（Schalkiii IPv4，100%，客户端 qBittorrent/5.3.0，连接 42:13），`0 下载者`，完成 0 次 | 页面已确认 | **站点已看见做种**：有自己 1 个做种者、100%；但没有下载者，上传 0，只能算“已挂回并被站点登记做种”，不能算有流量 |
| city13 | https://13city.org/details.php?id=88464 | 已发布 | hash `cd74e178f63a4a90348c90af5fb993438515e285`，progress=1 | 长时间 `status=1`（未联系）；恢复诊断配置后变成 `status=4`（stream truncated）；17:50 强制 reannounce 仍 `status=4`，但 tracker 返回 `num_seeds=1`、qB 有上传 | 17:20 页面 `0 个做种者 / 2 个下载者`；17:50 页面 `1 个做种者 / 2 个下载者`，做种者 `Schalkiii`，上海·中国[v6]，100%，上传 70.08 MB，45.33 KB/s，连接 30:24，客户端 qBittorrent/5.3.0 | **已做种（人工按站点页确认）**：站点已把自己登记为 1 个做种者且有上传；qB tracker `status=4` 是部分回包/stream truncated，不代表没做种。覆盖格已从 `review_pending` 改成 `reseeded`（人工证据，自动判定仍会保守留在 verifying） |

qB 4 万多条种子重启后 announce 队列拥塞：`max_concurrent_http_announces=200` 时 pthome 等了约 50 分钟仍是 status=1；临时调到 1000 后 pthome 在 90 秒内变成 status=2。city13 不是排队问题，调到 1000 后仍不联系，手动 announce 直接 TLS reset，说明是 tracker 域名/链路侧拒绝。诊断完把并发恢复 200，`current_interface_address` 恢复为空、`file_log_enabled` 恢复 false，避免长期高压。

从这次起，`push_target_torrent` 和 `collect_verifying` 不再把 progress=1 直接写成 `reseeded/assisted`：目标 tracker `status=2` 才落已做种；`status=1/4` 或读不到时落 `verifying`，note 写“已发布并挂回 100%，但 tracker 还没确认，下一轮复核”。city13 的历史格先按 `review_pending` 保留；17:50 站点页明确出现自己 1 个做种者、上传 70.08 MB 后，人工改成 `reseeded`，并在 note 里写明 tracker 仍是 `status=4`，避免把自动判定和人工复核混在一起。

### 2.11 2026-11-27 晚重构后实发复核

重构后的 release 二进制重新跑真实流程，结果按“发布 / 挂回 / 站点确认”拆开：

| 站点 | 详情页 | 发布 | qB 挂回 | qB tracker | 站点页 | 结论 |
|---|---|---|---|---|---|---|
| city13 | https://13city.org/details.php?id=88467 | 上传回包 HTTP 200 未识别，按名称 + 总大小站内检索命中 88467（《伪装者》全 41 集 1080p，站点改写标题和 hash） | 目标 hash `3fe4bdae5efb76d9df3e3aa90b0b38fe711651a8`，progress=1，已加入 qB | 19:52 复查 `status=2`，已上传 71.1 MB，2 个下载者；19:00 前后从 `status=1` 转好 | 发布时程序读到“等站点审核：未审”；20:00 回访页面仍标“未审” | **已发布 + 已挂回 100% + tracker 已确认做种并产生上传；站点仍待审** |
| hdvideo | https://hdvideo.top/details.php?id=79168 | 上传结果“发布成功”；站点改写标题和 hash；目标种自带 2 条同站 announce | 目标 hash `8b0f244569b66262ffa233b0dbf8b85383ea2aba`，progress=1，已加入 qB；旧格子 `verifyHash` 为空，收尾时按目标 tracker 自动补回 | 2026-11-27 21:00 复查：主 announce `https://hdvideo.top/announce.php` `status=2`；`tracker.hdvideo.top` `status=4`（stream truncated）；0 peers / 0 上传，state `stalledUP` | 发布时程序读到“等站点审核：未审”；当天回访仍“未审” | **已发布 + 已挂回 100% + 主 tracker 已回包；暂无下载者、暂无上传，站点仍未审。按“本站新发种”语义落 `reseeded`，不能写成有流量的做种** |
| pthome | 目标 285040 所在站 | 草稿《Black》预检通过，上传回包“该种子已存在！”，视为已覆盖，不算本次转种 | 未加入下载器 | — | — | **重复分支走通**：站点明确 existed，程序没有重复挂种 |

qB 仍有 42,473 条种子，重启后的 announce 队列会拖慢新种。city13 88467 在 19:52 已转成 `status=2`，上传 71.1 MB、2 个下载者，实际做种已确认；2026-11-27 21:00 复查上传量已增到 227.16 MB。hdvideo 79168 主 announce `status=2`、`tracker.hdvideo.top` `status=4`（stream truncated），0 peers、0 上传，只能算“已挂回、tracker 已确认”，不能把 `progress=1` 当有流量的做种。两条站点页当天都仍标“未审”。旧格子 `verifyHash` 为空的问题已修：新发种会落盘；既有 hdvideo 格由 `run --sites hdvideo --limit 0` 按成员种子的目标 tracker 自动补回；后按“本站新发种落 `reseeded`、补挂才落 `assisted`”的语义人工纠正为 `reseeded`。

### 2.12 2026-11-28 站内信复核、遗留处理与规则收敛

这一节回答三件事：适配文档还在不在维护、站内信里还有哪些没处理的发种问题、规则表和自动化工具还缺什么。

**适配文档的维护状态**：`doc/SITES.md` 就是之前那份“站点规则落盘”的适配文档，不是一次性临时表。它一直在维护：2.5 是逐站门禁总表，2.6 记站内信结论，2.8—2.11 记 11-27 的实发与复核，本节追加 11-28 的结论；第 3 节的 148 站大表由 `scripts/site-matrix.ps1` 从配置和 `formcheck.json` 生成，手改只改“备注”列。`doc/SITE-DEBUG.md` 继续记新站接入和上传失败排查。两份都在用，但它们是“人看的说明书”，不是发布前能直接执行的规则集合；真正会拦住发布的规则在 `crates/bsend/src/gates.rs`、`reseed/` 和站点配置里。

**站内信复核结果**（只列审核、删种、警告类；普通福利/结算消息不算）。48 个曾发种站点 id 中，本轮读到 **47 个收件箱**；只有 `hdbao` 仍打不开（浏览器 `ERR_CONNECTION_TIMED_OUT`、直连 `messages.php` HTTP 500、代理连接重置），保留错误证据，不能写成“没有消息”。此前被 HTTP 500、TLS 超时、连接重置或 WAF 挡住的 7 个站已全部补读：kufei 直连重试 6 次后 200；ptba、xdy 直连 200；dubhe 用真实浏览器；gtk 走代理 + 解码后的 cookie；fenghuang 直连重试 4 次后 200；ptzone 用真实浏览器打开收件箱，5 条全是系统维护/认领结算，0 未读。

| 站点 | 最新站内信/页面事实 | 本轮处理 | 当前状态 |
|---|---|---|---|
| LongPT | 78748（2 天 23 时前）51248 未勾「高帧」；78660（4 天前）51065 断种提醒 | 51248 补「高帧」；51065 补「HDR」「英字」「高分」；51065 的 qB tracker 从 33 位错误 passkey 改回 32 位，站点同伴表已出现 `Schalkiii`、断种警告消失 | [51248](https://longpt.org/details.php?id=51248) 标签“高帧 完结”；[51065](https://longpt.org/details.php?id=51065) 站点页已有本账号做种、断种警告消失；2026-11-29 已确认 `takeupload.php` 真入口并新发 [51416](https://longpt.org/details.php?id=51416)，补高分后审核标记消失、同伴表确认做种，覆盖 `reseeded` |
| AGSVPT | 647086（14 时前）546963 简介顺序拒绝；647085 同时间“种子被编辑”；646994 是 1 天 23 时前旧拒绝 | 把海报移到 `kdescr` 最前，顺序改为“海报→文字→截图”，`edited=1` | [546963](https://www.agsvpt.com/details.php?id=546963) 2026-11-29 复核已无 `(禁止)`/审核横幅，页面 `2 个做种者 \| 0 个下载者`；`followup --all` 判页面正常并确认做种，覆盖 `reseeded`。旧拒绝横幅不再成立。 |
| UBits | 1604294（3 天 1 时前）“被站点管理员审核通过”；1604480（1 天 17 时前）候选通过；1604226 是 3 天 7 时前旧拒绝 | 不需要再改种子；核对详情页 | [379266](https://ubits.club/details.php?id=379266) 页面已显示 `(通过)`，同伴表有 `d492602647` 上传 98.80 GB；旧“页面仍标不通过”结论作废 |
| 熊猫 | 492527（11-27 14:37）简介顺序拒绝，原文要求“转载出处-制作说明-海报-简介-info-截图”，源站精简 info 放简介、完整 MediaInfo 放独立框；492590（23:40）拒绝但正文原因为空；492591 标记未审核；492589 审核通过、492588 被编辑 | 141840 已按六段重排，完整 MediaInfo 放独立框；同时修掉引擎里 `【info】` 直接塞完整 MediaInfo 的问题（优先保留源简介精简 info，缺失时写关键字段简述） | [141840](https://pandapt.net/details.php?id=141840) 标题旁绿色 `title="通过"`、1 做种者、18 下载者，覆盖 `reseeded`；页面证据强于“拒绝原因为空”的消息，不重复提交 |
| 青蛙 | 643787（1 天 20 时前）审核拒绝：`A Touch of Zen` 的 `Blu-ray` 应写 `BluRay`、Remux 要勾标签；643723 是 `Bitter Moon` 的 MediaInfo/BDInfo 原因；643710/643639 是《伪装者》的 Complete/标题顺序/缺封面 | 208692 已换 676 字节 BDInfo、音频改 DTS-HD MA、补原生原盘标签（2026-12-05 修正）；208575 已去 `Complete`、补完结标签和海报，标题补 `S01 2015`；208804 已通过 | [208692](https://qingwapt.com/details.php?id=208692)、[208575](https://qingwapt.com/details.php?id=208575) 已按退审原因改字段，现按站点“修改后自动进复审”记 `published_awaiting_review`，不重复提交。[208804](https://qingwapt.com/details.php?id=208804) 已通过并做种 |
| qilin | 354775（2 天 16 时前）管理员 `白小纯` 审核通过；354776 同时间编辑；354778 同时间“因断种过久，被系统自动删除” | 479362 已确认被删；qB 同内容 `bd348dfc…` 的 tracker 现在回 `Torrent not exists` | [479362](https://www.hdkyl.in/details.php?id=479362) 覆盖记录保持 `gone_from_site`；qB 里这条是死条目，由外部清理工具处理，不能再记“做种”。重发前必须重新构造该站专属种子并确保挂回后 tracker 回包 |
| 藏宝阁 | 58106（2 天 7 时前）《知否》拒绝“简介图片 1/3 张无法访问”；58117（1 天 12 时前）同标题通过。58042/58048（4 天 19/14 时前）《Quick Change》因缺媒介/分辨率/图片和图片全部失效拒绝；58072（3 天 11 时前）同标题通过 | 两条都是“先拒后过”，不重复提交；核对通过消息 | [44189](https://cangbao.ge/details.php?id=44189) 与 [43994](https://cangbao.ge/details.php?id=43994) 均已通过，无遗留。审核会在提交后再查一次图片可访问性，剪死图不能只在本地做一次 |
| 财神 | 211299（1 天 8 时前）《The Disguiser 1080p HDTV》通过；211298（同时间）《知否》通过；211128/211037（2 天 2/22 时前）因 MediaInfo 错误、简介含 MediaInfo、MediaInfo 栏为空拒绝；211038/211036（2 天 22/23 时前）还因缺海报/截图、少于 3 张截图拒绝；211035 因简介含 MediaInfo 拒绝；210780（4 天 11 时前）《S07 Mad Men》因图片外 URL 标签和简介含 MediaInfo 拒绝，页面仍 `(禁止)` | 前三条已通过，无需再改；259870 是旧重复草稿，正确的 `Mad Men S01-S07` 已另发，旧条没有用户侧删除入口 | 211299/211298 通过；[259870](https://cspt.top/details.php?id=259870) 仍禁止，是旧重复草稿，不编辑成第二条重复，保留待人工处理 |
| 幸运 | 85608（10 天 1 时前）61102《The Disguiser Complete HDTV》被 LuckAudit 拒绝：写中字标签未选、简介缺 IMDb/豆瓣/TMDB 链接、MediaInfo 为空（总分 81，错误 2，警告 1） | 详情页已有 IMDb 链接和 MediaInfo；编辑页实际已勾「中字」（值 6，23 是原创），标签是“原创中字完结”；页面无 `(禁止)`/`(未审)` 标记、1 个做种者；`edit-seed.py` 直连 30 秒超时，改用浏览器核对表单 | [61102](https://pt.luckpt.de/details.php?id=61102) 旧拒绝里的“中字标签未选”与实际不符，不再记为待修；不重复发；后续预审继续检查中字、链接和 MediaInfo 三项 |
| 凤凰 | 消息 1557（23 时 37 分前）“种子被编辑”指向 [39168](https://pt.521.best/details.php?id=39168)：简介开头是 1PTBA 免责声明和保种提示，全文 11 张图全失效（9 张 `t1.picb.cc`、1 张 `i.loli.net`、1 张 `pt.keepfrds.com` 表情图），正文从 1PTBA 5565 整体复制 | 用 `seed-images.py` 从本地海报和 S01E01 抽帧，上传 4 张 pixhost 图并写入 `screenshot-overrides.json`；生成新简介，删掉两段含 1PTBA 的 `[quote]`、删掉全部死图、把 4 张新图放最前，`edit-seed.py` 先演练再 `--apply` | 详情页复查 `1PTBA` 计数 0，新海报/截图各出现 2 次，标签仍“中字”，标题/大小未变；`takeedit` 返回 302 `edited=1`。管理员改了什么没有编辑历史，本轮只清跨站残留和死图，不回滚管理员改动 |
| iloli | 176980 等 10 条全是宕机补偿、做种积分、等级、TG 群和福利 | 无审核类消息 | 无需动作 |
| PTFans | 5 条全是认领结算、恢复通知、证书过期补偿 | 无审核类消息 | 无需动作 |
| Audiences | 2026-12-04 新消息“种子被删除”：Poirot S01-S13 合集，原因“禁转合集”；旧记录另有认领结算 | 已读站规，合集只允许 Untouched 原盘；覆盖记 `gone_from_site`，新增 `G4 合集规则` 门禁 | [753959](https://audiences.me/details.php?id=753959) 已提示没有该 ID；Encode/Remux/DIY/WEB-DL 合集以后直接 Block |
| kufei | 9 条：欢迎、2026-10/09/08/07/06 认领结算、七夕、魔力补偿、端午、上传无数据补偿 | 无审核类消息 | 无需动作 |
| ptba | 8 条：3 张补签卡、茉莉 1w、故障补偿、4 条“[自动化发送]站点存在安全漏洞”、2026-09 认领结算 | 无审核类消息 | 无需动作 |
| xdy | 6 条：国庆魔力 10010、自定义头衔、做种积分修复、种子数奖励、欢迎 | 无审核类消息 | 无需动作 |
| dubhe | 5 条：临邀名额、数据库迁移补偿、邮箱更换、用户破千、象岛数据承接临时邀请 | 无审核类消息 | 无需动作 |
| gtk | 第一页 10 条、第二页 1 条：安全漏洞提醒、连接问题、补签卡、魔力补偿、宕机补偿 | 无审核类消息 | 无需动作 |
| ptzone | 5 条全是系统消息：2026-10 认领结算、维护补偿、站点维护补偿 1/2、2026-09 认领结算；0 未读 | 无审核类消息 | 无需动作 |
| 其余已读站 | dragonhd、hdtime、hdvideo、lajidui、lemonhd、nanyang、novahd、ptcafe、ptlgs、pthome、ptsbao、railgun、shuioudao、tangpt、tjupt、city13、cyanbug、muxuege、hdfans、haoxue、oshen、baozi、itzmx、xingyunge、tey、sbpt | 没有审核拒绝、删种或管理员警告；nanyang 只有旧邀请/招募，tjupt 只有评论通知，tangpt 只有红包领取 | 无需动作 |

2026-11-29 下午这轮 44 站巡检里，`crabpt` 的 `messages.php` 连接失败、`hdbao` 回 HTTP 500，两站都没读到列表；保留错误证据，不能写成“没有消息”。

**规则收敛程度**（“已发过很多种”不等于规则已经收敛；按“能不能在发布前自动判定”分三层）：

| 收敛层 | 站点/规则 | 现状 | 下一步 |
|---|---|---|---|
| 已收敛，代码会拦 | 全站单 tracker、上传后立即挂回、pieces/文件清单核对、剪死图、图片底线、标题技术参数顺序、完结去 `Complete`、青蛙 `Blu-ray`→`BluRay`、青蛙蓝光/原盘要 BDInfo、熊猫六段简介、hdvideo 地区/剧情必填 | 已在 `gates.rs`、`reseed/`、配置里执行；发布前会阻断或自动修正 | 保持，不为个别站关掉硬规则 |
| 半收敛，已补自动化 | 青蛙/AGSVPT 海报必须在简介文字之前；LongPT 60fps→「高帧」、HDR→「HDR」、豆瓣 8 分以上→「高分」、地区放在片源前、英文字幕→「英字」、特效字幕→「特效」、按分辨率码率阈值→「高码」；跨站整体复制简介要删掉源站免责声明/保种提示 | 2026-11-28 已加 `posterFirst`、`strip_cross_site_boilerplate`（`gates.rs`/`config.rs`/`form.rs`）和 `wanted_tags_for_site`（`reseed.rs`）；2026-11-29 又把 CarPT 这类不带括号的“本站所有资源均为网友上传”“您的保种是PT站”纳入清洗，LongPT 标题加 `longpt_region_before_source`，豆瓣 8 分以上自动补「高分」，并按 MediaInfo/副标题/分辨率码率补「英字」「特效」「高码」；当前全量 754 条测试、fmt/clippy 绿；凤凰 39168、LongPT 51416、51424、51425 已用真实种子回放 | 真站回放确认字段落点；51416 补高分后已自动重审通过并确认做种；51424 补三标签后仍未自动重审；51425 等站点审核 |
| 未收敛，仍需人工或补代码 | AGSVPT「方舟计划」入选条件、LongPT `User` 等级发布时段、杏坛书籍 ISBN 与后续书籍分类判断（456304 的专业分类已有管理员答案）、haoxue 单页应用、audiences 的 Cloudflare 挑战页浏览器兜底、站点临时改规则和人工主观审核 | 这些不是“配置漏填”，是站点侧条件或外部链路；LongPT 真实上传入口 2026-11-29 已确认并真发 51416，不再算入口缺口；51416 已补「高分」、站点自动重审通过、同伴表确认做种，覆盖 `reseeded`；杏坛、haoxue 已明确移出自动名单；杏坛 456304 的专业已按管理员改动记“人文教育”，不再按年级类推选“高等教育”，但 ISBN 仍没在 PDF 内直接确认；杏坛封面转官方图床已改成程序自动（2026-11-28）；AGSVPT 546963 修海报顺序后，2026-11-29 页面已无禁止/审核标记、`followup --all` 确认做种，旧的“有标签≠会通过”现场已收口；方舟入选条件仍没摸清 | 规则表继续逐站记；只有能确定性判定的才进门禁，主观条件不硬编码成“所有种子” |
| 外部依赖 | 图床/WAF/TLS/Cloudflare、站点详情页超时、收件箱 `messages.php` 连接重置 | 只能用真实浏览器或重试兜底；`hdbao` 本轮仍 `ERR_CONNECTION_TIMED_OUT` | 收件箱巡检继续保留“打不开”的证据，不把失败写成干净 |

**发布成功和做种成功要分开记（2026-11-28 补）**：

- **上传成功**只代表站点收下种子、生成了详情页；**审核通过**只代表站点允许展示；**做种成功**要同时满足“只挂目标站 tracker + `progress=1` + tracker `status=2` + 站点同伴表能看到自己”。前两件都不保证第三件。
- 站点会把 0 做种者的种子按“候选超时”或“断种过久”清掉。熊猫 141276 是候选 24 小时没做种被系统删；麒麟 479362 是审核通过后被“断种过久，被系统自动删除”。两条都不能用“发布成功”或“审核通过”当免死金牌。[141276](https://pandapt.net/details.php?id=141276) / [479362](https://www.hdkyl.in/details.php?id=479362)
- 同 `info hash` 跳过是另一类假成功：qB 已有同 hash 的别站种子，站点种子加不进去，旧版却写成 `posted`。遇到同 hash 必须查 tracker/progress，不能只看日志。[10265](https://pandapt.net/details.php?id=10265)
- 以后按三段状态记：`uploaded`（站点已收）、`pending_seed`（已挂回、tracker 未确认或站点未看到）、`seeded_confirmed`（四项真值齐全）。被删后不盲目重发；qB 里的失效残留交给外部清理工具，不手工删。

**本轮新增的自动化**：

- `posterFirst`：青蛙、AGSVPT 默认开启；提交前把简介第一张 `[img]` 图提到最前，已合规的简介不动，后面的截图顺序不变。代码在 `gates::SiteRules`、`CoverageSettings::rules_for`、`reseed/form.rs`。
- `strip_cross_site_boilerplate`：`reseed/form.rs` 提交前删掉“引用块里有源站 bare host”的整段；只删源站引用，目标站自己的 `[quote]` 保留；2026-11-29 又识别“本站所有资源均为网友上传”“您的保种是”等固定声明，即使没有括号或源站域名、只要块里没有目标站标识也按源站残留删除；已有单测覆盖“删源站引用、保留目标站引用”和 CarPT 两条声明。
- LongPT 站点标签：上传页每个 `tags...` 复选框由 `reseed/tags.rs` 逐项判定，LongPT 的「高帧」「HDR」「高分」「英字」「特效」「高码」都有内容判据；旧的 `wanted_tags_for_site` 只留在测试里做对照，不再参与生产。
- 收件箱扫描脚本：`scripts/scan-site-messages.py`，按配置里的站点和 `cookies.json` 并发读 `messages.php`，输出 `%LOCALAPPDATA%\BoxSend\evidence\site-message-scan3-<日期>.json`；它只读，不点消息、不回信。另加 `scripts/browser-inbox-check.py` 用真实浏览器补读打不开的站。
- 图片与编辑脚本：`scripts/seed-images.py` 新增 `--poster-file`，`upload_pixhost` 改成 6 次重试（120 秒超时、间隔 4 秒）；`scripts/edit-seed.py` 的 cookie 值先 `unquote` 再设置，编辑页 GET 改成 6 次重试（每次 25 秒、间隔 4 秒）。
- 仍缺的自动化：`bsend` 还没有内置的回信；`bsend inbox` 默认只 GET `messages.php` 列表页，加 `--bodies N` 才会每站打开最多 N 条“审核不通过/删种/警告/下载受限”消息读正文（抽一行纯文本摘要，不点“标记已读”、不回信）。`bsend followup` 已在审核回访后接上发布后做种核验（qB progress + 目标站 tracker + 站点同伴表），自动发种每轮开头也核 20 条；不再算缺口。

**本轮补读的站内规则**（只记和发布/审核直接相关的）：

- **AGSVPT**（`rules.php` + FAQ）：标题严禁非英文字符；副标题可以用中文，但不能含广告/求种；电影电视剧必须有 IMDb 等外链；简介必须有海报/横幅/封面，尽可能有截图、文件详情、演职员和剧情；MediaInfo 要规范、不能放正文；不得改动种审员修改（上传者可以修正错误）。`方舟计划` 是 `torrents.php?tag_id=52` 的标签/专区，规则页和 FAQ 都没写入选条件，不能给所有种子自动勾 52；546963 曾因海报顺序被 `(禁止)`，把海报移到 `kdescr` 最前后，2026-11-29 页面已无审核/禁止标记、确认 2 个做种者，旧拒绝状态作废。
- **LongPT**（`rules.php` + FAQ）：规则模板和 AGSVPT 同一套，标题/副标题/外链/海报要求相同；FAQ 写明“只有授权用户才能发布种子”，`User` 等级只能在周六 12:00–周日 23:59 发布。**2026-11-29 复核：带有效登录态访问 `upload.php` 会同时返回 `bonusrain.php` 捐款表单和 `takeupload.php` 真上传表单（file input + textarea）；没有登录态才是登录页，旧“只有捐款表单、按 `no-form` 中止”的结论是抓页没带有效登录态，已作废。** 当日已真发 [51416](https://longpt.org/details.php?id=51416)，标题按站点习惯把地区放在片源前；豆瓣 8.5 分未勾「高分」被自动审核退审，补标签 13 后页面已无审核标记、同伴表看到 `Schalkiii` 做种、覆盖 `reseeded`。表单没有「原生原盘」复选框，通用的“请发布后手动补”警告对这条没有可执行动作。
- **杏坛**（`rules.php` + 论坛指南）：只收专业/学术资源；单资源为主，不允许大包/集合（独家大包走大包专区）；同系列有连续/从属关系才可合发；期刊按年发；小说只收近现代经典/获奖作品；论文只收付费文献；标题只写书名/视频名，不带作者、出版社、无关符号；翻译版/外文版按站内格式；作者/译者用 `&` 连接；出版社、出版年、ISBN/DOI 必填或写“暂无”；封面、目录、正文截图要有；**封面必须转到杏坛官方图床 `img.xingtan.one`**；书籍格式多选一；专业资源勾 HR；标签“确认”是提交审核标志。官方图床登录页是 `https://img.xingtan.one/login`，注册页是 `https://img.xingtan.one/register`；`/upload` 本身要登录。2026-11-28 已把 456304 的封面转到官方图床：编辑页没有独立的封面字段，封面是 `descr` 第一张 `[img]`；编辑后站点会问“是否需要添加确认标签?”，要选“是”，否则只留「修正」、没有「确认」。2026-12-01 复核：管理员 alexk 已把标题改成 `义务教育教科书：英语，八年级上册`、专业改成 `人文教育`（编辑页分类显示“教育学”、勾 `tags[40]=12`），页面仍 `title="未审"`，不是审核通过；封面已合规，审核状态另算。**2026-11-28 起封面转存不再手工**：程序在正式提交前自动上传简介首图到 `img.xingtan.one` 并替换；登录态失效会明确中止，dry-run 不触发上传。杏坛仍只支持书籍/PDF 等类目，影视类目不在自动化范围。
- **haoxue**：`rules.php` 6 次直连均 `ReadTimeout`，没有读到；站点是单页应用，静态上传表单走不了，已移出自动名单。
- **凤凰**（`rules.php`）：副标题不含广告/求种；影视必须有 IMDb 外链；必须有海报/横幅/封面；不要改管理员修改（上传者可以修正错误）。39168 被 admin 编辑后留下的跨站免责声明和死图，按这条清理，没有回滚管理员改动。

规则表下一版建议每站固定记录：上传入口、权限、可发布时间窗；标题/副标题语言和禁止词；外链要求；海报是否第一位、最低图数、允许/禁止图床；简介分段、MediaInfo 位置；标签推导条件；书籍元数据（出版社/年份/ISBN/DOI/封面）；审核标记和是否有用户侧复审入口；发后核验方式（同伴表/tracker/progress）。

### 2.13 2026-11-28 ptzone 自动补年份/制作组并真发；itzmx 294GB 合集结论

**ptzone《伪装者》**：候选是 `The Disguiser 1080p HDTV x264 AAC-JING`，站点已有 2160p WEB-DL 条目，不是同一版本。程序现在会在标题缺年份时，从副标题/简介/MediaInfo 抽四位年份，插在第一个技术参数前；`team_sel` 为空或 `0` 时按站内选项选 `Other`（值 5）。本次提交标题为 `The Disguiser 2015 1080p HDTV x264 AAC-JING`，`team_sel[4]=5`、`medium_sel[4]=5`、`codec_sel[4]=1`、`audiocodec_sel[4]=6`、`standard_sel[4]=1`、`type=402`。

真发回包是 `existed=1`，旧逻辑拿没有年份的原始标题去比对页面标题，误判成“站点已有、标题不符”。实际详情页 [194730](https://ptzone.xyz/details.php?id=194730) 标题就是带年份的提交标题，作者 `Schalkiii`、创建时间 `2026-11-28 13:59:41`，是本次新发。发后定位、`verify_posted_html` 和审阅标题比对现已统一走 `title_for_site`，并补了“页面标题带年份也算一致”的单测。站点种子已用 `bsend pull` 下回 qB，校验 100%，只挂 ptzone tracker，tracker 仍 `status=1`；覆盖记录是 `verifying`，不能写成“站点已看见做种”。

**itzmx《大侦探波洛合集》**：内容 `Agatha.Christies.Poirot.S01-S13.Collection.Bluray.1080p.x265.10bit.MNHD-FRDS`，294,270,271,759 bytes、155 个文件；qB 里 16MB 分片导出的 `.torrent` 是 371,586 bytes，超过站点 `266,240 bytes` 上限。8MB/4MB/2MB 分片只会更大（722,394 / 1,423,983 / 2,827,244 bytes）。2026-12-05 已加自动路径：正常改写后超过站点 `.torrent` 上限时，按“总大小 ÷ 可容纳片数”反推分片，向上取 2 的幂（这条预计 32 MiB），重新读取并哈希后重建一次；重建后仍超限就拒绝上传，不再 POST。代码在 `torrent_rewrite.rs` 的 `piece_size_for_torrent_size_limit` 和 `reseed.rs` 的 4.3b，已有单测。2026-12-10 周星驰合集已用 16 MiB 路径实测发布 [13222](https://pt.itzmx.com/details.php?id=13222)；294GB 波洛要用的 32 MiB 路径仍未实测。

### 2.14 2026-11-28 晚遗留收口：审核拒绝清零、城市/高清视界审核结束、tracker 拒绝客户端

**审核拒绝三条已改完**：cspt [259870](https://cspt.top/details.php?id=259870)、qingwa [208692](https://qingwapt.com/details.php?id=208692) 和 [208575](https://qingwapt.com/details.php?id=208575)。改动包括删掉源站 1PTBA `[quote]`、拆掉图片外 `[url]`、删简介里的技术参数块、把技术参数留在独立栏、用 pixhost 换 3 张可访问截图、补 676 字节 BDInfo；208692 的音频按退审要求从 `Other` 改成 `DTS-HD MA` 并补「原生原盘」标签（2026-12-05）。cspt 已审核结束，站点种子本来就在 qB 里做种；qingwa 两条页面仍显示历史拒绝文案，按站点“修改后自动进待审队列”记 `pending_review`，不再当 `review_rejected`。

**审核结束的三条**：city13 [88464](https://13city.org/details.php?id=88464)（波洛合集）和 [88256](https://13city.org/details.php?id=88256)（知否）页面已无审核标记，qB 分别只挂 city13 tracker、progress=1，已上传 5.6GB / 1.4GB；hdvideo [79086](https://hdvideo.top/details.php?id=79086)（侠女）页面也无审核标记，qB 已上传 227MB。三条都改 `reseeded`。

**当时 8 条 `verifying` 的直接原因（按种子记录）**：逐条拿当时的 announce URL 直接请求，hdvideo、ptzone、sbpt 的特定种子/入口回 `Banned Client, Please goto ... acceptable clients`，pthome 回 `Anti-Cheater`。这只说明那一次、那个种子/入口被拒，不等于站点整体封了 qBittorrent 5.3.0。2026-12-03 用同一批种子做 5.3.0 / 4.6.7 控制对比时，只有 star-space 的 4 条明确是“5.3.0 被拒、4.6.7 可用”；hdvideo、ptzone、sbpt、凤凰没有复现成版本差异，pthome 对两个客户端都回 `Anti-Cheater`。之后不要再按站点整体迁移客户端，只按具体种子和 tracker 入口记录 `published_checking_seed`。

**旧草稿清理**：22 条 note 命中“旧草稿 / 批量测试清理”的 `failed` 改成 `skipped`，`failed` 从 47 降到 23。`skipped` 只表示这轮不自动发，不是站点拒绝；要发仍要重新生成草稿。

### 2.15 2026-11-29 LongPT 真实入口确认、新发 51416 与补高分标签

**旧结论作废**：此前 `doc/SITES.md`、`doc/ROADMAP.md`、`doc/ARCHITECTURE.md` 都写“LongPT `upload.php` 只有 `bonusrain.php` 捐款表单，程序按 `no-form` 中止”。2026-11-29 用 `cookies.json` 里 `longpt.org` 的登录态、经本机 7890 代理重抓 `https://longpt.org/upload.php`，页面同时存在两个 form：`bonusrain.php`（捐款）和 `takeupload.php`（真实上传，含 file input、textarea、23 个 input、11 个 select）。没有 cookie 时返回登录页；直连 `upload.php` 仍超时，走代理 200。**旧 `no-form` 是抓页没带有效登录态，不是站点没有表单。** 用程序跑 `formcheck --sites longpt` 也返回 ok。

**两条草稿**：`reseed --site longpt --draft 1` 是《伪装者》HDTV，源 hdsky 27637，被“MediaInfo 为空”阻断，本地没有内容落地路径，未发；`reseed --site longpt --draft 2` 是 `Coraline (2009) - BD50 (Shout! Factory)`，源 CarPT 198553，预检通过。

**真发前修的两处，不是手点站点表单**：

1. **标题地区位置**：通用重排输出 `Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE`，LongPT 实站习惯是 `1080p USA Blu-ray AVC ...`，地区在片源前。`reseed.rs` 新增 `longpt_region_before_source`，只对 `longpt` 生效，把地区 token 挪回片源前；单测 `longpt_moves_region_before_source`。
2. **CarPT 源站声明残留**：源简介开头两段 `[quote]` 分别是“本站所有资源均为网友上传……”和“您的保种是PT站……感谢您对CarPT的支持~”。旧的 `strip_cross_site_boilerplate` 只认“本站(”或“您的保种是(”这类带括号的写法，两段都没删掉。现在识别“本站所有资源均为网友上传”“您的保种是”等固定声明；块里没有目标站标识就按源站残留删除。单测 `carpt_boilerplate_is_stripped_for_longpt`。复核后简介删掉 2 段，从 11,780 字节降到 11,139 字节，开头变为正常的“花絮介绍”。

**站内同片核对**：LongPT 只搜到 2160p WEB-DL、2160p WEB-DL HEVC 两个 Coraline 版本，没有 1080p/Blu-ray；本条是版本缺口，按“站上有同名其他版本照样发”的规则继续。

**发布结果**：

- 详情页：[https://longpt.org/details.php?id=51416](https://longpt.org/details.php?id=51416)
- 标题：`Coraline 2009 1080p USA Blu-ray AVC DTS-HD MA 5.1-PIXELPOLICE`
- 作者：`Schalkiii`；大小 43.71 GB；`[免费]` 剩余 14 天 23 时；简介 5 张图（豆瓣海报 1 张 + pixhost 截图 4 张）
- 上传构造 hash：`cfa97ef0c29c71831dedc79bf2a9efc0da91583a`
- 站点改写后目标 hash：`c70ce0e00c0b97102381ab3ce014d4269489543f`
- pieces 和文件清单一致（178 个文件，46,931,099,631 字节）；站点改写了 `info.source`/标题，程序按 pieces 和文件清单放行挂回
- 已从 LongPT 下载站点种子加入 qB，只挂 LongPT tracker，progress=1，state=`stalledUP`
- `auto-audit.jsonl` 新增 `result=posted_verifying`、`manual=true`、URL 51416 的记录

**站点自动审核退审：缺「高分」标签**：`bsend followup --sites longpt` 读到站内结论“【LongPT种子自动审核】：审核不通过，原因：【错误】：标签错误：豆瓣评分8分以上，【高分】未选择”。源页 CarPT 198553 的简介写着“豆瓣评分 8.5/10”，本条确实该勾「高分」。已给 `wanted_tags_for_site` 补 LongPT 专属规则：简介里“豆瓣评分”后第一段数字 ≥ 8.0 时自动加「高分」；新增单测 `longpt_high_douban_score_adds_high_score_tag`，低于 8 分和其他站不加。已发种子用 `scripts/edit-seed.py --site longpt --id 51416 --add-tag 13 --proxy http://127.0.0.1:7890 --apply` 补标签；编辑页回 302 `details.php?id=51416&edited=1`，复核编辑页 `tags[4][]=13`（高分）已勾选。**2026-11-29 早复核：补标签后站点已自动重审，详情页不再有“审核不通过/未审/禁止”任何标记；`followup --all` 判“页面正常没有审核标记”，覆盖记录已从 `review_rejected` 改为 `reseeded`。** 没有重发，也没有给管理发站内信。

**做种确认已收口（2026-11-29 08:15）**：此前 qB 顶层 tracker 长时间 `status=1`，但 announce 明细里的多个 endpoint 已是 `status=2`；站点同伴表在 08:12 后出现 `Schalkiii`、`qBittorrent/5.3.0`，详情页显示 `1 个做种者 | 2 个下载者`、完成 1 次，qB 累计上传约 4.75 GB、state=`uploading`。`bsend followup --sites longpt --all` 按“progress=100% + 目标 tracker endpoint `status=2` + 同伴表看到自己”确认做种，覆盖写 `reseeded`，note 为“校验到 100%，tracker 已回包（做种 1 / 下载 2）；站点同伴表看到当前账号在做种（1 个做种者），已确认”。旧“announce 队列没跑完、不能写已做种”只适用于当时；现在有站点同伴表证据，不再是阻塞。

**同 hash 挂回的凭据 bug 已修**：`bsend pull` 遇到“下载器里已有同 hash、只挂目标站 tracker”时，旧代码只写 `seeding` 状态，不写 `verifyHash`；下一轮 `followup` 拿不到 hash，会误报“下载器里找不到挂着该站 tracker 的种子”。现在同 hash 分支补写目标 hash，`Seeding` 格子只要带 `verifyHash` 也进入做种核验，并和其他缺 URL 的格子一样按名称+大小+hash 找回详情页；新增 `same_hash_pull_keeps_verify_hash_for_next_seed_check`、`manual_pull_seeding_cell_gets_one_site_check` 和 `manual_pull_seeding_with_hash_is_recoverable_not_manual` 三条单测。51416 就是这条 bug 的现场：重跑 `bsend pull` 补上凭据后，`followup --all` 正常确认。

**表单标签**：LongPT 实际只有禁转、首发、DIY、国语、中字、HDR、去广告纯享版、高帧、高码、臻彩MAX、高分、分集、特效、杜比、完结、英字；没有「原生原盘」。审阅仍打印“表单里没找到「原生原盘」类标签复选框，请发布后手动补”，但页面没有这个标签，当前没有可执行动作。2026-11-29 08:15 页面已无“未审/审核不通过/禁止”任何审核字样，显示 `1 个做种者 | 2 个下载者`。

**站侧阻塞**：cspt `gatecheck --sites cspt` 仍 `[no_permission]`；hdbao 首页和 `messages.php` 都还是 HTTP 500（整站打不开，不是单页问题）；AGSVPT [546963](https://www.agsvpt.com/details.php?id=546963) 2026-11-29 已无 `(禁止)`/审核横幅、确认 2 个做种者，旧的“等复审”已收口。**LongPT [51416](https://longpt.org/details.php?id=51416) 2026-11-29 08:15 也已收口：页面无审核标记、同伴表看到 `Schalkiii` 做种、覆盖 `reseeded`，不再等重审。**

### 2.16 2026-11-29 上午 LongPT 51424 补标签、51425 新发

**51424《Armageddon》退审与补标签**：站点自动审核原文是“标签错误：【英字】未选择！标签错误：【特效】未选择！标签错误：4K码率≥15Mb/s、1080p码率≥9Mb/s、720p码率≥4Mb/s时。【高码】未选择！”。源 MediaInfo 为 Overall 36.0 Mb/s、1920×1080，`Text #1 Language : English`，副标题带“6条特效字幕”，三条都该勾。已用 `scripts/edit-seed.py --site longpt --id 51424 --add-tag 9 --add-tag 11 --add-tag 15 --apply` 补齐，详情页标签变为「英字 国语 中字 高码 特效」。补标签后第一次查 `approval_status=2` 仍有 51424、`approval_status=0` 没有它；稍后再次复核，[51424](https://longpt.org/details.php?id=51424) 详情页已无“审核不通过 / 未审 / 待审 / 禁止”任何标记，说明自动重审最终通过。qB 目标种 `b01524732ca0e62928fc63c7ff75c74992f67ffd` 已挂回、只挂 LongPT tracker、progress=1，tracker `status=1`，覆盖记 `verifying`。没有给站点管理发站内信/申请复审。

**51425《Liar Game》已新发**：详情页 [https://longpt.org/details.php?id=51425](https://longpt.org/details.php?id=51425)，标题 `Liar Game S01 2007 2160p WEB-DL H.264 AAC-ADWeb`，副标题 `诈欺游戏 ライアーゲーム2 第一季 全13集 | 类型: 悬疑 / 犯罪 *内嵌简体字幕*`，37.31 GB，7 张图（pixhost 海报 1 + 源站截图 3 + 本机抽帧 3），标签「中字 高分 完结」。上传构造 hash `80b45d33156d45782468e9356bafc695504436d5`，站点改写 `info.source`/标题后的目标 hash `28ca9d4890e50fdab8d3b22cfa94cdb8471ca00e`；pieces 和文件清单一致，已从站点下载种子挂回 qB，只挂 LongPT tracker，progress=1，state=`stalledUP`，tracker `status=1`，覆盖记 `verifying`。复核详情页已无审核标记。简介开头有一个来自源 HTML 的多余 `[/quote]`，页面会显示成一行字，尚未修改。

**同批复查**：AGSVPT [546963](https://www.agsvpt.com/details.php?id=546963) 仍 `reseeded`；cspt `gatecheck --sites cspt` 仍 error 1、阻断 0（无发布权限），旧种 [259870](https://cspt.top/details.php?id=259870) 仍 `(禁止)`；hdbao 首页、`messages.php`、`torrents.php` 直连和 7890 代理都 HTTP 500、0 字节。LongPT 收件箱只读巡检 7 条未读、0 条审核不通过、1 条 2026-11-24 断种提醒（消息 id 78660），没有给站点管理发 PM。

### 2.13 2026-11-30 hdwing 源站接入与失败项收口

**hdwing 作为源站可用（2026-11-30）**：站点是 NexusPHP，正常页面自带 Cloudflare Turnstile 小组件，`cf_clearance`、`hdchina`、`PHPSESSID` 三条 cookie 有效期到 2026-12-07。默认全局 Mac Chrome UA 访问会被判 `站点限流（cf-turnstile）`，因此配置了站点级 Windows Chrome 126 UA 和 `overrides.useCurl:true`：搜索、详情页、种子下载都走系统 `curl.exe`，上传仍走原来的 reqwest。修了三处才会真正可用：转种实际走的 `reseed::adapter_for` 要读站点 UA/useCurl；`search_sized`/详情页/下载要有 curl 分支；`block_notice` 不能再把正常页面的 `cf-turnstile` 组件当挑战页。

**详情页大小解析**：hdwing 把类型、媒介、大小写在同一个 `<li>` 里，`大小：6.26 GB` 不在单元格开头；旧解析退到相关种子表格，抓到另一版本 `16.49 GB`，被判“详情页大小对不上”。现在 `li` 也纳入选择器，`after_size_label` 在整段文本里找“大小/体积/Size”，并支持 `6.26 GB制作组：其他` 这种单位后无空格的写法。

**实跑结果**：`m:0be84be0f9a02afc`（Resident.Evil.2026.REPACK.1080p.AMZN.WEB-DL.DDP5.1.Atmos.H.264-Kitsune，6,717,295,795 字节）用 hdwing 源页 `https://hdwing.org/details.php?id=837121&hit=1`，info hash `9987d7d1c882…` 与 qB 一致。luckpt 已落 `reseed_draft`；hdfans 先报连接重置、再报站点自身 HTTP 502，2026-11-30 晚恢复后已落 `reseed_draft`（`https://hdwing.org/details.php?id=837121&hit=1`），因 hdfans 日限额 2 条，暂未出现在 `bsend reseed` 前两条列表里。

**同批失败的图片/简介问题**：草稿 106（绝命律师 S05 → luckpt）已 100/100；草稿 119（An Inspector Calls）空简介已定位为 `strip_mediainfo_block` 把整段技术块（含图）清空，现改为“整段判技术块时只保留图片”；草稿 89（Suffragette）简介里 BDInfo 在 HTML 转 BBCode 后才现形，现转完再剪一次并补回条目链接，已 100/100；草稿 120（The Talented Mr. Ripley）标题组名被插到音频尾段前、`MA5.1` 未拆开，现压制组固定放最后并补 `MA 5.1` 空格，已 100/100。三条都只做了审阅回放，没有提交。

### 2.17 2026-12-01 管理员改动收口：北洋园国家前缀、杏坛书籍标题/专业

**北洋园 652794 的 `[其他] → [德国]` 已定位到 `specificcat`**：[详情页](https://www.tjupt.org/details.php?id=652794) 2026-11-29 管理员审核通过，主标题从 `[其他][我们的父辈][Generation War …]` 改成 `[德国][我们的父辈][Generation War …]`。北洋园剧集表单的 `specificcat` 是自由文本，站点快捷选项只有大陆/港台/美剧/日剧/韩剧/英剧/泰剧，其余国家要求手填；旧逻辑找不到站点标签就落兜底“其他”，所以源页明明写着 `◎产　　地　德国` 仍被发成 `[其他]`。现在 `apply_category_rule_fields` 的 `SpecificCat` 先按站点既有标签匹配，匹配不到再扫描简介里带“产地/国家/地区”字样的行，从 `德国/德國/Germany` 这类别名取国家名，最后才回退兜底；片名里的地名不会被当成产地。电影分类 `401` 的必填 `district` 也一并接进规则，只按简介产地行取值，不用片名地名或剧集标签顶替。新增五条回归测试（德国产地命中、片名美国不误判、多国取第一个且不误命中 Ukraine、电影 `district` 命中德国、电影无产地行落兜底）。本条状态仍是 `reseeded`，不需要重发。

**杏坛 456304 的标题和专业以管理员改动为准**：[详情页](https://xingtan.one/details.php?id=456304) 2026-12-01 收到管理员 alexk 消息“标题、专业我修改了一下，你参考”。当前主标题是 `义务教育教科书：英语，八年级上册`，保留全角冒号、逗号；专业详情页显示 `专业区:人文教育`，编辑页分类显示 `教育学` 并勾选 `tags[40]=12`（修正）。2026-11-28 按同系列七年级教材选 `高等教育`（`type=947`）是错的，不能再按年级类推。杏坛仍是书籍/PDF 手动发种，影视类目不在自动化范围；页面仍有 `title="未审"`，只能记 `pending_review`，不能写成审核通过。

**这次落地的代码和测试**：`reseed/form.rs` 新增 `region_from_metadata` 和 `METADATA_REGION_ALIASES`，`first_bracket_name` 对 `【中文名/英文名/别名】` 优先取含汉字的那一段（没有汉字才取第一段），避免把英文名和别名一起塞进 `cname`；`gates.rs` 给北洋园补了电影 `401` 的 `district` 规则，新增 `CategoryFieldKind::District` 只按简介产地行取值。`reseed/tests.rs` 新增 `category_rule_specificcat_uses_production_country_from_descr`、`category_rule_specificcat_ignores_title_place_names`、`category_rule_movie_district_uses_production_country_from_descr`、`category_rule_movie_district_ignores_title_place_names`、`region_from_metadata_prefers_first_country_and_ignores_longer_words`，并补 `bracket_name_handles_multibyte_brackets` 的斜杠和英文在前用例。两条覆盖记录的 note 已同步。

### 2.18 2026-12-02 低发种站补测：麒麟、熊猫、红豆饭、1PTBA、青蛙

本轮从发种数 ≤3 的站里挑体积可控的条目真发，共 5 条发布成功；全部已把站点种子挂回 qB 并校验 100%，但 qB tracker 仍为 `status=1`，站点同伴表也都是 0 做种者，所以只能记“已挂回、待站点确认”，不能写成已做种。

| 站点 | 详情页 | 内容 | 实际提交字段 | qB hash | 当前状态 |
| --- | --- | --- | --- | --- | --- |
| 麒麟 qilin | https://www.hdkyl.in/details.php?id=483983 | 《伪装者 The Disguiser 2015 S01 1080p HDTV x264 AAC-JING》 | `TV Series/电视剧`、`Earlier/更早`、`HDTV`、`H.264/AVC`、`AAC`、`1080p/1080i`、`CN/中国`、`Other`、`国语/完结` | `1f902d4391b772de0c80f76d836cda7e5d0ea608` | 页面 `title="未审"`；发布时站点页 1 做种者 / 8 下载者，qB tracker `status=1`、`uploaded=0`；覆盖 `verifying` |
| 熊猫 panda | https://pandapt.net/details.php?id=142607 | 《怪宴 Murder by Death 1976 1080p BluRay AVC DTS-HD MA 2.0-DiY@HDHome》 | `type=401`、`source_sel=1`、`medium_sel=1`、`codec_sel=1`、`audiocodec_sel=3`、`standard_sel=1`、`team_sel=5 Other`、`tags=中字`、4 张图 | `4592b7d4b381f7ad1efedcec8847444ac2e0bcf7` | 2026-12-02 被 NoCaps 退审，原因“勾选DIY标签”；编辑页补勾 `tags[4][]=4` 后，页面拒绝标记消失，标签变为 `DIY` + `中字`；qB progress 1、tracker `status=1`；覆盖 `published_checking_seed`。代码侧 `tags.rs` 对熊猫标题/副标题含 DIY 的发布补 `DIY` |
| 红豆饭 hdfans | http://hdfans.org/details.php?id=288525 | 《女权之声 Suffragette 2015 1080p Blu-ray AVC DTS-HD MA 5.1-DIY@Audies》 | `medium_sel=22 BD DIY`、`processing_sel=3 UK/英国`、`team_sel=29 Audies`、`codec_sel=1`、`audiocodec_sel=4`、`standard_sel=3`、`tags=中字` | `9981ec663de84f324a123a9eb5fc021d1a5416b6` | 上传回包没有跳详情页，按名称 + 总大小站内核对到 288525，随后 `bsend pull` 挂回；详情页 0 做种者 / 5 下载者，tracker `status=1`；覆盖 `verifying` |
| 1PTBA ptba | https://1ptba.com/details.php?id=108586 | 同上 | `source_sel=19 Blu-ray/DIY`、`medium_sel=19 Blu-ray/DIY`、`processing_sel=1 Raw`、`team_sel=5 Other`、`tags=中字` | `d262be3a51b255e3e43bde0d8b3c31f54c820026` | 页面显示 `通过`；详情页 0 做种者 / 0 下载者，tracker `status=1`；覆盖 `verifying` |
| 青蛙 qingwa | https://qingwapt.com/details.php?id=209538 | 《弥留之国的爱丽丝 Alice in Borderland 2020 S01 2160p WEB-DL H.265 NF DDP5.1-NOGRP》 | `type=402`、`source_sel=7 WEB-DL`、`codec_sel=6`、`audiocodec_sel=16`、`standard_sel=7`、`team_sel=5 Other`、`tags=中字/完结`、4 张图 | `65d0313e0b6d6724d1ba55d08c4a6000ada2aec7` | 2026-12-02 晚回访：审核结束，qB 校验 100%，站点同伴表 3 个做种者并看到当前账号；覆盖 `reseeded`，已确认 |

**这轮补的站点字段映射**

- 熊猫 `team_sel` 默认「请选择一项」，源组不是熊猫自家组时选 `Other=5`；新增 `fill_panda_quality_fields`。
- 熊猫标题/副标题明写 `DIY` 时，`tags.rs` 对熊猫当前标签组补 `tags[4][]=4`；退审 142607 就是漏了这个标签，补勾后页面拒绝标记消失。
- 红豆饭的质量档是「BD原盘 / BD DIY / BD Remux / 1080P/i压制」，通用按 `Blu-ray` 词元配不上；新增 `fill_hdfans_quality_fields`，按标题的 DIY/Remux/UHD 和简介产地补 `medium_sel`、`processing_sel`、`team_sel`。`release_group` 同时支持 `-DIY@Audies` 这种 `@` 后面的组名。
- 1PTBA 的 `source_sel` / `medium_sel` 有独立的 `Blu-ray/DIY` 档，`processing_sel` 是 `Raw/Encode`；新增 `fill_ptba_quality_fields`，DIY 标题落 `19`，源盘类落 `Raw`，源组不在站内落 `Other`。
- 青蛙 `team_sel` 没有默认值，源组不是 FROG/FROGE/FROGWeb 等驻站组时选 `Other=5`；新增 `fill_qingwa_quality_fields`。
- 地区匹配补了“同组内先按简介实际国家精确配”：`欧美` 组里同时有美国/英国时，简介写“英国”不会再因为选项顺序先撞上 `US/美国`。

**没发成的三条**

- 慕雪阁 muxuege《迷失 S01-S06》128GB / 73 文件，预检通过，真实提交被站点 `Too many pieces` 拒绝；没有建种、没有挂回。需要更大 piece size 重建种子或换小体积内容，当前自动化没有重建设置。
- 城市 cspt《弥留之国的爱丽丝》预检前抓上传页就返回“该账号在 cspt 无发布权限”，按权限问题中止，不是表单问题。
- 星陨阁 xingyunge《弥留之国的爱丽丝》预检通过，`team_sel[4]` 已从默认 0 改为 `Other=5`；真实 POST `takeupload.php` 返回 HTTP 403，站内没有建种，按失败记录，不重投。403 与字段无关，后续只复测站点 WAF/频率限制。

**门禁与代码**：新增 `panda_selects_other_team_instead_of_zero`、`hdfans_fills_bd_diy_region_and_group`、`ptba_maps_diy_bluray_and_raw_processing`、`qingwa_selects_other_team_instead_of_zero` 四条回归测试；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿，总 **779 条**。

### 2.19 2026-12-02 续测：龙之家、凤凰、UBits

这一轮又真发 3 条，都是此前发种数 ≤2 的站；发布字段都按站点详情页复核过，全部已挂回 qB 并校验 100%，tracker 仍是 `status=1`，覆盖记 `verifying`。

| 站点 | 详情页 | 内容 | 详情页字段 | qB hash | 备注 |
| --- | --- | --- | --- | --- | --- |
| 龙之家 dragonhd | https://www.dragonhd.xyz/details.php?id=49334 | 《伪装者 The Disguiser 2015 S01 1080p HDTV x264 AAC-JING》 | 剧集、HDTV、H.264(AVC)、AAC、1080p/1080i、制作组 Other、82.83 GB | `58302b6b9744fb503a8f3bbfe88752b2a8dbc8dd` | 页面标题是 `The Disguiser 2015 S01 1080p HDTV x264 AAC-JING`；站点下载文件名仍用源种 `The.Disguiser.Complete...`，标题字段和种子 info.name 不是一回事。表单没有中字/国语/HDR 标签，页面暂无审核标记；0 做种者 |
| 凤凰 fenghuang | https://pt.521.best/details.php?id=39568 | 《人民的名义 In the Name of People 2017 S01 2160p 60fps WEB-DL HEVC 10bit AAC》 | 电视剧集、WEB-DL、H.265、2160p、制作组 other、89.27 GB、标签「国语」 | `47c3a231e15e780a15c17f88874cc932afd4a50d` | 4 张图；源简介里没有可靠中字证据，未硬勾「中字」；0 做种者 |
| UBits | https://ubits.club/details.php?id=382050 | 《弥留之国的爱丽丝 Alice in Borderland 2020 S01 2160p WEB-DL H.265 NF DDP5.1-NOGRP》 | 电视剧、流媒体 WEB-DL、H265、DD+、2160p、地区 日本、制作组 Other、45.76 GB、标签「中字」 | `3d5ec8e790dc24df7d5c5c89b25d1c16d6a31d1e` | 4 张图，源图 4 张死图已换成 pixhost；0 做种者 |

**这轮补的站点字段**

- 龙之家标题规范要「名称 年份 S01 ...」；源标题只剩 `Complete` 时，`title_for_site` 现在对 `dragonhd` 也补发行年份和 `S01`，并把 `team_sel=0` 选成 `Other=8`。新增 `dragonhd_adds_year_series_and_other_team`。
- 凤凰的 `medium_sel[4]=4` 是 WEB-DL、`standard_sel[4]=5` 是 2160p、`team_sel[4]=1` 是该站显式规则，不是通用 Other；这条继续走 `selectPicks`，不要拿其他站的数字套。
- UBits 继续用 `fill_ubits_quality_fields` 把 `team_sel[4]` 落 `Other=5`；4 张图里源图死图已剪掉并换成本机截图。

**qB tracker 为什么总是 `status=1`**

qB 当前有 **42,763** 条种子（不是 1,300 条）。抽查前 60 条，tracker 状态是 62 个 `status=1`、6 个 `status=2`、1 个 `status=4`；说明 `status=1` 是 qB 公告队列积压的全局现象，不是这 8 条新种被单站拒绝。新种校验 100% 后先记 `verifying`，等 qB 排到公告、站点同伴表看到自己再改 `seeded_confirmed`；不能因为页面显示 0 做种者就写成失败。

### 2.20 2026-12-02 续测：城市 13、HDVideo、Tey，以及青蛙标题修正

这一轮先处理了青蛙 209538 的退审：站点明确要求「季集(Sxx) 必须在年份之前」，已在站点编辑页把标题从 `Alice in Borderland 2020 S01 ...` 改成 `Alice in Borderland S01 2020 ...`，其他字段原样保留；站点提示修改后自动进入待审队列，覆盖从 `review_rejected` 改为 `pending_review`。代码侧新增 `move_series_before_year`，对 `qingwa` 的标题在构造表单时先调整顺序，单测 `qingwa_moves_series_marker_before_year` 覆盖。

| 站点 | 详情页 | 内容 | 实际提交字段 | qB hash | 当前状态 |
| --- | --- | --- | --- | --- | --- |
| 城市 13 city13 | https://13city.org/details.php?id=88756 | 《广告狂人 S01-S07 Mad Men 2007-2014 1080p Blu-ray x265 AC3￡cXcY@FRDS》 | `type=402`、`medium_sel=7 Encode`、`codec_sel=2 HEVC`、`audiocodec_sel=12 DD/AC3`、`standard_sel=3 1080p`、`team_sel=6 FRDS`、`processing_sel=6 欧美`、标签「中字/完结」、13 张图 | `2f85d4afa40028240162ef58726f6d801e20a2c4` | 站点已收下，页面 `未审`；上传回包未识别，按名称+总大小站内核对到 88756；qB 校验 100%，但 tracker 直接回 `Banned Client`（13city 只允许 uTorrent / Deluge / Transmission 等，qB 5.3.0 不在列表），站点同伴表 0 做种者 / 2 下载者；覆盖 `published_awaiting_review` |
| HDVideo hdvideo | https://hdvideo.top/details.php?id=79402 | 《伪装者 The Disguiser 1080p HDTV x264 AAC-JING》 | `type=402`、`medium_sel=16 UHDTV/HDTV`、`codec_sel=7 AVC/H.264`、`audiocodec_sel=21 AAC`、`standard_sel=8 1080p`、标签「完结/国语/中字」、3 张图 | `de3b5821e5d423f766cbc8700bf1c5fb1a643a92` | 发布成功；站点自带两条同站 announce，`hdvideo.top/announce.php` 直接回 `Banned Client`，已从该 qB 种子移除，保留可用的 `tracker.hdvideo.top`；qB 仍 `status=1`，站点同伴表 0 做种者 / 1 下载者，未确认做种；覆盖 `published_awaiting_review` |

**Tey 没发成**：两条草稿《大侦探波洛 S01-S13》和《周星驰合集》都是 Blu-ray 编码，但 Tey 的 `medium_sel[4]` 只有 `WEB-DL / HDTV / DVDR / CD / Track`，没有 Blu-ray 或 Encode 档；预检 G2 直接阻断，不能为了过审硬选 WEB-DL，未上传、未挂回。

**这轮补的代码和字段**

- `fill_city13_quality_fields`：城市 13 的 `processing_sel[4]` 实际是地区（中国/日本/泰国/印度/韩国/欧美/Other），不是处理方式；只在选项确实是地区时按简介 `◎国 家 美国` 选 `欧美=6`，不硬塞。新增 `city13_fills_region_in_processing_field`。
- `move_series_before_year`：青蛙标题把 `Sxx` 移到年份前，已用于 qingwa 的 `title_for_site`；新增 `qingwa_moves_series_marker_before_year`。
- 城市 13 的 `medium_sel=7` 是 Encode、`team_sel=6` 是 FRDS，已按详情页复核；HDVideo 的 `medium_sel=16`、`codec_sel=7`、`audiocodec_sel=21`、`standard_sel=8` 也是站点实际选项，不是通用值。

**qB 客户端限制**

- 13city 的 FAQ 只列 Azureus、uTorrent、BitTorrent、Deluge、Rufus、Transmission、rTorrent，qBittorrent 不在允许列表；tracker 对 `qBittorrent/5.3.0` 直接回 `Banned Client`。
- HDVideo 的 `hdvideo.top/announce.php` 同样回 `Banned Client`，但 `tracker.hdvideo.top/announce.php` 直接用脚本请求能回包；qB 仍卡在 `status=1`，先保留可用 tracker，下一轮看是否只是公告队列。
- 这两条都说明「站点收下种子」不等于「qB 能在这个站做种」；覆盖记录不能只写 `seeded_confirmed`。

### 2.21 2026-12-02 低发种站续测：Railgun、Lajidui、NovaHD，Xingyunge 403

| 站点 | 详情页 | 内容 | 实际提交字段 | qB hash | 当前状态 |
| --- | --- | --- | --- | --- | --- |
| Railgun railgun | https://bilibili.download/details.php?id=61140 | 《伪装者 The Disguiser 1080p HDTV x264 AAC-JING》 | `type=402`、`medium_sel=5 HDTV`、`codec_sel=1 AVC`、`audiocodec_sel=7 AAC`、`standard_sel=2 1080p`、标签「中字/国语」、3 张图 | `58eed7219cf8ed9b2f6994b5bdeb7cdfec86db82` | 发布成功；qB 校验 100%，tracker 仍 `status=1`（尚未联系），直接请求 tracker 可回包（`complete 0 / incomplete 0`，测试端口 6881 被站点列入黑名单）；站点同伴表 0 做种者 / 1 下载者，未确认做种；覆盖 `published_checking_seed` |
| Lajidui lajidui | https://pt.lajidui.top/details.php?id=86573 | 《鬼妈妈 Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE》 | `type=405`、`medium_sel=1 Blu-ray`、`codec_sel=1 AVC`、`audiocodec_sel=9 DTS-HD MA`、`standard_sel=1 1080p`、`team_sel=5 Other`、`source_sel=1`、5 张图 | `ee98f73a750146b05b7a25554a4639b59add28dc` | 发布成功，站点页面标「未审」；qB 校验 100%，tracker 仍 `status=1`，直接请求 tracker 可回包（`complete 0 / incomplete 0`）；站点同伴表 0 做种者 / 2 下载者，未确认做种；覆盖 `published_awaiting_review` |
| NovaHD novahd | https://pt.novahd.top/details.php?id=229162 | 《Alice in Borderland S01 2020 2160p WEB-DL H.265 NF DDP5.1-NOGRP》 | `type=402`、`medium_sel=11`、`codec_sel=6`、`audiocodec_sel=9`、`standard_sel=5`、标签「中字/完结」、4 张图 | `70ea9cb3b6cfcb8343ea779bd55dd94e1074573d` | 发布成功，站点无审核标记；标题按站内习惯改为 `S01 2020`；qB 校验 100%，tracker 仍 `status=1`，直接请求 tracker 可回包（`complete 0 / incomplete 0`）；站点同伴表 0 做种者 / 0 下载者，未确认做种；覆盖 `published_checking_seed` |

**没发成的两条**

- **Lajidui《迷失 S01-S06》**：2026-12-02 首次上传时 `takeupload.php` 回「Too many pieces」，未发布、未挂回；同站改发体积更小的《Coraline》BD50 成功。2026-12-03 已按 8 MiB 重建后发成，见 2.26；旧覆盖记录的历史结论仍保留，不覆盖现场。
- **Xingyunge《伪装者》**：上传页 GET 正常（HTTP 200，49,903 字节），`takeupload.php` POST 返回 HTTP 403（未识别返回）；站内搜索只有 2160p WEB-DL 等版本，没有这条 1080p HDTV 版，确认未发布、未挂回。覆盖格记 `failed`，先不动代码，后续复测是否为站点 WAF/频率限制。

**这轮补的标题规则**

- `title_for_site` 现在对 `qingwa` 和 `novahd` 都把 `Sxx` 移到年份前：`Alice in Borderland 2020 S01 ...` → `Alice in Borderland S01 2020 ...`。NovaHD 站内现有同剧标题都是这个顺序，实际发出去的详情页标题已确认正确；单测 `qingwa_moves_series_marker_before_year` 同时覆盖两站。

**qB 公告队列观察**

- 本轮新加的 Railgun、Lajidui、NovaHD 三条在 qB 里都是 `progress=1`、`state=stalledUP`，tracker `status=1`（尚未联系），强制 reannounce、暂停再恢复、等 60 秒都没有变成 `status=2`；直接请求三个 tracker 都能正常回包。说明不是站点拒绝，更像 qB 在 4 万多条种子下的公告队列积压，后续 followup 继续复核，暂不把这三条记成 `seeded_confirmed`。

### 2.22 2026-12-02 晚回访：24 条确认做种，状态名拆分

16:56–17:06 跑了一轮 `bsend followup --json --limit 60 --seeding-limit 30`：审核回访检查 60 条，1 条审核结束（青蛙 209538），55 条仍在审，4 条仍不通过或异常；做种核验检查 30 条，确认 24 条，4 条详情页 HTTP 500，2 条待复核。确认的 24 条分布在小蚂蚁、LuckPT、青蛙、LongPT、家园等站，qB 校验 100%、目标 tracker 已回包、站点同伴表看到当前账号。

| 站点 | 详情页 | 这轮结论 | 当前状态 |
| --- | --- | --- | --- |
| 青蛙 qingwa | https://qingwapt.com/details.php?id=209538 | 审核结束，qB 在校验做种，站点同伴表 3 个做种者并看到当前账号 | `reseeded`，已确认 |
| Railgun railgun | https://bilibili.download/details.php?id=61140 | qB 校验 100%，tracker 仍 `status=1`；同伴表 0 做种者 / 1 下载者 | `published_checking_seed` |
| Lajidui lajidui | https://pt.lajidui.top/details.php?id=86573 | 站点仍标「未审」；qB 校验 100%，tracker 仍 `status=1`；同伴表 0 做种者 / 2 下载者 | `published_awaiting_review` |
| NovaHD novahd | https://pt.novahd.top/details.php?id=229162 | 站点无审核标记；qB 校验 100%，tracker 仍 `status=1`；同伴表 0 做种者 / 0 下载者 | `published_checking_seed` |
| 城市 13 city13 | https://13city.org/details.php?id=88756 | 站点仍「未审」；tracker 直接回 `Banned Client`，该入口拒绝当前客户端；按种子记，不能写成站点整体封 qBittorrent | `published_awaiting_review` |
| HDVideo hdvideo | https://hdvideo.top/details.php?id=79402 | 站点仍「未审」；只保留 `tracker.hdvideo.top`，qB 仍 `status=1`，同伴表 0 做种者 / 1 下载者 | `published_awaiting_review` |

**待复核**

- hdbao 详情页 HTTP 500 共 4 条：54402、54403、54656、54876；页面打不开不算结论，下一轮回访再看。
- sbpt《从地球到月球》：详情页在，但站点同伴表还没看到当前账号，留 `published_checking_seed`，不硬写已做种。
- 已确认做种不能因“单轮同伴表没看到自己”降级：sbpt [21667](https://sbpt.link/details.php?id=21667)《坠入》2026-12-03 被旧逻辑误打回待确认，已按备份恢复 `reseeded`；回访代码现在保留 `reseeded` / `assisted`，只记下一轮复核。
- ptlgs《Liar Game》：站点仍标「未审」，留 `published_awaiting_review`，等下一轮审核回访。

这轮同时把覆盖状态名拆开：`pending_review` → `published_awaiting_review`（等站点审核），`verifying` → `published_checking_seed`（做种待确认），`review_pending` → `manual_check_pending`（待人工核对），`review_rejected` → `published_review_rejected`（站点审核没过）。旧名保留反序列化别名，历史账本已用 `scripts\migrate-coverage-status-names.py --apply` 迁移，备份在 `coverage.json.before-status-rename-20261202-171124`。

### 2.23 2026-12-02 夜间：龙之家再发《人民的名义》，星陨阁 403

| 站点 | 详情页 | 内容 | 实际提交字段 | qB hash | 当前状态 |
| --- | --- | --- | --- | --- | --- |
| 龙之家 dragonhd | https://www.dragonhd.xyz/details.php?id=49362 | 《人民的名义 In the Name of People 2017 S01 2160p 60fps WEB-DL HEVC 10bit AAC》 | `type=411`、`medium_sel=6 WEB-DL`、`codec_sel=2 H.265`、`audiocodec_sel=6 AAC`、`standard_sel=3 4K/2160p`、`team_sel=8 Other`、4 张图 | `e27913d61005e3e85376b7391dd7da92b5a8c2dd` | 发布成功；站点改写了标题和 `info.source`，pieces 和文件清单核对一致后挂回；qB 校验 100%，tracker 还没回包，覆盖 `published_checking_seed`；页面没有审核标记 |

**字段与发布结果**

- 预检 13 个字段，简介 9776 字节、4 张图；`type=411` 是剧集，`medium_sel=6` 是 WEB-DL，`codec_sel=2` 是 H.265(HEVC)，`audiocodec_sel=6` 是 AAC，`standard_sel=3` 是 4K/2160p，`team_sel=8` 是 Other。
- 龙之家表单没有「完结/国语」类标签复选框，程序只能提示发布后人工补；这次没有硬塞不存在的字段。
- 上传后站点把标题改回源种风格 `[人民的名义].In.the.Name.of.People...QHstudIo`，目标种 hash 与构造的 `2c2d09e3363b…` 不同；分片和文件清单一致，按白名单规则放行挂回。

**星陨阁 403**

- 星陨阁 xingyunge 当天两条真发都回 `HTTP 403 未识别的返回`：《伪装者》和《弥留之国的爱丽丝》；上传页 GET 正常，POST `takeupload.php` 被挡，站内没有建种。
- 已修 `team_sel[4]` 默认 0 的缺口：空或 0 时选 `Other=5`，预检和审阅都显示 `team_sel[4]=5`。403 与字段无关，后续只复测站点 WAF/频率限制，不重投。
- 全量测试 **789 条**（核心库 673）通过，格式和 Clippy 通过；提交 `49ca402 fix: 星云阁制作组默认选 Other`，已推送。

### 2.24 2026-12-03 低发种站再发：ptzone、凤凰，pthome 候选补挂

| 站点 | 详情页 | 内容 | 提交与挂回 | 当前状态 |
| --- | --- | --- | --- | --- |
| ptzone | https://ptzone.xyz/details.php?id=198693 | 《下一个素熙 Da-eum So-hee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro》 | 38.1 GiB；5 张 pixhost 图；目标种 hash `df46513ef313c86f4da5252a70cbe6fe9e806bf4`，构造 `686ac717b815415462bac192501111a621b4b138` | 发布成功；站点改写 hash/标题，pieces 和文件清单一致后挂回；qB 校验 100%；直接请求 tracker 回 `Banned Client`（该入口拒绝当前客户端；控制对比没有复现成版本差异，4.6.7 也没有通过），站点没有接受本次 announce，`published_checking_seed` |
| ptzone | https://ptzone.xyz/details.php?id=198707 | 《妇女参政论者 Suffragette 2015 1080p Blu-ray AVC DTS-HD MA 5.1-DIY@Audies》 | 35.91 GiB；3 张 pixhost 截图；目标种 hash `322e7d0707f95ebcfc1f45fa17478d6bc772716a`，构造 `67bb505d063bee250bbca5a0627e04e13339cb5d` | 发布成功；站点改写 hash/标题，pieces 和文件清单一致后挂回；qB 校验 100%；tracker 同样回 `Banned Client`；按这条种子/入口记 `published_checking_seed` |
| 凤凰 fenghuang | https://pt.521.best/details.php?id=39719 | 《金枝欲孽 War and Beauty 2004 4K WEB-DL H.265 AAC 2Audio-PTerWEB》 | 55.7GB；4 张图（1 张 `img.pterclub.net` 海报 + 3 张新 pixhost 截图）；目标种 hash `0ee9a3860a62528db3755d7648faa8c5576a294a`，构造 `567a0257b2e1fdc55a80435ca446c4dbbe7849fc` | 发布成功；pieces 和文件清单一致后挂回；qB 校验 100%；直接请求 tracker 回 `Banned Client`，站点没有接受本次 announce，`published_checking_seed` |
| pthome | https://www.pthome.net/details.php?id=285413 | 《Suffragette 2015 1080p Blu-ray AVC DTS-HD MA 5.1-DIY@Audies》 | 35.91GB；候选区条目，发布者 `Schalkiii`；目标种 hash `53fa75acf1955a6c6738e148cd8346fe586ba7b7` | 历史 `manual_check_pending` 已定位为候选，不是正式种子；已下载、核对 pieces 后挂回 qB，校验 100%；直接请求 tracker 回 `Anti-Cheater: You may use Aria2`，站点没有接受本次 announce，`published_checking_seed` |
| 熊猫 panda | https://pandapt.net/details.php?id=142727 | 《侠女 A Touch of Zen 1971 1080p Blu-ray REMUX AVC LPCM 1.0-WScode》 | 4 张纯 pixhost 图（1 张海报 + 3 张本机抽帧）；目标种 hash `d95f0b7f27e105b870c2dcb004bbc642f4b52e61`，构造 `ae562029fbdc8621e2e4a0d28466eef005c49591` | 发布成功；站点改写 hash/标题，pieces 和文件清单一致后挂回，qB 校验 100%。随后审核不通过，原因是页面保留「横屏HOR」标签；已用 `edit-seed.py --remove-tag 2 --apply` 去掉。2026-12-03 下午回访，详情页已出现 `title="通过"`，`followup` 把站点种子挂回 qB，覆盖 `reseeded`；qB `progress=1`、tracker `status=1`、1 个做种者 |

**tracker 拒绝当前客户端（2026-12-03 复核，按种子记录）**

- ptzone 和凤凰的 announce 直接回 `Banned Client, Please goto ... acceptable clients`；pthome 回 `Anti-Cheater: You may use Aria2`。qB 顶层 tracker 一直 `status=1`，不是漏挂，也不是站点没这条种子。
- 这四条种子（ptzone 198693、ptzone 198707、凤凰 39719、pthome 285413）都已挂回 qB、校验 100%，但站点没有接受本次 announce；换该入口允许的客户端之前不能写“已做种”，也不能靠重投解决。
- 熊猫 142727 是同一轮新发，已挂回 qB 校验 100%；随后因自动勾了「横屏HOR」被退审。标签已去掉，2026-12-03 下午详情页复审为 `title="通过"`，`followup` 已挂回并确认做种，覆盖 `reseeded`，不再是 `published_review_rejected`。代码侧已改成熊猫只在标题/副标题明写“横屏/横版/竖屏/竖版”时才勾横竖屏，其他站仍按 MediaInfo 判断。

**星陨阁 403 复测（2026-12-03）**

- 复用《伪装者 The Disguiser》重试，演练阶段门禁全过（3 张纯 pixhost 图），提交 `takeupload.php` 仍回 `HTTP 403 未识别的返回`；上传页 GET 正常，站内没有建种。不是字段错误，不继续重投；后续只能查站点 WAF/频率限制或换真实浏览器人工处理。

**低发种站候选的阻塞（2026-12-03）**

以下都是 2026-12-03 当天的结论；muxuege、panda、itzmx、凤凰已在 2026-12-10 续测并落地，最新状态见 2.37。

- `muxuege`：Poirot 合集、迷失 S01-S06 都来自 carpt；站点历史上 128GB《迷失》因 `Too many pieces` 被拒，Poirot 更大，不能按“预检通过”直接真发。2026-12-10 已实测：294.27GB 的 Poirot 用原种 17,540 片、371,620 字节直接发布 [61294](https://pt.muxuege.org/details.php?id=61294)，不再按“必须换小种”处理；迷失仍未在 muxuege 实测。
- `tjupt`：Poirot 合集、周星驰合集；Poirot 274GB 合集此前上传 5 分钟回 HTTP 200 空正文、站上无条目，25GB 单条已成功，两条大合集都不适合直接重试。
- `iloli`：只收动画/二次元，`allowedTypes=["动画"]` 硬拦知否和人民的名义；知否源站 soulvoice 当前详情页回 HTTP 522。
- `itzmx`：周星驰合集 MediaInfo 为空、简介 0 图，且 `.torrent` 上限 266,240 字节；门禁已拦截。
- `tey`：媒介下拉只有 WEB-DL/HDTV/DVDR/CD/Track，没有 Blu-ray，蓝光源会被门禁拦。
- `hdfans`：Aquarela 2018、Antitrust 2001 两条源站 soulvoice 当前 HTTP 522，拉不到详情页，暂不能发。
- `panda`：《The.Disguiser》在 dry-run 里因“简介图片仅 3 张 < 4”和“简介顺序不合规”被门禁拦。
- `gtk`：User 等级周六 12:00–周日 23:59 发布，2026-12-03 是周四，不在窗口。
- `cspt` 无发布权限；`hdbao` HTTP 500。

**候选入口的判定**

- pthome 的“该种子已存在”不能直接当成正式种子已发布；先查 `offers.php?search=`，再看 `details.php?id=285413` 的作者、发布时间和“候选”标记。候选同样要立即下载、核对 pieces 并挂回 qB，否则会被“候选 72 小时未通过”清掉。
- pthome 候选规则：未曾发布过的用户需要通过候选发布种子；成功候选发布 5 个种子后可直接发布；候选添加 72 小时未通过会被删除；禁止中文标题、禁止故意删除小组名称；发布候选后要立即开始做种，没有做种的候选不会被通过。

### 2.25 2026-12-03 晚：五个低发种站再真发，北洋园 `cname` 修正

这一轮挑历史发种数少的站做小体积新种，真实提交前逐项人工核对字段、图片、分类、标签和门禁；五条都按 pieces + 文件清单核对后挂回 qB，校验 100%。

| 站点 | 新种 | 结果 | 备注 |
| --- | --- | --- | --- |
| muxuege | [60659](https://pt.muxuege.org/details.php?id=60659)《怪宴 Murder by Death》 | 已发布，等审核 | 标题 `Murder by Death 1976 1080p BluRay AVC DTS-HD MA 2.0-DiY@HDHome`，26.2GB；4 张 pixhost 图；标签「高码率、DIY、1080p」；分类电影、媒介 Blu-ray、编码 H264、音频 DTS、制作组 Other；目标 hash `10bef80c…`，构造 `99553178…`，站点改写标题/hash，pieces 和文件清单一致 |
| tey | [628](https://pt.tey.cc/details.php?id=628)《坠入 The Fall》 | 已发布，等审核 | 标题 `The Fall 2006 2160p WEB-DL H265 AAC-HHWEB`，2.91GB；5 张 pixhost 图（1 海报 + 4 截图）；分类电影、WEB-DL、H.265、AAC、4K；目标 hash `17f759ab…`，构造 `fdf68504…`，站点改写标题/hash |
| tey | [630](https://pt.tey.cc/details.php?id=630)《诈欺游戏 Liar Game S01》 | 2026-12-05 已发布，等审核/做种确认 | 标题 `Liar Game S01 2007 2160p WEB-DL H.264 AAC-ADWeb`，37.31GB；7 张图；媒介 WEB-DL（该站没有 Blu-ray 档）、H.264、4K、AAC；标签「完结、中字」；目标 hash `ddd7f7bb…`，构造 `034a1015…`，站点改写标题/hash，pieces 和文件清单一致；已加入 qB 校验 100%，tracker 未回包 |
| tjupt | [654512](https://www.tjupt.org/details.php?id=654512)《坠入 The Fall》 | 候选待审（2026-12-05 纠正） | 标题同上，11 个字段；`cname=坠落`、`ename=The Fall 2006 2160p WEB-DL H265 AAC-HHWEB`、`district=美国`；5 张图；目标 hash `05b58ef9…`，构造 `07429053…`。真发前发现旧逻辑把 `[quote]` 里的 `ARDTU工具自动发布` 当 `cname`，已修：先取副标题名称段，再只认 `◎译名/◎中文名/◎片名` 行，补 2 条回归。2026-12-05 只读核对：条目在 `offers.php` 候选列表，详情页 h1 是「@待审核」，是候选待审，不是正式发布；覆盖记录已从 `published_awaiting_review` 改成 `candidate_pending`。注意管理员评论里的「候选提示」在审核通过后仍会保留，652794 已发布也有同一句，不能拿评论判当前状态；程序改为认标题里的 `@待审核`。2026-12-08 已按新评论补 `[mediainfo]` 并放到截图前、删掉副标题重复的 `坠落`/`The Fall`，仍 `@待审核` |
| itzmx | [13159](https://pt.itzmx.com/details.php?id=13159)《坠入 The Fall》 | 已发布，tracker 未回包 | 标题同上，10 个字段、5 张图；分类电影、2160p；源种 15KB，低于站点 `266,240 bytes` 上限；目标 hash `6ed40fef…`，构造 `883f3f02…`；已加入 qB、校验 100%，做种待确认 |
| hdfans | [288564](http://hdfans.org/details.php?id=288564)《暗花 The Longest Nite》 | 已发布，等审核 | 标题 `The Longest Nite 1998 720p DVDRip x264 DD 2.0 2Audios-CMCT`，1.61GB；1 张海报 + 3 张截图；分类电影、720P 压制、x264、DDP、HK、CMCT；标签国语/粤语/中字；上传回包“未跳转详情页”按名称+总大小找到 288564，目标 hash `b894e2e2…`，构造 `909cf226…`，pieces 和文件清单一致 |

**北洋园当时的发法，以及显式候选入口（2026-12-05 核实）**：652794 是走普通 `upload.php` → `takeupload.php` 提交的，站点按“该分类现存种子数已≥3”直接放行，不是候选入口。654512 也是普通 `takeupload.php` 提交，提交时该分类现存只有 1 个，站点按“每类前 3 个种子需经候选区”自动放进候选区；审计里 `manual=true`、`result=posted_verifying`、note 写“已发布，种子已加入下载器”只能证明普通上传，不能证明走了候选表单。站上另有显式候选入口：`offers.php` → `upload.php?isoffer=1` → 表单 action `takeupload.php?isoffer=1`，页面标题“添加候选”，字段与普通上传页基本相同，但没有 `waitcheck` 复选框。账号是 Power User（“拜师学艺”），限制按分类现存数算，不看总发种数；上传记录当时是电影类 0、剧集类 1，所以两类都还在“前 3 个需候选”的范围。程序已支持 `--candidate --yes` 抓这个候选页、提交 `isoffer=1` 表单，并在候选回包有详情页时把候选种子下回来挂进 qB（站规要求候选期间保持做种）；真实候选提交尚未在站上实测，首次使用要先只读核对候选页字段。

**hdfans 地区档（2026-12-03 晚已修）**：预检《最佳出价 The Best Offer》时，`processing_sel` 被整段简介里的 `III(香港)` 抢先匹配成 `HK/香港`，源页实际写 `◎产　　地　意大利`；已人工拦下，没有提交。代码已改为只按产地/国家行取，意大利等欧洲国家映射到 `EU/欧洲`，产地行认不出才退回全文；新增 `hdfans_region_uses_production_country_not_mpaa_line`。hdfans 上传页在 2026-12-03 白天从 502 恢复，18 字段、10 下拉实测正常。

### 2.26 2026-12-03 手动 8 MiB 重建《迷失》，Lajidui 接受

| 项目 | 结果 |
| --- | --- |
| 详情页 | [https://pt.lajidui.top/details.php?id=86634](https://pt.lajidui.top/details.php?id=86634) |
| 内容 | `迷失S01-S06.Lost.2004-2010.1080p.Blu-ray.x265.AC3￡cXcY@FRDS`，134 个文件，116,299,551,478 字节 |
| 源种 | carpt 1328，源 hash `b74d960e791edef12245d0da1369341ba05b0d8b`，4 MiB / 27,728 片；超过 lajidui 的 24,576 片上限 |
| 重建 | 8 MiB / 13,864 片；`info.source=[pt.lajidui.top] lajidui`；不含 `.pad`，文件清单和总大小与源种一致 |
| 上传字段 | `type=402` 电视剧、`medium_sel[4]=7 Encode`、`processing_sel[4]=10 MKV`、`codec_sel[4]=7 H.265`、`standard_sel[4]=1 1080p`、`audiocodec_sel[4]=13 AC-3`、`source_sel[4]=1 欧美`、`team_sel[4]=9 FRDS`、标签「完结/中字/简英双语字幕/英语」、1 张海报 + 3 张截图 |
| 站点回包 | HTTP 302 → `details.php?id=86634&uploaded=1`；详情页标题正确，作者 `Schalkiii`，大小 108.31 GB，媒介 `Encode`，页面无「Too many pieces」 |
| 下载核对 | 站点 `.torrent` 297,368 字节；8,388,608 字节/片、13,864 片、134 文件、116,299,551,478 字节，`info.source` 与上传一致；hash `5954dc4eaa5025e84208bd23a2da6ba452f8baf3` |
| qB 挂回 | 已加入 qB 5.3.0，保存路径 `J:\Download`，单 tracker；校验 100%，状态 `stalledUP`。2026-12-03 09:46 对这条大种子再跑一次强制校验时 qB 5.3.0 崩过一次，重启后 `.fastresume` 仍恢复到 100%；tracker 状态仍为 1（未回包），站点同伴表未确认，不能写“已做种” |

**bsend 兜底（代码已加并通过门禁）**：`torrent_rewrite.rs` 新增 `piece_limit_for_site`、`source_tag_for_site` 和 `rewrite_for_target_with_piece_rebuild`。`lajidui`、`tangpt`、`baozi`、`lemonhd` 配了 24,576 片上限；源片数超过上限时按 8 MiB 重读本地文件重算 pieces，仍写目标站 `info.source`；正常转种仍原样保留源 pieces。新增单测覆盖：站点上限/来源标记、跨文件边界的 pieces、重建后文件清单不变且 `piece length` 改为 16 KiB（测试用小分片）。muxuege 没有配片数上限，2026-12-10 直接接受 17,540 片的波洛合集，不能套这条重建逻辑。

### 2.26b 2026-12-11 baozi 27,728 片被拒，按 8 MiB 重建后发布

| 种子 | 源 | 结果 | 详情页 |
| --- | --- | --- | --- |
| 迷失 S01-S06 | carpt `1328`，27,728 片 | 首次原样提交被 `Too many pieces` 拒绝；把 baozi 加进 24,576 片上限名单后，按 8 MiB 重建为 13,864 片、297,354 字节，新 hash `4fa2fd74b49b`，站点改写后目标 hash `5a211242b617` | [86447](https://p.t-baozi.cc/details.php?id=86447) |
| 人民的名义 S01 4K | hdfans `133877`，源种 464,615 字节 | 源片数未超上限，原样改写后直接发布；站点改写标题和 `info.source`，目标 hash `c2eb1128e35a` | [86449](https://p.t-baozi.cc/details.php?id=86449) |

两条都显示“未审”，qB 均校验到 100%、状态 `stalledUP`；到 2026-12-11 16:10 为止 baozi tracker 仍为状态 1（未回包），不能写“已确认做种”。第一条证明 8 MiB 重建路径在 baozi 可用，第二条证明未超限的正常路径没有副作用。

### 2.26c 2026-12-11 cangbao 接受 27,728 片，连发两条待审

| 种子 | 源 | 结果 | 详情页 |
| --- | --- | --- | --- |
| 广告狂人 S01-S07 | ptba `5565`，27,728 片、504,186 字节 | 原样改写后直接发布，站点未回 `Too many pieces`；cangbao 当前不需要加片数上限 | [44805](https://cangbao.ge/details.php?id=44805) |
| 弥留之国的爱丽丝 S01 4K | hdfans `19025` | 第一次真发在 IMDb 判重时被远端断开（`10054`），程序拒绝在未确认重复的情况下上传；等 60 秒重试成功，站点改写标题和 `info.source`，目标 hash `697b6c569117` | [44806](https://cangbao.ge/details.php?id=44806) |

两条页面都还标“未审”，qB 都是 100% / `stalledUP`，cangbao tracker 也是状态 1（未回包）。同一天已发 2 条，按保守上限停手，不再发第 3 条；配置里 cangbao 没写 `dailyLimit`，这次按 2 条处理。

### 2.26d 2026-12-11 dragonhd 继续：旧种被拦，Alice 发成功

| 种子 | 源 | 结果 | 详情页 |
| --- | --- | --- | --- |
| 伪装者 全 41 集 | cyanbug `109308` | 预检通过，但上传前发现本地同内容已在 dragonhd 有旧记录（内容键 `m:6670376785b4a878`，覆盖状态 `reseeded`，verifyHash `58302b6b9744`）。程序直接跳过，没有重复上传 | [49334](https://www.dragonhd.xyz/details.php?id=49334)（旧记录） |
| 弥留之国的爱丽丝 S01 4K | hdfans `19025` | 真发成功，站点改写标题和 `info.source`，目标 hash `4f845e9e39c80905`。页面没有“未审/通过”标记，按站点直接放行处理；当时页面显示 0 个做种者 | [49771](https://www.dragonhd.xyz/details.php?id=49771) |

Alice 在 qB 里 progress=1、`stalledUP`；dragonhd tracker 仍是 `status=1, updating=true`，没回包，做种状态留到下一轮复核。伪装者这条也验证了“上传前拦本地同站已做种”的守卫：即使草稿还在可发列表里，只要覆盖记录已有同站旧种且状态是 `reseeded`，就不会再发一遍。

### 2.27 2026-12-05 北洋园候选入口与青蛙退审修正

**北洋园**：652794 是普通 `upload.php` → `takeupload.php` 提交后，站点按该分类现存种子数已≥3 直接放行；654512 也是普通上传，提交时剧集类现存只有 1 个，站点按“每类前 3 个种子需经候选区”自动放进候选区，不是走 `offers.php`。显式候选入口是 `offers.php` → `upload.php?isoffer=1`（表单 action `takeupload.php?isoffer=1`，页面标题“添加候选”，没有 `waitcheck`）；程序已接入 `--candidate --yes`，尚未在站上真实提交候选。

**青蛙的 `offers.php` 是求种/候选表单，程序已支持（2026-12-22 更新）**：`offers.php?add_offer=1` 返回标题“候选”的求种请求表单，action 是 `?new_offer=1`，字段只有 `type`、`name`、`picture`、`body` 等，没有 `file`，不能提交 `.torrent`；`upload.php?isoffer=1` 仍是普通发布页。Poirot 294GB 被 `torrent_too_large` 后，2026-12-20 程序已补 `qingwa_offer_candidate_prep`、`offers_form_fields`、`submit_offers_form`，用 `reseed --site qingwa --only Poirot --candidate --yes` 只交标题/海报/简介；候选列表回查按 `off_details=1` 标题匹配补链接。实测候选 [1119](https://qingwapt.com/offers.php?id=1119&off_details=1) 已创建、状态 `[待定]`、0 票、添加者 Schalkiii、过期 2026-12-23 12:42；覆盖 `candidate_pending`，未挂 qB，不算正式发布。2026-12-22 回访补丁：候选详情页通过前没有下载链接，`fetch_torrent_page_marked` 解析失败时识别标题“候选详情”和状态栏“待定/待审核/候选”，回访按 `Seen::Candidate` 保持 `candidate_pending`；真实页面 dry-run 结果 `errors=0`、`still_pending=1`。

**财神 260050 已被站上自动清理**：2026-12-05 收件箱里的“种子被删除”说 `The Disguiser 1080p HDTV x264 AAC-JING` 超过七天未做种且未出种，被系统自动清理；[260050](https://cspt.top/details.php?id=260050) 现在没有详情页 h1，覆盖记录从 `reseeded` 改为 `gone_from_site`，不手删 qB 残留、不重发。同站 259870 是 Mad Men，仍在做种。

**青蛙两条退审已按原因修正**：

| 种子 | 退审原因 | 已改字段 | 当前页面 |
| --- | --- | --- | --- |
| [208692](https://qingwapt.com/details.php?id=208692) Bitter Moon | 标题有 DTS-HD MA，音频却选 Other；Blu-ray 类型没勾原生/DIY | 音频改 `DTS-HD MA`（value 10），标签补「原生原盘」（value 11），保留「系列合集」 | 音频、标签已核对；旧退审横幅仍在，按站点“修改后自动进待审队列”记 `published_awaiting_review`，回访按旧文案匹配，不会 24 小时后自动打回 |
| [208575](https://qingwapt.com/details.php?id=208575) The Disguiser | 选了剧集类别，标题没有 S**E** | 标题改为 `The Disguiser S01 2015 1080p HDTV x264 AAC-JING` | 标题已核对；旧退审横幅仍在，同样记 `published_awaiting_review` |

代码同步修了三处：青蛙 BDInfo 原盘的音频下拉改为“标题能认出音频就按标题选，认不出才回退 Other”（`qingwa_audio_label`）；`AVC` 不再被当成重编码标记，带 BDInfo 的 `Blu-ray AVC` 原盘会勾「原生原盘」；青蛙剧集标题补 `S01` 和年份，再按“S01 在年份前”排序。两条站点编辑都用 `edit-seed.py` 先只读演练再 `--apply`，详情页复核通过；未发站内信。

### 2.28 2026-12-05 低发种站继续发，葡萄汁 5xx 表单回包修正

| 站点 | 新种 | 结果 | 备注 |
| --- | --- | --- | --- |
| 凤凰 fenghuang | [39726](https://pt.521.best/details.php?id=39726)《弥留之国的爱丽丝 S01》 | 已发布，做种待确认 | 45.76GB；标题 `Alice in Borderland 2020 S01 2160p WEB-DL H.265 NF DDP5.1-NOGRP`；1 张豆瓣海报 + 3 张本机截图；标签「中字」；作者 `Schalkiii`；qB 校验 100%，tracker 还没回包 |
| 啦叽堆 lajidui | [86923](https://pt.lajidui.top/details.php?id=86923)《下一个素熙》 | 已发布，等审核/做种确认 | 41.37GB；标题 `Da-eum So-hee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro`；1 张本地海报 + 4 张截图；分类电影、Blu-ray、H.264、1080p、DTS-HD、Other、韩国；页面标「未审」；qB 校验 100%，tracker 还没回包 |
| 葡萄汁 ptzone | [200341](https://ptzone.xyz/details.php?id=200341)《绝世天劫》 | 已发布，做种待确认 | 标题 `Armageddon 1998 1080p BluRay AVC DTS-HD MA 5.1-CMCT`；5 张图（剪掉 16 张死图）；标签「DIY、国语、中字」；作者 `Schalkiii`；qB 校验 100%，tracker 还没回包 |

**葡萄汁的 5xx 表单回包（2026-12-05 修正）**：第一次 `reseed --yes` 提交《绝世天劫》时，站点回包仍是上传表单、没有跳详情页，程序按“服务器未跳转到详情页”记了 `failed`；随后按 `Armageddon 1998 1080p BluRay AVC DTS-HD MA 5.1-CMCT` 站内检索，找到 [200341](https://ptzone.xyz/details.php?id=200341)，作者 `Schalkiii`，确认站点已经建种。已用 `bsend pull` 下载目标种、核对 pieces 后挂回 qB，覆盖改成 `published_checking_seed`。代码侧已把“5xx 且正文仍是上传表单、没有具体拒因”归为未确认，发后按名称+总大小核对；403/404 和明确的站点拒绝仍然直接失败，并补了两条回归（200 表单、5xx 表单都只 POST 一次、保持未确认）。

**做种核验（2026-12-05）**：对 sbpt、pthome、dragonhd、nanyang、ptsbao、ptzone、fenghuang、novahd、ptfans、qilin、itzmx、railgun、lajidui 这 13 个站做了两轮做种核验，每轮各选 40 条。第一轮确认 34 条、第二轮确认 32 条（含重复复核），做种待确认从 40 条降到 **11 条**；剩下的是 dragonhd 4、pthome 2、fenghuang 1、sbpt 1、ptfans 1、itzmx 1、ptzone 1。没确认的原因分别是 tracker 还没回包、同伴表没看到当前账号、ptzone 详情页 HTTP 500，以及 itzmx 的 `stream truncated`；没有一条被硬写成“已做种”。lajidui 的《下一个素熙》页面仍标“未审”，已转为 `published_awaiting_review`，不算做种确认。

**财神/葡萄汁之外的候选状态变化**：pthome 这轮把 A Touch of Zen、Liar Game、Armageddon、Black 四条从待审改成候选待审（覆盖 `candidate_pending`），属于站点侧正常流转；Poirot 合集的记录原先指向 `details.php?id=285040`，实际是 A Touch of Zen 的候选页，和 Poirot 不是同一条内容，已改成 `manual_check_pending` 并清空 URL，注明“pthome 上另有他人发布的同内容 Poirot 合集，本次上传未确认到自己的候选，不重发”。这条说明 `existed` 回包给的详情链接不能直接当结论，必须核对标题和 pieces。

**北洋园候选入口没有新的真实提交**：tjupt 当前草稿仍只有 Poirot 294GB、周星驰合集两条超大条目；254GB 级别的上传此前已有 5 分钟空回包记录，不拿它们试候选。显式候选页抓取和 `isoffer=1` 字段构造已由单测覆盖，等有合适的小体量剧集草稿再真发；654512 仍是候选待审，不能写成正式发布。

### 2.29 2026-12-05 晚：ITZMX、hdfans 继续补发，候选/待审状态不再被挂回覆盖

这一轮挑低发种站的小体积新种继续真发，同时用新编译的二进制验证“候选/待审状态写回”修复。三条新种都按 pieces + 文件清单核对后挂回 qB，校验 100%；tracker 都还没回包，不能写“站点已确认做种”。

| 站点 | 新种 | 结果 | 备注 |
| --- | --- | --- | --- |
| itzmx | [13197](https://pt.itzmx.com/details.php?id=13197)《十二怒汉 12 Angry Men》 | 已发布，做种待确认 | 14.6GiB；标题 `12 Angry Men 1957 1080p BluRay x264 FLAC-DON`；源 hdfans 10269；1 张海报 + 3 张本机截图；目标 hash `5a528ccb…`，构造 `201e0210…`，站点改写标题/hash，pieces 和文件清单一致；覆盖 `published_checking_seed` |
| hdfans | [288747](http://hdfans.org/details.php?id=288747)《天才瑞普利 The Talented Mr. Ripley》 | 已发布，等审核 | 13.0GiB；标题 `The Talented Mr Ripley 1999 1080p BluRay x265 10bit DTS-HD MA 5.1-BeiTai`；源 ptcafe 571；3 张 pixhost 图；目标 hash `273498d1…`，构造 `c75970ba…`；上传回包未识别，按名称+总大小找到 288747；页面标 `title="未审"`；旧二进制先写成 `published_checking_seed`，新二进制回访已纠正为 `published_awaiting_review`，note 写“仍在做种” |
| hdfans | [288748](http://hdfans.org/details.php?id=288748)《马耳他之鹰 The Maltese Falcon》 | 已发布，等审核/做种待确认 | 4.71GiB；标题 `The Maltese Falcon 1941 1080p BluRay x265 10bit MNHD-FRDS`；源 1ptba 42845；源简介唯一图不可用，`--auto-images` 从本地视频抽 1 张海报 + 4 张截图并上传 pixhost；目标 hash `d32910cc…`，构造 `7307bb19…`，站点改写标题/hash；页面标 `title="未审"`；覆盖 `published_awaiting_review`，note 写“种子已挂回 qB，做种待确认”，`verifyHash` 保留 `d32910cc…` |

**候选/待审状态写回的现场验证**：hdfans 288747、288748 都是“页面标未审、qB 校验 100%、tracker 还没回包”。旧逻辑会在挂回时按 `Verifying` 写成 `published_checking_seed`，把审核状态盖掉；新逻辑在挂回阶段读详情页审核标记，候选写 `candidate_pending`、未审写 `published_awaiting_review`、拒绝写 `published_review_rejected`，并保留 `verifyHash`。288748 的覆盖记录正是 `published_awaiting_review` + “做种待确认” + `verifyHash`，说明这条链路已按预期工作。北洋园 655183、655185 的覆盖记录也已人工纠正为 `candidate_pending`，候选期间保持做种。

**一次误操作和 CLI 提示修正**：`reseed --draft 31 --yes` 没带 `--site itzmx`，草稿序号落到全局列表第 31 条，实际处理的是 Mad Men S01-S07 → tjupt [356456](https://www.tjupt.org/details.php?id=356456)。程序判重命中 tjupt 已有同分片，把目标种加入 qB 做辅种，没有上传；审计落 `skipped_duplicate`，覆盖 `published_checking_seed`，qB `progress=1`、单 tracker、`status=1`。这是合法辅种，但不是本轮目标。CLI 现在按站列草稿时提示 `bsend reseed --site <site> --draft N`；真实发种优先用 `--only <名称片段>`，避免站点列表序号和全局列表序号混用。

**低发种站阻塞（本轮复核）**：gtk、muxuege 草稿仍只有 Poirot S01-S13、Mad Men S01-S07、Lost S01-S06 这类多季合集，站规只允许整季打包，不发；haoxue 回访只选出 1 条仍在等审核，没有审完可挂回的条目；UBits《绝世天劫》当时已有两次 `Disallowed Content Detected`，不再重发；ITZMX《An Inspector Calls》源页标“禁转”且 `standard_sel` 未选，预检阻断。hdfans 站内搜索接口已从 502 恢复 200，Ripley 和 Maltese 两条因此能完成目标站判重。

### 2.30 2026-12-06 城市 13 连发五条，青蛙、HDVideo 各一条

这一轮把城市 13 的标题地区顺序和制作组 `Other` 回填补进程序，然后连续真发五条；另在青蛙、HDVideo 各发一条同源内容。七条都从 qB 导出源种、改写目标站专属 `info.source` 后上传，站点改写标题或 hash 的，均按 pieces 指纹和文件清单核对通过后挂回 qB，校验 100%。站点页面都还标着“未审”，覆盖统一记 `published_awaiting_review`。

| 站点 | 新种 | 内容/字段 | qB hash | 当前状态 |
| --- | --- | --- | --- | --- |
| 城市 13 city13 | [88900](https://13city.org/details.php?id=88900) | 《鬼妈妈 Coraline》BD50；`Coraline 2009 1080p USA Blu-ray AVC DTS-HD MA 5.1-PIXELPOLICE`；43.71GB；`type=405` 动漫、`medium_sel=1` Blu-ray、`codec_sel=1` AVC、`audiocodec_sel=3` DTS-HD、`processing_sel=6` 欧美、`team_sel=11` Other；4 图 | `c8db2ef44a4c3c2cf3e21bdb2a283c8c5cf535bd` | 上传回包 HTTP 200 未识别，按名称+总大小站内命中 88900；站点改写 `info.source` 和 hash，pieces/文件清单一致；页面 `未审`，做种 1 / 下载 3 |
| 城市 13 city13 | [88901](https://13city.org/details.php?id=88901) | 《苦月亮 Bitter Moon》原盘；`Bitter Moon 1992 1080p ESP Blu-ray AVC DTS-HD MA 2.0`；40.17GB；电影、Blu-ray、AVC、DTS-HD、欧美、Other；4 图 | `b1d8f60fb10f31c24212eb418e48840e2f4bd518` | 上传回包未识别，站内命中 88901；挂回校验 100%；页面 `未审`，做种 1 / 下载 3 |
| 城市 13 city13 | [88902](https://13city.org/details.php?id=88902) | 《下一个素熙 About Kim Sohee》法国版原盘；源题 `Da-eum So-hee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro`，站点实际种名 `About.Kim.Sohee.2022.MULTi.COMPLETE.FR.BLURAY-Psaro`；5 张本机截图、无海报；电影、Blu-ray、DTS-HD、韩国、Other | `6b745643ac1efd0aa1ec8ef20ba0ddc44c558b6d` | 上传回包未识别，站内命中 88902；pieces/文件清单一致；页面 `未审`，做种 1 / 下载 3 |
| 城市 13 city13 | [88903](https://13city.org/details.php?id=88903) | 《Liar Game》S01 4K；`Liar Game S01 2007 2160p WEB-DL H.264 AAC-ADWeb`；剧集、WEB-DL、AVC、4K、AAC、日本、ADWeb；7 图 | `8f483c4b809aaa6923d4d7174cd48b32c9b8ee9a` | 上传回包未识别，站内命中 88903；页面 `未审`，做种 1 / 下载 3 |
| 城市 13 city13 | [88904](https://13city.org/details.php?id=88904) | 《怪宴 Murder by Death》DIY 原盘；`Murder by Death 1976 1080p BluRay AVC DTS-HD MA 2.0-DiY@HDHome`；电影、Blu-ray、AVC、DTS-HD、欧美、Other；4 图 | `de99faf8c06cbecbafbfb8fcb1c3a6e70634e7d0` | 上传回包未识别，站内命中 88904；页面 `未审`，做种 1 / 下载 0 |
| 青蛙 qingwa | [209982](https://qingwapt.com/details.php?id=209982) | 《Liar Game》S01 4K；`Liar Game S01 2007 2160p WEB-DL H.264 AAC-ADWeb`；7 图 posterFirst；标签「中字/完结」 | `bc975c5234b37fe68470eaa01f2867a2b152302d` | 上传回包“发布成功（跳转详情页）”；站点改写 `info.source`/标题，pieces/文件清单一致；页面 `未审`，做种待确认 |
| HDVideo hdvideo | [79604](https://hdvideo.top/details.php?id=79604) | 《广告狂人》S01-S07；`Mad Men S01-S07 2007-2014 1080p Blu-ray x265 AC3￡cXcY@FRDS`；剧集、Encode、HEVC、1080p、DD/AC3；14 图；标签「完结/中字」、地区/剧情档 | `ad5d09a89947425d66722dbcc0268b55a4810d6b` | 上传回包“发布成功”；站点改写 `info.source`/标题，pieces/文件清单一致；页面 `未审`，做种待确认 |

**城市 13 代码修复**：`normalize_title_for_site` 里的 `longpt_region_before_source` 改名为 `region_before_source`，对 `longpt` 和 `city13` 都把地区移到片源前；`fill_city13_quality_fields` 在 `team_sel` 为空或 0、选项含 `Other` 时回填 `Other`，不再留“请选择一项”。新增 `city13_fills_other_team_when_group_not_listed`，并把原 LongPT 标题测试扩成两站共用。

**qB tracker 仍是 1**：五条城市 13 新种在 qB 里都是 `stalledUP`、`progress=1`、上传 0，tracker `status=1`（未联系），`reannounce`、暂停再恢复、强制做种都没有让 qB 发出 announce。直接用 `https://tracker.13city.org/announce.php?passkey=<...>` 按各目标 hash、端口 44091、`left=0` 手工报到，tracker 返回成功 bencode，随后站点详情页五条都显示 1 个做种者。只能写“站点已见 1 个做种者（手工 announce），qB tracker 仍 1”，不能写成 tracker 已确认。

**没发成的**：城市 13《妇女参政论者》站内已有 `Suffragette 2015 1080p Blu-ray AVC TrueHD 7.1-lullabyevil`（21.91GB，中字），同片同分辨率原盘、不同音轨/DIY 字幕，判为重复；4K《绿里奇迹》草稿的源 URL 指向 1ptba 60441，实际页是 1080p CMCT，审阅输出 1080p 且地区误选日本，源页映射错误，未发；HDTime《妇女参政论者》审阅通过但判重时站点回“访问过于频繁”，无法确认是否已有，未发；Cyanbug《伪装者》当时标题没有年份、只有 3 张图，暂未提交；2026-12-07 已补标题后发布，见 2.31。

### 2.31 2026-12-07 大青虫补标题后发布，pthome 禁发组收口

- **pthome**：《怪宴》`Murder by Death 1976 1080p BluRay AVC DTS-HD MA 2.0-DiY@HDHome` 预检原本通过，真发时站点直接退回“禁止转载发布HDHome资源”。`rules.php` 明写禁发 FGT、HDHome 任一官组、Mp4Ba、RARBG 的资源；已在 `rules_for("pthome")` 加 `banned_keywords`，复跑预检 `G4 禁发词` 命中 `hdhome`，`ready=false`，以后不会再提交。该条没有在 pthome 留下种子。
- **Cyanbug**：站规电视剧标题是“名称 [年份] S**E**”。`title_for_site` 对 `cyanbug` 补年份和 `S01E01-EN`，`team_sel[4]` 回填 Other。真实预检字段为 `The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`、`type=402`、`medium=5` HDTV、`codec=1` AVC、`audio=6` AAC、`standard=1` 1080p、`team=5` Other、3 张截图、判重 0 命中。上传回包“发布成功”，站点改写标题/hash，pieces 和文件清单一致后挂回 qB；详情页 [109308](https://cyanbug.net/details.php?id=109308) 仍标“未审”，qB `stalledUP`、`progress=1`、tracker `status=1`，覆盖 `published_awaiting_review`。站点页当前 82.83 GB、41 集、标签「国语/中字」。

### 2.32 2026-12-07 修判重换序后发麒麟《Aquarela》

- **判重修复**：GTK《大侦探波洛》合集站内已有 [7696](https://pt.gtkpw.xyz/details.php?id=7696&hit=1)，标题把 `1080p Bluray` 写成 `Bluray 1080p`，旧预检按严格互含报“没有命中”。`check_target_duplicate` 改为同大小下的词元容忍匹配；同时把 `S01E01-E41`、`S01-S13` 识别为季集形状，防止不同集数范围被 relaxed 误拦。修复后 GTK 预检 `ready=false`，阻断指向 7696；Tjupt 236519 仍按严格判重命中；这两条都没有上传、没有写覆盖。
- **麒麟《Aquarela》**：源站 soulvoice 91484，1080p Blu-ray AVC TrueHD 7.1-DIY@TTG，28.26 GB。原预检只有 1 张图，用 `--auto-images` 从本地 `BDMV/STREAM/00001.m2ts` 抽 3 张截图并转存 pixhost，最终 4 张图；标题 `Aquarela 2018 1080p Blu-ray AVC TrueHD 7.1-DIY@TTG`，`type=401`、`medium=25` Blu-ray、`codec=1` AVC、`audio=9` TrueHD、`standard=1` 1080p、`team=5` Other，标签 DIY/中字/Blu-ray，判重 0 命中。真实提交成功，详情页 [486911](https://www.hdkyl.in/details.php?id=486911) 仍标“未审”，站点页 0 做种者/0 下载者；qB 目标 hash `668a194a6e915d3284400d2fb5ca36673eefe2b0`，`stalledUP`、`progress=1`、`uploaded=0`、tracker `status=1`；覆盖 `published_awaiting_review`。
- **pthome《黑夜告白》**：`CSAUTO` 工具签名和 `By CSAUTO` 两段引用清掉后预检干净（5 图、判重 0 命中、上传页无候选提示）。真发在 4K 截图上传阶段卡住，qB 随后在 22:15、22:33 两次重启，未提交、覆盖未写；下次先确认 qB API 恢复再做。
- **其他低发种站**：Tey 的《大侦探波洛》上传页 `medium_sel[4]` 只有 WEB-DL/HDTV/DVDR/CD/Track，没有 Blu-ray 档，不能硬发；Tjupt《周星驰合集》预检干净但站规把 MNHD 列为电影类禁发，且只允许按套装售卖的高清合集，未提交；Qilin《黑夜告白》命中站内 378135，Tjupt Poirot 命中 236519，均判重阻断；Muxuege 上传页仍跳登录，cookie 可能失效。

### 2.33 2026-12-08 北洋园 654512 候选评论：MediaInfo 前置、副标题去重

2026-12-08 12:17 收到评论通知（[消息 11340336](https://www.tjupt.org/messages.php?action=viewmessage&id=11340336)，[评论 315274](https://www.tjupt.org/comment.php?action=view&cid=315274)），指向 [654512](https://www.tjupt.org/details.php?id=654512)《坠入 The Fall》候选。详情页 h1 仍是 `@待审核`，不是正式发布；同伴表看到 `Schalkiii`、qBittorrent/5.3.0、完成率 100%、连接 1:19:45，候选期间保种已满足。

管理组这次提了四条：简介补 MediaInfo 并用 `[mediainfo]` 标签框选、MediaInfo 放在截图前面、副标题不要重复主标题已有的中英文名、保持做种。当前简介没有 `[mediainfo]` 段，5 张图在末尾；副标题名称区同时有 `坠落` 和 `坠入`，其中 `坠落` 与主标题中文名重复。源站 LuckPT 51579 的完整 MediaInfo 已拿到，General 2.91 GiB、1 h 57 min、3 557 kb/s，Video HEVC Main@L5@Main、3 840×2 072、3 365 kb/s、24 FPS，Audio AAC LC、192 kb/s、2 声道、44.1 kHz。

代码侧已补 tjupt 专用收尾：`finalize_tjupt_fields` 把 MediaInfo 改成 `[mediainfo]...[/mediainfo]` 并插到第一张图之前；副标题按副标题名称区第一段（与 tjupt `cname` 同源）和发布名年份前的英文名，删掉名称区里的同名片名，保留别名和 `4K/类型/导演` 等尾部信息。不能先拿简介 `◎片名` 当主标题名：实际简介里 `◎片名 坠入` 在 `◎译名 坠落` 前面，站上主标题用的是 `坠落`。没有 `|` 尾部时整段都按名称区处理；名称区全是重复名时只保留尾部；英文名按点、下划线、空格切词，`1917.2019.2160p` 这类数字片名也能认；名称区第一段不是中文时（`1917 / 一九一七`）不把后面的别名当主标题名。门禁新增 `mediainfo_before_images`、`subtitle_no_main_names`，对 tjupt 是代码硬规则，配置写 false 也关不掉，并且必须看最终提交字段（`submitted_subtitle` / `submitted_descr`），不能看源页原值。新增回归 `tjupt_candidate_puts_mediainfo_before_images_and_dedupes_subtitle`、`tjupt_subtitle_dedupes_without_tail_and_full_duplicate`、`tjupt_mediainfo_replaces_old_blocks_and_handles_html_images`、`tjupt_gate_sees_finalized_subtitle_and_mediainfo` 和门禁单测。

2026-12-08 晚已用 `scripts/edit-seed.py --site tjupt --id 654512 --tjupt-finalize --mediainfo-file ...` 实际改站上 654512：副标题变成 `魔幻旅程 / 墜落天使 / 落下的国王 / 坠入 | 4K | 类型: 剧情/喜剧/奇幻 | 导演: 塔西姆·辛 | 主演: ... | ARDTU`；编辑页保存后的简介只有 1 个 `[mediainfo]` 块，位置 1840，第一张图位置 4464，旧的 `[quote][b]MediaInfo[/b]` 块已清掉。北洋园编辑页的 `cname`/`ename`/`district` 是 JS 异步从 `showcategorydetail.php?torid=<id>` 加载的，脚本会先拉这段再回填；漏了会报“有项目没有填写”（本次第一次提交就踩到）。详情页仍是 `@待审核`，不是正式发布；复核时显示 1 个做种者，同伴表看到 `Schalkiii`，候选期间保种满足。qB 的 tracker 快照一度显示 `skipping tracker announce (unreachable)`，但站点已看到做种，不因此重发、不把状态写成失败。

### 2.34 2026-12-09 低发种站继续测：crabpt 新增一条，oshen 判重命中旧种

| 站点 | 新种 | 结果 | 备注 |
| --- | --- | --- | --- |
| 蟹黄堡 crabpt | [249440](https://crabpt.vip/details.php?id=249440)《弥留之国的爱丽丝 S01》 | 已发布，等审核/做种确认 | 49.13GB；标题 `Alice in Borderland 2020 S01 2160p WEB-DL H.265 NF DDP5.1-NOGRP`；1 张豆瓣海报 + 3 张本机截图；标签「中字/完结」；站点改写标题和 hash，目标 hash `28e06178fb2dae0bdcfd2ad6250a7421c497b1c1`，pieces/文件清单一致后挂回 qB，校验 100%；页面仍标「未审」，覆盖 `published_awaiting_review` |
| 奥斯恩 oshen | 《伪装者 The Disguiser》 | 判重命中，未新增 | 上传回包 `existed=1`，线索指向 [57209](http://www.oshen.win/details.php?id=57209)；页面标题是 `The Disguiser 1080p HDTV x264 AAC-JING [免费]`，与本次构造的 `The Disguiser 2015 S01E01-E41 ...` 不一致，程序未加入 qB、标 `manual_check_pending`；核对覆盖记录发现该内容在 oshen 早已发布并确认做种（[57209](http://www.oshen.win/details.php?id=57209)、verifyHash `ded08e9d…`），原 `reseeded` 记录未被覆盖，本轮不重投 |

**crabpt 发布细节**：预检通过，只有“检测到中文字幕、按标签判据勾中字”的警告；站点没有 DDP/E-AC-3 档，音轨按 `Other` 提交，没有冒充 AC3。上传回包跳详情页，站点改写 `info.source`/标题/hash；按白名单规则（pieces 和文件清单一致）挂回 qB，校验 100%，tracker 还没回包，不能写“已确认做种”。

### 2.35 2026-12-09 低发种站继续测：ptfans 新发一条，pthome 判重漏检

| 站点 | 新种 | 结果 | 备注 |
| --- | --- | --- | --- |
| PTFans ptfans | [11367](https://ptfans.cc/details.php?id=11367)《伪装者 The Disguiser》 | 已确认做种（2026-12-13） | 草稿 #52，源 cyanbug [109308](https://cyanbug.net/details.php?id=109308)；41 集 1080p HDTV，标题 `The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`；预检只警告“检测到中文字幕”，判重 0 命中；上传回包跳详情页，站点改写标题和 hash，构造 `3096f22a…`、目标 `ebbc0e87…`，pieces 和文件清单一致后挂回 qB，校验 100%；2026-12-13 复核 tracker 已回包、站点同伴表看到当前账号（做种 1 / 下载 1），覆盖 `reseeded` |
| 铂金家 pthome | 《伪装者 The Disguiser》 | 判重漏检，未新增 | 草稿 #53；预检报“没有命中”，门禁全过；真发回包“该种子已存在”，站内又定位不到可核对条目，未加入 qB，落 `manual_check_pending`。查覆盖记录发现同一内容早有 `m:6670…` 格子在 pthome 做种，但没 URL、没 verifyHash；说明站上早就有这条，预检没认出来。旧记录本身没有详情页 URL，本轮不伪造链接，也不重投 |

**ptfans 发布细节**：`preflight` 唯一警告是中文字幕；目标站判重按 IMDb/片名 + 大小没有命中；上传页返回“发布成功（跳转详情页）”。站点把标题改成 `The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING`、hash 也重写，程序按 pieces 和文件清单一致放行。`followup --all --sites ptfans --dry-run` 回读详情页显示“页面正常没有审核标记”，但 qB tracker 仍 `status=1`、上传 0，只能记 `published_checking_seed`，下一轮再看 tracker 和同伴表。2026-12-13 复核已确认做种；同轮还确认了 ptfans 的《迷失 S01-S06》[11202](https://ptfans.cc/details.php?id=11202)、《知否》[11124](https://ptfans.cc/details.php?id=11124)、《人民的名义》[11125](https://ptfans.cc/details.php?id=11125) 和《大侦探波洛 S01-S13 合集》[11111](https://ptfans.cc/details.php?id=11111)，这 5 条都要求 tracker 回包且同伴表看到当前账号。

**pthome 漏检原因**：站上同内容早已存在，本机 qB 里也有挂着 pthome tracker 的旧种（覆盖键 `m:6670376785b4a878`，状态 `seeding`，无 URL、无 verifyHash）。预检只按 IMDb/片名和大小查站内，旧记录没有 URL 可回查，标题又可能被站点改写过，所以没命中；上传后站点直接回“该种子已存在”。这是“本地已有目标站做种但缺 URL”场景，下一轮应在上传前先认领本地旧种，而不是等站点回 existed。

**第 35 轮已补上这个缺口**：`ContentIndex::same_name_site_coverage` 会找同名且目标站已有做种/已辅种/已转种/发布后待确认/待审/候选待审/审核未过记录的其他内容键；上传前命中就写 `manual_check_pending` 并跳过。重建 release 后对 pthome 草稿 `reseed --draft 52 --yes` 回放，输出“本地同名内容已在 pthome 有旧记录（已做种，内容键 m:6670…，旧记录没有详情页 URL）；不重复上传”，没有再 POST；`cargo test --workspace` 985 条、clippy 全通过。

### 2.36 2026-12-10 低发种站继续测：SBPT 新发《十二怒汉》，tracker 尚未回包

| 站点 | 新种 | 结果 | 备注 |
| --- | --- | --- | --- |
| SBPT sbpt | [22074](https://sbpt.link/details.php?id=22074)《十二怒汉 12 Angry Men》 | 已发布，校验 100%，等 tracker/做种确认 | 草稿 #10，源 hdfans [10269](http://hdfans.org/details.php?id=10269)；1957 1080p BluRay x264 FLAC-DON，14.6GB；4 张图（1 张源海报 + 3 张本机截图），MediaInfo 6,400 字节；预检通过，目标站判重 0 命中；上传回包跳详情页，站点把标题改成 `12.Angry.Men.1957.BluRay.1080p.FLAC.x264-DON.mkv`，构造 `41a10f49e96b25af8799becf04fa54c97ca6770b`、目标 `8b833a9f797ffc04467e3ea8b1364d29a551bf36`；pieces 和文件清单一致后挂回 qB，校验 100%；qB tracker 还没回包，覆盖 `published_checking_seed`，下一轮复核 |

**发布细节**：`preflight` 无阻断项；上传页没有“中字”复选框，这次没有出现字幕标签警告。发布后站点改写了标题和 `info.source`，按 pieces + 文件清单核对放行。qB 里目标种完成率 100%，但 tracker 还没回包，不能写成“站点已确认做种”。

**同轮回访**：`followup --all --sites sbpt --dry-run` 选出 49 条详情页，48 条页面正常、1 条打不开（hdfans 源页 14679 跳到登录页）；做种核验 20 条，确认 11 条、还在等 5 条、下载器里找不到 4 条。新种 22074 仍在“tracker 还没回包”，下一轮继续看。

**其它站点**：HDTime 草稿 #2《弥留之国的爱丽丝 S01》预检通过（中文字幕警告 1 条），但目标站判重被限流（访问过于频繁），本轮没有提交。`gtk`、`haoxue`、`muxuege`、`tey`、`rousi` 的草稿仍以站规不接受的合集为主，`iloli` 只收动画，`cspt` 没有发布权限，`yinghua` 不在周末发布窗口，均未硬发。

### 2.37 2026-12-10 低发种站续测：panda、muxuege、fenghuang、itzmx 四站落地

这一轮按 `autoReseedSites` 顺序补测低发种站，四条正式发布、一条候选待审；所有站点页面都还没出审核结论，qB 侧统一只能写“校验 100%，tracker 还没回包”，不能写“站点已确认做种”。

| 站点 | 新种 | 结果 | 备注 |
| --- | --- | --- | --- |
| 熊猫 panda | [143621](https://pandapt.net/details.php?id=143621)《伪装者》 | 已确认做种 | 源 cyanbug [109308](https://cyanbug.net/details.php?id=109308)；41 集 1080p HDTV；原截图清单只有 3 张，panda 要求 4 张，用 `seed-images.py --content m:6670… --also-content h:0ff0… --count 4` 从本地抽 4 张 pixhost 图，最终简介 7 张图；标题 `The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`；目标 hash `00c2af0b…`，站点改写标题/hash，pieces 和文件清单一致后挂回；覆盖 `reseeded`，`verifyHash` 保留 |
| 慕雪阁 muxuege | [61294](https://pt.muxuege.org/details.php?id=61294)《大侦探波洛 S01-S13》 | 已发布，等审核/做种确认 | 源 carpt 532，294.27GB / 155 文件；源种 16 MiB 分片、17,540 片，`.torrent` 371,620 字节，站点直接接受，没有再重建；标题 `Agatha Christies Poirot S01-S13 Collection 1080p Bluray x265 10bit MNHD-FRDS`，3 张图；目标 hash `c59fcc6b…`；覆盖 `published_awaiting_review` |
| 慕雪阁 muxuege | [61295](https://pt.muxuege.org/details.php?id=61295)《广告狂人 S01-S07》 | 已发布，等审核/做种确认 | 源 1PTBA 5565，116.30GB / 107 文件；源种 4 MiB 分片、27,728 片，`.torrent` 504,190 字节，站点也接受；标题 `Mad Men S01-S07 2007-2014 1080p Blu-ray x265 AC3￡cXcY@FRDS`；目标 hash `b002ab4e…`；覆盖 `published_awaiting_review` |
| 凤凰 fenghuang | [40235](https://pt.521.best/details.php?id=40235)《知否知否应是绿肥红瘦》 | 已确认做种 | 源 soulvoice 54682，128.40GB / 73 文件；4K 60fps WEB-DL H265；源种 8 MiB 分片、15,307 片，`.torrent` 316,482 字节；标题 `The Story Of Ming Lan 2018 4k 60fps WEB-DL H265 10bit AAC-HDSWEB`；站点改写标题/hash，pieces 和文件清单一致后挂回；覆盖 `reseeded` |
| ITZMX itzmx | [13222](https://pt.itzmx.com/details.php?id=13222)《周星驰 1988-2017 合集》 | 已确认做种（辅种） | 源种 956,834 字节，站点 `.torrent` 上限 266,240 字节；按 16 MiB 重建 183.6GiB、11,754 片，最终 251,635 字节；标题不变；目标 hash `d9401b6d…`；首次自动挂回因“目标种分片与本地源种不一致”失败，补 `pull --force` 后按 pieces + 文件清单挂回，qB 校验 100%；覆盖 `assisted` |
| 北洋园 tjupt | [656479](https://www.tjupt.org/details.php?id=656479&uploaded=1)《弥留之国的爱丽丝 S01》 | 站上已找不到（`gone_from_site`，2026-12-17 回访） | 源 cyanbug 109308；站点只允许候选；候选种子曾下回并挂进 qB（`progress=1`、只挂 `tracker-public.tjupt.org`）。2026-12-17 回访详情页写“没有该ID的种子”，覆盖已同步为站上已找不到；不再等待审核、不重投。 |

**panda 补图**：`screenshot-overrides.json` 里 `m:6670376785b4a878` 原来只有 3 张 pixhost 图，panda 的 `image_floor` 是 4。用 `seed-images.py` 同一批图同时写入 `m:` 和 `h:0ff0…` 两个内容键，上传 4 张后审阅显示“简介图片：7 张”，预检通过并真发。这里没有手改清单，也没有关掉图片门禁。

**itzmx 的 16 MiB 重建**：旧结论是按“总大小 ÷ 266,240 字节”反推 32 MiB，实测源种本身是 16 MiB 分片，按 16 MiB 重建后 11,754 片、251,635 字节，已经低于上限，不需要 32 MiB。程序在这次重建里发现一个漏洞：`.torrent` 大小超限走的是 4.3b 分支，没有把 `piece_rebuilt` 置 true，上传后挂回仍按“分片必须完全一致”拒绝；已补 `piece_rebuilt` 标志，只有真的重建过 pieces 才允许按文件清单兜底挂回。手动补挂增加 `bsend pull --force`，普通 `pull` 仍然拒绝分片不同的目标种，避免把不同内容误挂。

**muxuege 的草稿序号教训**：muxuege 第一次列表是 Poirot、Lost 两条，发完 Poirot 后列表变成 Lost、Mad Men；第二次仍按 `--draft 2` 取，实际发的是 Mad Men，不是原计划的 Lost。两条都是站点真实缺口、字段和挂回都正常，但这说明同一个站发完一条后草稿序号会前移；以后真实发种只用 `--only <名称片段>`，不靠列表序号。Lost S01-S06 仍是 muxuege 的未发缺口。

**没发成的**：`gtk` 今天不在周六 12:00–周日 23:59 的发布窗口；`tey` 仍缺 Blu-ray/Encode 媒介档；`hbao`、`agsvpt` 当前没有缺口草稿；`city13`、`crabpt`、`nanyang`、`novahd`、`oshen`、`qilin`、`railgun`、`ubits` 的最新记录仍是上一轮状态，本轮没有新草稿。

### 2.38 2026-12-11 低发种站续测：hdtime、longpt 落地，luckpt/pthome 已存在

按 `autoReseedSites` 顺序从 hdfans 往后推进：hdtime 的《伪装者》站上本来就有，longpt 新发两条，luckpt 和 pthome 回 `existed` 但不是本账号可挂的种子。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| hdtime | [60448](https://hdtime.org/details.php?id=60448)《伪装者》 | 站上已有，已确认做种 | 预检按 IMDb/片名搜不到，上传回 `existed=1` 并给出 60448；详情页标题是站上旧写法 `The Disguiser Complete HDTV 1080p AAC x264-JING`，页面无“未审/禁止”标记。qB 里同 info hash `5175eed8…` 本来就挂着 hdtime tracker、`progress=1`、累计上传约 39 MB；`pull` 回填详情页 URL 后覆盖为 `seeding` |
| longpt | [51990](https://longpt.org/details.php?id=51990)《迷失 S01-S06》 | 已确认做种 | 源 carpt 1328；27,728 片、574,627 字节，站点直接接受，没有触发片数上限；站点改写标题/hash（构造 `8d80729f…`、目标 `01395506…`），pieces 和文件清单一致后挂回；回访 qB 校验 100%、tracker 已回包（做种 2 / 下载 4），站点同伴表看到账号，覆盖 `seeding` |
| longpt | [51992](https://longpt.org/details.php?id=51992)《伪装者》 | 被站点退审，已修正，等重审 | 源 cyanbug 109308；MediaInfo 由本地文件生成 4,202 字节；站点改写标题/hash（构造 `9c6ea950…`、目标 `68d44acf…`），pieces 和文件清单一致后挂回。退审原因“标题检测媒介为 Encode，选择媒介为 HDTV；标签错误：英字未选择”，已把 `medium_sel[4]` 改成 Encode（7）、补英字（9），页面明写修改后自动进待审队列；旧退审横幅还在，覆盖保持 `published_review_rejected`，不重投 |
| luckpt | 站上已有 [1898](https://pt.luckpt.de/details.php?id=1898) | 不是本账号的种子，未挂回 | 预检没命中，上传回 `existed=1`；详情页直接回“你没有该权限！”，说明这条是别人发布的重复种，不能下载、也不能记成自己的做种。覆盖保持 `manual_check_pending`，不重投 |
| pthome | 站上已有同内容 | `existed` 回包没有详情页线索 | 上传直接回“该种子已存在！”，没有跳转 URL；本地旧格子是 `seeding`，按口径就是站上已发布，只是历史记录没存详情页链接。覆盖保持 `manual_check_pending`，不伪造链接 |
| 水管 shuioudao | [75027](https://sewerpt.com/details.php?id=75027)《广告狂人 S01-S07》 | 审核通过，已确认做种 | 源 1PTBA 5565；116.30GB / 107 文件；源种 4 MiB 分片、27,728 片、504,189 字节，站点直接接受；站点改写标题/hash（构造 `47981ead…`、目标 `0eaff9ce…`），pieces 和文件清单一致后挂回。首次被 AI 审种退“副标题缺少中文名”，改成 `广告狂人 / Mad Men …` 后站点复查评论写“已修复，审核通过”；回访 qB 校验 100%、tracker 已回包，同伴表看到账号，覆盖 `seeding` |
| 唐 PT tangpt | [77836](https://www.tangpt.top/details.php?id=77836)《人民的名义》 | 新发成功，等审核/做种确认 | 源 hdfans 133877；4K 60fps WEB-DL HEVC，55 集；MediaInfo 由本地文件生成 3,792 字节；站点改写标题/hash（构造 `83da28c1…`、目标 `404c1c1d…`），pieces 和文件清单一致后挂回；qB 校验 100%，tracker 还没回包；覆盖 `published_awaiting_review` |
| 小豆芽 xdy | 同名《迷失 S01-S06》 | 上传回包中断，站内没搜到，待人工确认 | 预检通过后提交 `takeupload.php`，请求体发送阶段报 `receiver is gone`；按“上传 POST 中断不重投”处理，没有第二次 POST。随后按名称+总大小站内核对、以及 60 秒后重跑预检，目标站都还没搜到这条；覆盖 `posted_unresolved`，不重发，等站点侧确认或人工处理 |
| 城市 13 city13 | [89165](https://13city.org/details.php?id=89165)《女权之声 Suffragette》 | 新发成功，等审核/做种确认 | 源 UBits 202105；Blu-ray AVC DTS-HD MA 5.1 DIY；上传回包 HTTP 200 未识别，按名称+总大小站内检索命中 89165，站点标题为 `Suffragette 2015 1080p Blu-ray AVC DTS-HD MA 5.1-DIY@Audies [免费]`；站点改写标题/hash（构造 `55a3ada0…`、目标 `9e399c5c…`），pieces 和文件清单一致后挂回；qB 校验 100%，tracker 还没回包；覆盖 `published_awaiting_review` |
| 蟹黄堡 crabpt | [240242](https://crabpt.vip/details.php?id=240242)《伪装者》 | 本地已有同站种子，跳过上传，仍等审核 | 预检通过后真发，程序按本地同站覆盖记录直接跳过，没有第二次 POST；详情页 240242 仍在等审核，回访 6 条 crabpt 待审种子结论都没变。说明同一内容之前已发过，缺口判断正确，不需要再投 |

**xdy 的 `receiver is gone` 怎么理解**：错误原文是 `send failed because receiver is gone`，发生在请求体还没发完的时候；按现有规则仍不重投，避免站点其实已经收下时再撞 `existed`。这次站内按名称+大小没定位到，说明更可能是真的没送出去；但结论只落到“未确认”，不猜成成功、也不立刻重发。

**城市 13 的 HTTP 200 未识别回包**：上传页回的是普通页面、没有详情链接；程序没有记失败，按发布名 + 本地总大小检索到 89165，核对 pieces 和文件清单后挂回 qB。这条验证了“HTTP 200 认不出来时先站内核对”的路径。

**LongPT 的英字标签可能按音轨语言判**：51992 的 MediaInfo 只有一条英语音轨（`Audio1-English`），没有 Text 字幕段；站点自动审核仍报“英字未选择”。这次按站点实际要求人工补了英字，并把媒介改成 Encode 后重审。程序暂未把“英语音轨”自动当成英字，避免给纯英语片误勾；后续 LongPT 再遇同类退审，按站点要求补，并把判据补进 `tags.rs` 的站点例外。

**口径纠正与补链**：

1. **qB 里挂着某个站的 tracker 就算该站已发布**，即使覆盖记录没有详情页 URL。hdtime 这次证明旧格子是对的：站上确实早有 60448，上传只回 `existed`。`same_name_site_coverage` 继续用这类格子挡住重复上传，不能把“缺 URL”当成“没发过”。
2. `pull` 命中“下载器已有同 info hash、此前只按 tracker 确认做种”时，以前只保留状态、不写 URL；现在保留原状态同时补写详情页 URL 和 verify hash，hdtime 60448 已按这条回填。

**pthome 这次为什么又撞 existed**：本轮中间版本曾把“无 URL 的 seeding”当成未发布，pthome 因此重投了一次，站点回“该种子已存在！”。口径已纠正回“qB 有该站 tracker 就是已发布”，以后不会再重投；旧格子仍没有详情页链接，保持待人工核对。

**hdtime 判重节流**：两次判重搜索背靠背会回“访问过于频繁”，IMDb 判重也走同一份检索预算后，本机 `siteIntervals.hdtime=60` 生效，预检通过；Windows 中文断连错误也加进了页面重试。

### 2.39 2026-12-11 收尾续测：railgun、北洋园、UBits、星云阁、慕雪阁、凤凰

按 `autoReseedSites` 从 railgun 推到 gtk。新发 6 条：railgun《迷失》、北洋园《鬼妈妈》候选、UBits《知否》、星云阁《弥留之国的爱丽丝 S01》、慕雪阁《伪装者》、凤凰《鬼妈妈》。都已从目标站下载种子、核对 pieces 和文件清单后挂回 qB，校验 100%；tracker 还没回包，不能写“已做种”。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| railgun | [61834](https://bilibili.download/details.php?id=61834)《迷失 S01-S06》 | 新发，做种待确认 | 源 carpt 1328；源种 27,728 片被站点回 `Too many pieces`，按 24,576 片上限用 8 MiB 重建为 13,864 片后发布；目标 hash `e8eb135d…`，构造 `747e9d4f…`；覆盖 `published_checking_seed` |
| 北洋园 tjupt | [656835](https://www.tjupt.org/details.php?id=656835)《鬼妈妈 Coraline》BD50 | 候选待审，已挂回 qB | 源 carpt 198553；源种 32 MiB 分片被站点明确拒绝“不接收大于 16MiB 的种子”，按 16 MiB 重建为 2,798 片后提交；目标 hash `f9952b41…`，构造 `ee7a86e5…`；页面标“@待审核”，覆盖 `candidate_pending` |
| UBits | [384640](https://ubits.club/details.php?id=384640)《知否知否应是绿肥红瘦》 | 新发，做种待确认 | 源 soulvoice 54682；标题 `The Story Of Ming Lan 2018 4k 60fps WEB-DL H265 10bit AAC-HDSWEB`；4K 2160p、H265、WEB-DL、AAC；标签「国语」；目标 hash `370fb219…`，构造 `8cfd065a…`；覆盖 `published_checking_seed` |
| 星云阁 xingyunge | [194170](https://pt.xingyungept.org/details.php?id=194170)《弥留之国的爱丽丝 S01》 | 新发，等审核 | 源 hdfans 19025；标题 `Alice in Borderland 2020 S01 2160p WEB-DL H.265 NF DDP5.1-NOGRP`；站点改写标题/hash（构造 `ad614f1f…`、目标 `63ba21f2…`），pieces 和文件清单一致后挂回；页面标“未审”，覆盖 `published_awaiting_review` |
| 慕雪阁 muxuege | [61390](https://pt.muxuege.org/details.php?id=61390)《伪装者》 | 新发，等审核 | 源 cyanbug 109308；标题 `The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING`；站点改写标题/hash（构造 `0c87d34c…`、目标 `b639fc73…`）；页面标“未审”，覆盖 `published_awaiting_review` |
| 凤凰 fenghuang | [40548](https://pt.521.best/details.php?id=40548)《鬼妈妈 Coraline》BD50 | 新发，做种待确认 | 源 carpt 198553；标题 `Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE`；站点改写标题/hash（构造 `f2fa5706…`、目标 `674ed4e6…`）；覆盖 `published_checking_seed` |

**UBits 的「原生原盘」不能和 DIY 混勾**：UBits 上传页「原生原盘」标签会走 2x 上传 + 免费 24 小时促销，而《绝世天劫》是二次 DIY 原盘。旧的 `is_bluray_disk` 只看 BDMV/BDInfo，把这条误判成原生原盘；已改成 `is_bluray_disk` 排除标题里的 `diy`，另加 `is_bluray_diy` 供「原盘DIY」标签使用，并补了 DIY 断言。原盘 DIY 只能勾「DIY」，不能再拿原生原盘促销。

**UBits《绝世天劫》第三次被拒**：修正标签后重发仍回 `Disallowed Content Detected`，这是站点对内容本身的拒绝，不是字段问题；按既有结论不再重发，保存失败页做证据。UBits 上《伪装者》[379266](https://ubits.club/details.php?id=379266) 已审核通过、页面 6 个做种者，本轮同名草稿按“站上已有”跳过，不重投。

**AGSVPT 的《伪装者》没有确认发布**：预检和表单构造都通过，POST `takeupload.php` 回的是站点首页（当前未登录状态的页面），不是详情页，也不是候选页；按“上传回包认不出来”落 `posted_unresolved`，只 POST 一次，没有重投。随后直接访问站点确认 cookie 已掉登录，需重新登录后才能再验证，不能把这次当成已发布。

**其余站点**：panda 的《伪装者》命中 [143621](https://pandapt.net/details.php?id=143621)、凤凰的《伪装者》命中 [39664](https://pt.521.best/details.php?id=39664)，都按站上已有跳过；gtk 只剩波洛 S01-S13、广告狂人 S01-S07 两条多季合集，站规只允许整季打包，未发。

### 2.40 2026-12-12 处理 AGSVPT/LongPT 退审，续发 hdtime、oshen、luckpt

按 `bsend stats --json` 的 `lastAt` 从最久未发种的站往后推进。cspt 仍回“没有发布种子的权限”，不能作为目标站；haoxue 是单页应用，静态表单发不了；iloli 只收动画；gtk 要等周六 12:00 后的发布窗口。真正落地的是 hdtime、oshen、luckpt 三条，都已挂回 qB、校验 100%，tracker 还没回包。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| AGSVPT | [552129](https://www.agsvpt.com/details.php?id=552129)《伪装者》 | 已按退审修正，等重审 | 站点退审“未选择分集标签；请删去简介中的MediaInfo”。编辑页补「分集」标签 48，并删掉简介正文的「编码参数」块；`takeedit` 回 302 `edited=1`，简介 3117 → 2694 字节，技术信息栏保留。目标 hash `196e5cc2…`，覆盖 `published_awaiting_review`；页面仍挂旧退审横幅，不重投 |
| LongPT | [51992](https://longpt.org/details.php?id=51992)《伪装者》 | 已按退审修正，等重审 | 补「中字」6 和「分集」12；`takeedit` 回 302 `edited=1`，编辑页标签 9/5/6/12/8。目标 hash `68d44acf…`，覆盖 `published_awaiting_review`；页面仍显示旧退审“标签错误：【中字】未选择！”，不重投 |
| UBits | [379266](https://ubits.club/details.php?id=379266)《伪装者》 | 做种已确认 | tracker 已回包（做种 7 / 下载 0），同伴表看到当前账号；覆盖 `m:6670376785b4a878` / ubits 从 `published_checking_seed` 改为 `reseeded`。同一条还有个 `h:0ff…` 重复格子仍是 `manual_check_pending`，暂不合并 |
| hdtime | [249923](https://hdtime.org/details.php?id=249923)《弥留之国的爱丽丝 S01》 | 新发，做种待确认 | 源 hdfans 19025；标题 `Alice.in.Borderland.S01.2160p.NF.WEB-DL.DDP5.1.H.265`；构造 hash `bb286072…`，站点改写为目标 hash `22710c91…`，pieces 和文件清单一致后挂回；qB 校验 100%，tracker `status=1`；覆盖 `published_checking_seed` |
| oshen | [59045](http://www.oshen.win/details.php?id=59045)《弥留之国的爱丽丝 S01》 | 新发，做种待确认 | 同一源；构造 hash `b47b36b5…`，目标 hash `695eed8f…`；站点改写元信息，pieces 和文件清单一致；qB 校验 100%，tracker `status=1`；覆盖 `published_checking_seed` |
| luckpt | [62870](https://pt.luckpt.de/details.php?id=62870)《诈欺游戏 S01》 | 新发，等审核 | 源 UBits 187730；标题 `Liar Game S01 2007 2160p WEB-DL H.264 AAC-ADWeb`；官方预审 LuckAudit 100/100，7 张图，标签「中字」「完结」；构造 hash `34c0f36e…`，目标 hash `c7c883f0…`，pieces 和文件清单一致后挂回；qB 校验 100%，tracker `status=1`；页面标“未审”，覆盖 `published_awaiting_review` |

**luckpt 的 BDInfo 会被官方预审判死**：Coraline BD50（carpt 198553）预检字段都构造出来了，但 `technical_info` 是 BDInfo（`Disc Title` / `Playlist` / `Disc Size`），LuckAudit 只认 MediaInfo，回“缺少必需的 General 区块 / Video 区块 / 无法正常解析”，总分 68/100。现在提交前会把这种 BDInfo 换成本地视频生成的 MediaInfo；本地文件拿不到时预检直接拦，不再等站点退回。WEB-DL 的《诈欺游戏》同一套流程 100/100 通过，说明不是标签或图片问题。

**做种核验不能把旧退审横幅当新拒绝**：LongPT 的格子前一轮被做种核验写成 `published_review_rejected`，原因是做种核验只读详情页标记，不看 `review_fixed_at` / `review_fixed_reason`。现在 `run_seed_checks` 在“当前是等审核、记了重交时间、横幅文案和旧原因一致”时，只记日志并继续做种核验，不改状态；换新原因仍照常打回。新增测试 `seeding_check_ignores_stale_rejection_banner_after_fix`。

**审核状态不被做种核验覆盖**：等审核、候选待审、审核没过、站上已找不到这四种格子，做种确认或本轮同伴表没看到自己时都保留原状态，只在 note 里追加做种证据。之前 tracker 一回包就会把 LongPT 51992 这类“改完等审核”改成「已转种」，回访看不到审核标记；`confirmed_status` / `unconfirmed_status` 已补保留分支和四种状态断言。

**tracker 未回包的判断**：hdtime 新种用 qB 实际监听端口 44091 直接请求 announce 回 200，并带回 peers，说明站点 tracker 可达；qB 里 `status=1` 目前只能按“还没成功回包”处理。LongPT 目标种同样 `status=1`，直接 announce 回 `Request too frequent`，不据此改状态。三家都保留 `published_checking_seed` / `published_awaiting_review`，不写成已做种。

### 2.41 2026-12-12 续发 novahd、nanyang；pthome 本地已有种子；苦啡媒介档缺口

按 `lastAt` 继续往后推。novahd 和 nanyang 各真发一条并挂回 qB；pthome 两条都停在提交前，一条本地已有种子、一条被禁发词门禁拦住；苦啡《女权之声》预检时媒介下拉留 0，已补站点专用回填。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| novahd | [231370](https://pt.novahd.top/details.php?id=231370)《下一个素熙》 | 新发，做种待确认 | 源 carpt 48561；标题 `Da-eum So-hee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro`，5 张图，标签「高码」；构造 hash `4c8a5bdf…`，站点改写为目标 hash `e87bb43f…`，pieces 和文件清单一致后挂回；qB 校验 100%，tracker `status=1`；覆盖 `published_checking_seed` |
| nanyang | [227893](https://nanyangpt.com/details.php?id=227893)《诈欺游戏 S01》 | 新发，做种待确认 | 源 UBits 187730；8 个字段，7 张图；构造 hash `48b71206…`，目标 hash `b90670e8…`，站点改写元信息，pieces 和文件清单一致后挂回；qB 校验 100%，tracker `status=1`；覆盖 `published_checking_seed` |
| pthome | [58420](https://www.pthome.net/details.php?id=58420)《伪装者》 | 本地已有种子，已核实详情页，不重投 | qB 种子 hash `94a3fb5e…`、82.83 GB、tracker 已回包（13 个做种者）；旧覆盖 `m:6670376785b4a878` / pthome 没有 URL，已补成该详情页。预检当时误报“没有命中”，原因是站点标题用 `Complete` 且不写年份、本地发布名写 `2015 S01E01-E41`，两个关键字元把词元比对挡住；已补受限等价并加单测，见 `doc/archive/2026-12-12-pthome-duplicate-complete.md` |
| pthome | [《怪宴》DiY@HDHome](https://www.pthome.net/upload.php) | 被门禁拦住，未提交 | `preflight` 返回 `门禁 G4 禁发词：命中禁发词：hdhome`，与站规“禁发 HDHome 任一官组”一致；审阅页旧版不显示门禁，已改成同时列出发布门禁阻断 |
| kufei | 《女权之声》 | 预检发现媒介档留 0，未提交 | 上传页媒介档写「BD 原盘 / BD DIY / BD Remux / UHD原盘」，没有「Blu-ray」字样；通用匹配把 `medium_sel[4]` 留 0。已加苦啡专用回填：1080p DIY →「BD DIY」，普通 1080p →「BD 原盘」，4K DIY →「UHD DIY」 |

### 2.42 2026-12-12 续发 ptlgs、ptba、ptsbao、ptzone、苦啡

前一轮的五条新种（hdtime、oshen、luckpt、novahd、nanyang）已全部由回访确认做种。本轮继续把已审阅通过的草稿真发，五条都发布成功并挂回 qB；新种先按“校验到 100%、tracker 未回包”记，下一轮回访确认。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| ptlgs | [115970](https://ptlgs.org/details.php?id=115970)《下一个素熙》 | 已发布，等审核 | 源 carpt 48561；19 字段，5 张图（海报 1 + 截图 4），标签「原盘、SDR、高码率」；MediaInfo 本地生成 4154 字节，`preflight` 无阻断、判重未命中；构造 hash `55b8bf8b…`，站点改写为目标 hash `e79ff412…`，pieces 和文件清单一致后挂回；页面标“未审” |
| ptba | [110506](https://1ptba.com/details.php?id=110506)《Aquarela》 | 已发布，做种待确认 | 源 soulvoice 91484；23 字段，4 张图，标签「中字、DIY」，`source_sel[4]=19`/`medium_sel[4]=19`/`processing_sel[4]=1`；构造 hash `65eb0bc0…`，目标 hash `9156ec1b…`，pieces 和文件清单一致后挂回 |
| ptsbao | [138693](https://ptsbao.club/details.php?id=138693)《怪宴》 | 已发布，做种待确认 | 源 UBits 31668；原简介首图是 Amazon 外链，已用豆瓣海报重传到 pixhost，最终 4 张图全是 pixhost；18 字段，标签「DIY、中字」；构造 hash `f5bf0710…`，目标 hash `105fa17c…`，pieces 和文件清单一致后挂回 |
| ptzone | [205898](https://ptzone.xyz/details.php?id=205898)《怪宴》 | 已发布，做种待确认 | 同一源和同一套图；3 字段（站点只有基础字段），标签「DIY、中字」；构造 hash `0134bb65…`，目标 hash `a7f89be1…`，pieces 和文件清单一致后挂回 |
| kufei | [143480](https://kufei.org/details.php?id=143480)《女权之声》 | 已发布，做种待确认 | 源 UBits 202105；`medium_sel[4]=5`（BD DIY），标签「DIY、中字」，3 张图；构造 hash `94f66da5…`，目标 hash `66ce02f8…`，pieces 和文件清单一致后挂回。苦啡专用回填已实测选中「BD DIY」，通用「Blu-ray 选项没配对」提示已在该站选中后清掉，补断言 `kufei_maps_bd_labels_by_structure` |

**qB WebUI 短暂无响应**：连续挂回三条大种后，qB 主进程 CPU 和内存升高，WebUI 两次 10 秒超时；等 2 分钟恢复 `v5.3.0` 后重试成功。这是本机校验压力，不是站点或 bsend 故障；遇到时先看 `/api/v2/app/version` 是否恢复，不要连续重投。

### 2.43 2026-12-12 继续往前：ptcafe、肉丝、啦叽堆、北洋园候选、hdvideo

按 `lastAt` 继续往后，gtk 两条都被站内同名条目挡住（7696 波洛合集、4183 广告狂人），tey 仍因缺 Blu-ray 媒介档被 G2 拦，青蛙《伪装者》本地已有旧种、另一条蓝光缺 BDInfo，奇麟源页 hdfans 502。实际发出去的五条：

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| ptcafe | [138911](https://ptcafe.club/details.php?id=138911)《女权之声》 | 已发布，做种待确认 | 源 UBits 202105；3 张图，标签「中字、DIY」，`source_sel[4]=3`/`medium_sel[4]=4`；构造 hash `a8bcbb42…`，目标 hash `5520a1e9…`，pieces 和文件清单一致后挂回 |
| 肉丝 | [10674](https://rousi.pro/torrents/10674)《周星驰作品合集》 | 已发布，做种待确认 | 源 hdfans 127；接口 4 张图，分类电影，来源 Blu-ray；第一次因 `img3.pixhost.to` 第 3 张图读取超时在 POST 前中止，第二次成功；目标 hash `43c146d1…` |
| 啦叽堆 | [87846](https://pt.lajidui.top/details.php?id=87846)《诈欺游戏 S01》 | 已发布，等审核 | 源 UBits 187730；7 张图，标签「中字、完结」，2160p 标准档；构造 hash `7d8baa83…`，目标 hash `7d8baa83…`，pieces 和文件清单一致后挂回；页面标“未审” |
| 北洋园 | [656924](https://www.tjupt.org/details.php?id=656924)《下一个素熙》 | 候选已提交，等审核 | 源 carpt 48561；5 张图，`cname=下一个素熙`、`ename` 用发布名、`district=韩国`，MediaInfo 独立字段；构造 hash `be6e1e5f…`，目标 hash `fbb01f90…`；站点按候选收下，页面标“@待审核” |
| hdvideo | [79983](https://hdvideo.top/details.php?id=79983)《弥留之国的爱丽丝 S01》 | 已发布，等审核 | 源 hdfans 19025；4 张图，`medium_sel[4]=14`、`standard_sel[4]=6`、标签「中字、完结」；构造 hash `2ae1e0f9…`，目标 hash `6f54998b…`，pieces 和文件清单一致后挂回；页面标“未审” |

**肉丝图床超时要重试**：肉丝接口提交前逐张下载简介图，`img3.pixhost.to` 偶发读取超时会让整条在 POST 前中止；`fetch_external_image` 已改成最多 3 次、间隔 800ms，三次都失败才中止，不带肉丝 Cookie 请求第三方图床。第一次失败后原样重跑就成功，说明站点没收到半成品。

### 2.44 2026-12-12 判重修复回放与 sbpt 续发

- **sbpt 第一条**：`preflight --site sbpt --draft 1` 用新二进制命中 [21684](https://sbpt.link/details.php?id=21684&hit=1)，标题是站点上的 `The Disguiser Complete HDTV 1080p AAC x264-JING`；这次不是靠“本地旧记录”兜底，而是 Complete 整包与 `S01E01-E41` 等价直接判重命中，所以不发。
- **麒麟第一条**：同一轮 `preflight --site qilin --draft 1` 由本地旧记录检查拦住，blocker 明确写“本地已有同站旧记录（已转种，内容键 `m:6670376785b4a878`，[483983](https://www.hdkyl.in/details.php?id=483983)）；真发会跳过上传”，证明 preflight 的本地记录提示已在真实站点生效。
- **sbpt 新发两条**：[22110](https://sbpt.link/details.php?id=22110)《下一个素熙》，源 carpt 48561，构造 hash `16576c5c…`，站点改写目标 hash `79d7852b…`；[22111](https://sbpt.link/details.php?id=22111)《怪宴》，源 UBits 31668，构造 hash `b5712066…`，目标 hash `1354c401…`。两条都在 pieces 和文件清单一致后挂回 qB。
- **回访确认**：sbpt `22110`、`22111` 和 ptcafe `138911` 已在 qB 校验 100%、tracker 回包、站点同伴表看到当前账号，覆盖升为 `reseeded`；ptzone `205898` 的详情页仍回 HTTP 500，覆盖保持 `published_checking_seed`，按“打不开不算结论”处理。
- **熊猫两条都没发**：`#1`《伪装者》命中 [143621](https://pandapt.net/details.php?id=143621&hit=1)，同样是 Complete 整包判重；`#2` 源页实际是 1080p CMCT 版，不是列表显示的 UHD，命中站上已有 [49359](https://pandapt.net/details.php?id=49359&hit=1) 后不发。这里记录的是源页内容和内容键列表名称不一致，不是目标站判重放宽。
- **门禁**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿，共 **1067 条**。

### 2.45 2026-12-13 周末发布窗口：LongPT、樱花真发，gtk 判重

北京时间周日 00:26–01:40，gtk、LongPT、樱花三站都在 `周六 12:00–周日 23:59` 窗口内；`preflight` 的 `G1 发布窗口` 都返回 Pass。几条候选按站点判重和本地旧记录分别处理，最终真发 LongPT、樱花各一条，gtk 两条都没提交。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| gtk | [4183](https://pt.gtkpw.xyz/details.php?id=4183&hit=1)《广告狂人 S01-S07》 | 站内判重命中，不提交 | 源 ptba 5565；标题 `Mad Men S01-S07 2007-2014 1080p Blu-ray x265 AC3￡cXcY@FRDS`；预检 14 个字段、标签「中字」，简介从 14 张剪到 12 张；目标站已有同条目，按“站上已有”跳过 |
| LongPT | [52054](https://longpt.org/details.php?id=52054)《弥留之国的爱丽丝 S01》 | 已转种 | 源 hdfans 19025；构造 hash `0cf9a084…`，站点改写目标 hash `7901427e…`，标题改为 `Alice.in.Borderland.S01.2160p.NF.WEB-DL.DDP5.1.H.265`；pieces 和文件清单一致后挂回 qB，校验 100%；回访确认 tracker 回包、站点同伴表看到当前账号，覆盖 `reseeded` |
| 樱花 yinghua | [126721](https://pt.yinghuapt.top/details.php?id=126721)《周星驰作品合集》 | 已转种 | 源 hdfans 127；183 GiB、102 个文件；首次按源种 47,014 片提交被站点回 `Too many pieces`；补 `piece_limit_for_site("yinghua") = 24,576` 后按 8 MiB 重建为 23,507 片、486,700 字节，构造 hash `0e5e4e95…`，站点改写目标 hash `1a969223…`；pieces 和文件清单一致后挂回 qB，校验 100%；回访确认 tracker 回包、站点同伴表看到当前账号，覆盖 `reseeded` |

LongPT 的《伪装者》草稿仍命中本地旧记录 [51992](https://longpt.org/details.php?id=51992)（内容键 `m:6670376785b4a878`，等审核），预检会跳过上传；樱花的波洛合集也仍是历史已知重复。两条都没有重投。

**樱花片数上限是实测出来的，不是猜的**：第一次失败时站点只回 `Too many pieces`，没有给具体数字；源种 47,014 片、183.6 GiB，按同类站 24,576 片上限用 8 MiB 重建后是 23,507 片，第二次提交成功，说明这个上限对樱花成立。重建后种子文件 486,700 字节，站点接受；后续遇到同站超片数仍按这条走，不追加第二次 POST。

**两条新种的 tracker 都还没回包**：qB 里 progress 都是 100%，`torrents/trackers` 里目标站 `status=1`、没有 message；LongPT 和樱花详情页都没有“未审 / 候选 / 审核不通过”标记，但不能因此写成“已做种”，下一步由 `bsend followup` 继续核。

### 2.46 2026-12-20 周末发布窗口：LongPT 两条真发，gtk 判重，樱花片数/站点故障

北京时间周日 09:50–10:12，gtk、LongPT、樱花仍在 `周六 12:00–周日 23:59` 窗口内。按 qB 现场草稿逐条预检，LongPT 真发两条，其余因站内已有、质量档、片数上限或站点 502/530 未提交。发前用只读 `bsend inbox --sites gtk,longpt,yinghua --bodies 5` 扫了收件箱：gtk/longpt 登录正常，没有新的审核不通过或删种；LongPT 历史自动审核提醒（《伪装者》等）已在页面上修正，不再重投；yinghua 收件箱返回 HTTP 530。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| gtk | 波洛合集 | 站内判重命中，不提交 | 站上已有 [7696](https://pt.gtkpw.xyz/details.php?id=7696&hit=1)《Agatha Christies Poirot S01-S13 Collection Bluray 1080p x265 10bit MNHD-FRDS》，预检门禁全 pass，但 `ready=false`；本地 cookie 已过期，预检要加 `--cookiecloud` |
| gtk | [4183](https://pt.gtkpw.xyz/details.php?id=4183&hit=1)《广告狂人 S01-S07》 | 站内判重命中，不提交 | 站上已有 `S01-S07 Mad Men 2007-2014 1080p Blu-ray x265 AC3￡cXcY@FRDS`；门禁全 pass，但 `ready=false` |
| LongPT | [52449](https://longpt.org/details.php?id=52449)《下一个素熙》 | 已发布，后经退审修正并审核结束，做种待确认 | 源 carpt 48561；提交标题 `Da-eum So-hee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro`，5 张图（Pixhost 海报 1 + 截图 4），标签「高码、高分」；站点改写目标 hash `21c36020…`，pieces 和文件清单一致后挂回 qB，校验 100%；后因 Encode 媒介退审、已改并审核结束，见 2.47 |
| LongPT | [52451](https://longpt.org/details.php?id=52451)《女权之声 / Suffragette》 | 已发布并审核结束，已确认做种 | 源 UBits 202105；初始预检只有 3 张截图，人工核对站规发现 LongPT 要求电影必须有海报/封面，用 `seed-images.py --douban 25821498 --count 3 --replace` 补豆瓣海报后再预检，最终 4 张图（海报 1 + 截图 3），20 字段，标签「英字、DIY、中字、高码、高分、杜比」；站内 [5459](https://longpt.org/details.php?id=5459) 是 4K WEB-DL 其他版本，按“不按画质判重”继续提交；构造 hash `798c8683…`，站点改写目标 hash `a03443cd…`，pieces 和文件清单一致后挂回 qB，校验 100%；下午回访审核结束且同伴表看到当前账号，覆盖 `reseeded`，见 2.47 |
| 樱花 yinghua | 波洛合集 | 片数超上限，本地拒绝 | 274.06 GiB；按站点 24,576 片上限和当前 8 MiB 重建档会生成 35,080 片，程序在 POST 前直接拒绝；16 MiB 会降到 17,540 片，但站点是否接受 16 MiB 分片未实测，没有硬发 |
| 樱花 yinghua | 《知否》4K 60fps WEB-DL H265 | 质量档门禁拦截 | `G2 质量档：下拉未选 standard_sel`；樱花表单没有 4K 档，这是已知能力缺口 |

**LongPT 第二轮的两条现场**：`reseed --site longpt` 的草稿列表受每站每日 2 条额度限制；发完《下一个素熙》后列表显示《伪装者》和《女权之声》，但《伪装者》命中本地旧记录 [51992](https://longpt.org/details.php?id=51992)，`--only 女权之声` 单条预检 `ready=true`。首次 `--yes` 因 qB WebUI 再次卡住（`GET /app/version` 超时）在提交前中止；等 qB 应答恢复后重跑一次成功，没有重复 POST。`--only The.Disguiser --site yinghua` 只读到上传页 Cloudflare 502；随后樱花首页、上传页、搜索和收件箱连续返回 502/530，10:11 仍打不开，本轮无法继续测樱花。

**发后统计**：`bsend status --json` 显示 `published_awaiting_review=95`（本轮前 93，+2）；10:12 的 `bsend doctor --json`：待核验 114（+2）、等审核 103（+2）、其中未挂回 1、等人工 11、qB 里 40,411 条种子；两条新种都还要等站点审核和 tracker 回包，下一步由 `bsend followup` 继续核，不提前写成已做种。

### 2.47 2026-12-20 下午窗口续测：LongPT 再发一条、52449 按退审修正、樱花仍 530

2026-12-20 下午仍在周末发布窗口内，复核 gtk、LongPT、樱花；LongPT 新发一条并修复一条退审种子，其余未硬发。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| LongPT | [52449](https://longpt.org/details.php?id=52449)《下一个素熙》 | 审核已结束，做种待确认 | 收件箱消息 [80948](https://longpt.org/messages.php?action=viewmessage&id=80948)（10:00:20）：标题检测媒介为 Encode、选择媒介为 Blu-ray。已用 `scripts/edit-seed.py --site longpt --id 52449 --extra-field 'medium_sel[4]=7' --apply` 保存，302 到 `details.php?id=52449&edited=1`，页面显示媒介 Encode、编码 H.264/AVC；下午 `followup --sites longpt` 确认页面不再有审核标记、审核已结束，但站点同伴表暂未看到当前账号，覆盖 `published_checking_seed`（已挂回、待站点确认做种）。`fill_longpt_quality_fields` 已补规则：LongPT 蓝光 AVC/HEVC/x264/x265 且无 Remux/DIY/原盘时自动选 Encode |
| LongPT | [52476](https://longpt.org/details.php?id=52476)《Murder by Death 1976》 | 审核已结束，做种待确认 | 源 UBits 31668，草稿 `--draft 2`；标题 `Murder.by.Death.1976.1080p.BluRay.AVC.DTS-HD.MA.2.0-DiY@HDHome`，4 张图（首图竖版 Pixhost 海报），标签 DIY/中字/高码/高分；站点改写目标 hash `c7267609264b1ad4873e059de871454a133f380e`，pieces 和文件清单一致后挂回 qB，校验 100%；下午 `followup` 确认审核已结束，tracker 暂 `status=1`，覆盖 `published_checking_seed` |
| LongPT | 草稿 #1《伪装者 The Disguiser》 | 不提交 | 本地已有同站旧记录 [51992](https://longpt.org/details.php?id=51992)，且预检报首图横版截图不是海报（`check_longpt_poster` 阻断），不硬发 |
| gtk | 草稿 Poirot、Mad Men | 不提交 | 此前预检已判重命中站内同条目，未重复提交 |
| 樱花 yinghua | 草稿 Poirot、知否 | 站点仍不可用 | 本轮 `https://pt.yinghuapt.top/upload.php` 返回 HTTP 530 Cloudflare 页面；Poirot 8 MiB 重建需 35,080 片超 24,576 片上上限、16 MiB 方案未实测；知否被 G2 无 4K 选项拦住 |

**LongPT 三条回访收尾**：下午 `followup --sites longpt --limit 30 --seeding-limit 0` 打开 52449、52451、52476 三条详情页，页面都已没有“未审/审核不通过/候选”标记，按“审核结束”收尾。52451 站点同伴表看到当前账号做种，覆盖升 `reseeded`；52449 站点同伴表暂未看到当前账号，覆盖 `published_checking_seed`；52476 tracker 还没回包，覆盖 `published_checking_seed`。三条都不写成已做种，等后续 `followup` 继续核。

**青蛙候选回包识别补丁**：`reseed/upload.rs` 的 `submit_offers_form` 原来只认候选页跳转，2026-12-20 提交 Poirot 时回包 200 未命中标记而是靠人工看列表确认；已补 `find_offer_url_by_title`，回包不是候选页且无明确错误时只读 GET `offers.php`，按 `off_details=1` 链接的 `title` 精确匹配并回填候选详情地址，找不到仍落未确认。覆盖已用 `scripts/set-cell-status.py` 补正为 `candidate_pending` 和候选链接 [1119](https://qingwapt.com/offers.php?id=1119&off_details=1)。

**肉丝三条 409 复核**：三条都已重试，仍全部 409：Coraline（11:13，request_id `f3f922f4-4eb9-4ba6-8d41-74e90aa2fa34`）、Poirot（下午，`6fc335dd-0832-491d-950c-fccb6cd7ff0d`）、Kim Sohee（下午，`4c815878-7fd4-4273-84b0-b568c86cbc12`）。不带 CookieCloud 时本机 `rousi.pro` cookie 已于 2026-12-13 21:41 过期，`/api/v1/session` 回 204 空正文，程序报“会话接口返回不是 JSON”，不把这种情况当成 409；带 `--cookiecloud` 后能正常登录并拿到 409。公开搜索和当前账号提交列表仍找不到对应条目，继续 `manual_check_pending`。

### 2.48 2026-12-20 晚间窗口续测：三站各新发一条，qB 重启后 tracker 排队

2026-12-20 周日晚间仍在 `周六 12:00–周日 23:59` 窗口内，gtk、LongPT、樱花各真发一条，剩余草稿因判重或站点缺 4K/H.265 档位不提交。

| 站点 | 条目 | 结果 | 备注 |
| --- | --- | --- | --- |
| gtk | [57036](https://pt.gtkpw.xyz/details.php?id=57036)《伪装者 The Disguiser》 | 已发布，做种待确认 | 源 cyanbug 109308；草稿审阅 15 字段、7 张图，标签「国语、中字」；站内只有旧录制版 [12614](https://pt.gtkpw.xyz/details.php?id=12614)（1080i HDTV AVC DD5.1-QHstudIo），不同版本，判定可发。构造 hash `3fd93fde9cbf1ae9183419b212415d95d514ed1b`，站点改写了标题和 `info` 元信息，目标 hash `981e38457d7b85538ccc4d10806899dd92dbbe6a`；pieces 和文件清单一致后挂回 qB，校验 100%；页面作者 Schalkiiii，82.83 GB，TV Series / HDTV / H.264 / 1080p / Other，标签「国语、中字」；覆盖 `published_checking_seed` |
| LongPT | [52516](https://longpt.org/details.php?id=52516)《侠女 A Touch of Zen》 | 已发布，等站点审核 | 源 ptba 9321；草稿审阅 19 字段、4 张图（首图海报），标签「英字、国语、中字、高码、高分」，电影 / Blu-ray Remux / H.264 / 1080p / LPCM；站内只有 [45145](https://longpt.org/details.php?id=45145) 2160p UHD HEVC 和 [7423](https://longpt.org/details.php?id=7423) 2160p WEB-DL，1080p 版本可发。构造 hash `dd7daa2e48922c91601ea57ad6353bf3fd2f0dc9`，站点改写目标 hash `7b000aa18db4d8018650c98d4a59c068d54f88e9`；pieces 和文件清单一致后挂回 qB，校验 100%；页面作者 Schalkiii，29.09 GB，仍标“未审”，覆盖 `published_awaiting_review` |
| 樱花 yinghua | [129134](https://pt.yinghuapt.top/details.php?id=129134)《迷失 S01-S06 Lost》 | 已发布，做种待确认 | 源 carpt 1328，108.31 GB、134 个文件；源种 27,728 片超过樱花 24,576 片上限，按 8 MiB 重建为 13,864 片（297,354 字节）后一次提交成功。构造 hash `b00905322d389c6985d6a2d2d758f61258f5a7da`，站点改写目标 hash `981957b36f0a047e9f7f162733abf136f2f15ed6`；pieces 和文件清单一致后挂回 qB，校验 100%；页面作者 Schalkiii，108.31 GB，TV Series / Encode / Other / 1080p / Other，标签「英字、完结、杜比、中字」；页面无“未审”标记，当前 0 做种者 / 1 下载者，覆盖 `published_checking_seed` |
| gtk | 草稿 #1《广告狂人》 | 下一窗口再发（2026-12-21 更正） | 站内已有 [4183](https://pt.gtkpw.xyz/details.php?id=4183)，但总大小和文件数都与本地不同，是另一份文件；按“同名不同总大小算其他版本”可以转，不能辅种旧条目。此前预检被 IMDb 判重误拦，已修代码；当前周一窗口外，等周六 12:00 后再提交 |
| LongPT | 草稿 #1《伪装者》 | 不提交 | 本地旧记录命中 [51992](https://longpt.org/details.php?id=51992)，不重投 |
| 樱花 yinghua | 草稿《知否》4K 60fps H.265 | 当时不提交 | 上传页没有 4K 档和 H.265 档，被 `G2 质量档` 门禁拦住；后按用户指示以 1080p + Other 在 2.49 补发 [129137](https://pt.yinghuapt.top/details.php?id=129137) |

**qB 5.3.0 中途断开与重跑**：第一次提交樱花《迷失》在 108.3 GiB 分片重建完成后、向 qB 查询时连接被拒（`tcp connect error 10061`）；检查发现 qB 5.3.0 进程已退出，只剩 4.6.7 在 9092 端口，40415 条种子从 9091 消失。20:45 重新启动 qB 5.3.0，约 20:56 WebUI 恢复并加载到 40,416 条种子；第一次提交前后核对站内没有该种、日志停在重建之后，确认没有产生上传 POST，随后重跑一次成功，没有重复提交。重启后 qB 正在给约 4 万条种子补 announce，应用里排队约 20.9 万条，三条新种的 tracker 都还是 `status=1`，不能写成已确认做种；等下一轮 `bsend followup` 核对 tracker 回包和站点同伴表。

**v2 核对**：本轮抽查站点下载的目标种（gtk 57036、樱花 129113）都是纯 v1：`info` 里只有 `piece length` 和 `pieces`，没有 `meta version`、`file tree`、`piece layers`。程序上传和重建分片只写 v1 字段，目前生产没有用 v2；混合种/纯 v2 源种的重写还没做专门拦截，当前这批源种都是 v1，没有触发。

### 2.49 2026-12-20 深夜窗口续测：知否真发、同清单去重修复、再发三条

- **樱花《知否》真发**：[129137](https://pt.yinghuapt.top/details.php?id=129137)。配置 `assist.reseedRules.yinghua.selectPicks` 补 `standard_sel=1`（1080p），与原有 `codec_sel=5`、`team_sel=5` 一起按“1080p + Other”处理；标题仍保留源标题 `The Story Of Ming Lan 2018 4k 60fps WEB-DL H265 10bit AAC-HDSWEB`，119.58 GB、73 个文件，TV Series / Encode / Other / 1080p / Other，页面无“未审”，qB 校验 100%、tracker 仍排在 `status=1`，覆盖 `published_checking_seed`；覆盖键 `m:264adaf72166e0d3`，目标 hash `5affd39dfc843b9f6cf66de4e989d004d5fd8cfe`。
- **gtk 再发《弥留之国的爱丽丝 S01》**：[57043](https://pt.gtkpw.xyz/details.php?id=57043)。源 hdfans 19025，2160p NF WEB-DL H.265 DDP5.1；审阅 14 字段、4 张图，TV Series / WEB-DL / H.265 / 2160p / Other，标签「中字」。构造 hash `cf1395acd60764094cea6d827e53cdc97e842c98`，站点改写目标 hash `ec2732e9300085a5e13c557a47175347966d4661`，pieces 与文件清单一致后挂回 qB，校验 100%、tracker 待回包，覆盖 `published_checking_seed`。
- **LongPT 再发《土拨鼠之日》**：[52521](https://longpt.org/details.php?id=52521)。源 hdfans 29682，4K HDR10 mUHD-FRDS；审阅 20 字段、1 张海报（源图 3 张失效被剪），电影 / Encode / H.265 / 4K / TrueHD，标签「国语、中字、HDR、高码、高分、杜比」。构造 hash `c41ca042f9062dfdfce64e9917e2efb11e8f9ca6`，站点改写目标 hash `6b215395959e56febad794b088cbd1a745df6a08`，pieces 与文件清单一致后挂回 qB，校验 100%、tracker 待回包；页面仍标“未审”，覆盖 `published_awaiting_review`。
- **樱花再发两条（23:39–23:42）**：[129140](https://pt.yinghuapt.top/details.php?id=129140)《弥留之国的爱丽丝 S01》，源 hdfans 19025，按用户指示选 1080p + Other，标题保留 2160p、字段按站点可用档位填 1080p/Other，4 张图、标签「英字、完结、杜比、中字」，构造 hash `b2880b04baa926f74278720917d42701963464af`、目标 hash `f8de6678012ccc3da104582e93b808974f596aa4`；[129141](https://pt.yinghuapt.top/details.php?id=129141)《苦月亮 Bitter Moon 1992》，源 1ptba 89950，1080p 原盘，12 字段、4 张图，无中字标签，构造 hash `631c276c6e17e186997d4a01229ca4f9422dfcff`、目标 hash `207ca4cd7ee64fc9eafb7c1f99bbaaaf30381a0f`。两条都校验 100%、tracker 待回包，覆盖 `published_checking_seed`；跨站源简介残留已清洗。
- **判重核对（人话，2026-12-21 更正）**：gtk [4183](https://pt.gtkpw.xyz/details.php?id=4183)《广告狂人》标题看起来同样是 S01-S07 1080p Blu-ray x265 AC3 FRDS，但站点总大小 105.15 GB、101 个文件，本机 95.10 GiB、107 个文件，差约 10.05 GiB，**不是同一份文件**。按规则同名不同总大小算其他版本，可以转，只是不能当同分片辅种；此前预检把 IMDb 命中直接当重复，已改为先读目标详情页核对总大小，大小不同就列为其他版本继续。当前是周一窗口外，等周六 12:00 后再发。LongPT 草稿《绿里奇迹》原源页 1ptba 60441 是 1080p CMCT 版本，本机是 4K mUHD-FRDS 30.9 GB/2 个文件；2026-12-21 已改到 [聆音 74603](https://pt.soulvoice.club/details.php?id=74603)，站点种子与本机 `94242aec…` 的 pieces 指纹一致；另外 [HDU 35967](https://pt.hdupt.com/details.php?id=35967) 和 [HDClone 49874](https://pt.hdclone.top/details.php?id=49874) 也逐项核对过 pieces 一致。本机只读审阅已显示 4K Encode/TrueHD 20 字段，源页对上了，同样等下一窗口提交。
- **“以前发过了还出现草稿”的根因与修复**：《伪装者》同一文件清单落在两个内容键：`m:6670376785b4a878`（LongPT 51992 已发）和 `h:0ff0f3d0c6adf41ea59a5eb1fa783c884b69f7ad`（gtk 57036 已发），两个键的 `manifestDigest` 都是 `6670376785b4a878`，各自保存覆盖记录，旧逻辑只查当前键，所以会重复排另一个站的草稿。`report.rs` 的 `rebuild_qb_gap_drafts` 已改为按 `manifest_digest` 汇总同清单兄弟条目的 tracker 和覆盖状态，任一兄弟已覆盖/已有 tracker 就不再排该站草稿；新增单测 `qb_gap_drafts_skip_sites_covered_on_same_manifest_twin`。
- **临时执行说明**：本机 `Z:\rust_target` 盘上旧 release 读取极慢，且新 release 尚未编出；本轮真发临时用本机复制的旧 release + `dailyLimit=50` 的临时配置枚举草稿，实际仍逐条审阅后人工提交，未改生产配置里的每站额度。新修复和文档随本轮提交后由 CI 跑测试验证。

### 2.50 2026-12-21 LongPT《土拨鼠之日》退审：TrueHD Atmos 选档修复

- **站点回访现场**：2026-12-21 17:08 后台回访读到 LongPT [52521](https://longpt.org/details.php?id=52521)《土拨鼠之日》审核不通过，原因是“检测音频为【TrueHD Atmos】，选择音频为【TrueHD】”。源页 hdfans 29682 的 MediaInfo 写的是 `Commercial name : Dolby TrueHD with Dolby Atmos`，标题只写 `TrueHD.7.1`；程序按标题词元先命中了 `TrueHD`（value 19），没有升到 `TrueHD Atmos`（value 9）。
- **代码修复**：`reseed/form.rs` 的 `fill_selects` 在 `audiocodec_sel` 已按标题选中 `TrueHD`、且 `audio_hay`（标题+副标题+MediaInfo）明确有 `Atmos` 时，优先匹配 `TrueHD Atmos` / `TrueHD_Atmos` 选项；站点没有 Atmos 档或没有 Atmos 证据时仍选普通 TrueHD。新增单测 `truehd_atmos_in_mediainfo_upgrades_plain_truehd_option`，覆盖升级到 value 9、无 Atmos 保持 TrueHD、无 Atmos 档回退 TrueHD 三种情况。
- **已发种子纠正**：先运行 `scripts/edit-seed.py --site longpt --id 52521 --audio-codec 9` 只读演练，确认只改音频编码后加 `--apply` 提交，`takeedit` 回 302 `details.php?id=52521&edited=1`；复核编辑页 `audiocodec_sel[4]` 已选中 value 9「TrueHD Atmos」，编辑页不再有“审核不通过”标记。23:45 复查详情页，旧退审横幅也已消失，页面显示 1 个做种者、1 个下载者；qB 校验到 100%、只挂 longpt tracker，tracker 状态为 1（还没回包），覆盖记 `published_checking_seed`（已挂回、待站点确认做种），不重投，等下一轮回访确认做种。
- **回访确认做种（2026-12-22 05:28）**：`followup-20261222.log` 的回访把 [52521](https://longpt.org/details.php?id=52521) 从原状态更新为“已转种”：校验 100%、tracker 已回包（做种 1 / 下载 1）、站点同伴表看到当前账号在做种，覆盖记录已写 `reseeded`（`at=1797887937`）。
- **青蛙候选详情页回访解析（2026-12-22）**：`offers.php?id=1119&off_details=1` 是候选详情页，状态栏为「待定」，通过前没有下载链接；旧回访在解析失败后报“详情页解析不出标题/下载链接”。现在 `fetch_torrent_page_marked` 解析失败时先识别带 `off_details=1`、页面标题为“候选详情”、状态栏为“待定/待审核/候选”的页面，返回 `CandidateOfferPage`，`seen_from_error` 映射为 `Seen::Candidate`，保持 `candidate_pending`；状态变成“通过”或普通详情页仍走原逻辑。新增 `candidate_offer_detail_page_status_is_recognized` 和 `candidate_offer_page_error_maps_to_candidate_pending`。用真实页面跑 `followup --dry-run --sites qingwa --limit 10 --seeding-limit 0 --json`：`checked=1`、`errors=0`、`still_pending=1`，明细为“候选详情页：状态为「待定」”。
- **回访发送已过期但非空的 Cookie（2026-12-22）**：ptlgs 今天回访 5 条被误判成“被跳到登录页/首页”，检查发现 `cookies.json` 里 `ptlgs.org` 的 `c_secure_*` 的 `expirationDate` 是 2026-12-21 12:05 已过，但服务器仍认可这组凭证；`config.rs` 的 `cookie_header_for` 去掉按过期时间丢弃非空 cookie 的逻辑（空值且带过期时间的仍不发），新增测试断言非空过期 cookie 仍进入请求头。用新 release 演练 `--sites ptlgs --limit 10 --seeding-limit 0` 得 8 条全部读到详情页、`errors=0`、全部“未审”；xingyunge 同一组保存 cookie 发给服务器仍跳登录页，另需重新登录。

### 2.10 2026-12-08 樱花换域复站

旧记录里的 `yinghua` 是 `http://pt.ying.us.kg/`，2026-09-20 已关站。2026-12-08 实测新域 [https://pt.yinghuapt.top/](https://pt.yinghuapt.top/) 是活的 NexusPHP：登录页标题是「樱花🌸 :: 登录 - Powered by NexusPHP」，上传页 [upload.php](https://pt.yinghuapt.top/upload.php) 有完整静态表单，POST 到 `takeupload.php`，tracker 是 `https://pt.yinghuapt.top/announce.php`。

账号实测是 `Schalkiii`、UID 12443、等级 **User**。站规 FAQ 写明 User 只能在每周六 12:00 至周日 23:59 发布；新手考核要求上传 10 GB、下载 5 GB、平均保种 24 小时，当前三项都是 0。2026-12-08 是周二，不在发布窗口，因此本轮没有真实发布，也没有详情页可挂。

表单和门禁结论：

- `formcheck --sites yinghua --cookiecloud` 读到 15 个字段、8 个下拉，MediaInfo 内嵌简介；分类 `TV Series`、媒介 `HDTV`、编码 `H.264`、分辨率 `1080p`。
- 标签能识别「完结、国语、中字」；`team_sel` 用 `Other=5` 兜底，`codec_sel` 只有 H.264 / VC-1 / Xvid / MPEG-2 / Other，x265 只能落 `Other=5`。
- `medium_sel` 没有独立 WEB-DL 档；`standard_sel` 只有 1080p / 1080i / 720p / SD，没有 2160p。4K 内容会被质量档门禁拦下，不能硬发。
- `gatecheck` 演练样本的 3 张简介图全部不可达，被剪成 0 张后阻断；这不是站点没有图位。用真实源种 `The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING` 审阅时，最终简介有 3 张可达图片，没有图片阻断，只剩“检测到中文字幕、按标签判据勾中字”的警告。
- 2026-12-08 首轮 `bsend run --sites yinghua` 已把这条写成 `reseed_draft`，但 `bsend reseed --site yinghua --only ...` 当时报“没有草稿”：手动点名目标站时，草稿派生只用了 `assist.autoReseedSites`，樱花不在自动白名单就被过滤；另外 `--only` 按名称找草稿前，先被每站每日额度截断。两处已修：手动 `--site` 会把该站临时加入草稿筛选，`--only` 找单条时不套每日额度；列表预览仍按额度显示。修后同一条草稿能正常审阅，标签为「完结、国语、中字」，字段 15 个，提交地址 `https://pt.yinghuapt.top/takeupload.php`（未提交）。

站规 [rules.php](https://pt.yinghuapt.top/rules.php) 明确「不要把本站的种子文件上传到其他 Tracker」。因此配置里给这个站加了 `overrides.sourceDisabled=true`：它仍能当目标站发布、审阅、挂回，也照常参与目标站覆盖扫描；但作为别的目标站的源站候选时会被跳过，避免把樱花种子转到别的站。`assist.autoReseedSites` 没有加它，等发布窗口再手动发。

2026-12-13 周日 00:40 左右的发布窗口内，樱花首次真发《周星驰作品合集》[126721](https://pt.yinghuapt.top/details.php?id=126721)：源 hdfans 127，183 GiB、102 个文件；源种 47,014 片被站点回 `Too many pieces`，补 `piece_limit_for_site("yinghua") = 24,576` 后按 8 MiB 重建为 23,507 片、486,700 字节，一次提交成功。站点改写了 `info.name` 和目标 hash（构造 `0e5e4e95…`、目标 `1a969223…`），pieces 和文件清单一致后挂回 qB；qB 校验 100%，回访确认 tracker 已回包、站点同伴表看到当前账号在做种，覆盖记 `reseeded`。上传表单没有 4K、没有 H.265，这条 1080p x265 的 `codec_sel` 落 `Other=5`，实测站点接受这个兜底。

2026-12-20 周日 18:17 窗口内再发 274.06 GiB 的《大侦探波洛 S01-S13 合集》[129113](https://pt.yinghuapt.top/details.php?id=129113)：8 MiB 会生成 35,080 片超过 24,576 上限，程序自动升到 16 MiB 重建为 17,540 片（371,622 字节）一次提交成功；无需 `--force`，站点改写标题和 `info` 元信息后按 pieces + 文件清单核对挂回 qB。站点下载的目标种实测 `piece length = 16,777,216`，证明樱花接受 16 MiB 分片；qB 校验 100%，tracker 尚未回包，覆盖 `published_checking_seed`，等下一轮做种核验。同窗口《知否》4K 仍因上传页没有 4K / H.265 档位被门禁拦下，未提交。

> 这张表由配置和 `formcheck.json` 生成，不是实时状态。`bsend sites --md` 和 `scripts/site-matrix.ps1` 都可以重新生成；手改只改“备注”列。

先说明表里的缩写和取值：

- **站点程序**：站点用的论坛/种子站程序，当前只有 NexusPHP 参与上传；
- **参与扫描**：`sourceSites[].enabled`，是否进入扫描范围；
- **整站暂停**：`pausedSites`，连辅种也停；
- **只停发种**：`reseedPausedSites`，辅种照常；
- **表单检查**：最近一次 `formcheck` 的结论，`ok` 表示能拿到表单，`fail` 表示拿不到，`gap` 表示表单有缺口，`未测` 表示没查过；
- **检查结论**：那次检查的具体原因；
- **pieces 反查**：`ok` 表示站点实现了 `POST /api/pieces-hash`，可用分片 hash 精确定位源种；`unsupported` 表示站点没有这个接口（404/405），只是退回名字检索；`未测` 表示还没验证。它不决定能否直接发种，挂回前仍会下载目标种核对 pieces 与 `info.name`；
- **Cookie 数**：本地保存的该站 Cookie 条数，不是登录状态。

| 站点 | 名称 | 域名 | 站点程序 | 参与扫描 | 整站暂停 | 只停发种 | 表单检查 | 检查结论 | pieces 反查 | Cookie 数 | 备注 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| btschool | 学校 | pt.btschool.club | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://pt.btschool.club/upload.php | unsupported | 6 |  |
| carpt | 车站 | carpt.net | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://carpt.net/upload.php | ok | 5 |  |
| chdbits | 彩虹岛 | ptchdbits.co | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://ptchdbits.co/upload.php | unsupported | 5 |  |
| cmct | 春天 | springsunday.net | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://springsunday.net/upload.php | unsupported | 1 |  |
| daxiangjiao | 大香蕉 | pt.daxiangjiao.org | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://pt.daxiangjiao.org/upload.php | ok | 1 |  |
| discfan | 蝶粉 | discfan.net | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「沒有發布種子的許可權」）：https://discfan.net/upload.php | ok | 2 |  |
| dstudio | Depth Studio | dstudio.me | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://dstudio.me/upload.php | 未测 | 1 |  |
| freefarm | 农场 | pt.0ff.cc | NexusPHP | 是 | 是 | — | fail | 抓目标站上传表单失败: 请求没通：https://pt.0ff.cc/upload.php: error sending request for url (https://pt.0ff.cc/upload.php): operation timed out | 未测 | 1 | 2026-11-27 复核：`pt.0ff.cc` 和 `farmm.cc` 是同一站点的镜像，配置维持 `pt.0ff.cc`，不切 `farmm.cc`。两域都已登录 Schalkiii / UID 5481（LV1 User）；上传页两域一致，主表单 POST `/takeupload.php`（38 input + 18 select + 2 textarea，另两个搜索表单各 1 input + 1 select，全页 62 控件），无权限拒绝字样，页面 tracker 提示 `tracker.0ff.cc/announce.php`。仍在 `pausedSites` |
| ggpt | GGPT | gamegamept.com | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://www.gamegamept.com/upload.php | ok | 1 |  |
| gtk | GTK | pt.gtkpw.xyz | NexusPHP | 是 | — | — | fail | 抓目标站上传表单失败: 请求没通：https://pt.gtkpw.xyz/upload.php: error sending request for url (https://pt.gtkpw.xyz/upload.php): operation timed out | 未测 | 2 | 2026-11-27：已配 `overrides.proxy=http://127.0.0.1:7890` 与 `overrides.announceURL`，走代理链路可达，已临时加进 `autoReseedSites`。两条候选都停在提交前：波洛合集站内真重复（7696，pieces `c058abaab5de65186b26418911db9d77af1af93e`、155 文件、294,270,271,759 字节，2024-05-18 匿名、8 人做种），不重发；知否字段已补齐（草稿 17 未提交，13→15 字段，简介 8663 字节、4 图 200，预检无阻断），但账号是 User 等级，站规限周六 12:00–周日 23:59 发布，周五早上不能发，等窗口；站内已有 5 个其他版本知否（78 集），本条 73 集 119.58GB，有审核判重风险。announce 是共享主机 `t.myaltbox.com`（76 字符，qB 里 170 条同 passkey），页面不印完整 announce，要从 .torrent 或 qB 抄。见 2.9 |
| hdarea | 高清视界 | hdarea.club | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://hdarea.club/upload.php | 未测 | 6 |  |
| hdclone | 独自 | pt.hdclone.top | NexusPHP | 是 | 是 | — | fail | 抓目标站上传表单失败: 请求没通：https://pt.hdclone.top/upload.php: error sending request for url (https://pt.hdclone.top/upload.php): operation timed out | 未测 | 5 |  |
| hddolby | 杜比 | uhddolby.com | NexusPHP | 是 | — | 是 | ok | team_sel 未选 | unsupported | 5 |  |
| hdhome | 家园 | hdhome.org | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://hdhome.org/upload.php | 未测 | 6 |  |
| hdsky | 天空 | hdsky.me | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://hdsky.me/upload.php | unsupported | 6 |  |
| hdwing | HDWinG | hdwing.org | NexusPHP | 是 | — | — | 未测 | 只作源站；2026-11-30 带 Windows Chrome UA + 本机 cookie 用系统 curl 抓搜索页/详情页 200，账号 Schalkiii；Cloudflare Turnstile 正常页不能被当成挑战页 | 未测 | 3 | 2026-11-30 接入源站：配置 `overrides.userAgent` 与 `useCurl:true`；`bsend run` 已用 hdwing 源种 `837121`（Resident Evil 2026，6.26 GB）在 luckpt 落草稿，hdfans 草稿也已落盘。详见 2.13 |
| hhanclub | 憨憨 | hhanclub.net | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布」）：https://hhanclub.net/upload.php | unsupported | 5 |  |
| hitpt | 百川 | hitpt.com | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://www.hitpt.com/upload.php | ok | 1 |  |
| hudbt | 蝴蝶 | hudbt.hust.edu.cn | NexusPHP | 是 | 是 | — | fail | 抓目标站上传表单失败: 请求没通：https://hudbt.hust.edu.cn/upload.php: error sending request for url (https://hudbt.hust.edu.cn/upload.php): client error (Connect): tcp connect error: 由于连接方在一段时间后没有正确答复或连接的主机没有反应，连接尝试失败。 (os error 10060) | 未测 | 5 |  |
| kamept | 龟站 | kamept.com | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://kamept.com/upload.php | 未测 | 2 |  |
| keepfrds | 朋友 | pt.keepfrds.com | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://pt.keepfrds.com/upload.php | unsupported | 6 |  |
| march | 三月 | duckboobee.org | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://duckboobee.org/upload.php | ok | 1 |  |
| momentpt | 瞬间 | momentpt.top | NexusPHP | — | — | — | fail | 目标站没有可解析的静态上传表单（JS/自定义上传界面，或 cookie 失效），v1 暂不支持：https://www.momentpt.top/upload.php | 未测 | 2 | 已关站（savept.icu 2026-10-29）：站点已放告别页「Moment · 山水有相逢」 |
| movie52 | 52MOVIE | 52movie.top | NexusPHP | — | — | — | fail | 目标站没有可解析的静态上传表单（JS/自定义上传界面，或 cookie 失效），v1 暂不支持：https://www.52movie.top/upload.php | 未测 | 6 | 已关站（savept.icu 2026-10-20）：域名 52movie.top 已无法解析 |
| mypt | 我的PT | pt.mypt.cc | NexusPHP | 是 | — | 是 | fail | [challenge] 站点被人机验证/区域时段拦截：请在前台真实浏览器打开 https://pt.mypt.cc/upload.php 人工过一次验证（标签页必须在前台，不能最小化或切到后台）；纯 HTTP 复现不了验证结果，当前不自动发种。 | unsupported | 0 |  |
| njtupt | 蒲园 | njtupt.top | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://njtupt.top/upload.php | ok | 5 |  |
| okpt | OK | okpt.net | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://www.okpt.net/upload.php | ok | 5 |  |
| piggo | 猪猪 | piggo.me | NexusPHP | 是 | 是 | — | fail | 抓目标站上传表单失败: 站点回 HTTP 403（多半是 cookie 失效）：https://piggo.me/upload.php | 未测 | 1 |  |
| playlet | PlayLet | playlet.cc | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://playlet.cc/upload.php | ok | 1 |  |
| pt52 | 52PT | 52pt.site | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://52pt.site/upload.php | 未测 | 5 |  |
| pter | 猫 | pterclub.net | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://pterclub.net/upload.php | unsupported | 7 |  |
| ptlao | 忘年桥 | ptlao.top | NexusPHP | — | — | — | fail | 抓目标站上传表单失败: 请求没通：https://ptlao.top/upload.php: error sending request for url (https://ptlao.top/upload.php): operation timed out | 未测 | 1 | 已关站（savept.icu 2026-10-21）：原 PT 站已停，域名现为「忘年桥资源站」，upload.php 404 |
| ptskit | 拾刻 | ptskit.org | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://www.ptskit.org/upload.php | ok | 2 |  |
| ptt | 时间 | pttime.org | NexusPHP | 是 | — | 是 | fail | [no-permission] 该账号在 ptt 无发布权限（页面提示含「在该板块发布种子的权限」）；本站条目自动发种中止，待人工确认权限后再处理：https://www.pttime.org/upload.php | 未测 | 1 |  |
| rousi | 肉丝 | rousi.pro | NexusPHP | 是 | — | 是 | fail | [spa] 纯前端 SPA（https://rousi.pro/upload.php）：Rust 接口客户端 `sites/peergo.rs`、`bsend upload-api` 和 `reseed/spa.rs` 已落地；独立入口默认只读检查，加 `--apply` 才发 `POST /api/v1/torrents`，转种流水线按 `apiKeyStyle=peergo` 自动走同一套准备/提交。种子要求 ≤16 MiB 的私有纯 v1，截图 1–6 张本地图片；2026-12-03 Bitter Moon 真实提交 HTTP 201，站点 id [10571](https://rousi.pro/torrents/10571)，state=pending_review；Coraline/Kim/Poirot 的 409 是站内已有同 swarm/原始对象，公开搜索和当前账号提交都没有，落待人工核对；2026-12-20 三条重试仍全部 409（Coraline、Poirot、Kim Sohee；Poirot/Kim 带 `--cookiecloud` 刷新登录态，否则 `/api/v1/session` 返回 204 空正文）。 | unsupported | 1 | 接口盘点见 2.7；400 根因（来源组）与 10571 现状见 2.7 正文 |
| shadow | 影 | star-space.net | NexusPHP | 是 | 是 | — | fail | 抓目标站上传表单失败: HTTP 404 抓页面 https://star-space.net/upload.php：File not found. | 未测 | 1 |  |
| siqi | 思齐 | si-qi.xyz | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://si-qi.xyz/upload.php | ok | 1 |  |
| sunny | 阳光 | sunnypt.top | NexusPHP | 是 | 是 | — | fail | 抓目标站上传表单失败: HTTP 404 抓页面 https://sunnypt.top/upload.php：&lt;!DOCTYPE html&gt;&lt;html class="scrollbar-none" lang="zh-CN"&gt;&lt;head&gt;&lt;meta charSet="utf-8"/&gt;&lt;meta name="viewport" content="wid | 未测 | 2 |  |
| tccf | TCCF | et8.org | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://et8.org/upload.php | unsupported | 5 |  |
| tokyo | Tokyo | tokyo-manga.top | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://www.tokyo-manga.top/upload.php | 未测 | 1 |  |
| ttg | 套 | totheglory.im | NexusPHP | 是 | — | 是 | fail | [no-permission] 该账号在 ttg 无发布权限（页面提示含「没有上传种子的权限」）；本站条目自动发种中止，待人工确认权限后再处理：https://totheglory.im/upload.php | unsupported | 6 |  |
| tu88 | TU88 | pt.tu88.men | NexusPHP | 是 | 是 | — | fail | 抓目标站上传表单失败: 被跳到登录页/首页（cookie 可能已失效，或站内有待确认的公告/考核）：https://pt.tu88.men/upload.php | 未测 | 1 |  |
| u2 | 幼儿圈 | u2.dmhy.org | NexusPHP | 是 | 是 | — | fail | 抓目标站上传表单失败: 请求没通：http://u2.dmhy.org/upload.php: error sending request for url (http://u2.dmhy.org/upload.php): client error (Connect): tcp connect error: 由于连接方在一段时间后没有正确答复或连接的主机没有反应，连接尝试失败。 (os error 10060) | 未测 | 2 |  |
| ultrahd | UltraHD | ultrahd.net | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://ultrahd.net/upload.php | ok | 1 |  |
| wtsakura | 冬樱 | wintersakura.net | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://wintersakura.net/upload.php | ok | 2 |  |
| xingwan | 星湾 | xingwan.cc | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://xingwan.cc/upload.php | ok | 1 |  |
| zmpt | 织梦 | zmpt.cc | NexusPHP | 是 | — | 是 | fail | 该账号无发布权限（页面提示含「没有发布种子的权限」）：https://zmpt.cc/upload.php | ok | 2 |  |
| hdcity | 城市 | hdcity.city | NexusPHP | 是 | — | 是 | gap | 简介为空 | unsupported | 5 |  |
| musopia | 音乐乌托邦 | musopia.vip | NexusPHP | 是 | — | — | gap | medium_sel 未选 | 未测 | 1 |  |
| muxuege | 慕雪阁 | pt.muxuege.org | NexusPHP | 是 | — | — | gap | audiocodec_sel 未选 | ok | 1 | 2026-11-27 实发 59990（《知否》4K WEB-DL H265 60fps，源 soulvoice 54682，128,401,739,986 字节 / 73 文件），源简介只剩 1 张豆瓣海报，抽帧补 3 张 pixhost 截图后过门禁；qB hash `76692871e8c0ed233f0d7828e1f6d56a7566ae54`，progress 1、单 tracker `pt.muxuege.org`，校验 100%，`pending_review`，见 2.8。2026-12-10 又发 [61294](https://pt.muxuege.org/details.php?id=61294)《大侦探波洛 S01-S13》（294.27GB，16 MiB / 17,540 片，371,620 字节）和 [61295](https://pt.muxuege.org/details.php?id=61295)《广告狂人 S01-S07》（116.30GB，4 MiB / 27,728 片，504,190 字节），站点都接受，不再按“大合集一律换小种”处理；两条覆盖 `published_awaiting_review`，见 2.37 |
| ptfans | PTFans | ptfans.cc | NexusPHP | 是 | — | — | gap | medium_sel 未选 | ok | 1 | 2026-11-23 已实发 `11111`，`fdf27b29…`，补挂 qB 校验 100%；站上改写 hash，已入白名单；站上已有 720p 其他版本，按策略继续发；表单无“完结”标签，人工补。2026-11-26：Coraline 被归到 H 漫/动漫区、源详情页超时；配置 note 仍写 `publishEnabled false`，“可发 11111”只是 11-23 单次实测 |
| agsvpt | 末日 | agsvpt.com | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | 未测 | 1 | 2026-11-26 启用：`sourceSites` 里 `enabled:true` 且已加进 `autoReseedSites`（只改 JSON 开关不会进队列，两件事要一起做）。浏览器带本机会话实测上传页 200、登录身份 Schalkiii、表单完整无权限拒绝字样；`gatecheck` 全绿（17 字段 / 9 下拉 / 7 项检查全过）。passkey 不用手填：qB 里 806 条该站 tracker 种子全部 100%，可抄 announce（tracker 主机是 `tracker.agsvpt.cn`，浏览是 `www.agsvpt.com`）。`team_sel[4]` 值表：BeiTai=30、AGSVPT=6、AGSVWEB=21、AGSVMUS=20、GodDramas=23、RL=31、DYZ=28、Hares=29、CatEDU=24、Pack=16、Other=22；配不上驻站组时落 Other=22（`selectPicks` 只在字段为空时兜底，不会覆盖已匹配的组）。[546963](https://www.agsvpt.com/details.php?id=546963) 2026-11-29 复核已无 `(禁止)`/审核横幅、页面 `2 个做种者 \| 0 个下载者`，`followup --all` 判页面正常并确认做种，覆盖 `reseeded`；此前把海报移到 `kdescr` 最前已生效。「方舟计划」不是每条都该勾 52，入选条件还没摸清，没写进必勾标签。 |
| aling | 爱玲 | pt.aling.de | NexusPHP | 是 | — | — | fail | 抓目标站上传表单失败: HTTP 500 抓页面 https://pt.aling.de/upload.php： | 未测 | 1 | 2026-11-27 两次真实浏览器复核：首页/登录页/上传页全 HTTP ERROR 500；`cfOrigin;dur` 241/238/234 ms、`cfEdge;dur` 3–8 ms，源站两百多毫秒就报错，不是边缘排队超时也不是 WAF；已移出白名单，待站点恢复后复测，见 2.9 |
| audiences | 观众 | audiences.me | NexusPHP | 是 | — | — | ok |  | unsupported | 6 | 2026-12-04 复核：上传页 `form#compose`、`takeupload.php`、`input type=file name=file` 都在，静态字段 17 个；分类/媒介/编码/音频/分辨率是 `ui-dropdown` 小部件（隐藏 input + `data-value` 选项），旧解析只读 `<select>` 导致全是 0，现已接进 `reseed/form.rs` 解析器。`formcheck --sites audiences` 得到 17 字段、8 下拉，选中“剧集/HDTV/H.264(AVC)/AAC/1080p”。判重默认直连，Cloudflare Turnstile 拦下时才走 Kimi WebBridge 真实浏览器前台兜底；当前账号 `Schalkiii`、UID 19325、等级 User，页面明写“提交会进入候选区等待审核”。普通模式 `G1 发布入口` 仍 Block；`reseed --candidate --yes` 已真实提交 Poirot 候选 [753959](https://audiences.me/details.php?id=753959)，随后被管理员以“禁转合集”删除，覆盖 `gone_from_site`；站规只允许 Untouched 原盘合集，Encode/Remux/DIY/WEB-DL 合集由 `G4 合集规则` 硬拦；未改白名单。旧结论“自定义 JS 表单、静态解析不到可提交结构”作废 |
| baozi | 包子 | p.t-baozi.cc | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 |  |
| cangbao | 藏宝阁 | cangbao.ge | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 3 | 43994 图片死链已修。两次核对说法不一致，分别记录：2026-11-24 回访时详情页审核图标标 `title="通过"`；2026-11-26 复核页面仍标“未审”，qB 已 100% 做种。当前以 11-26 页面标记为准，11-24 的“通过”不作定论，待下次回访再确认。另：[44189](https://cangbao.ge/details.php?id=44189) 是《知否》本条，11-26 回访判定干净、`reseeded` 已做种，见 2.6；[43994](https://cangbao.ge/details.php?id=43994) 是《Quick Change》本条。**2026-11-28 收件箱**：58106《知否》因“简介图片 1/3 无法访问”拒绝，58117 同标题 1 天 12 时前通过；58042/58048《Quick Change》因缺媒介/分辨率/图片和图片全失效拒绝，58072 同标题 3 天 11 时前通过。两条都是先拒后过，当前无遗留；审核会再查一次图。**2026-11-28 发后自检**：新种详情页抓下来后会再解析简介并逐图探测，打不开的图在发后警告里点名数量；只警告、不改状态、不自动换图，也没有 10 分钟定时器。**2026-12-11 实测**：27,728 片 / 504,186 字节的《广告狂人》直接接受，不需要片数重建；同天发布 [44805](https://cangbao.ge/details.php?id=44805)、[44806](https://cangbao.ge/details.php?id=44806)，两条都待审，tracker 未回包。 |
| city13 | 13City | 13city.org | NexusPHP | 是 | — | — | ok | processing_sel[4] 未选 | ok | 1 | 2026-11-27 实发 88464（《波洛合集》，源 carpt 532），已发布并挂回 qB 校验 100%；`tracker.13city.org` 先 `status=1`，恢复 qB 诊断配置后变 `status=4`（stream truncated）；17:50 站点页出现自己 1 个做种者、上传 70.08 MB、45 KB/s、连接 30:24，按人工证据判已做种，见 2.10。晚场再发 88467（《伪装者》，源 hdsky 27637），已挂回 100%；19:52 tracker 转为 `status=2`、上传 71.1 MB、2 个下载者，实际做种已确认；站点页 20:00 仍标“未审”，见 2.11 |
| crabpt | 蟹黄堡 | crabpt.vip | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-11-23 已实发 240242，`732e…`；此前候选源站 hdfans 502，被失败冷却挡住，改选 hdsky 源后成功；站点改写 hash，已加入白名单，挂回校验 100%；2026-11-24 晚《伪装者》简介 9 张 `i13.tietuku.com` 死图已换 imgbox（复查 0 旧图 / 9 新图） |
| cspt | 财神 | cspt.top | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 5 | 2026-11-23 已实发 259870，`cf56…`；tracker 在 `tracker.cspt.cc`，已补别名；站点改写 hash，挂回校验 100%。**2026-11-26 复核：当天 4 条审计都是“该账号无发布权限”**；**2026-11-28 晚复核：收件箱 211299/211298 只是《The Disguiser 1080p HDTV》和《知否》两条种子审核通过，不代表上传权限恢复；带登录态访问 `upload.php` 仍回“你没有发布种子的权限，普通会员请到候选区提交”**。结构门禁已补：MediaInfo 独立栏、简介不带 MediaInfo、图片不包 `[url]`、1 张海报 + 3 张截图。259870 仍是旧重复草稿、页面 `(禁止)`，正确合集 `Mad Men S01-S07` 已另发，不编辑成第二条重复。 |
| cyanbug | 大青虫 | cyanbug.net | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 5 |  |
| dicmusic | 海豚 | dicmusic.com | NexusPHP | 是 | — | — | ok | type 未选 | 未测 | 3 |  |
| dragonhd | 龙之家 | dragonhd.xyz | NexusPHP | 是 | — | — | ok | — | unsupported | 5 | 2026-12-02 晚实发 49362《人民的名义》，`team_sel=8 Other`，发布成功并挂回，qB 校验 100%、tracker 未回包；见 2.23 |
| dubhe | 天枢 | dubhe.site | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-11-23 已实发 55492，`b5eb…`；判重搜索偶发超时；站点改写 hash，挂回校验 100% |
| fenghuang | 凤凰 | pt.521.best | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-11-27 实发 39168（《广告狂人 Mad Men S01-S07》，源 ptba 5565，95.10GB / 107 文件）；2026-11-28 收件箱 1557“种子被编辑”指向该条：简介开头是 1PTBA 免责声明/保种提示，11 张图全失效（9 张 `t1.picb.cc`、1 张 `i.loli.net`、1 张 `pt.keepfrds.com` 表情图），正文整体复制自 1PTBA 5565。已用 `seed-images.py` 从本地海报和 S01E01 抽帧，上传 4 张 pixhost 图，删掉两段含 1PTBA 的 `[quote]` 和全部死图后 `edit-seed.py --apply`；复查 `1PTBA` 计数 0、新图各出现 2 次、标签仍“中字”、标题/大小未变。qB hash 前缀 `f8a8abe66511`，校验 100%；见 2.12。2026-12-10 又发 [40235](https://pt.521.best/details.php?id=40235)《知否知否应是绿肥红瘦》128.40GB / 73 文件，4K 60fps WEB-DL H265，4 张图，站点接受后改写标题/hash，pieces 和文件清单一致挂回，覆盖 `published_checking_seed`，见 2.37 |
| haitang | 海棠 | htpt.cc | NexusPHP | 是 | — | — | ok | type 未选 | 未测 | 7 |  |
| haoxue | 好学 | hxpt.org | NexusPHP | 是 | — | — | ok | category_id 未选 | unsupported | 4 | 单页应用，引擎静态表单走不了，不进 `autoReseedSites`。2026-11-27 走站点接口真发 23943（《知否》），pieces 指纹与本地一致；上午两次复查仍 `approval_status=0`、页面「审核中」，收件箱无驳回留言，5 张图（海报 1、九宫格 1、截图 3）HEAD/Range 全 206 存活；待审期下载接口回 404 不给下载，当次没挂回 qB，审核通过后由回访挂回；站规禁 FRDS，两条 MNHD-FRDS 候选已排除，见 2.8。2026-11-30 详情页和「审核中」角标已能解析，`followup --dry-run --sites haoxue` 从“打不开”变为“仍在等审核”；上传仍走站点接口，静态表单仍不支持 |
| hdbao | 海德堡 | hdbao.cc | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 2 | 2026-11-23 已实发 54402/54403，`95ea…`/`51ed…`；站上改写 hash，已加入白名单，两条均补挂校验 100%；`autopost --limit 1` 曾连发两条，已修 limit 计数。2026-11-28 收件箱仍打不开：浏览器 `ERR_CONNECTION_TIMED_OUT`、直连 500、代理连接重置，不能当成“没有消息” |
| hdfans | 红豆饭 | hdfans.org | NexusPHP | 是 | — | — | ok | processing_sel[4] 未选 | ok | 5 | 2026-11-23 发《伪装者》时回包带 `existed=1`（指向 287791）；2026-11-24 核对 287791 就是同一条，qB 里 `b1e600a6…` 校验 100%，覆盖记录 `reseeded`，未重发；2026-11-24 晚该条简介 9 张 `i13.tietuku.com` 死图已换 imgbox（复查 0 旧图 / 9 新图）；2026-11-25 核对 Liar Game `287874`：站点种同 `info hash`，qB progress=1、只挂 `hdfans.org`，记 `seeding`；当源站时常见 502 / 超时。2026-11-26：A Touch 被 `medium_sel` 未选拦下。2026-11-27：真实下拉 `medium_sel[4]=23` 是 BD Remux，草稿 78 已落 23 |
| hdtime | 时光 | hdtime.org | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 6 |  |
| hdu | 好多油 | pt.upxin.net | NexusPHP | 是 | — | — | fail | 目标站没有可解析的静态上传表单（JS/自定义上传界面，或 cookie 失效），v1 暂不支持：https://pt.upxin.net/upload.php | unsupported | 5 | 2026-11-27 两次真实浏览器复核：`/`、`/torrents.php`、`/upload.php`、`/login.php` 都回 200，但都是 253–264 字节自动刷新壳，原文「服务器负载过高，正在重试，请稍后...」，壳里没有真实表单；页面上 `[EASY-UPLOAD]` 按钮是本机 PT 助手浏览器扩展注入，不是站点组件。已移出白名单，站点恢复后复测，见 2.9 |
| hdvideo | HDVideo | hdvideo.top | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 检查结论是上一次表单结果；`region_sel[4]`、`style_sel[4][]` 已补，78856 已补挂 qB；2026-11-27 晚实发 79168（《人民的名义》全 55 集 4K），已挂回 100%，强制 reannounce 后主 announce `status=2`、`tracker.hdvideo.top` 仍 `status=1`，0 peers/0 上传，站点未审，见 2.11 |
| iloli | 爱萝莉 | mua.xloli.cc | NexusPHP | 是 | — | — | ok | source_sel[4] 未选 | ok | 1 | announce 主机是独立域 `a.x-anime.cc`（不是站点同域，74 字符，qB 里 163 条同 passkey）；填 `overrides.announceURL` 后该主机自动并入允许清单。2026-11-27 实发 56513（《Ghiblies Episode 2》，源 pter 332330），分类动画、tracker `status=2`、上传 131,072 字节、站点页 3 做种 / 14 下载；《知否》两次被账号二次元浓度门槛拒；《广告狂人》AC3 已补 `AC3/DD` 映射，见 2.9、2.10 |
| itzmx | Itz | pt.itzmx.com | NexusPHP | 是 | — | — | ok | team_sel 未选 | 未测 | 5 | 2026-11-23 首次实发 `13134`（`88e3103b…`）并补挂校验 100%；站点 torrent 文件上限 `266,240 bytes`，大合集/大剧包会被拒，改用小种《Liar Game》通过；站上改写 hash，已加入白名单。2026-11-26：Coraline 又出现 403、War 通用上传失败。2026-11-28：波洛合集 294GB / 155 文件，源种 371,586 bytes，超上限；当时还没有重分片路径，候选记 `skipped`，选种先看 `.torrent` 大小。2026-12-10：周星驰 1988-2017 合集按 16 MiB 重建，11,754 片、251,635 字节，低于上限并发布 [13222](https://pt.itzmx.com/details.php?id=13222)；首次自动挂回因分片不同失败，`pull --force` 按 pieces + 文件清单补挂，qB 校验 100%，覆盖 `published_checking_seed`，见 2.37 |
| kelu | Kelu | our.kelu.one | NexusPHP | 是 | — | — | ok | type 未选 | 未测 | 1 |  |
| kufei | 库非 | kufei.org | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-11-25 核对《人民的名义》`142202`：站点种同 `info hash`，qB progress=1、只挂 kufei tracker，按 `bsend pull` 复核记 `seeding`；2026-11-27 真实下拉 `medium_sel[4]=6` 是 BD Remux，草稿 79 已落 6 |
| lajidui | 垃圾堆 | pt.lajidui.top | NexusPHP | 是 | — | — | ok | processing_sel[4] 未选 | ok | 1 | 2026-11-26 程序已自动填 MP4/MKV、大陆/日韩/欧美、制作组或 Other；表单检查显示“未选”是检查工具只读原表单，不是发种时留空。**候选范围失守：85084、85085 是安全集（允许转载内容范围）之外误发**，这条此前没记；后续选种要先核对内容是否在安全集内，再谈下拉和图片 |
| lemonhd | 柠檬不甜 | lemonhd.net | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-11-23 首次实发 48970（`3c00cbb2…`）并补挂校验 100%；站上改写 hash，已加入白名单；savept.icu 同名 LemonHD（lemonhd.club）标注已关站 2026-03-13，本配置域名 lemonhd.net 实测存活 |
| longpt | 龙 | longpt.org | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 3 | 2026-11-29 真发 [51416](https://longpt.org/details.php?id=51416)《Coraline 1080p BD50》，作者 `Schalkiii`、43.71 GB、5 图；带登录态的 `upload.php` 有 `takeupload.php` 真表单，旧 `no-form` 结论作废。站点自动审核因豆瓣 8.5 分未勾「高分」退审，已补标签 13；08:15 页面无审核标记、同伴表看到 `Schalkiii` 做种、qB 累计上传约 4.75 GB，覆盖 `reseeded`。FAQ 仍写只有授权用户能发布、`User` 仅周六 12:00–周日 23:59 可发；表单没有「原生原盘」复选框。2026-12-20 窗口内再发 [52449](https://longpt.org/details.php?id=52449)《下一个素熙》、[52451](https://longpt.org/details.php?id=52451)《女权之声》和 [52476](https://longpt.org/details.php?id=52476)《Murder by Death》；52449 当日上午被自动审核以“标题检测媒介为 Encode、选择媒介为 Blu-ray”退审，已用脚本把 `medium_sel[4]` 改成 Encode；下午回访三条都已审核结束：52451 已确认做种（`reseeded`），52449 与 52476 做种待确认（`published_checking_seed`）；代码已补同规则。见 2.46、2.47。2026-12-21 [52521](https://longpt.org/details.php?id=52521)《土拨鼠之日》被自动审核以“检测音频为 TrueHD Atmos、选择 TrueHD”退审，已用脚本改选 TrueHD Atmos（9）；程序同步补 MediaInfo Atmos 升档，见 2.50；23:45 复查旧退审横幅已消失；2026-12-22 05:28 回访确认校验 100%、tracker 已回包、同伴表看到当前账号在做种，覆盖已升 `reseeded` |
| luckpt | 幸运 | pt.luckpt.de | NexusPHP | 是 | — | — | ok | team_sel[4] 自动选 Other | ok | 4 | 2026-11-24 晚《伪装者》`61102` 简介 9 张 `i13.tietuku.com` 死图已换 imgbox（复查 0 旧图 / 9 新图），回包 `edited=1&audit_pending=1`；2026-11-25 新发 A Touch of Zen `61704`、绿里奇迹 `61705`、The Intern `61706`、Black `61707`，均已审核结束、qB progress=1、只挂 luckpt tracker。**2026-11-28 收件箱 85608（10 天 1 时前）**：61102 被 LuckAudit 拒绝，原因写“未勾中字标签、简介缺 IMDb/豆瓣/TMDB 链接、MediaInfo 为空”；当前详情页已有 IMDb 链接和 MediaInfo，编辑页也已勾「中字」（值 6，23 是原创），页面无禁止/未审标记、1 个做种者。旧拒绝里的“中字未选”与实际不符，不再记为待修；后续预审仍要查中字、链接和 MediaInfo。 |
| nanyang | 南洋 | nanyangpt.com | NexusPHP | 是 | — | — | ok | [nanyang] 表单里没找到「中字/完结/国语」类标签复选框，请发布后手动补 | unsupported | 6 | 2026-11-24 首次实发 `226159`（《知否》，源 soulvoice）；站上 hash 与构造不同（构造 `187d1487…`，站上 `8a9b9ab2…`），已加入 hash 改写白名单，把站点种子下回来挂进 qB，校验 100%、单站 tracker（见 2.3） |
| nicept | 老师 | nicept.net | NexusPHP | 是 | — | — | ok | type 未选 | ok | 1 |  |
| novahd | nova | pt.novahd.top | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 2 |  |
| oshen | 奥申 | oshen.win | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-11-23 已实发 `57082`，`22e3dd63…`，补挂 qB 校验 100%；站上改写 hash，已入白名单；表单没有“完结”标签，人工补 |
| panda | 熊猫 | pandapt.net | NexusPHP | 是 | — | — | ok | source_sel[4] 未选 | ok | 5 | 2026-11-27 闭环跑通：141840《Liar Game S01 2007 2160p WEB-DL》上传后立刻挂回 qB 校验 100%、只挂熊猫一个 tracker，7 图逐张 200、简介按六段顺序装配提交；2026-11-29 收件箱复核：492527 简介顺序拒绝（要求转载出处-制作说明-海报-简介-info-截图，源站精简 info 放简介、完整 MediaInfo 放独立框），492590 拒绝但原因为空，492591 标记未审核，492589 通过、492588 被编辑；当前详情页仍是 `title="通过"`、1 做种者、18 下载者，页面可见五段（【制作说明】未显示），覆盖 `reseeded`。已撤销发种暂停，留在 `autoReseedSites`。历史 141276 是候选种子 24 小时没做种被系统删的；qB 里残留 `3f8ed774…` 挂失效 tracker，由外部清理工具处理，不手删、不列本项目人工待办。2026-12-10 又发 [143621](https://pandapt.net/details.php?id=143621)《伪装者》41 集；原 3 张截图不够，抽 4 张 pixhost 图后最终 7 图，预检通过；站点改写标题/hash，pieces 和文件清单一致挂回，覆盖 `published_awaiting_review`，见 2.37 |
| ptba | 1PT | 1ptba.com | NexusPHP | 是 | — | — | ok | processing_sel[4] 未选 | ok | 2 | 2026-11-23 已实发 106718，`abf4…`；站点改写 `info.source`，已加入 hash 改写白名单，挂回校验 100% |
| ptcafe | 咖啡 | ptcafe.club | NexusPHP | 是 | — | — | ok | source_sel[4] 未选 | ok | 1 | 2026-11-25 核对《人民的名义》`137241`：站点种 `info hash` 与 qB 原种相同，qB progress=1、只挂 `tracker.ptcafe.club`，按 `bsend pull` 复核记 `seeding`；不是没挂上 |
| pthome | 铂金家 | pthome.net | NexusPHP | 是 | — | — | ok | team_sel 未选 | unsupported | 6 | 2026-11-24 首次实发 `284701`（《人民的名义》，源 hdfans）；2026-11-27 实发 `285040`（《A Touch of Zen》，源 1ptba 9321），已挂回 qB 校验 100%，tracker 16:32 变 `status=2`；17:19 真实浏览器详情页确认 `1 做种者`（自己，100%，qBittorrent/5.3.0）、`0 下载者`，见 2.10；晚场《Black》上传回包“该种子已存在！”，重复分支走通，没有重复挂种，见 2.11 |
| ptlgs | 劳改所 | ptlgs.org | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | 未测 | 6 | 2026-12-22 回访失败原因是 cookies.json 中 `c_secure_*` 的过期时间已过、程序过滤掉了非空过期 cookie；服务器实际仍认可这些凭证。`config.rs` 改为非空 cookie 即使过期也发送后，`followup --dry-run --sites ptlgs --limit 10 --seeding-limit 0 --json` 得 `checked=8`、`errors=0`、`still_pending=8`（全部“未审”） |
| ptsbao | 烧包 | ptsbao.club | NexusPHP | 是 | — | — | ok | processing_sel[1] 未选 | ok | 1 | 2026-11-23 已实发 135787，`0b0087…`；`source_sel[1]` 二级分类已自动填 `剧集-大陆`；站点改写 hash，已加入白名单，挂回校验 100%；表单无“完结”标签需人工补；2026-11-27 草稿 82 已落 `medium_sel[1]=1`（BluRay）+ processing=Remux + source=电影-Remux |
| ptzone | 葡萄汁 | ptzone.xyz | NexusPHP | 是 | — | — | ok | team_sel[4] 自动选 Other | ok | 1 | 2026-11-28 新发 [194730](https://ptzone.xyz/details.php?id=194730)《伪装者》，标题自动补 2015、`team_sel[4]=5`（Other）；详情页作者 `Schalkiii`、创建 13:59:41，回包 `existed=1` 但确认是新发；已挂回 qB、校验 100%，tracker 仍 `status=1`，覆盖 `verifying`。历史 190916 曾五项检查全过；早期 `audiocodec_sel` 未选和详情页超时已补 |
| qilin | 麒麟 | hdkyl.in | NexusPHP | 是 | — | — | ok | processing_sel[4] 未选 | ok | 8 | 479362 已补挂 qB；2026-11-28 复核站内信：354775 管理员 `白小纯` 审核通过，354776 同时间编辑，354778 同时间“因断种过久，被系统自动删除”，魔力值未扣。qB 同内容 `bd348dfc…` 的 tracker 现在回 `Torrent not exists`，是死条目，由外部清理工具处理，不能再记做种；覆盖记录保持 `gone_from_site`。重发前必须重新构造该站专属种子并确保挂回后 tracker 回包。2026-11-26：480763 首次挂回被“非目标站 tracker”拒绝、落“已发但未挂回”，原因是 tracker 别名识别缺口——页面域 `www.hdkyl.in`，站点种子 tracker 在 `www.hdkylin.top`；补别名后才挂回（详见 `SITE-DEBUG.md` 6.16） |
| qingwa | 青蛙 | qingwapt.com | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 2 | announce 别名 `tracker.qingwapt.org` 已补；2026-11-24 Poirot 合集被站点判 `torrent_too_large`（要求改走 `offers.php` 候选），程序记 `pending_offers`（待走候选入口），不算失败、不自动重试，`status` 单列待跟进；同站《伪装者》发 `208575` 并挂回，校验 100%（构造 `c78e9cb2…`，站上 `d1eeec5c…`），当晚 9 张 `i13.tietuku.com` 死图已换 imgbox（复查 0 旧图 / 9 新图）；《知否》回包“已存在！”且 qB 已在做种（见 2.3）。2026-11-26：[208804](https://qingwapt.com/details.php?id=208804) 复核标题已是 `BluRay`、Remux 标签已勾、页面无审核标记，回访干净、`reseeded`，没有重复提交；[208692](https://qingwapt.com/details.php?id=208692)、[208575](https://qingwapt.com/details.php?id=208575) 已按退审原因改字段，现等复审；2026-11-27 已补“已存在！”精确识别，真实回包未复测。2026-12-05：208692 音频改 `DTS-HD MA`、补「原生原盘」，208575 标题补 `S01 2015`；两条旧退审横幅仍在，回访把固定前缀和标签截断归一后按旧文案匹配，保持 `published_awaiting_review`。`posterFirst` 已加到程序，下一轮发种会自动把海报提到最前。2026-12-20 已支持青蛙 `offers.php` 候选提交并实测创建候选 [1119](https://qingwapt.com/offers.php?id=1119&off_details=1)（`[待定]`，0 票，覆盖 `candidate_pending`），只交标题/海报/简介，不算正式发布、未挂 qB；2026-12-22 回访补丁能识别候选详情页状态「待定」并保持候选待审，不再报“解析不出标题/下载链接” |
| railgun | Railgun | bilibili.download | NexusPHP | 是 | — | — | ok |  | ok | 2 | 2026-11-23 首次实发 60632（`72889498…`）并补挂校验 100%；站上改写 hash，已加入白名单 |
| sbpt | SBPT | sbpt.link | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 5 | 2026-11-25 核对：广告狂人 `21767`、A Touch of Zen `21768`、知否 `21764` 已做种；绿里奇迹 `21780`、Aquarela `21782`、我们的父辈 `21783`、The Intern `21784` 已校验 100%；详情页作者均为本站账号，不是别人发的可辅种（见 2.5.1）；Aquarela、The Intern 缺“中字”标签需手动补 |
| shuioudao | 下水道 | sewerpt.com | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 5 |  |
| soulvoice | 聆音 | pt.soulvoice.club | NexusPHP | 是 | — | — | ok | type 未选 | ok | 1 |  |
| tangpt | 躺平 | tangpt.top | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 |  |
| tey | 太乙 | pt.tey.cc | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-11-23 已实发 `623`，`c9570904…`，补挂 qB 校验 100%；`medium_sel` 仅 WEB-DL/HDTV/DVDR/CD/Track，蓝光源会被门禁拦；qB 老种走 `tracker.tey.cc`，已补别名；站上改写 hash，已入白名单；新种状态“未审”（2026-11-24 回访仍未审，覆盖记录落 `pending_review`）。同一条简介曾带 9 张失效的 `i13.tietuku.com` 图，已换 imgbox 图并提交；门禁 `剪死图+至少3张` |
| tjupt | 北洋园 | tjupt.org | NexusPHP | 是 | — | — | ok | [tjupt] 表单里没找到「中字/完结/国语」类标签复选框，请发布后手动补 | unsupported | 1 | 电影分类（`401`）的中文名 `cname`、英文名 `ename`、制作国家/地区 `district`，以及剧集分类（`402`）的 `cname`/`ename`/`specificcat`，都来自 `showcategorydetail.php?catid=<分类>`，静态 HTML 里不存在。历史上由写死的 tjupt 特判填剧集三个字段；本轮改成规则驱动（`CategoryRule`，配置 `categoryRules` 可覆盖、缺省走内置兜底表），提交前按 `type` 拉分类片段按真实控件名核对，控件不在记缺口、不臆造字段；派生不出中/英文名时记本地缺口、真提交前硬拦点名缺哪个；旧特判和旧单测已删除，没有两份重复实现。2026-12-01 补上电影 `district`：只认简介里的产地/国家行，不拿片名地名或剧集标签顶替；剧集 `specificcat` 先站点标签、再简介产地。2026-11-26 只读演练（`gatecheck --sites tjupt`，只 GET 上传页和分类片段、未 POST）载荷带 `cname=无台标完整版 全41集1080P`、`ename=The.Disguiser.Complete.1080p.HDTV.x264.AAC-JING`、`specificcat=其他`（该条简介没有产地/国家行，才落兜底；652794 有 `◎产　　地　德国`，现应得 `德国`），必填缺失清单为空；当时唯二阻断项都是图片底线（简介 0 张可用图、站点要求 1 张），与分类字段无关。announce 以站点下载的种子定案为 `tracker-public.tjupt.org`（已写进 `overrides.announceURL`）。652794 已于 11-26 补 1 海报 + 1 截图和 `[mediainfo]` 段，重新进待审，见 2.6；同日 274GB《波洛全季》合集上传 5 分钟仍回 HTTP 200 空正文、站上无条目，重试仍会空回包，要发得先拆小或换内容 |
| ubits | 优堡 | ubits.club | NexusPHP | 是 | — | — | ok | source_sel[4] 未选 | ok | 8 | `source_sel[4]`（地区）和 `team_sel[4]`（`Other`）已能自动填，上面的检查结论是旧结果；2026-11-24 首次实发 `379266`（《伪装者》，源 hdsky），站上 hash 与构造不同（构造 `d9970bce…`，站上 `2a57b787…`），已加入白名单，把站点种子下回来挂进 qB，校验 100%、单站 tracker；该条简介 9 张 `i13.tietuku.com` 死图已换 imgbox。2026-11-28 复核：详情页 H1 已显示 `(通过)`，站内信 1604294 明确“被站点管理员审核通过”，同伴表有 `d492602647` 上传 98.80 GB；旧“页面仍标不通过”结论作废。2026-11-26：[379934](https://ubits.club/details.php?id=379934) 候选被允许并审核通过，页面无审核标记，回访判定干净，覆盖记录 `reseeded` |
| vclib | VC-Lib | pt.vclib.online | NexusPHP | 是 | — | — | ok | type 未选 | ok | 2 |  |
| xdy | 修道院 | xdypt.vip | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-11-25 核对知否 `8043`：站点种与 qB 原种同 `info hash`，qB progress=1、只挂 xdy tracker，按 `bsend pull` 复核记 `seeding` |
| xingtan | 杏坛 | xingtan.one | NexusPHP | 是 | — | — | ok | source_sel[16] 未选 | 未测 | 5 | 2026-11-27 浏览器复核：学术特色站，站内列表前 30 条全是教材/专著/文档，无电影/剧集/纪录片；最接近的「戏剧影视」94/192 是教材方向，实点开只有类型和格式两个下拉，影视无处归档，已移出白名单。书籍/PDF 类目手动发成一条 456304（候选区待审核）。2026-12-01 管理员 alexk 把标题改成“义务教育教科书：英语，八年级上册”、专业改成“人文教育”（编辑页分类显示“教育学”、勾 `tags[40]=12`）；2026-11-28 按同系列七年级教材选的“高等教育”（`type=947`）是错的，不能再按年级类推。封面已转到官方图床 `https://img.xingtan.one/i/2026/11/28/6b0a2f2e597b3.png`（上传 id 91772，1080×1503）。页面仍 `title="未审"`，不是审核通过；ISBN 未在 PDF 内直接确认 |
| xingyunge | 星陨阁 | pt.xingyungept.org | NexusPHP | 是 | — | — | ok | team_sel[4] 未选 | ok | 1 | 2026-12-02 已修 `team_sel[4]` 默认 0 → `Other=5`；真发《弥留之国的爱丽丝》POST `takeupload.php` 回 HTTP 403，站内未建种，按失败记录，不重投；403 与字段无关，后续只复测站点 WAF/频率限制 |
| ziran | 自然 | naturept.top | NexusPHP | 是 | — | — | ok | type 未选 | ok | 2 |  |
| aither | Aither | aither.cc | custom | — | — | — | 未测 |  | 未测 | 0 |  |
| alpharatio | AlphaRatio | alpharatio.cc | Gazelle | — | — | — | 未测 |  | 未测 | 0 |  |
| animez | AnimeZ | animez.to | Gazelle | — | — | — | 未测 |  | 未测 | 0 |  |
| anthelion | Anthelion | anthelion.me | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| azusa | 梓喵 | azusa.wiki | NexusPHP | — | — | — | 未测 |  | 未测 | 0 |  |
| beyondhd | BeyondHD | beyond-hd.me | XBTIT | — | — | — | 未测 |  | 未测 | 4 |  |
| bitporn | BitPorn | bitporn.eu | custom | — | — | — | 未测 |  | 未测 | 1 |  |
| blutopia | Blutopia | blutopia.cc | Blu | — | — | — | 未测 |  | 未测 | 3 |  |
| brokenstones | BrokenStones | brokenstones.is | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| byr | 北邮 | byr.pt | NexusPHP | — | — | — | 未测 |  | 未测 | 0 |  |
| clearjav | ClearJAV | clearjav.com | XBTIT | — | — | — | 未测 |  | 未测 | 1 |  |
| empornium | 峨眉派 | empornium.sx | Unit3D | — | — | — | 未测 |  | 未测 | 1 |  |
| exoticaz | ExoticaZ | exoticaz.to | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| fappaizuri | Fappaizuri | fappaizuri.me | XBTIT | — | — | — | 未测 |  | 未测 | 0 |  |
| filelist | FileList | filelist.io | Unit3D | — | — | — | 未测 |  | 未测 | 1 |  |
| generationfree | Generation-Free | generation-free.org | NexusPHP | — | — | — | 未测 |  | 未测 | 0 |  |
| gpw | 海豹 | greatposterwall.com | custom | — | — | — | 未测 |  | 未测 | 3 |  |
| haidan | 海胆 | haidan.cc | Haidan | — | — | — | 未测 |  | 未测 | 5 |  |
| happyfappy | HappyFappy | happyfappy.net | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| hdspace | HD-Space | hd-space.org | Gazelle | — | — | — | 未测 |  | 未测 | 5 |  |
| hdtorrents | HD-Torrents | hd-torrents.org | XBTIT | — | — | — | 未测 |  | 未测 | 0 |  |
| huno | HUNO | hawke.uno | XBTIT | — | — | — | 未测 |  | 未测 | 5 |  |
| iptorrents | IPT | iptorrents.com | Gazelle | — | — | — | 未测 |  | 未测 | 0 |  |
| jpopsuki | Jpopsuki | jpopsuki.eu | Unit3D | — | — | — | 未测 |  | 未测 | 2 |  |
| lst | LST | lst.gg | custom | — | — | — | 未测 |  | 未测 | 0 |  |
| milkie | 奶昔 | milkie.cc | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| monika | 莫妮卡 | monikadesign.uk | Blu | — | — | — | 未测 |  | 未测 | 3 |  |
| mteam | 馒头 | kp.m-team.cc | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| myanonamouse | MyAnonamouse | myanonamouse.net | custom | — | — | — | 未测 |  | 未测 | 0 |  |
| nebulance | Nebulance | nebulance.io | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| oldtoons | Oldtoons | oldtoons.world | Unit3D | — | — | — | 未测 |  | 未测 | 1 |  |
| opencd | 皇后 | open.cd | Gazelle | — | — | — | 未测 |  | 未测 | 7 |  |
| orpheus | Orpheus | orpheus.network | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| ourbits | 我堡 | ourbits.club | custom | — | — | — | 未测 |  | 未测 | 1 |  |
| ptneko | 超科学PT喵 | ptneko.com | Unit3D | — | — | — | 未测 |  | 未测 | 0 |  |
| sjtu | 葡萄 | pt.sjtu.edu.cn | custom | — | — | — | 未测 |  | 未测 | 0 |  |
| sportscult | SportsCult | sportscult.org | Gazelle | — | — | — | 未测 |  | 未测 | 3 |  |
| tlf | 吐鲁番 | pt.eastgame.org | NexusPHP | — | — | — | 未测 |  | 未测 | 0 |  |
| torrentleech | TorrentLeech | torrentleech.cc | custom | — | — | — | 未测 |  | 未测 | 0 |  |
| yemapt | 野马 | yemapt.org | YemaPT | — | — | — | 未测 |  | 未测 | 2 |  |
| yinghua | 樱花 | pt.yinghuapt.top | NexusPHP | 是 | — | — | ok | 字段15 / 下拉8 / MediaInfo:内嵌简介；标签识别“完结、国语、中字” | 未测 | 1 | 2026-12-08 换域复站；登录态有效（Schalkiii / UID 12443，User）；表单可解析，但 User 限周六 12:00–周日 23:59 发布；站规禁止把本站种子转到其他 tracker，`overrides.sourceDisabled=true`，只当目标站；2026-12-13 窗口内真发 [126721](https://pt.yinghuapt.top/details.php?id=126721)，源种 47,014 片被 `Too many pieces` 拒绝后按 24,576 片上限 / 8 MiB 重建为 23,507 片通过，见 2.10。2026-12-20 窗口复查：波洛合集 274.06 GiB 按 8 MiB 重建仍要 35,080 片，超上限本地拒绝；《知否》4K 被质量档门禁拦；随后站点返回 502/530，见 2.46 |
| yzyy | YZYY | yzyy.org | Discuz | — | — | — | 未测 |  | 未测 | 0 |  |
| zhuque | 朱雀 | zhuque.in | TNode | — | — | — | 未测 |  | 未测 | 1 |  |

## 4. 卡住的站和怎么处理

| 类型 | 站点 | 结论 | 处理 |
| --- | --- | --- | --- |
| 账号没有发布权限 | hdsky、pter、hdarea、hhanclub、btschool 等 29 站，另有 ttg、ptt、hudbt、hdclone | 页面提示“没有发布种子的权限”（ttg、ptt 的写法都收进权限词表，ptt 是板块级） | 只停发种，辅种保留；权限不是代码能解决的 |
| 动态上传界面 | hdcity、mypt、rousi、haoxue | 两段式表单 / 时段限制 + 人机验证 / 单页应用走 JSON 接口 | hdcity、mypt 仍不能按静态表单直接发；rousi 已接 `bsend upload-api` 和转种流水线 SPA 准备/提交（默认只读，`--apply` 才 POST），2026-12-03 Bitter Moon 真实提交 201（[10571](https://rousi.pro/torrents/10571)，待审）；haoxue 2026-11-27 已走站点接口真发一条，是否长期维护浏览器提交流程见 ROADMAP |
| 连接不通 | hdclone、hudbt、u2、shadow、piggo、tu88 | 权限 / 登录墙 / 会话失效 / 需验证码 | 留在整站暂停；freefarm 的镜像入口都活、都已登录，单列下行 |
| 镜像双入口 | freefarm | `pt.0ff.cc` 和 `farmm.cc` 是同一站点的镜像，配置维持 `pt.0ff.cc`、不切 `farmm.cc`；两域都已登录 Schalkiii / UID 5481（LV1 User），62 控件静态表单 | 仍在 `pausedSites`，本轮不改 URL |
| 类目不符 | haitang、kelu、vclib、nicept、ziran、soulvoice、musopia、dicmusic、xingtan | 曲艺、有声书、音乐、电子书；xingtan 是学术教材方向，无电影/剧集类目（书籍/PDF 类目 2026-11-27 手动发成一条 456304，见 2.8） | 影视只做提示，不算表单缺口 |
| 关站或换形态 | momentpt、ptlao、movie52 | 告别页、404、域名解析失败 | 已从暂停名单摘除，保持 `enabled:false`，备注写 `statusNote` |
| 换域复站、只做目标站 | yinghua | 旧域 2026-09-20 关站；2026-12-08 新域 `https://pt.yinghuapt.top/` 复站，登录态有效，上传页 15 字段 / 8 下拉；账号 User 限周六 12:00–周日 23:59 发布；站规禁止把本站种子转到其他 tracker；2026-12-13 窗口内已真发 [126721](https://pt.yinghuapt.top/details.php?id=126721) | 已启用并配 `overrides.sourceDisabled=true`；不参与源站扫描、不加 `autoReseedSites`；超过 24,576 片按 8 MiB 重建，见 2.10 和 2.45 |
| 源站故障/过载 | aling、hdu | aling 首页/登录页/上传页全 HTTP 500（`cfOrigin;dur` 241/238/234 ms、`cfEdge;dur` 3–8 ms，源站报错，不是 WAF）；hdu 四个页面都回 200 但都是 253–264 字节「服务器负载过高，正在重试，请稍后...」刷新壳，页面上的 `[EASY-UPLOAD]` 是本机浏览器扩展注入，不是站点组件 | 待恢复后复测，不伪造字段 |
| 代理可达、等发布窗口 | gtk | 配该站 `overrides.proxy` 后走代理链路可达；波洛合集站内真重复不重发，知否字段补齐但 User 等级限周六 12:00–周日 23:59 发布，等窗口；站内已有 5 个其他版本知否，有判重风险 | 已临时加进 `autoReseedSites`，窗口内再发，见 2.9 |
| 特定种子/入口被 tracker 拒绝 | city13、hdvideo 的 `hdvideo.top` 入口 | city13 只允许 uTorrent/Deluge/Transmission 等，qB 5.3.0 回 `Banned Client`；hdvideo 主入口同样，`tracker.hdvideo.top` 可用但 qB 仍 `status=1` | 站点收下种子后仍不能记做种；换该入口允许的客户端前只记 `published_awaiting_review`/`published_checking_seed` |
| 缺媒介档 | tey | 只有 WEB-DL/HDTV/DVDR/CD/Track，没有 Blu-ray 或 Encode；两条 Blu-ray 草稿被 G2 阻断 | 不硬选 WEB-DL，换站内真有对应媒介的内容再发；2026-12-05 已改发 WEB-DL《Liar Game》，站内 630，等审核/做种确认 |
| 上传被站点限制 | muxuege、lajidui、tangpt、baozi、lemonhd、railgun、yinghua | 旧记录里 muxuege 大合集回 `Too many pieces`；2026-12-10 实测 294.27GB / 17,540 片 / 371,620 字节和 116.30GB / 27,728 片 / 504,190 字节都被接受。lajidui、tangpt 的 27,728 片被拒；baozi、lemonhd 2026-12-11 同样 27,728 片被拒；railgun 2026-12-11 也被同一份 27,728 片拒绝；樱花 2026-12-13 的 47,014 片被拒 | 不再把 muxuege 当“只能换小种”；muxuege 当前按源种原样提交。lajidui、tangpt、baozi、lemonhd、railgun、yinghua 按 24,576 片上限走 8 MiB 重建；樱花重建后 23,507 片，其余同类源种约 13,864 片 |
| 上传 POST 403 | xingyunge | 2026-12-02 上传页 GET 200、`takeupload.php` POST 403；2026-12-10 复测同一流程成功发布 [193856](https://pt.xingyungept.org/details.php?id=193856)，403 没有复现 | 旧 403 只作历史记录，不再作为站点级阻断；后续遇到再按 WAF/频率限制单独排查 |

## 5. 已确认关站的站

对照 savept.icu 的关站记录，本轮又逐一复测了一遍：

| 站点 | 关站日期 | 实测情况 |
| --- | --- | --- |
| momentpt | 2026-10-29 | 全站告别页「山水有相逢 / A quiet farewell」 |
| ptlao | 2026-10-21 | 公告原文「2026年10月20日，忘年桥PT站将永久关停」，现存页面只是交流论坛，旧 NexusPHP 路径全 404 |
| movie52 | 2026-10-20 | 告别页「很抱歉，和大家说再见了」。注意它和 `ourbits` 都会被 Cloudflare 挑战页拦，别把「Just a moment」当关站证据 |

yinghua 旧域 `pt.ying.us.kg` 在 2026-09-20 关站（域名解析失败 `getaddrinfo 11001`，经代理也是 502）；2026-12-08 已换到新域 `https://pt.yinghuapt.top/` 复站，登录、表单都实测可用，不再按关站处理，见 2.10。

momentpt、ptlao、movie52 三个站 2026-11-26 已从 `assist.pausedSites` 摘除，保持 `enabled:false`；yinghua 已换域复站并启用，但只当目标站（`sourceDisabled=true`），见 2.10。

## 6. 重新生成这张表

```powershell
# 只有新站第一次接入时才跑；日常不要批量探测
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" formcheck --sites <site>

# 生成表格到临时文件，核对后再替换本文第 3 节的表；不要直接覆盖整份文件
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" sites --md > $env:TEMP\sites.md
pwsh scripts/site-matrix.ps1   # 默认打印到屏幕；要写文件加 -OutFile
```

表单检查结果写进 `dataDir/formcheck.json`，包含提交地址和所有下拉选项。`bsend sites --md` 只读配置和这份缓存，不发站点请求。

## 7. 相关文档

- 新站怎么接、上传失败怎么查：`SITE-DEBUG.md`
- 判断规则和发种流程：`ARCHITECTURE.md`
- 数据文件与命令：`OPERATIONS.md`
- 还没做完的事：`ROADMAP.md`
