# BoxSend 是怎么工作的

这份文档讲清楚三件事：BoxSend 为什么这样判断、一条种子怎么发出去、出问题时先看哪里。运行数据和命令在 `OPERATIONS.md`，站点情况在 `SITES.md`，还没做完的事在 `ROADMAP.md`。

## 1. 它解决什么问题

BoxSend 做两件事：

- **发种**：qBittorrent（下称 qB）里已经下好的影视内容，上传到另一个 PT 站。
- **辅种**：目标站已经有同一套文件内容，把站点的种子下载回来，挂进 qB 一起做种。

只处理影视、剧集、纪录片。教育、成人等类型由标题关键词黑名单拦掉，命中后不占当天的发布额度。

代码主体在 `rust/`：`bsend` 是引擎，`bsend-cli` 是命令行 `bsend.exe`，`bsend-gui` 是桌面界面。根目录的 `Sources/` 和 `Tests/` 是早期 Swift 版本存档，`windows/` 是打包脚本，都不是现在开发主线。

## 2. 判断目标站有没有：看 qB，不逐站搜索

这是现在最核心的规则。

- qB 里某段内容带着目标站的 tracker，就认为目标站已经有这段内容。
- qB 里没有目标站的 tracker，就认为目标站大概率没有。
- 平时不再为了“有没有”去逐个站点搜索。搜索很慢、容易被限流，站点改版后结果也不稳定。
- 只有真要发某一条之前，才对目标站再确认一次；这一步已经接进发种前检查，不额外逐站搜索。

tracker 是种子文件里记录的站点服务器地址。判断时会把域名大小写、端口、路径、`user:pass@` 前缀、域名末尾的点这些差异归一化，也会认站点配置里的别名和子域名；页面带 `www.` 与裸域按同一站处理。否则同一个站换个写法就会被误判成“没有”。

### 2.1 这个判断的边界

qB 有 tracker，不等于站上一定还有这个种子。站点可能删种、账号可能被禁用，所以真正上传前还要再确认。

qB 没有 tracker，也不等于站上一定没发过。可能是站上已经有，只是本地没挂那份种子，或者换了域名。因此新流程在“确认时发现站上已有”的情况下，会把这条记成待人工核对，而不是直接当失败。

### 2.2 为什么不再写“没有”的记录

旧逻辑会给“内容 × 站点”的每个组合写一条“没有”的记录。147 个站、几千条内容，记录会越滚越大，而且大部分永远不会再读。

现在只记录真正发生过动作的组合：发过、辅过、失败过、跳过过。没有发过的组合不落记录，需要时从 qB 实时算。

## 3. 覆盖记录里还留什么

覆盖记录文件是 `coverage.json`，按内容分组，每组下面记各个站点的处理结果。字段名和手改边界见 `OPERATIONS.md`，这里只说每个状态是什么意思。

所有会写这份文件的进程共用数据目录下的 `bsend-state.lock`：`scan`、`run`、`prime`、`reseed --yes`、`pull`、`followup`、`autopost`，以及 GUI 的扫描、跑一轮、转种。所有流程都是先拿锁、再读 `coverage.json`；读在锁外会被别的进程插进来写入，最后拿旧快照整份覆盖。锁在启动时拿、进程结束时释放；第二个写进程会直接报“已有长任务在跑”。只读命令（`status`、`report`、`audit`）不拿锁。bsend 和 GUI 持锁期间锁文件每分钟刷新一次；超过 2 小时没有刷新才视为崩溃残留，由下一次写任务自动接管，长任务不会因为跑得久被抢锁。锁文件里写 `pid` 和一次性 `token`；释放时只删自己 token 的那把，旧进程不会误删接管者的新锁。接管陈旧锁时先抢同目录下的 `.takeover` 边车锁，拿到后再确认主锁仍然陈旧，才把旧文件原子改名并重试创建；这样两个进程同时看到同一把陈旧锁也只有一个能接管，不会把对方刚建的新锁改名抢走。边车锁随接管结束删除，超过 60 秒的残留边车视为上次接管崩溃、下一次接管时清掉。手工脚本拿锁通常只有几秒，不做心跳。预演（`dry_run`）一律不落盘，即使调用方把 `persist` 写成 true。

读取 `coverage.json` 时，只有“文件不存在”才当成初次运行、给空索引。权限不足、路径是目录、磁盘 I/O 失败这类错误会把原文记进 `ContentIndex::load_error`；内存里虽然仍是空索引，但 `save` 会直接拒绝覆盖，避免一次读失败把真实记录写成空文件。JSON 解析失败仍按损坏处理：先把原文件复制成唯一编号的 `coverage.json.corrupt` 留证并保留原文件，再从空索引加载；如果备份失败也记 `load_error` 并拒绝覆盖主账本。落盘是紧凑明文 JSON（2026-12-22 起，字段名不变，外部脚本照常用 `json.loads` 读；三个整份重写覆盖记录的维护脚本也共用 `scripts/coverage_lock.py` 的 `compact_json_text`，不会再写回缩进格式）。

| 状态 | 白话解释 |
| --- | --- |
| `seeding` | 这个站在 qB 里已经有种子在做种 |
| `assisted` | 旧辅种流程挂上的种子；新流程不再产生带多个站点 tracker 的记录 |
| `reseeded` | 已经发布，并从目标站下载种子挂回 qB；发布当时校验 100% 且目标 tracker 已回包就记这里，后续做种核验在站点同伴表看到当前账号会补上第三份证据 |
| `published_checking_seed` | 已挂回 qB，但校验还没到 100%、目标 tracker 还没回包，或首次做种核验时 tracker 回了包但同伴表没看到当前账号；都不能算站点已确认做种。已经确认过的 `reseeded / assisted` 不因单次同伴表未刷新降到这里。旧名 `verifying` 仍能读 |
| `failed` | 这次失败，过一段时间才能重试 |
| `manual_check_pending` | 站内检索命中，但清单或 hash 对不上，等人核对；其中 note 以 `posted_unresolved` 或 `existed_unresolved` 开头的，是“站上已发、qB 没挂回”，应去补挂而不是重发。旧名 `review_pending` 仍能读 |
| `wait_source` | 本地没有可用的源种子，导不出文件 |
| `reseed_draft` | 临时的待发队列；一轮结束后应该变成成功、失败或跳过 |
| `skipped` | 终态，不再自动发。只用于命中内容类型黑名单（`assist.skipKeywords`） |
| `pending_offers` | 站点明确要求改走候选入口（例如青蛙的 `torrent_too_large` 只肯走 `offers.php`）。不入队自动重试，但也不算完事：`status` 单列“待跟进”；青蛙可显式 `reseed --candidate --yes` 提交候选，其他站仍需按站接入 |
| `published_awaiting_review` | 站上已经发布，但站点还没审完或还没放行下载；种子在站上，只是暂时拿不到，等回访收尾，不算失败。旧名 `pending_review` 仍能读 |
| `candidate_pending` | 候选已提交、站点还没批；候选详情页也跳 `details.php`，页面写“候选种子 / 种子状态为候选 / @待审核”时都按候选待审，不能当正式发布。候选期间也要把种子挂回 qB 做种，但挂回成功不改变本状态 |
| `published_review_rejected` | 站点明写审核不通过（附原因）；种子可能仍在 qB 做种，要人改简介或种子后在站上处理，程序不重发。旧名 `review_rejected` 仍能读 |
| `gone_from_site` | 回访时详情页报“没有该 ID 的种子”或 404；站上已经没有这条，qB 里那条删不删由人决定 |
| `other_version` | 站上已有同片的其他版本，分片不一样 |
| `same_hash_skip` | 目标种子和 qB 已有种子完全同一个 `info hash`，qB 不允许重复添加；查原种 tracker、progress 和 tracker 状态：只挂目标站、progress=1 且 tracker `status=2` 时才记 `seeding`（站点已回包），挂别站、没有 tracker、还没下完或 tracker 没回包都记本状态 |
| `rejected` | 人工否决，确认不是同一内容 |
| `miss` | 站内没有，作为负缓存保留一段时间，到期后会重新搜索 |

`published_awaiting_review` 和 `published_checking_seed` 不是前后两个阶段，而是两条并行的线：前者说“站点还没放行”，后者说“本地还没确认做种”。一条种子可以同时满足两者；`status` 只记当前更要处理的那一头，另一头写在 `note` 里。发布成功后的状态名统一带 `published_` 前缀，看到就知道“站上已经有了”，不会和站内检索、待人工核对混在一起。`candidate_pending` 同理：候选页还标着待审核时，挂回 qB、校验到 100% 都只写进 note，不能把状态改成 `published_checking_seed`；`verifyHash` 必须保留，供下一轮做种核验。

`autopost` 不再要求覆盖记录里先有 `reseed_draft` 条目。它每一轮直接读 qB 的实时种子列表，找出“白名单站点没有 tracker、源种子已定位、内容还在 qB”的组合，现场生成待发清单。`reseed_draft` 只作为过渡期的旧记录保留。

## 4. 覆盖率看哪个数字

命令行 `status` 和 `report` 现在把“qB 里有没有”作为主口径：

- **已有**：qB 里带该站 tracker 的内容数。
- **缺口**：全库内容总数减去“已有”。
- **覆盖率**：已有除以全库内容总数。

这三个数回答的是“这个站在我全部内容里铺开了多少”，不会因为“只挑容易判的内容去判”而虚高。

旧的记录口径还在 JSON 里：`cells`（判过的记录数）、`covered`（判过且已覆盖的记录数）、`coveredRatio`（已覆盖除以判过）供历史对比；另有一个 `libraryRatio`（已覆盖记录除以全库内容数）也从记录出发，只作旧视角参照。`status` 的新表已经不再把它们当主列。

## 5. 发一条新种的完整过程

```text
从 qB 找缺口 → 选源种子 → 导出 .torrent → 改 tracker 和来源标记
→ 算新 hash 并确认不重复 → 上传 → 从目标站下载种子 → 独立挂回 qB → 校验
```

### 5.1 找缺口

每一轮从 qB 拉一次全量种子列表，按内容归组。对白名单里的每个站，如果这组内容没有任何一个成员种子带着该站 tracker，就算缺口。

还要同时满足：

- 源种子已经定位，记录里有详情页地址；
- 内容还在 qB 里，不是已消失的归档；
- 源种子没有“禁止转载”标记；
- 标题不命中内容类型黑名单；
- 站点没有暂停、没有在失败冷却期（默认冷却关闭）、今天没到限额。

满足后生成一条待发记录。同一个内容对同一个站只会出现一次。每站最多保留当天额度那么多条，避免一次生成几万条。

### 5.2 选源种子并导出

从这段内容的成员种子里选一个已经下完的，优先选能识别出 tracker 的私有站种子。用 qB 的 `torrents/export` 接口拿到原始 `.torrent` 字节，不重新做种。

### 5.3 改种子

只改两处：

1. 把 tracker 地址换成目标站的唯一地址；
2. 在种子信息里写入目标站专属的 `info.source` 值。

`info.files`、`info.pieces`、`info.name`、`piece length` 这些决定“这是什么文件”的内容原样保留。这样本地已有的文件可以直接复用，不需要重新下载。

例外只有目标站明确限制片数时：`piece_limit_for_site` 目前给 `lajidui`、`tangpt`、`baozi`、`lemonhd`、`railgun`、`yinghua` 配了 24,576 片上限；源种超过上限时，`rewrite_for_target_with_piece_rebuild` 按 8 MiB 重读 qB 保存目录里的文件、重算 pieces，并保留文件清单和总大小。正常站、正常片数的种子仍走上面的原样保留路径，不能无条件重算。hybrid 源种里带 `.pad` 的清单项不要求磁盘上存在对应文件，重建分片时按清单长度用全零字节补位参与 v1 分片计算。2026-12-03 已用 8 MiB / 13,864 片的《迷失》在 lajidui 实测通过（[86634](https://pt.lajidui.top/details.php?id=86634)）；tangpt 同一条 27,728 片源种首次被站点以 `Too many pieces` 拒绝，按 24,576 片上限重建为 13,864 片后发布 [77679](https://www.tangpt.top/details.php?id=77679)。baozi 2026-12-11 也被同一条 27,728 片源种以 `Too many pieces` 拒绝，按同一上限重建为 13,864 片后发布 [86447](https://p.t-baozi.cc/details.php?id=86447)；lemonhd 同日同样拒绝 27,728 片，重建为 13,864 片、297,357 字节后发布 [50946](https://lemonhd.net/details.php?id=50946)。railgun 同日也拒绝同一份 27,728 片源种（`Too many pieces`），按同一上限重建为 13,864 片后发布 [61834](https://bilibili.download/details.php?id=61834)。樱花 2026-12-13 首次上传 183 GiB / 47,014 片的《周星驰作品合集》被回 `Too many pieces`，补进 24,576 片上限名单后按 8 MiB 重建为 23,507 片，一次提交成功 [126721](https://pt.yinghuapt.top/details.php?id=126721)。muxuege 2026-12-10 直接接受 17,540 片、371,620 字节的波洛合集，不需要重建，不能反推它有 24,576 片上限。

`info.source` 是种子信息块里的来源标记，PT 站通常用它区分不同站的同内容种子。写入目标站的值以后，新种子的 info hash 会和源种子不同，qB 才能把两份种子同时挂住。

少数站点在 `takeupload.php` 阶段会自己改写种子元信息（1ptba 已逐字节确认是把 `info.source` 写成 `[1ptba.com] 1PTBA.COM`；cspt、dubhe、ptsbao、crabpt、hdbao、tey、oshen、ptfans、itzmx、railgun、lemonhd 实测也出现 hash 差异，pieces 和 `info.name` 未变，但具体改写字段没有逐字节核对），此时站上返回的 hash 和本地构造的 hash 必然不同。挂回时不要求 hash 相等，只核对两件事：pieces 指纹一致、文件清单一致（比较时忽略首段根目录名）；标题不一致也放行，因为站点会按自己的规范改 `info.name`。`allows_target_hash_rewrite` 白名单只用于日志标注“该站已实测改写”，不是放行条件；pieces 或文件清单对不上就拒绝挂回，宁可落人工。

个别站另有上传文件本身的大小上限。`itzmx` 的 `takeupload.php` 只收不超过 `266,240 bytes` 的 `.torrent`，大合集/大剧包会被业务错误框拒绝。`reseed.rs` 在正常改写后会按 `torrent_size_limit_for_site` 检查 `.torrent` 长度；超限时由 `piece_size_for_torrent_size_limit` 按“总大小 ÷ 可容纳片数”反推分片（向上取 2 的幂），再走一次 `rewrite_for_target_with_piece_rebuild`，重建后仍超限就拒绝上传，不追加 POST。2026-12-10 已用《周星驰 1988-2017 合集》实测 16 MiB 重建：11,754 片、251,635 字节，发布 [13222](https://pt.itzmx.com/details.php?id=13222)。重建后目标种分片和本地源种不同，自动挂回被普通分片核对拒绝，必须由 `bsend pull --force` 按文件清单补挂；294GB 波洛的 32 MiB 路径仍未实测。

北洋园另有单片上限：2026-12-11 上传 BD50《鬼妈妈》的 32 MiB 分片源种，被站点明确回“当前种子分块大小为：32.00 MiB…本Tracker不接收分块大于16MiB的种子”，没有生成种子。`piece_size_limit_for_site` 已给 `tjupt` 配 16 MiB 上限，源种超过时按 16 MiB 重建后一次提交，不再靠第二次 POST 试错。

### 5.4 目标站的 tracker 地址从哪来

上传的种子必须带目标站自己的 tracker 地址，而且这个地址里要有你的个人 passkey（站点用来认人的一串字符）。程序按下面的顺序取：

1. 先看这个站在 `boxsend.json` 里有没有配 `overrides.announceURL`；
2. 没配，就从 qB 现有种子中找一条属于该站的 tracker，把整条地址抄过来；
3. 两边都找不到就中止，不会伪造一个没有 passkey 的地址去上传。

第一次向某个站发种时，qB 里本来就没有这个站的种子，第 2 步一定拿不到。所以新站接入时要在配置里补一条：

```json
{
  "id": "hdsky",
  "overrides": {
    "announceURL": "https://tracker.example.com/announce.php?passkey=你的个人密钥"
  }
}
```

地址从站点自己的“做种/下载”页面复制，必须是这个站、这个账号的完整 tracker 地址。程序上传前会核对地址里的域名确实属于该站，填错会直接中止，不会把种子发到别的站。

填了 `announceURL` 以后，该地址的主机自动并入允许的 tracker 主机清单：和页面域名、内置别名、手写的 `overrides.announceHosts` 合并去重。识别 qB 已有做种、上传守卫两处消费同一份清单；没填 `announceURL` 的站行为不变。这个口子是 2026-11-27 补的：iloli 的 announce 主机是独立域 `a.x-anime.cc`，不是站点同域，旧逻辑按站点域名匹配，既认不出已有做种，上传守卫又把配置主机当别站拦下。

### 5.5 上传前必须检查

- 新种子的 info hash 不能已经存在于 qB；
- 上传构造的新种子只能有一个 tracker，不能把多个站合并；
- 目标站地址必须属于该站：优先用配置文件里的完整地址，没配才从 qB 现有 tracker 抄；不能拿别的站地址凑数。

任何一条不满足就中止，不带着疑问上传。

### 5.5.1 简介门禁（2026-11-23 起）

`gates.rs` 读的是**最终要提交的简介**（`apply_site_rules` 剪死图/转 BBCode 之后），不是源页原文。图相关的两条是**代码硬规则，不读配置**：

| 规则 | 作用 |
| --- | --- |
| 剪死图（无条件） | 每个站、每次提交前逐张 GET 简介图片，非 2xx/非图片类型就剪掉（带目标站上传页 Referer） |
| 要图站最低图数 | `gates::image_floor` 按站点硬编码：藏宝阁/优堡/太乙/麒麟 3 张，熊猫 4 张，财神 4 张（1 张海报 + 3 张截图），ptlgs 4 张（1 张海报 + 3 张截图）；死图被剪掉后数量不够就拦 |

站点规范里仍按站配 `titleNoCjk`（主标题出现汉字即拦）、`descrOrder`（按给定标题标记检查顺序）、`requireLinks` / `requireMediainfo`。熊猫高清配 `titleNoCjk=true`，图数由硬规则给 4 张，并要求 `【转载出处】→【制作说明】→【海报】→【简介】→【info】→【截图】`；配置文件里的 `requireImages` 一律被覆盖。图片全部失效时不要绕过门禁，先把原图/海报/截图重传到可用图床，再改简介。

**观众站合集门禁（2026-12-04）**：`SiteRules.collection_untouched_only` 只对 audiences 默认打开。`is_collection_release` 认 `Collection`、`Complete Series`、`Box Set`、`合集`、`套装`、`全集` 以及 `S01-S13` / `Season 1-13` / `1-13季` 这类多季范围；`is_untouched_collection` 只认标题/副标题明写 `Untouched`、`原盘`、`BDMV`、`ISO`、`BD25/50/66`，或者只写 Blu-ray/BluRay 且没有编码/重封装痕迹。合集命中但不是 Untouched 原盘，或带 `x264/x265/H.264/H.265/HEVC/AVC/REMUX/DIY/Encode/WEB-DL/WEBRip/HDTV/BDRip` 任一痕迹时，`G4 合集规则` 直接 Block；单季和非合集不触发。这条来自 audiences `rules.php` 的 2023.4.20 合集条款：只允许 Untouched 原盘合集，原盘 DIY/Remux/Encode/WEB-DL 合集一律不收；2026-12-04《大侦探波洛》S01-S13 Encode 合集被管理员按“禁转合集”删除，覆盖记 `gone_from_site`。

**源种禁转/限转门禁（2026-12-04）**：`ReleaseInfo.repost` 在解析源页时判定，只认种子自己的转载权限，不扫站点通用提示。认的位置有：标题/副标题里的 `[禁转]`、`[限转]`、`禁止转载`、`禁止转发`、`禁止转贴`、`谢绝转载`、`严禁转载`、`不得转载`；详情表「禁止转载 / 禁转 / 限转」行的值为“是”；NexusPHP「标签」行里的整词「禁转/限转」；pter 这类 `torrents.php?tag_exclusive=yes` 的禁转标签链接；简介开头单独一行写权限声明。站点页脚的“转载本站禁转资源…”和 PTSbao 的“带限转标签的种子…”是站点级提示，不在这些位置，不能当成种子禁转，否则会把所有种子误拦。`G4 转载权限` 对禁转和限转都 Block；真实发种在目标站判重前就停下，禁转还会把内容索引的 `forbid_reseed` 置 true，后续自动发种直接跳过这条内容。2026-12-04 重扫 46 个自动发种站的规则/FAQ，45 个能读到页面（hdbao 整站 500，暂时读不到）；hdvideo、ptcafe、panda、pthome、ubits、tjupt、city13、nanyang、audiences 都写明带禁转标签或未允禁转的资源不能转载。扫描证据在 `%LOCALAPPDATA%\BoxSend\evidence\site-rules-scan-20261204.json` 和 `site-rules-scan-20261204-oshen.json`。

**候选区页面默认拦，显式候选模式才放行（2026-12-04）**：上传页明写“当前账号不能直接发布、提交会进入候选区 / 候选区等待审核”时，`FormDrill.candidate_only` 置位，`evaluate_publish_gates` 的 `allow_candidate=false` 下追加一条 `G1 发布入口` 的 `Block`，消息是“站点明写当前账号只能进候选区，自动发种不能把候选回包当正式发布；先人工确认候选流程”。识别范围同时覆盖上传表单块和整页，简体和繁体/简繁混排都要命中。`bsend reseed --candidate` 必须同时带 `--yes`，而且只允许 `candidate_only=true` 的页面；普通上传页即使有 `waitcheck` 也会被 `G1` Block，不能把一次正式发种强制降级成候选。候选入口有三种：普通上传页的 `waitcheck` 复选框（audiences 等），站点单独的 `isoffer=1` 候选表单（北洋园 `upload.php?isoffer=1`，提交地址 `takeupload.php?isoffer=1`，没有 `waitcheck`），以及青蛙的独立求种/候选表单 `offers.php?add_offer=1` → `?new_offer=1`（只交 `type/name/picture/body`，没有 `file`；2026-12-20 已接，预检不要求 MediaInfo/BDInfo）。`prepare_upload_candidate_with_config` 先抓候选页，只有页面是静态上传表单且 action 带 `isoffer=1` 才用，其他站没有这个入口就回退普通上传页；青蛙的 `offers.php` 分支在候选准备阶段单独接管。`candidate_fields` 对有 `waitcheck` 的站点注入 `waitcheck=1`，对 `isoffer=1` 表单直接提交原字段，对青蛙 `offers.php` 只保留 `type/name/picture/body` 四字段；青蛙回包 200 但没有候选标记时，程序只读回查 `offers.php` 列表按 `off_details=1` 链接标题精确匹配补候选地址，找不到仍落未确认。成功后落 `CandidatePending`，不占正式发种额度；北洋园站规要求候选期间保持做种，所以候选回包有详情页时程序会把候选种子下回来、按 pieces 和文件清单核对后挂进 qB，但状态仍是 `CandidatePending`，不能写成已发布或已确认做种。普通发种路径仍被 `G1` 拦住。候选回包会跳 `details.php`，所以 `candidate_marker` 同时认 `offers.php`、候选提示页和详情页标题里的 `@待审核` / `rowhead` 里的“候选种子 / 种子状态为候选 / 種子狀態為候選”，不能只看最终 URL，也不能拿导航里的同名字样当证据。候选模式没有识别到任何候选证据时，按“候选提交结果未确认”落 `CandidatePending`，绝不掉进正式发布分支；`candidate_only_notice` 只认明写措辞，普通上传页不会因为页面里有“候选”两个字就误拦。GUI 草稿页的「候选审阅」复用 `review_reseed_with_options_candidate` 构造候选字段、复用 `review_gate_results_candidate` 判定门禁，只允许确实标了 `candidate_only` 的页面通过；核对后点「确认候选」复用同一份审阅产物走 `run_reseed_reviewed_candidate`（候选直发），只落 `candidate_pending`，不挂 qB、不冒充正式发布。正式审阅和候选审阅共用同一张草稿的审阅凭据槽位，互相覆盖且只能确认一次。

**候选状态也要回访（2026-12-04）**：`CandidatePending` 已算 `is_review_related`，`bsend followup` 会打开候选详情页；`review_mark` 先认页面上的候选标记并返回 `ReviewMark::Candidate`。候选标记在详情表里、位置在下载链接之后，所以不能只扫标题段；现在只认详情页标题里的 `@待审核`（北洋园）、`rowhead` 单元格里的“候选种子”，或页面明写的“种子状态为候选 / 種子狀態為候選”，导航里的“候选 (2)”和侧边栏泛字样不算。**管理员评论里的“候选提示”不是当前状态**：北洋园已发布的 652794 详情页里仍留着审核当时的“候选提示”评论，审核通过后不会消失；拿它判断会把已发布种子误打回候选。候选标记消失就 `Settle`，走和普通审核通过相同的下载、pieces 核对、挂回 qB 路径。这样候选页不会因为“没有审核标记”被误判成审核通过，也不会一直停在人工 `pull`。

**`gatecheck` 与真实发种共用最终门禁（2026-12-04）**：`bsend gatecheck` 不再自己拼 `GateInput`，改为调用 `reseed::evaluate_publish_gates` 的窄封装 `gatecheck_gate_results`。候选区、图片门槛、官方预审这些结论必须和 `autopost` / 手动发种完全一致；改门禁时只改 `evaluate_publish_gates`，不要在 CLI 里复制第二套判断。

**上传页只读预览（2026-12-04）**：页面带 `upload-preview.js` 或 `.upload-preview-trigger` 时，`reseed/upload_preview.rs` 在正式 `takeupload.php` 之前把同一份字段和种子文件 POST 到预览端点（按钮 `data-preview-endpoint` 可覆盖，默认 `upload_preview.php`），读取 JSON `{ok, checks, file}`。只有在 `ok=true` 时，预览 `level=error` 或文本命中候选区提示才直接停，不再提交正式种子；网络、非 JSON、HTTP 非 2xx 或 `ok=false` 只记警告，不挡发布。预览是站点自己的只读接口，不落库、不发布，也不算一次正式上传；它不能替代 `existed` 判重。audiences 的预览实测只返回“按当前规则，这个种子会进入候选区等待审核”，对应的 MediaInfo 必须放在 `[mediainfo]` 标签里，`rewrite_audiences_mediainfo_tag` 只改这一个站。

**上传页标签逐项判据（2026-12-03）**：标签字段（`tags`、`tags[]`、`tags[4][]` 等）只由 `reseed/tags.rs` 决定。`plan_tags` 扫上传页所有 `tags...` 复选框，把每个文案归一后映射到 `TagKey`：能由标题、副标题、简介或 MediaInfo 推出的走 `Auto`；题材、声明、来源、无法核实的走 `Never` 并写理由；没有映射的进 `unknown`，`prepare_upload` 把它写进 `required_gaps`，提交前硬拦。`apply_tag_plan` 先清掉页面标签组里的旧值，再写本次 `check` 的项，防止旧的 `multiPicks.tags` 或上一次构造残留混进来。多标签组站点只勾当前分类的字段组：`crabpt`/`panda`/`ptba`/`iloli`/`ptfans` 用 `tags[4][]`，`ptsbao` 用 `tags[1][]`；页面有多个组但站点没配当前组时全部落未知并阻断。`requiredTags` 是站点级显式必勾规则，允许按配置强制勾，但页面没有对应控件时同样记缺口。HDR 判据先剔除 `no-hdr`/`no-hdr-opt`/`no-hdr10`/`no-hdr10+`/`no-dhdr10` 这些否定声明；原盘只认 `BD25/BD50/BD66/BD100/BDMV/ISO/原盘` 或 MediaInfo 的 BDMV/Blu-ray Video，`Bluray x265` 是重编码，不能勾「原盘」。

`SiteRules` 新增 `separateMediainfo`、`descrNoMediainfo`、`descrNoLinkedImages` 三项，只有财神默认打开。`GateInput.mediainfo_field` 记录 MediaInfo 落在哪个独立字段，空值或「内嵌简介」都算没有独立栏；`descr_has_mediainfo_block` 先扫最终简介里的 `[code]` / `[quote]` / `<pre>` / `<fieldset>` / `<code>` 块，再扫整段正文，命中 MediaInfo/BDInfo 特征就拦；`has_url_wrapped_image` 扫 `[url]…[img]` 和 `<a>…<img>`。`reseed::form::enforce_structural_rules` 在 `assemble_descr_by_order` 装配完最终简介后再查同样三条，写进 `required_gaps`；手动 `reseed` 在提交前中止，自动发种也走同一套 `GateInput`。对应用例 `gates::tests::cspt_structure_gates_block_mediainfo_in_descr_and_linked_images` 和 `reseed::tests::cspt_structure_gaps_cover_mediainfo_and_linked_images`。

**幸运站中字硬断言（2026-12-03 调整）**：`preflight` 不再用旧的 `wanted_tags` 列表判断中字；它只提示「检测到中文字幕，提交前按上传页标签判据检查『中字』」。真正的硬拦在 `prepare_upload` 之后：`tags::plan_tags` 逐个标签复选框判定，`enforce_chinese_sub_tag` 再按最终 `picked_tags` 查一次，有中文字幕但表单实际没勾上「中字」就写 `required_gaps`，上传前中止。官方 LuckAudit 仍是最终证据；不要把「预检通过」当成 LuckAudit 通过。2026-11-28 用《人民的名义》草稿只读审阅时，LuckAudit 报「中文字幕未选择中字标签」并让发布中止；这条标题/简介没有「中字」等标记、生成的 MediaInfo 也没有 Text 段，所以 `has_chinese_subs()` 没识别出来，靠的是官方预审这一层。

**藏宝阁发后图片复探（2026-11-28）**：`verify_posted` 抓到新种详情页后，对 `cangbao` 额外用 `parse_release_page` 取页面简介，再调 `prune_dead_images` 逐图探测；有打不开的图就追加警告「新种页简介有 N 张图片复探打不开（藏宝阁审核会再查图）」。这是发后即时复探，不改覆盖状态、不自动换图，也没有 10 分钟定时器；定时复探等图床稳定性有更多记录再决定。

**发种前按 `descrOrder` 装配简介（2026-11-27 起）**：只在站点规则配了 `descrOrder` 时触发，没配的站简介一字不动。装配在剪死图之后做，只复用留下的可用图。源简介已经六段齐全且顺序正确时原样保留，不重复包段、不重排；否则按规则顺序拼段：`【转载出处】` 放源站名 + 源详情页链接；`【制作说明】` 放标题里取到的制作组，取不到就写目标站名，不留空段；`【海报】` 放独立海报字段里的图，没有就用简介第一张可用图；`【简介】` 放去掉图片、已有段标题和其余段正文后的纯文本，空了用标题写一行；HTML 源简介里的 `<br>`、`<p>`、`<div>` 等块级标签会换成换行，不把多行挤成一行；段标题只认行首（允许前面有 `[b]`、`[color=…]` 这类 BBCode 格式标记），正文里顺口提到【info】不会把后面的简介截掉；源简介只有部分段标题时，段外的自由文本保留，`【info】`、`【截图】` 等段的正文不会混进简介；`【info】` 优先保留源简介里已有的精简 info 段，源里没有或本身就是完整 MediaInfo 时改写成关键字段简述（完整 MediaInfo 放独立栏，不能整段塞进简介）；`【截图】` 放海报之外的其余可用图。图片格式跟随原简介（HTML `<img>` 或 BBCode `[img]`），复用现有渲染逻辑，不另起一套。装配后自查一遍：段标记齐全且顺序与规则一致、总图数达到站点下限、MediaInfo 不缺；任一项不满足就落阻断缺口，保留原简介，不带缺段的简介提交。

**UBits 的简介格式（2026-12-06）**：UBits 详情页的海报由 `[ptgen]https://movie.douban.com/subject/<id>/[/ptgen]` 渲染，不是普通 `[img]`。源页有豆瓣 id 时，`rewrite_ubits_ptgen_descr` 把简介整理成“转载/制作声明 + `[ptgen]` + 截图”，保留已有 ptgen，删掉重复的 `◎` 字段和剧情；`image_split_counts` 把 ptgen 记 1 张海报，简介里的 `[img]` 全算截图。`G3 豆瓣海报` 只在源页有豆瓣 id 时要求 ptgen；没有豆瓣条目的内容仍按“海报 + 3 张截图”的图片下限判断，不能硬塞 ptgen。383138《天才瑞普利》只放 3 张截图被退“缺海报图”，管理员改后的格式就是 `[quote] + [ptgen] + 3 张 pixhost 截图`。

图床选择：当前常规图床是 `pixhost.to`，`scripts/seed-images.py` 默认上传 pixhost；`imgbox.com` 只作历史兼容，UBits 会把 imgbox 当死图。图片清单写在 `screenshot-overrides.json`，按内容键区分；同一部剧有 HDTV/WEB-DL 等多个内容键时，用 `seed-images.py --also-content` 或 `--for-name` 一次写齐，不要只补一个键，也不要手写 JSON。清单写入走同目录临时文件 + `os.replace`，写到一半中断不会留下半截 JSON。发布时程序会把清单里的图追加到简介末尾；重要图仍应自建或另存。

**截图尺寸与图床上限（2026-12-01 起）**：`seed-images.py` 默认按 `--max-width 3840` 输出，只缩不放：4K 片源保留 3840 宽，1080p 不会被放大；`--max-width 0` 保留原分辨率，并用偶数尺寸过滤避免编码器报错。默认 JPG，PNG 只在实际需要无损时用。Pixhost 和 imgbox 的单图上限按十进制 10,000,000 字节计算，gifyu 按 100,000,000 字节；真实上传前逐张检查。手工运行超限直接报错退出，不悄悄压小；确实需要时加 `--shrink-oversize`，才会按自动模式同一套逻辑转 JPG/逐级降宽。自动截图清单（`--auto`）会给超限图自动转 JPG，再按 3840→640 逐级降宽，仍超限才报错。`--dry-run` 只把超限项列进 `oversize`，方便先看会卡在哪张。gifyu 已实现上传协议并能拿到直链；直连首页会被 Cloudflare 403 challenge 挡，走本机代理（`assist.imageProxy` 或 `BOX_SEND_IMAGE_PROXY`，如 `http://127.0.0.1:7890`）时实测能上传。现在它作为 pixhost 失败后的备用图床，`seed-images.py --fallback-uploader gifyu` 会自动切换；Rust 的死图探测把 `gifyu.com` 当可信图床跳过，站点侧能否显示要另看审核结果。

**发种前自动截图（2026-12-01 起，2026-12-08 收口）**：`assist.autoScreenshots` 默认 `true`，只控制自动流程，不改变人工审阅。真实发种先把最终提交字段构造完，只有最终简介图片少于站点硬性底线（没有底线按 3 张）或源图被全部剪掉时，才看 `screenshot-overrides.json` 有没有该内容键的清单、按需抽图；源图已经够用就直接提交，不再额外抽 3 张、重复上传图床。缺图时通过 `coverage.json` 找成员种子，从 qB 拿落地路径，用 `mediainfo::pick_media_file` 选代表视频，再调 `seed-images.py --content … --video … --count 3/4 --format jpg --uploader pixhost --fallback-uploader gifyu --replace --auto --keep-poster --out <dataDir>/screenshot-overrides.json`；配了 `assist.imageProxy` 时还会带 `--proxy`。`local_media_file` 会按内容成员逐个试，不因第一条种子的路径失效就误报“没有完整视频”。源简介没有图时抽 4 张，并在有豆瓣条目时加 `--douban`；有源图时先按目标站 Referer 下载第一张，既探活也读宽高：竖版或方图才保留作海报、抽 3 张，横版截图或打不开就抽 4 张（有豆瓣条目时优先取海报）。宽高读不出来时按可保留处理，不因解码失败误丢原图；PNG/JPEG/GIF/WebP/AVIF/HEIC 都能读，WebP 和 ISO BMFF（AVIF/HEIC）不再走“读不出尺寸就保留”的保守分支。自动截图上传成功后会把「图床 + 文件内容指纹 → 直链」写进截图清单同目录的 `screenshot-uploads.json`，每传一张立即原子落盘；文件是带 `uploaded_at` 的版本 2，旧纯 URL 映射读时自动迁移，默认保留 30 天，`--upload-cache-days` 可改，`0` 关闭；查缓存、上传、写缓存用同目录 `.lock` 串行，两个进程不会在同一个未命中窗口重复上传。进程在上传成功和写缓存之间崩溃仍可能留一张图床孤儿图，外部图床没有事务接口，不能假装完全消除。脚本找不到、qB 没有完整视频、图床失败都只记“自动截图跳过”，不阻断发布；dry-run 和人工审阅仍不触发图床上传。简介正文仍以源站文字为底稿，豆瓣只做海报兜底，不自动撰写剧情简介。截图清单里的 `keep_poster: true` 由 `strip_descr_images_after_first` 执行：只保留简介第一张图，剪掉后面的源站截图，再把本机上传的图追加到末尾。

**按最终图片缺口补图（2026-12-01 起）**：自动截图不再只以“没有清单”为触发条件。审阅构造完最终提交字段后，会数最终简介里的图片：低于站点硬性底线，或连自动截图目标 3 张都不到，就再调一次 `ensure_screenshots` 重抽并重建字段。重抽只覆盖 `screenshot-overrides.json` 里带 `"auto": true` 的清单；手工清单没有这个字段，永远保留，不会被自动流程改掉。自动补图失败或补完仍不足时只记日志，最后仍由 `required_gaps`/发布门禁如实拦截。真实回放：把 `Murder.by.Death` 的自动清单临时压到 1 张后跑 `bsend reseed --auto-images`，日志先报“最终 2 张（自动补图目标 3 张）”，重抽 3 张并重建字段，LuckAudit 仍 100/100；真实数据目录的清单未被改动。

**简介底稿与豆影兜底（2026-12-01 起）**：简介文字仍以源站为底稿，程序不改写、不重排；只有源简介里没有像样剧情时，才用豆影 API 在末尾补一段。判断标准是去掉图片、`◎` 字段行和技术行后，正文至少有 40 个汉字和 1 个句末标点；已有剧情就不请求。默认走豆影免 Key 网页接口 `https://doubaninfo.com/api.php`（POST `url` + `douban=1`，返回 BBCode），不需要注册；配了 `assist.doubaninfoKey` 就先走带 Key 的 JSON 接口 `assist.doubaninfoJsonApi`，Key 放 `X-API-KEY` 请求头，不拼进 URL。Key 失效、额度用完或 JSON 里没有剧情（豆瓣条目看 `summary`，IMDb 条目看 `plot`）时自动退回免 Key 网页接口；英文 BBCode 的 `◎ Description` 段也能取剧情。接口超时、返回空或源页没有豆瓣/IMDb 条目都只记日志，不挡发布。海报走同一入口：`seed-images.py` 先取豆影 BBCode/JSON 里的第一张图，失败再退回豆瓣移动接口，最后才只保留视频截图。

**杏坛官方图床自动转存（2026-11-28）**：`bsend::imagebed::rehost_xingtan_cover` 只在目标站是 `xingtan` 时触发，取最终简介（剪死图、转 BBCode 之后）的第一张图；如果已经是 `img.xingtan.one` 就跳过，否则用 `Config::cookie_header_for("img.xingtan.one")` 的登录态请求 `https://img.xingtan.one/upload`，从页面 `meta[name=csrf-token]` 取 CSRF，按页面里的 `strategy_id`（没有就默认 1）向同源 `POST /upload` 传 `file`、`_token`、`strategy_id`、`permission=1`。回包只接受 `status=true` 且 `data.links.url` / `data.url` / `data.pathname` 解析出的地址属于官方图床；解析不到就中止，不保留外链。上传成功后替换简介第一处旧地址，并把其他提交字段里相同的旧地址一并换掉。登录态来自 `cookies.json`，失效时程序会提示重新登录图床再跑 CookieCloud 刷新；审阅/dry-run 不触发这个外部写操作。图床请求默认直连；如果本机直连 `img.xingtan.one` 被网络挡下，可在 `sourceSites[]` 的 `xingtan` 配 `overrides.proxy`，只让这个站的图床请求走代理，不影响其他站。

**独立海报/截图字段（2026-11-25 起）**：有些站的上传页把海报、截图放在独立字段（例如 ptlgs 的 `cover` / `screenshots`；其它站按上传页真实字段名配置）。配置写在 `sourceSites[].overrides.posterField` / `screenshotField`，`reseed::fill_image_fields` 从**最终简介**（剪死图、转 BBCode 之后）按出现顺序抽图：第一张填海报，其余一行一个填截图；页面没有这个字段就不硬塞，简介没图时把字段清掉，避免提交死链。独立字段不替代简介本身，简介仍要保留完整图文。ptlgs 站规是“海报 + 至少 3 张截图”，所以总图数按 4 张计入 `gates::image_floor`。

`scripts/edit-seed.py` 默认只读演练，`--apply` 才 POST；除指定字段外其余表单原样回填，避免误改分类/媒介/标签。`--processing` 改文件容器下拉，`--team` 改制作组下拉，`--append-image` 在简介末尾追加图片并跳过已有链接。北洋园编辑页的 `cname`/`ename`/`district` 由 JS 异步加载，脚本会先读 `showcategorydetail.php?torid=<id>` 回填；`--tjupt-finalize --mediainfo-file` 负责把 MediaInfo 放到首图前并去掉副标题重复片名。编辑已发布种子后，站点会重新进审核队列，是否通过以站点状态为准。

### 5.5.2 站内判重：audiences 直连优先，Kimi WebBridge 兜底（2026-12-11 起）

audiences 的 `torrents.php` 有 Cloudflare Turnstile；保存的 Cookie 直连通常能直接拿到结果页，所以平时先直连，只有直连拿不到结果页才启动真实浏览器：

- 直连固定用系统 curl（同一个 Cookie、同一个 UA，TLS 指纹能过 Cloudflare）；reqwest/rustls 会被挡成挑战页，只有 curl 不可用才退回 reqwest。返回页面标题须是“搜索结果/搜索結果”，并且有 `id="torrenttable"` 结果表或“没有种子”提示；零结果两种版式都算“查过了、站内没有”。出现 `搜索人机验证未通过`、`just a moment`、`cf-chl`、`challenge-platform` 或非结果页时不当作空结果，转浏览器兜底。
- Kimi 通道用用户已登录的真实浏览器打开 `{base}/torrents.php` 建标签页；页面有长连接，`navigate` 可能报 30 秒超时，但标签页其实已经打开，后续按 `location.href` 和 `document.visibilityState` 确认，不把导航超时直接判失败。
- 浏览器搜索改为直接导航到带 `search=` 的结果页，再读页面 DOM。不要退回页面内 `fetch`：没有 Turnstile token 时站点会忽略 `search` 参数，返回整页种子列表（实测 1.26 MB、303 行），WebBridge 会把超长回包截断成“未知错误”，还可能把整页列表误当搜索结果。
- 结果页只保留含 `details.php?id=` 的结果行，最多 120 行、120000 字符，再附 3000 字正文摘要；标题不含“搜索结果”且详情链接超过 120 行时，明确报“没有进入结果页，先完成人机验证”，不拿列表页当“没有命中”。
- IMDb 区判重共用同一入口；页面 `visibilityState=hidden` 时明确报“标签页在后台”，提示切到前台；2026-11-25 实测：Kimi 能选中已打开的 audiences 标签页，但 Edge 窗口最小化时页面一直是 hidden，显式 `turnstile.render` 也没有 token；把页面切到前台后重试。

代码在 `kimi.rs` 和 `sites/nexusphp.rs` 的 `AudiencesSearch` / `audiences_search_page_ok` / `fetch_search_html` / `search_sized_browser`；`KimiBrowser` 默认 `http://127.0.0.1:10086/command`，session 固定 `bsend-audiences`，可用 `KIMI_WEBBRIDGE_URL` 覆盖地址。

### 5.6 上传与挂回

上传请求本身有单独超时，缺省 120 秒，可用 `assist.reseedRules.<site>.uploadTimeoutSec` 逐站放宽。**POST 网络层超时/断连时不再原样重投**（2026-11-28 起）：第一次请求可能已经被站点收下，只是回包在链路上断了；再投一次会命中 `existed=1`，把刚发的新种误判成旧种。此时返回 `UploadResult { uncertain: true }`，由发后定位按名称+总大小站内核对：找到就下载目标种、核对 pieces 并挂回；找不到才落 `posted_unresolved` 待人工，绝不靠重投去猜。站点回 HTTP 200 但正文 0 字节时单独报“后端没有返回内容，通常是处理超时或崩溃；本次未确认发布”，不混成“未识别的返回”。tjupt 的 25GB 单条可完成，274GB 合集会在站点后端处理到超时后回空正文；这是站点侧上限，不是把超时值再放大就能解决。

**HTTP 200 未识别 / POST 网络中断都先核对再定性（2026-11-27 起，2026-11-28 扩到网络中断）**：返回 `HTTP 200 未识别的返回`（包括 `augment_upload_error_with_dump` 追加的“回包已存 …”）或 POST 时连接中断时，`submit_upload` 返回 `UploadResult { uncertain: true }`，不直接抛失败、也不原样重投。后续照常走发后定位：按发布名 + 本地总大小做站内检索，找到详情页/下载链接就继续下载目标种、核对 pieces 并挂回 qB；找不到落 `posted_unresolved` 待人工确认，不占失败冷却。403/404、空回包、明确的站点拒绝和重复文案仍按原分类处理；日志会明确写“上传结果未确认：不直接判失败、不重投，先按名称+总大小站内核对是否已经收下”。hdfans 288175/288180 是现场：首次 POST 已建种，旧版因链路中断重投，第二次回 `existed=1`，被误记成补挂；两条详情页作者都是 `Schalkiii`、目标种内嵌源文件名，复核后按新发 `posted_verifying` 纠正。

**Remux 的质量档下拉（2026-11-27 起）**：`fill_selects` 发现标题/副标题含 `REMUX`、且当前字段是 `medium_sel` 时，先走 `pick_remux_option`：4K 先找 `UHD Remux`，非 4K 先找 `BD Remux` / `Blu-ray Remux` / `Remux`，站点没有 Remux 档才回退 `BluRay` / `Blu-ray`。这样不会被 `Blu-ray` 泛匹配把 `BD原盘` / `BD DIY` / `BD Remux` 三个同名候选算成歧义而留空；hdfans、kufei、hdvideo、ptzone、city13、ptsbao 的真实下拉已逐站核对，前三个站的草稿审阅已落档。

**`ui-dropdown` 自定义下拉（2026-12-04）**：有些 NexusPHP 主题不把选项放在 `<select>` 里，而是 `<div class="ui-dropdown">` 包一个同名 hidden input 和 `<ul><li><a data-value="…">选项文案</a></li></ul>`。`form.rs` 的 `custom_dropdown_blocks` / `custom_dropdown_names` 把两者配对，`select_options` / `select_names` 同时认 `<select>` 和这种小部件；`audiences` 的 `formcheck` 因此从“17 字段、0 下拉”变成“17 字段、8 下拉”，分类/媒介/编码/音频/分辨率能正常选中。只解析上传表单块里的控件，不把导航栏的筛选下拉算进提交字段；找不到 `data-value` 时不猜值，按没命中处理。

**剧集分类先站点标签、后简介产地（2026-12-01 起）**：`CategoryFieldKind::SpecificCat` 不能只查站点快捷标签。`SERIES_REGIONS` 先保留大陆/港台/美剧/日剧/韩剧/英剧/泰剧这类站点习惯；匹配不到时扫描简介里带“产地/国家/地区”字样的行，从 `德国/德國/Germany` 等别名取国家，最后才落“其他”。只扫描带标签的行，标题里的地名（如《美国往事》）不算产地。北洋园 652794 是现场：源页写 `◎产　　地　德国`，旧逻辑落“其他”，管理员审核时把主标题 `[其他]` 改成 `[德国]`。`first_bracket_name` 同步优先取 `【中文名/英文名/别名】` 里含汉字的那一段，没有汉字才取第一段，避免 `cname` 把英文名和别名一起带进主标题。电影分类的 `CategoryFieldKind::District`（北洋园 `401` 的 `district`）只按简介产地行取值，不先查 `SERIES_REGIONS`，因为“美剧/英剧”不是电影地区字段接受的取值；归不出时用规则默认值“其他”。

**页面抓取超时重试（2026-11-27 起）**：HTTP 检索、详情页、上传表单页读取遇到明确的超时/连接重置/连接关闭/管道断开时，最多再试 2 次（共 3 次，间隔 0.5 秒、1 秒）；403、登录墙、站点限流不重试。这样偶发 30 秒超时不会直接把一次判重判成失败，但真断网或 cookie 失效仍按原错误上报。真实站点（dragonhd、ptzone）的复测尚未做，当前只有单测覆盖“第一次超时、第二次命中”。

**按站代理（2026-11-27 起）**：站点请求默认直连（不读系统代理）。`sourceSites[].overrides.proxy` 填了代理地址后，只有这一个站的 HTTP 客户端走该代理；qB 下载器、CookieCloud、其他站的客户端仍然直连。留空或缺省维持直连，行为不变；日志只记代理的 host:port，不回显带账号口令的地址。

**只当目标站（2026-12-08 起）**：`sourceSites[].overrides.sourceDisabled=true` 时，该站仍作为目标站参与覆盖扫描、发布、审阅和挂回，但 `source_adapters` 的源种定位会跳过它，不会把它的种子转到别的站。用于站规明确禁止把本站种子转到其他 tracker 的站；樱花是第一个。开关只影响源站选择，不是整站暂停。

**按站 UA 与系统 curl（2026-11-30 起）**：`sourceSites[].overrides.userAgent` 覆盖全局 UA，`overrides.useCurl=true` 让这个站的搜索页、详情页和种子下载改走系统 `curl.exe`；上传仍走 reqwest multipart。两者都只在站点级生效，不影响其他站。hdwing 实测需要 Windows Chrome UA + curl 才能稳定拿到 Cloudflare 后的页面；`reseed::adapter_for` 和 `sites::build_adapters` 两条构造路径都必须透传，否则会出现“预演通、转种不通”的半截状态。

**通用拒绝的回包留档（2026-11-27 新增能力，已落地并有单测；当天 iloli 真实拒绝回包已留档实样核对）**：上传被站点拒绝、又解析不出具体原因时（通用“上传失败！”等），把回包正文原样写到系统临时目录 `bsend-upload-<站点id>-<时间戳>.html`，错误信息里带文件路径和剥掉标签后的可见文字；HTTP 200 未识别回包在转成“未确认发布”前也会先留一份。已经能解析出具体原因的失败（缺必填、重复、种子过大、会话失效等）不写临时文件。写盘失败静默忽略，不影响原错误上报。

**没有上传控件的页面不拿别的表单顶替（2026-11-27 起）**：`form_action` 只在“含 file input 或 textarea 的上传表单块”里取 action，找不到就返回空，不再退回整页第一个 `<form>`；`has_static_form` 同样只认 file input / textarea，只有 hidden、number 的捐款、搜索、登录表单归 `NoForm`。2026-11-29 复核 LongPT 时纠正了旧结论：带有效登录态抓 `https://longpt.org/upload.php`，页面同时有 `bonusrain.php` 捐款表单和 `takeupload.php` 真上传表单（file input、textarea、23 个 input、11 个 select）；没有登录态才会落到登录页，`takeupload.php` 单独 GET 仍回“上传失败！”，不能拿它证明站点没有入口。旧“longpt 只有捐款表单、按 `no-form` 中止”是抓页没带有效登录态，已作废；程序现在按 `takeupload.php` 正常构造并已真发 51416。

上传成功后，从目标站下载刚发布的 `.torrent`，作为一份**独立种子**加进 qB。这是**硬步骤**：下载失败不是“发完就算”，程序会在 4 轮、每轮 15 秒内重试（站点刚建种时常先回 `torrent not registered`），仍拿不到才记 `posted_unresolved` 待人工，回访用 `bsend pull` 补；站点要先审才给下载的落 `published_awaiting_review`，审完由回访自动挂回。上传回包里的 `details.php?id=` 不能单独当证据：成功页常混着侧边栏的相关旧种，实测直接取第一条会挂错。程序现在按 id 配对详情和下载链接，最终跳转是详情页时优先用它；只有一类链接时用唯一那条；详情和下载的 id 对不上就两个都不用。拿不到链接时会再按「发布名 + 本地总大小」做站内检索，结果行或详情页大小对不上就不采；仍然定位不到才记 `posted_unresolved` 待人工确认，不会拿本地构造种顶替。

大小初筛的容差是 `max(0.5%, min(2 MiB, 1%))`，再额外带上站点文本的显示精度：页面写 `274.04 GiB` 时，`0.01` 个显示单位（约 10.7 MiB）也算合法余量；`1.00 MB` 的量子只有 10 KiB 级，不会套用 GB 的绝对余量。这个余量只用于「名字 + 大小」挑候选，最终仍靠下载回来的 `pieces` 精确比对，不能拿显示大小当同一内容的证据。

详情页上的总大小不是“看到数字就算”，同一个页面里有好几种带数字的东西都不是种子总大小：做种数、日期这类纯数字，简介里 MediaInfo 的单个文件体积（`Size : 7.99 GiB`），文件列表每一行的体积，页眉的账户统计（`上传量：1.35 TB`）。标准 NexusPHP 还把大小和类型、媒介写在同一格里（`大小：77.43 GB 类型: 动漫 …`）。程序只认“数字 + 显式单位”，先找以「大小 / Size」开头的单元格并取标签后的第一个大小，找不到再退回“整格只有一个带单位大小”的短单元格；MediaInfo、文件列表、页眉统计一律跳过。取不到就不参与大小比对，不会拿计数凑一个字节数，也不会因为一个假大小把正确候选判成“大小不符”。

挂回前只看两件事：目标种 pieces 指纹必须与 qB 里某个完整本地副本一致（不一定是上传时的源种，分片长度可能不同），文件清单也必须一致（比较时忽略首段根目录名）。站点常改写 `info.source` 或标题，目标种 hash、`info.name` 与上传构造不同都不影响；`allows_target_hash_rewrite` 白名单只用于日志标注“该站已实测改写”，不参与放行。pieces 或文件清单对不上就拒绝挂回，宁可人工处理，不往 qB 塞错种。

同 `info hash` 的种子在 qB 里只能有一条。只有目标种同 hash 的那条只挂目标站 tracker、`progress=1`、qB 状态为 `uploading / stalledUP / forcedUP`、目标 tracker `status=2`，且站点同伴表看到当前账号，才记“已确认做种”；tracker 状态 1（未联系）、暂停态或同伴表未见自己都只能算“已挂回、待确认”。否则按策略不改原种、不加第二条，记 `SameHashSkip`。**`SameHashSkip` 不是发布成功**：站上已发布但 qB 没有做种，审计词是 `same_hash_skipped`，note 写“当前没做种，待人工处理”，不能包成 `posted`。qB 把 `** [DHT] **` / `** [PeX] **` / `** [LSD] **` 也列在 trackers 里，这些说明条不是别站 announce，判断“只挂目标站”时要跳过。格子此前已经确认过 `reseeded / assisted / seeding` 的，同 hash 复检失败只保留原结论并记下原因，不降成 `same_hash_skip`。

上传成功、种子已加入 qB，但还没确认做种时（校验窗口结束没到 100%，或到了 100% 但 tracker 还没回包），格子落 `Verifying`，结果走 `PostedVerifying`，审计词是 `posted_verifying`，界面写“已发布，种子已加入下载器，还没确认做种”，下一轮接着收尾。它算一次发布额度（上传确实发生了），但不算已做种。旧版把它和 `Reseeded` 一起包成 `Posted`，界面会直接写“转种完成”；更旧的版本还会把 progress=1 直接写 `Reseeded`。

站点上其实已经发布（新发成功或 existed），但下载目标种、校验或挂回 qB 失败时，不记发种失败：格子落 `ReviewPending`，note 前缀 `posted_unresolved` 或 `existed_unresolved`，不进失败冷却。新发后的 `posted_unresolved` 已经真实上传，必须占发布额度；`existed_unresolved` 是旧条目补挂失败，不占额度。下一轮或人工按详情页补挂。

历史欠账可以手工补：把站点详情页上的种子下回来、按 pieces 找到本地内容后挂进 qB，不重新上传；命令是 `bsend pull --site <站点id> --url <详情页>`（旧名 `reattach` 仍可用）。它只拉详情页、下载站点生成的 `.torrent`。**不接受本地构造种**，但 `--file` 允许提供已经从站点下载、自动下载被 Cloudflare 卡住时手工落盘的站点 `.torrent`；仍按 pieces 和文件清单核对。站点审核没通过时挂本地构造种只会得到一条永远没有 tracker 响应的废种。

上传阶段按站点片数或 `.torrent` 大小上限重建过 pieces 的种子，目标种分片必然和本地源种不同；自动挂回只在 `piece_rebuilt=true` 时允许“分片不同、文件清单一致”作为独立种子重新校验，普通种子仍按 pieces 严格拒绝。补挂同类种子时加 `bsend pull --force`，它只在普通 pieces 匹配失败后按文件清单兜底；不带 `--force` 不会放宽。2026-12-10 itzmx 13222 是首个 `.torrent` 大小分支重建后靠 `--force` 挂回的现场。

站点审核是另一条线：站点收下了种子但还没放行时，拿不到站点种子，上面的挂回流走不通。这时格子落四个专门状态之一——`CandidatePending`（候选待审，已提交候选但站点还没批）、`PendingReview`（等站点审核）、`ReviewRejected`（站点明写审核不通过）、`GoneFromSite`（回访时详情页说没有这条）——都不算失败、不重发。页面标记由 `sites/nexusphp.rs` 的 `review_mark` 识别，只认明写的字样；候选页先认详情页标题里的 `@待审核`（北洋园）、`rowhead` 里的“候选种子”或明写的“种子状态为候选”，其余标记只在详情页“标题到下载链接”之间那一段找（免得把导航栏的“审核中心”算进来）：等审核（`title="未审"`、“尚未通过审核”等）→ 不通过（“审核不通过，原因：…”、`title="不通过"`）→ 通过（只认 `title="通过"`），明写的压过“请稍后再试”这类含糊说法。管理员评论里的“候选提示”不是当前状态，已发布的 652794 仍有这条评论，不能拿它判候选。详情页说“没有该ID的种子”或 HTTP 404 时抛 `NoSuchTorrent`，和登录失效、限流区分开。收尾在 `review.rs`：`decide`（纯函数）看“页面现在怎么说 × 格子现在是什么”决定不改 / 改结论 / 收尾；`recheck_reviews` 负责打站点、写格子，审完的就走 `pull_with_data` 把站点种子挂进 qB（下载器里本来就在做种的只改格子）。候选页还标候选就 `Keep`，候选标记消失才 `Settle`，不会把候选页当成审核通过。自动发种每轮开头调一次，`bsend followup` 可手动跑；`--limit` 分批时按 `lastReviewCheck` 轮转（旧记录缺这个字段时退回 `lastSeedCheck`，和 `doctor` 的下一批回访清单共用 `SiteCoverage::review_check_time()`），结论没变（仍在审、打不开、站点配置错误）也写回访时间，下一轮不会反复只看同一批；做种核验另用 `lastSeedCheck`，两个时间分开，审核回访不会冒充做种核验。`--dry-run` 不写任何时间。`--all` 才带上我们自己发出去的条目（已转种 / 做种待确认，或带详情页链接的“已在做种”；扫描按下载器 tracker 写的“已在做种”没有链接，那是站上别人的种子，不看）。覆盖扫描的“已在做种”标记不覆盖这几个审核状态——qB 里挂着该站 tracker，不代表站上还在审、没删这条（实测熊猫 141276：qB 还挂着，站上详情页已报没有这条）。人工改完种子重交时，`scripts/set-cell-status.py` 会把 `reviewFixedAt` 和 `reviewFixedReason`（旧退审文案第一句）写进格子；青蛙这类站的历史退审横幅不会立刻消失，回访看到同一句旧文案只留在 `published_awaiting_review`，站点换了新退审原因才按拒绝处理。老记录没有 `reviewFixedReason` 时按 24 小时宽限兜底。

挂回 qB 时沿用源内容的保存目录，并处理“多文件种子是否带根目录”的差异，否则 qB 会新建一个空目录，校验一直是 0%。这部分见 7.2。

挂回后核对 tracker：全部 tracker 的 host 必须属于目标站。站点自己的种子偶尔带两条同站 announce（例如 hdvideo 的 `tracker.hdvideo.top` 和 `hdvideo.top`），这不是多站合并，保留站点原样；只要出现别的站 host 就中止，不补挂、不改原种子。`host_matches` 会把 `www.` 剥掉再比，并认站点配置里的 announce 别名；例如 cspt 页面在 `cspt.top`、种子 tracker 在 `tracker.cspt.cc`，tey 页面在 `pt.tey.cc`、种子 tracker 在 `tracker.tey.cc`，qingwa 页面在 `qingwapt.com`、种子 tracker 在 `tracker.qingwapt.org`，不补别名会被误判成别站或 qB 覆盖 0。

选 announce 也是同一套口径：从 qB 现有种子里取该站 announce、校验 `overrides.announceURL` 的 host、挂回后核对 tracker，三处都走 `host_matches`（选 announce 和校验经 `qbittorrent::announce_host_matches`）。2026-11-24 之前前两处写的是另一套“相等或以 `.host` 结尾”，站点地址带 `www.` 时（如 `www.pthome.net`）会把自己的 `t.pthome.net` 当成别站，没内置别名就报“不在 announceHosts 里”。

### 5.7 校验

种子加进 qB 后等它校验到 100%。到了且目标 tracker `status=2` 才记 `reseeded`；只到 100% 但 tracker 没回包，或还没到 100%，都记 `published_checking_seed`，下一轮继续查，不重复发。**校验 100% 不代表站点 tracker 已回包。** 现在写覆盖记录时会同时读取目标 tracker 的 qB 状态：`status=2` 落 `reseeded/assisted`，`status=1/4` 或读不到落 `published_checking_seed`，note 写“tracker 还没确认，下一轮复核”。2026-11-27 city13 [88464](https://13city.org/details.php?id=88464) 就是 `progress=1`、站点页 0 做种者、tracker 先 `status=1` 后变 `status=4` 的反例；对用户汇报时必须拆成“已发布 / 已挂回 / 站点已看见做种”三件事。

### 5.8 发布后持续做种核验

发种当时写状态只读 qB 的 progress 和目标 tracker，不打开站点，所以 `reseeded` 只到“tracker 已回包”这一层。发布后还要持续核：`bsend followup` 在审核回访后默认再查 20 条，自动发种每轮开头也查 20 条；`--seeding-limit` 可改条数，`0` 表示这轮不查。

只核 `reseeded / assisted / published_checking_seed` 且带详情页链接的格子；扫描按 qB tracker 写出来的几十万条 `seeding` 不碰。排序看覆盖记录的 `lastSeedCheck`，最久没核过的先查，没核过的排最前；这样不会总围着最新几条转。

每条按固定顺序取证，前一步不成立就不打后面的站点请求：

1. qB 里这条种子 `progress` 必须到 100%，且状态是 `uploading / stalledUP / forcedUP`；暂停、停止、排队、重新校验都不算正在做种；
2. 只看**目标站** tracker：qB 里同时挂着的别站 tracker 不算；`status=2` 是已回包，`status=1` 只是还没联系上，继续走第 3 步；tracker 明确回 `Banned Client` / `Anti-Cheater` 时提前停在 `published_checking_seed`；
3. 打开详情页认当前登录账号（页眉“欢迎回来 / 歡迎回來”、`#userlink` / `#curuser` 容器或“用户信息”图标），再打 `viewpeerlist.php?id=<种子 id>`，只看第一张做种者表，确认当前账号在里面；自己那一行可能没有主页链接，按第一列纯文本显示名精确匹配。肉丝这类 `apiKeyStyle=peergo` 的 SPA 站不解析外壳：详情读 `/api/v1/torrents/{id}` 的标题、大小和 `state`，同伴表读 `/api/v1/torrents/{id}/peers`，按会话用户名核对；接口 404 才按站上已没有处理，接口 500 或其他错误仍算“这轮没结论”。只剩 `verifyHash`、没有详情 URL 时，肉丝也走接口找回：按内容名+总大小检索，下载 `/api/v1/torrents/{id}/download` 核对 info hash，一致才写回 URL，再继续详情和同伴核验；找回过程中详情接口明确 404 或 `state` 已删除时直接落 `gone_from_site`，不保留 `Verifying` 无限重试。

qB 校验 100%、目标站 tracker 在、站点同伴表看到当前账号，才写 `reseeded`（新发种）或 `assisted`（补挂）。**已经确认过的 `reseeded / assisted` 不因一次同伴表没刷新就降级**：仍留在原状态，note 记“本轮同伴表暂未看到、下一轮复核”；只有本来就在 `published_checking_seed` 的才继续留这个状态。同伴表打不开、认不出当前账号同理，只算“这轮没结论”，不把已确认的格子打回做种待确认。详情页如果又标“未审 / 审核不通过”，核验会改回 `published_awaiting_review / published_review_rejected`；详情页说没有这条就落 `gone_from_site`；qB 里找不到挂回种子或 tracker 没回包，留 `published_checking_seed`。演练模式照样请求和判断，但不写覆盖记录。普通站每条最多两次站点请求；肉丝的详情和同伴接口各自会先读一次会话，最多四次，仍共用站点节流和请求预算；缺 URL 找回的检索和下载另算。

### 5.9 肉丝 SPA 上传接口

肉丝的上传页是纯前端 SPA，静态 HTML 抓不到表单，走独立的 `POST /api/v1/torrents`。代码在 `sites/peergo.rs`，只接受 `apiKeyStyle=peergo`，不把 SPA 接口硬套到其他站。

请求前先做只读检查：`GET /api/v1/session` 拿 CSRF、`GET /api/v1/me/capabilities` 确认 `torrent.submit`、`GET /api/v1/categories` 和 `/categories/{id}/facets` 拉分类字段。本地再核对 `torrent_file` ≤16 MiB、`info.private=1`、纯 v1（没有 `file tree`，`meta version` 缺省或 1）、`pieces` 长度是 20 的倍数；截图 1–6 张 JPEG/PNG/WebP/GIF；`title`/`subtitle` 非空，`description` ≤4 MiB，`media_info` ≤16 MiB。

multipart 字段是 `category_id`、`title`、`subtitle`、`description`、`media_info`、`anonymous`、可选的 IMDb/TMDB/豆瓣 id、`screenshots`（多文件）、`torrent_file`。`facet_selections` 按前端真实写法发**重复分片**，每片一个 `{"facet_id":"genre","option_keys":["科幻"]}`；`genre` 是中文 key，`region` / `resolution` 是英文 id。请求头带 `X-CSRF-Token`、`Idempotency-Key` 和 `Accept`，CSRF 只放内存，`Debug` 不输出。

CLI 是 `bsend upload-api`：默认只检查，`--apply` 才真发；`--facet key=value` 可重复。转种流水线也已接入：`reseed/spa.rs` 在 `preflight`/`reseed` 里按 `apiKeyStyle=peergo` 走同一套准备和提交，分类按标题/简介推断（电影/电视剧/纪录片/综艺）。必填 facet 从豆瓣类型行、制片国家行、标题/MediaInfo 分辨率推断；电影还有一组 `requirement_group=source`，`source-medium` / `release-type` 各自 `required=false`，但整组必须选一个，`infer_source_requirement` 按标题/简介选 `blu-ray` / `uhd-blu-ray` / `web-dl` / `hdtv` / `dvdrip` / `cam`，认不出落 `other`。最终简介里的图片全部按顺序下载成 `screenshots`（最多 6 张），第一张就是封面，不删除；提交时写临时 `.torrent` 并跑本地硬校验。发后用接口回包 id 生成详情页和 `/api/v1/torrents/{id}/download`，不再用普通 NexusPHP 详情页找下载链接。

真实提交前还有几层结构要求。上传种子只保留 `announce`、`announce-list` 和 `info`；`announce-list` 按站点自己的形状补两级（HTTPS + `wss://`），`info` 里的 `entropy`、`ttg_tag`、`x_cross_seed` 等外站字段删掉。标题直接用种子 `info.name` 原样，不能把 `5.1`、`H.265` 拆成 `5 1`、`H 265`；`info.source` 用站内新种常见的 `ROUSI`。2026-12-03 用 Bitter Moon 草稿真实提交 HTTP 201，站点 id [10571](https://rousi.pro/torrents/10571)，state=`pending_review`，4 张截图、29 文件、40.3 GB；qB 已加入并校验 100%，tracker 还没回包。Coraline、Kim Sohee、Poirot 的 409 `torrent_already_exists` 是站内已有同 swarm/原始对象，公开搜索和当前账号 `/me/torrent-submissions` 都找不到，程序落待人工核对，不重投、不伪造详情页。

审核回访也按 SPA 走：`followup` 遇到 `apiKeyStyle=peergo` 时读 `/api/v1/torrents/{id}` 的 `state`，`pending_review` 记等审核，`published` 才算审完并从 `/api/v1/torrents/{id}/download` 下载种子挂回 qB，`rejected` 记审核没过，`deleted` 记站上已没有；不去解析 SPA 外壳 HTML，也不把“页面没有审核字样”当成通过。

发布后的做种核验同样不能抓 SPA 外壳：`reseed/spa.rs` 的 `seeding_page` 用 `/api/v1/torrents/{id}` 的 `title`、`total_size_bytes`、`state` 和 `uploader_display_name` 组出详情，`seeding_peerlist` 用 `/api/v1/torrents/{id}/peers` 的 `seeding_connections`、`username` / `display_name` 汇总做种者并核对当前账号。详情接口 404 转成 `NoSuchTorrent`；其他 HTTP 错误、空 `items` 或同伴表暂时没刷新都只算“这轮没结论”，不把已确认的做种状态降级。`review.rs` 只在 `apiKeyStyle=peergo` 时走这两条接口，普通 NexusPHP 站仍走 HTML 详情页和 `viewpeerlist.php`。

## 6. 一个种子只挂一个站点

这条规则管的是“一个种子只向一个站汇报”，不是机械地只许一条 URL：

- 上传构造的种子只保留目标站一个 tracker；
- 禁止调用 qB 的 `addTrackers`；
- 禁止把源站和目标站的 tracker 合进同一个种子；
- 发布后从目标站下载种子，独立添加，不和源种子混在一起；
- 目标站自己的种子若含多条同站 announce（同一站的不同域名），允许原样保留；挂回后程序会核对每条 tracker 的 host，出现别站就中止。

原因很直接：PT 站通常禁止一个种子同时向多个站汇报；混在一起还容易出现 passkey 泄露、站点判定作弊、两边都停止做种。独立种子各有各的 hash，互不影响。

## 7. 辅种怎么做

### 7.1 先比 pieces 指纹，不比标题

先把几个容易混的叫法定死：

- **`info hash`**：整个 `info` 字典的 SHA1，是种子信息块的身份。tracker/announce 不在 `info` 里，所以同一份内容只换 tracker 仍可能得到同一个 `info hash`；qB 因此不能同时存两份同 hash、不同 tracker 的种子。
- **`pieces`**：`info` 里按每个分片算出的 20 字节 SHA1 串；分片长度不同，`pieces` 就不同。
- **pieces 指纹**：代码里的 `pieces_hash`，是对 `pieces` 整串再算一次 SHA1，只用于快速比对内容。它既不是单个分片的 SHA1，也不是 `info hash`；指纹相同通常说明分片串一致，但仍要核对文件清单和分片长度才算同一份内容。
- **分片长度**：`piece length`，例如 8 MiB、16 MiB；文件内容一样但分片长度不同，`pieces` 和 pieces 指纹都会不同（hdvideo 7607 的 8 MiB 目标种和 sbpt 的 16 MiB 种就是这种情况，只能拿 qB 里同是 8 MiB 的本地副本去对）。

| 情况 | 判断 | 做法 |
| --- | --- | --- |
| 目标种 `info hash` 和 qB 不同，但 pieces 指纹与某个本地完整副本一致 | 可以跨站辅种 | 新加一份种子，复用本地文件，等校验到 100% |
| 目标种 `info hash` 和 qB 完全相同 | qB 不允许同 `info hash` 两份 | 先查原种 tracker、progress 和 tracker 状态：只挂目标站、progress=1 且 tracker `status=2` → 记 `seeding`（站点已看见做种），不再 add；挂别的站、没有 tracker、还没下完或 tracker 没回包 → 记 `same_hash_skip` 或“已挂回待确认”，不能给原种补挂，也不能新增第二条 |
| pieces 指纹和所有本地完整副本都不一致 | 站上是另一个版本，或分片边界不同 | 不能拿本地文件辅种；但可以按“允许其他版本”继续发自己这条 |

判断以 `info hash` 和 pieces 指纹为准。标题一样不代表文件一样，标题不同也不代表不能发。

### 7.2 多文件种子的根目录

qB 加多文件种子时，默认会放到 `<保存目录>/<种子根目录>/`。如果目标站的根目录名和本地不一样，qB 会新建一个空目录，校验结果就是 0%。

程序会先比较“去掉根目录后的文件清单”：

- 完全一致：把保存目录指到已有内容，并告诉 qB 不要再套一层根目录（`contentLayout=NoSubfolder`）；
- 对不上：拒绝添加，记 `Mismatch`，不猜路径。

### 7.3 什么算“站上已有”

只认三种证据：

- 上传后最终跳转地址带 `existed=1`；
- 页面错误框里出现明确的重复措辞，例如“已经上传”“已存在”“被人上传”“already exists”；
- 重填页（正文仍带 `multipart/form-data`）或超过 8KB 的长页面里，出现“该种子已存在！”/“该种子已经存在！”精确完整句；只写“已存在！”/“已经存在！”的提示也兜底认。

上传表单被原样返回、且没有上述精确提示时不算重复；页面里随便出现“存在”两个字也不算。旧逻辑就因为整页搜“已存在”，把校验失败页误判成重复；帮助文案里的“提示种子已存在”也有反例测试。

比对标题之前会先裁掉站点追加的角标，例如 `[免费] 剩余时间：23时59分钟`、`[50%]`：它们不是标题正文，不裁的话真重复会因为“标题不符”被放过，或者反过来把不同的条目当成同一条。裁的位置是标题里最早出现的那个角标，和内置角标表的顺序无关；正常不带角标的标题不会被误裁。

站内判重按发布名和译名做词元包含时有一条受限等价（2026-12-12）：一侧写 `Complete` 且不写年份，另一侧是连续季集范围（`S01E01-E41`、`S01-S13`）时，年份和季集范围可以互相替代；两侧都写年份但年份不同、或两个季集范围不同，仍判不同。分词只保留介质写法的连字符（`Blu-ray`、`WEB-DL`、`DTS-HD`），季集范围的连字符也保留，其他连字符按分隔符拆开，所以 `x264-JING` 不会粘成 `x264jing`；单个 `S01E01` 不算范围，不能拿它和 Complete 整包互换。站内搜索没命中时，preflight 还会查本地内容索引，同站已有旧记录就在 `localExisting` 里阻断，不等到真发才停。

## 8. 失败、冷却和限额

自动发种默认不做冷却：被拦或失败后，下一轮直接重试，由人看审计（`auto-audit.jsonl`）决定要不要再跑。`assist.backoffHours` 不填或填 0 是默认；只有显式配了小时数才按“同一条内容 + 同一个站”在窗口内跳过，拦截和失败共用一个窗口，试运行同样受限。`pending_offers`（等候选入口）和 `candidate_pending`（候选待审）不算失败，不进冷却；`bsend audit` 单列“候选待审”，同站点同内容键出现候选纠正行时会压掉更早的正式发布误判。

四类站侧阻塞也不算失败、不进冷却（2026-11-27 起）：`no_permission`（账号无发布权限）、`two_fa`（站点要求先过二次验证）、`challenge_gate`（被人机验证/区域时段拦截）、`spa_api`（上传界面是纯前端 SPA/JSON 接口，程序拿不到表单）。审计单列这四个分类，覆盖记录落 `skipped` 中性终态并在备注写“站侧阻塞 + 分类”，程序不自动重发；`bsend audit` 合计单列“站侧阻塞”行，不混进失败率。老的 `review_failed` / `failed` 路径不变，仍进冷却。

日限额按北京时间切日，`posted` 和 `posted_verifying` 都算一次上传；被拦截、重复、失败、待跟进不占发布额度。

## 9. 自动运行

`bsend autopost --loop-mode --interval-secs 1800` 会串行循环：

```text
收件箱只读扫描 → 找缺口 → 生成待发清单 → 源种子审阅 → 发布检查 → 上传 → 下载挂回 → 记审计
```

每轮真实发种开头先做一次只读收件箱扫描（2026-12-01 起）：`autopost` 取自动发种白名单里、配置中真实存在的站，再用 `--sites` 过滤，用 `sites::build_adapters` 构造站点适配器，调 `inbox::scan_sites` 只 GET `messages.php` 列表页。不按“有没有草稿”筛——审核拒绝往往发生在种子发出去之后，那时格子已经不是草稿，只看草稿会把最该看的站漏掉。日志写打不开的站、未读数、审核不通过/删种/警告条数和最多 5 条未读消息；不点消息正文、不回信、不改覆盖记录。没有 Cookie、站点配置不合法或扫描失败都只记“收件箱巡检跳过”，不阻断发种；全量站清单仍用 `bsend inbox`。手动排查时 `bsend inbox --bodies N` 才会打开“审核不通过/删种/警告/下载受限”消息的详情页读正文（`inbox::extract_message_body` 先排除 `#outer`/`#nav_block` 这类整页外壳，再取最长正文单元格；自动发种仍然只读列表页）。

任何一步失败只影响当前这条，不跳过审计。审计写不进去时会停止后续发布，避免当天限额失控。

Windows 计划任务只给命令示例，不自动创建。需要常驻时用任务计划程序调用上面的命令。

## 10. 发布范围怎么定

现在有两套开关：

- `sourceSites[].enabled`：参与扫描和生成待发的站点范围；
- `assist.autoReseedSites`：自动发种白名单。空的时候真实发布一条也不发，防止漏填后把全部站点都发一遍；只有演练会拿全部站点做发布检查预演。

实际发布时还要排除：

- 整站暂停 `assist.pausedSites`；
- 只停发种 `assist.reseedPausedSites`；
- 当天额度已满、还在失败冷却期的站点（冷却默认关闭）。

`targetSites` 是旧界面留下的字段，引擎不读，可以忽略。

## 11. 代码在哪里

| 文件 | 负责什么 |
| --- | --- |
| `reseed.rs` | 单条内容的共享类型、标题/简介解析和主流程编排 |
| `reseed/form.rs` | 上传表单解析、字段构造、分类/图片/区域/站点规则 |
| `reseed/audit.rs` | 发布前检查、官方预审、审阅结论 |
| `reseed/upload.rs` | 构造并提交上传、上传失败回包解析 |
| `reseed/upload_preview.rs` | 站点自带只读预览端点：端点发现、JSON 解析、候选/错误阻断 |
| `reseed/post.rs` | 发后定位、详情页核对、挂回结论 |
| `reseed/tests.rs` | 上传、表单、标题、图片与发布门禁回归测试 |
| `reseed/title.rs` | 标题角标裁剪与标题归一化 |
| `qbittorrent.rs` | qB 登录、种子列表、导出、添加、校验 |
| `coverage.rs` | 内容索引、tracker 归一化、覆盖记录、一轮扫描编排 |
| `index.rs` / `models.rs` | 覆盖记录的数据结构、内容条目、哈希/文件清单模型 |
| `report.rs` | 报表、从 qB 缺口生成待发清单、对账、审计汇总 |
| `autopost.rs` | 自动发种编排、限额、失败冷却、审计 |
| `review.rs` | 审核回访：等站点审核、审核没过、站上已找不到之后的收尾；发布后做种核验（qB progress + 目标 tracker + 站点同伴表） |
| `matcher.rs` | `info hash`、pieces 指纹、名称判重 |
| `bencode.rs` | 读取 `.torrent` 顶层结构，取 hash、文件清单（v1 `files` 和 v2 `file tree`）和发布名 |
| `torrent_rewrite.rs` | 单 tracker 种子改写，正常保留源种分片；目标站有片数上限时按 8 MiB 重建 |
| `layout.rs` / `manifest.rs` | 推送种子的落盘布局、逐文件清单指纹 |
| `resolver.rs` | 源种定位：按已做种源站和源站名单找可用源种 |
| `sites/nexusphp.rs` | NexusPHP 站点的搜索、表单解析、上传与审核标记 |
| `sites/mod.rs` | 站点目录、host 匹配和站点框架选择 |
| `gates.rs` / `config.rs` | 发布检查规则、站点发布窗口（gtk/LongPT/樱花周末）与配置结构与默认值 |
| `kimi.rs` | audiences 等站点的 Kimi WebBridge 检索通道 |
| `cookiecloud.rs` | CookieCloud 加密备份的拉取与解密 |
| `throttle.rs` | 每站请求间隔、限流退避和轮次预算；节奏可经 `throttle-state.json` 跨进程保留 |
| `lock.rs` | 同一数据目录只允许一个长写任务 |
| `piecesapi.rs` | 站点 pieces-hash 批量查询通道 |
| `mediainfo.rs` | 本地 MediaInfo 提取（Windows DLL 接口） |
| `imagebed.rs` | 杏坛官方图床封面自动转存（CSRF、策略 id、回包解析） |
| `poststats.rs` | 按站点统计发种数量与最后发种时间（只读两份 JSONL） |
| `inbox.rs` | 只读收件箱巡检：解析 `messages.php` 列表行、未读标记和粗分类 |
| `bsend-cli/src/main.rs` | 入口、连接 qB、构建适配器 |
| `bsend-cli/src/cli.rs` | clap 命令与参数定义 |
| `bsend-cli/src/commands.rs` | `status`、`report`、`stats`、`inbox`、`autopost`、`audit` 等命令处理与格式化辅助 |
| `bsend-gui/src/*` | 桌面界面、后台任务、配置与诊断视图 |

2026-11-27 的拆分把表单、预审、上传、发后写回和测试移到 `reseed/{form,audit,upload,post,tests}.rs`，CLI 的参数与命令处理移到 `cli.rs`、`commands.rs`。常驻文档不再维护易失效的手写行数；当前测试基线以 `doc/TESTING.md` 为准。剩下的主流程编排继续硬拆收益低于回归成本，暂不再拆。

## 12. 已经踩过的坑

- qB 5.x 的种子列表不再返回完整的 tracker 集合；在一个种子只挂一个站的前提下，单个 tracker 字段就够判断。
- 上传回包的 `details.php?id=` 不可信；实测多条新种的初始 id 都打不开，曾把旧种当成新种。
- 整页搜“已存在”会误判；必须看错误框的结构。
- `<meta name="description">` 不是上传字段，只认 `input`、`textarea`、`select`。
- Cloudflare 会对表单里的内联 `on*=` 属性计数，4 处就可能 403；提交前要清掉事件属性。
- MediaInfo 的图形界面版不能无界面运行，必须调 `MediaInfo.dll` 的 C 接口。
- 搜索表单可能污染上传字段的类型；定位上传块时按 `type=file`、`takeupload`、`upload` 打分。
- 早期每个请求慢 30 秒是系统代理残留；qB 的版本接口也不再返回 JSON，连通性要看种子列表接口。
- 30 秒全局超时对**上传**这一步不够：站点要在服务端解 bencode、算 hash、查重再落库，北洋园实测回不来，客户端会先断开（断开后站上也不会有记录，不用担心中途落库重复）。所以只有 `post_upload` 放宽到 120 秒，列表和检索仍是 30 秒。
- 有些站点的“拒绝”长得像成功页：青蛙的 Poirot 合集回包是一个自动 submit 到 `offers.php?add_offer=1` 的 `torrent_too_large` 表单。只看“有没有报错字样”会把它当成功，得按表单 id 识别。

## 13. 相关文档

- 运行数据、命令、巡检、排障：`OPERATIONS.md`
- 测试分层、假服务端和新增用例：`TESTING.md`
- 站点清单、白名单、受阻原因：`SITES.md`、`SITE-DEBUG.md`
- 还没做完的事：`ROADMAP.md`
