# BoxSend 运行与排障手册

这份文档讲运行数据放在哪、每个文件哪些能改哪些不能改、常用命令怎么用、出问题按什么顺序查。程序为什么这样设计看 `ARCHITECTURE.md`。

## 1. 数据目录

数据目录取自配置文件 `boxsend.json` 里的 `dataDir`；没配就放在配置文件同目录。实机是：

```text
%LOCALAPPDATA%\BoxSend
```

Windows 下通常展开成 `C:\Users\<用户名>\AppData\Local\BoxSend`。程序没有 `~/.boxsend` 这种默认路径，找不到文件先来这里看。

### 1.0 构建链：本机 cargo 是 huacnlee/cargo fork（2026-12-23）

`cargo --version` 显示 `(huacnlee/cargo …)` 就是在用这个 fork（12-23 03:01 装在 `C:\CommonTools\scoop\persist\rustup\.cargo\bin\cargo.exe`，原版留作同目录 `cargo.rustup.exe`）。行为与官方 cargo 的差别只有构建产物布局：

- **所有 target-dir 配置失效是有意的**：`--target-dir`、`CARGO_TARGET_DIR`、`build.target-dir`、`build.build-dir` 一律忽略并打 warning（`this cargo always uses ./target`）。仓库根 `.cargo/config.toml` 的 `Z:/rust_target` 对它无效，**不要当成待修 bug**。
- **中间产物按项目隔离**：`~/.cargo/targets/<仓库名>-<hash>/`（hash 取自 `.git` 目录，box-send 是 `box-send-7f18939d`）；依赖统一建在 `shared-deps/`，多项目复用；最终二进制照常出现在 `./target`。
- **fork 缓存必须在 C 盘（2026-12-23 实测）**：`~/.cargo/targets` 是指向 `C:\rust_cargo_fork_targets` 的 junction。曾试过指到 Z 盘（USB 外接盘，JMicron 桥 2.8 TB 机械盘，与 qB 做种数据同一物理盘）——小文件 I/O 慢到编译停滞（rustc 零 CPU 38–54 分钟无进展，一天两次）、fork GC 撤销的产物与 `.d` 元数据失配（`os error 3`）、写 28 MB 要 20 分钟；迁回 C 盘空目录后冷缓存全量重建 + 全量门禁 17m22s 完成。**Z 盘只给原版 cargo 的 `Z:\rust_target` 用**（仓库 `.cargo/config.toml` 的 target-dir 只有原版认）。原版 cargo 可用副本在 `D:\rust_orig_bin\cargo.exe`（直接跑 `cargo.rustup.exe` 会报 unknown proxy name，rustup 代理按文件名分发）。**不要按 12-22 的「GUI 编译停滞」模式误诊**——fork 在位时 `CARGO_TARGET_DIR=D:/…` 通道同样无效。
- **fork 自带自动 GC**：项目缓存按「最近一天最大构建的 2 倍」限额，依赖共享区 50 GB/7 天，无需手工 `cargo clean`；可用 `~/.cargo/config.toml` 的 `[build.gc]` 调（`max-size = "none"` 关闭）。fork 每天后台自更新，`CARGO_FORK_AUTO_UPDATE=0` 关闭。
- **要回官方 cargo**：`cargo.rustup.exe` 改回 `cargo.exe` 即可（或重跑官方 rustup 安装器），此时仓库 `.cargo/config.toml` 的 `Z:/rust_target` 重新生效，`CARGO_TARGET_DIR` 临时通道也恢复。
- 换回官方版还是保留 fork 是环境选型，两边都支持：fork 省磁盘（依赖复用+自动 GC）但缓存落 Z 盘慢；官方版可指 C/D 盘快通道但多项目重复构建占空间。改这个选型前先跟用户确认。

| 文件 | 用途 | 能不能手改 |
| --- | --- | --- |
| `boxsend.json` | 主配置，程序只读 | 改前备份；负数会被改成 0 或下限 |
| `coverage.json` | 内容索引和覆盖记录 | 可以，但要按第 2 节的格式 |
| `auto-audit.jsonl` | 自动发种审计，日限额和失败冷却都靠它 | 只追加或整行删除，不要改中间字段 |
| `reseed-log.jsonl` | 每次审阅/上传/挂种的流水 | 只追加或整行删除，整个文件删掉也可以 |
| `pieces-cache.json` | 分片比对缓存 | 删单条或整个文件都行，会重新算 |
| `formcheck.json` | 上次表单检查的字段和下拉选项 | 可以删，下次检查会重算 |
| `gatecheck.json` | 发布检查矩阵和官方预审结果 | 可以删，会重算 |
| `screenshot-overrides.json` | 内容 key 对应的公网截图地址；由 `scripts/seed-images.py` 生成 | 只增删地址 |
| `cookies.json` | 按站点保存的 Chrome Cookie | 删某个站会触发重新同步 |
| `cookies.json.bak` | 上一次保存前的 Cookie 备份；只在当前文件损坏时用来恢复 | 保留 |
| `cookies.json.corrupt-*` | 恢复时隔离出来的损坏 Cookie 文件 | 保留，程序不会自动删 |
| `coverage.json.corrupt` | 解析失败时隔离出来的坏文件 | 保留，程序不会自动覆盖 |
| `coverage.json.bak-*` | 覆盖记录的自动备份（改前另存，只增不减） | 留最近几份，旧的用 `scripts/prune-coverage-backups.py` 演练/清理；手工命名的默认不删 |
| `qb-sync/` | qB 增量同步快照和游标；游标里有 WebUI 会话 SID | 可整个删掉，下次自动全量重建；不要外传 |
| `startup.log` | 旧 Windows 界面留下的日志 | 现在的界面不写，可以删 |

`cookies.json` 损坏时程序会失败关闭：GUI/CLI 不会带着空 Cookie 启动，也不会把损坏内容写进 `.bak`。先确认没有任务在跑，再执行 `bsend cookies --restore` 从 `.bak` 恢复；命令只接受能解析的备份，当前文件还能解析时会拒绝覆盖，损坏文件改名为 `cookies.json.corrupt-<时间戳>` 留证。备份也坏了就只能重新同步 CookieCloud 或手工登录浏览器后写回。

## 2. 覆盖记录 `coverage.json`

文件结构是：

```json
{ "contents": { "m:<内容短标识>": { "...": "..." } } }
```

每段内容包括：

```text
name / totalSize / fileCount / manifestDigest
torrents{hash → 种子信息}
trackerHosts
firstSeen / goneSince
coverage{站点 id → 处理记录}
source / forbidReseed
```

每个“处理记录”有五个字段，必须齐全：

```text
status / at / url / note / verifyHash
```

少一个字段，整个文件就会解析失败。程序先把坏文件隔离为 `coverage.json.corrupt`；若已有同名备份，会另建带时间戳的唯一备份，不覆盖旧证据。无论备份是否成功，损坏索引都记为读取错误：真实扫描、回访和发种在连接 qB 或请求站点前直接中止，`save` 也拒绝用空索引覆盖。先人工恢复备份并确认内容，再继续运行。文件还在但权限或磁盘读不了时同样失败关闭；只读的 `status`、`report`、`layoutcheck` 会打警告，不会把空索引当真实统计。手改前先复制一份。

### 2.1 手改规则

- 想让某站某条内容重新处理：删掉该站那条记录即可。
- 不要写 `status: "missing"`。表示“没有”的枚举值是 `miss`。
- 状态值使用下划线写法：
  `seeding / assisted / reseeded / published_checking_seed / manual_check_pending / rejected / miss / wait_source / failed / reseed_draft / other_version / same_hash_skip / skipped / pending_offers / candidate_pending / published_awaiting_review / published_review_rejected / gone_from_site`。
  旧名 `verifying`、`review_pending`、`pending_review`、`review_rejected` 仍能读，但新写入一律用上面的名字。注意：`auto-audit.jsonl` 里的 `result` 词（如 `pending_review` / `review_rejected`）是发种结果标签，不是覆盖 `status`；覆盖状态只看上面的新名字。
- `skipped` 是内容黑名单的终态，第二轮不会再排队；`note` 里会写命中了哪个关键词。站侧阻塞（账号无发布权限、要过 2FA、被人机验证拦截、上传界面是纯前端）也落 `skipped` 这个中性终态，`note` 写明"站侧阻塞"和对应分类；这类不是发错了，程序不自动重发，要人工处理后删掉该站记录才会重新排队。
- `pending_offers`（待走候选入口）用在站点要求改走候选页（NexusPHP 的 `offers.php`）时，例如判定种子超过体积上限。这类不是“完事”，也不该当失败反复重试：记录留着给人跟进，`bsend status` 单列“待跟进”，下一轮不会自动重新排队。
- `candidate_pending`（候选待审）用在已经通过受控候选入口提交、站点把它放进候选区时。它不算正式发布、不占正式发种额度；普通候选不挂 qB，北洋园候选会按站点要求把候选种子挂回 qB 保持做种，状态仍保持 `candidate_pending`。`bsend followup` 会继续看候选详情页，页面还标“候选种子”就继续等，标记消失后按同一条收尾路径把站点种子挂回 qB。候选页也会跳 `details.php`，不能只看 URL 判断正式发布。
- 站点审核的三类：`published_awaiting_review`（等站点审核，站上已发布但站点还没放行、拿不到站点种子）、`published_review_rejected`（站点明写审核不通过，`note` 里是站点给的原因）、`gone_from_site`（回访时详情页说没有这条）。都不算失败、不重发、不进失败冷却；由回访收尾（见第 6 节的 `bsend followup`），`bsend status` 的“待跟进”里逐条点名。想人工了结其中一条：删掉该站那条记录即可。旧名 `pending_review / review_rejected` 仍能读。
- 审核被拒的标记认两种写法：详情页标题旁标 `(禁止)` / `（禁止）`，或明写“审核不通过”，一律判审核被拒、落 `published_review_rejected`，不能再记成“已在做种”。例外是刚改完重交、格子里存了 `reviewFixedReason` 的：页面还挂着同一条旧退审文案时先留在 `published_awaiting_review`，等站点换新结论；详见 `ARCHITECTURE.md` 5.8 前的审核回访说明。
- 覆盖记录里的 `url` 必须是目标站自己的详情页链接：写入前程序校验域名，把源站链接写进目标站格子会被拒绝写入并报“链接与站点不符”；草稿阶段存源种链接不受影响。2026-11-26 纠正一条留痕：内容键 `m:5826983b00126e58` 的 agsvpt 格子原来写成 `seeding` + `https://cyanbug.net/details.php?id=5586`（状态错、链接是源站），已改为目标站链接并补标签 52 和 4 张图；2026-11-29 页面已无禁止/审核标记、确认做种，覆盖 `reseeded`。同批内容键 `m:0996dd966965cbb1` 的 tjupt 格子保持 `published_awaiting_review`，`note` 改成“2026-11-26 已补海报+截图和 `[mediainfo]`、重新进待审、还差中文名拆分”。
- `reseed_draft` 在新流程里只是临时的待发标记，不是永久待办。
- 加白名单不会自动生成待发记录。新流程每轮从 qB 的实时缺口生成；`scan` 只刷新内容索引，不改站点处理记录。
- 改完运行 `bsend status`，能正常解析再继续。

### 2.2 容易误读的结果

| 结果 | 实际意思 |
| --- | --- |
| `skipped_duplicate` | 目标站已经有同分片条目，不是站点拒绝上传 |
| `same_hash_skip` | 目标种子和 qB 已有种子完全同 `info hash`，但不满足“只挂目标站 tracker、progress=1 且 tracker `status=2`”（没挂目标站、挂了别站、还没下完或 tracker 没回包）；不改原种子、不 add 第二条。满足条件时记 `seeding`，不记这个 |
| `published_awaiting_review` | 站上已发布，但站点还没审完或还没放行下载；等回访，不算失败。旧名 `pending_review` |
| `published_checking_seed` | 已挂回 qB，正在等校验完成、tracker 回包或同伴表看到自己；和站点审核无关。旧名 `verifying` |
| `other_version` | 站上同内容但分片不同，不是“重复” |
| `existed_pending` | 回包说重复，但回包里没有可核对的详情页/下载链接；回包 id 经常是错的。note 以 `existed_unresolved` 开头时，表示站上已有、下载/挂回 qB 失败 |
| `posted_unresolved` | 本次新发后下载目标种、校验或挂回 qB 失败；待人工补挂，不记失败、不进失败冷却，但真实上传已发生，占发布额度。旧条目的 `existed_unresolved` 不占额度 |
| `posted_verifying` | 上传成功、种子已加入 qB，但校验没跑完，或校验到 100% 但 tracker 还没回包；界面不写“转种完成”，下一轮接着收尾。算一次发布额度，但还不算已做种 |

**发布成功不等于做种成功**：上传成功和审核通过都不等于站点已经看到你在做种。站点会按“候选 24 小时没做种”或“断种过久”自动删种；只有“只挂目标站 tracker + `progress=1` + tracker `status=2` + 站点同伴表能看到自己”才是 `seeded_confirmed`。熊猫 141276、麒麟 479362 都是现场。被断种删掉后不要盲目重发；qB 里的失效残留交给外部清理工具，不手工删。
| `wait_source` | 没有任何可用成员种子，导不出源文件 |
| `manual_check_pending` | 站上命中了，但清单或 hash 对不上，等人核对。旧名 `review_pending` |
| `pending_offers` | 站点要求改走候选入口（`offers.php`）；程序不自动重试，人工或显式 `reseed --candidate --yes` 提交候选（青蛙 2026-12-20 已接），`status` 里单列“待跟进” |
| `candidate_pending` | 已通过受控候选入口提交，站点还在候选区审核；不算正式发布、不占正式发种额度，普通候选不挂 qB（北洋园候选会挂回保持做种），`followup` 继续看候选页，批准后自动挂回 |

`bsend status` 把“等站点侧动作”的记录单列成“待跟进（等站点侧动作，程序不自动重试）”，共六类：待走候选入口（`pending_offers`）、候选待审（`candidate_pending`）、等站点审核（`published_awaiting_review`）、站点审核没过（`published_review_rejected`）、站上已找不到（`gone_from_site`）、站上已发但 qB 未挂回（note 以 `posted_unresolved` 或 `existed_unresolved` 开头）。等候选的条目会点名列出（最多 10 条，附站点当时给的原因），超过 10 条提示去 `bsend audit --days 1` 看明细。候选待审也会点名列出详情页，不会因为不自动重试就从视野里消失。这几类都不能拿普通 `manual_check_pending` 的处置方式去重发。

`bsend status --json` 输出同一份数据的 camelCase JSON（只读，不写索引）：`contents`、`memberTorrents`、`goneContents`、`resolvedSources` 是索引总量；`byStatus` 是覆盖状态分布，键沿用索引里的 snake_case 名称（如 `published_awaiting_review`）；`followUp` 固定含 `pending_offers`、`candidate_pending`、`published_awaiting_review`、`published_review_rejected`、`gone_from_site` 五个数组，`postedUnresolvedItems` 单列“站上已发、qB 未挂回”；`pendingByStatus` 是还会自动处理的待办；`whitelistWithoutDrafts`、`draftCountsBySite`、`enabledDrafts`、`disabledDrafts`、`reseedDraftItems`、`waitSource` 对应单站表和草稿/待找源清单；`sites`、`totals` 直接复用覆盖报告结构。空索引也会输出完整 JSON 对象。

## 3. 覆盖率怎么读

`status` 和 `report` 的主口径已经从“判过多少”改成“qB 里有没有”：

- **已有**：qB 里带该站 tracker 的内容数。
- **缺口**：全库内容总数减去“已有”。
- **覆盖率**：已有除以全库内容总数。

这三个数回答“这个站在全部内容里铺开了多少”，适合跨站比较。

旧的字段还保留在 JSON 里：

- `cells`：该站处理过的内容数；
- `covered`：`seeding / assisted / reseeded` 的数量；
- `coveredRatio`：`covered` 除以 `cells`，只看已处理部分；
- `libraryRatio`：旧口径的全库覆盖。

`coveredRatio` 可能显示 100%，但全库只覆盖 4%，因为没处理过的内容根本没进分母。不要拿它当铺满度。现在 `status` 表已经换成“已有 / 缺口 / 覆盖率”三列，`report` 表同时保留旧列供历史对比。

## 4. 审计与失败冷却

`auto-audit.jsonl` 每行是一条自动发种结果：

```text
at / site / key / result / url? / error? / note? / gates? / manual?
```

`result` 常见值：

`posted / posted_verifying / blocked / failed / review_failed / skipped_duplicate / other_version / existed_pending / posted_unresolved / candidate_pending / pending_offers / pending_review / review_rejected / same_hash_skipped / no_permission / two_fa / challenge_gate / spa_api`

用途：

- **日限额**：按北京时间切日，`posted` 和 `posted_verifying` 都算一次上传；后者只是做种还没确认；
- **失败冷却**：默认关闭（`assist.backoffHours` 不填或填 0）。同一内容 + 同一站点被拦或失败后，下一轮直接重试，由人看审计再决定要不要再跑；只有显式配了小时数（例如 6）才会在窗口内跳过，且拦截和失败共用这一个窗口。`pending_offers` 不进冷却，因为它不是失败；
- **站侧阻塞四类不进冷却、不算失败**：`no_permission`（账号无发布权限）、`two_fa`（站点要求先过二次验证）、`challenge_gate`（被人机验证/区域时段拦截）、`spa_api`（上传界面是纯前端 SPA/JSON 接口，程序拿不到表单）。这四类是站点侧条件，不是我们发错了：审计单列这四个分类，不进失败冷却，覆盖记录落 `skipped` 中性终态、不落 `failed`，程序不自动重发。`bsend audit` 合计里有一行"站侧阻塞"单独列出这四类条数，不混进失败率；
- **聚合查看**：`bsend audit --days N [--site X] [--json]`，主表按六类汇总：
  `posted / blocked / failed / duplicate / other_version / other`，另外报告格式坏掉的行数。待跟进单列，不混进六类：`candidate_pending`、`pending_offers`、`pending_review`、`review_rejected`、`posted_unresolved`。同一站点 + 同一内容键出现过 `candidate_pending` 时，更早的 `posted` / `posted_verifying` / `pending_review` / `posted_unresolved` 行会被压掉，避免把候选继续算成正式发布或待补挂。

`reseed-log.jsonl` 每行记录一次动作：

```text
at / started_at / key / name / source_site / source_url
target_site / result / url / note / cell_status / seeded
```

`seeded=false` 表示当前不能算“已在做种”：可能是站上已发布、但本机没挂上种子；也可能是 `posted_verifying`，种子已经加入 qB，但校验还没跑完，或校验到 100% 而 tracker 还没回包。先看同一条记录的 `cell_status` 和 `result` 区分：`published_checking_seed` / `posted_verifying` 去下一轮复核，其他情况再查目标种下载和添加时的目录布局，不要先怀疑上传。日志写失败只会打印错误，不影响发种结论。**注意 `seeded=true` 只证明“已经挂回 qB”，不证明站点 tracker 已回包**：还要看覆盖格 note 里的 tracker 状态，或直接查 qB `torrents/trackers` 的 `status`。`status=2` 才是站点已看见，`status=1` 只是还没联系上，`status=4` 是 tracker 报错。qB tracker 的 message 里带 `Banned Client` / `Anti-Cheater` / “客户端被禁用/禁止”时，note 会直接写“tracker 拒绝当前客户端（原因），换站点允许的客户端后再试”，这不是网络抖动，也不能写成已做种。

当前口径：手动跑 `bsend reseed --yes` 成功后也会往 `auto-audit.jsonl` 追加一条 `manual=true` 的记录，并计入当天 `posted` 额度；重复、被拦、失败同样落审计，方便和自动队列按同一套日限额/失败冷却口径排查。`manual` 字段就是用来区分人工补发和自动发种的。

### 4.0 qB 重启后的 announce 队列

qB 里有 4 万多条种子时，重启后会把所有种子重新排队 announce。默认 `max_concurrent_http_announces=200`，新挂回的种子可能排在几十分钟之后，`torrents/trackers` 长期显示 `status=1`（未联系）且 `updating=true`，这不是发种代码失败。

- 先看目标种的 `last_activity` 是否还等于 `added_on`；是的话说明一次 announce 都还没发出去。
- 再看 qB 日志和 tracker 域名本身；`status=1` 同时手动请求也 TLS reset/超时的，是网络或站点 tracker 侧问题，不是队列。
- 队列拥塞可以临时把 `max_concurrent_http_announces` 调到 1000，观察目标种是否变成 `status=2`；诊断完恢复 200，别长期高压。本轮还临时设过 `current_interface_address=192.168.10.111` 和 `file_log_enabled=true`，诊断完已分别恢复为空和 `false`，避免绑定错网卡或日志暴涨。
- 2026-11-27 实测：pthome 在 200 并发下等了约 50 分钟仍是 `status=1`，调到 1000 后 90 秒内变成 `status=2`；city13 调到 1000 仍不联系，手动 announce 被 TLS reset，属于站点 tracker 链路阻塞。
- 2026-12-11 复测：qB 5.3.0 的 `setPreferences` 不能发 `Content-Type: application/json`，会直接 400；要发 `application/x-www-form-urlencoded`，字段 `json={"max_concurrent_http_announces":1000}`。40,341 条种子重启后，1000 并发等 90 秒四个抽样种仍是 `status=1, updating=true`，恢复 200 后也没马上变 2；这次是 4 万条同时重排，队列比 11-27 更长，不能按“90 秒必好”判断。qB 完整退出约用了 20 分钟，退出后自动重启，40,341 条全部恢复，四个新种 progress=1，不能用强杀代替正常退出。
- 2026-12-13 复核 LongPT 52054、樱花 126721：两条在 qB 里 progress=100%、`stalledUP`，目标 tracker 都是 `status=1`、message 为空。直接拿 qB 里的 announce URL 分别走 IPv4/IPv6：两条 IPv4 都回 HTTP 200（`complete 0 / incomplete 0`，带 `warning: Port 6881 is blacklisted`），IPv6 都在 20 秒超时。说明 tracker 本身可达，当前是 qB 走了坏 IPv6 或 announce 队列没轮到，不是站点封客户端；不要据此重投，也不要把覆盖状态写成已做种。随后做种核验时 tracker 已回包、站点同伴表看到当前账号在做种，两条都升为 `reseeded`。qB 单次快照可能又回到 `status=1`，不能凭一次快照否定已经确认过的做种。

### 4.0.1 qB 5 万条上限、分页和增量缓存

qB 的 `GET /api/v2/torrents/info` 单页最多返回 50,000 条。2026-11-27 现役已经 42,470 条，接近上限；`all_torrents()` 仍保留 offset 翻页、按 hash 去重，并在超过 50,000 条时打“已分页取回 N 条”。排障时如果看到这个提示，不是错误，说明列表已经翻页。

2026-12-09 起，`scan` / `run` / `autopost` / GUI 扫描默认先走 `dataDir/qb-sync/` 里的增量缓存：第一次冷启动用 `sync/maindata?rid=0` 建基础快照，之后只按 rid 取变更。实机 43,163 条种子实测：冷启动约 13.5 秒（约 98 MB）；有几百条变更时约 0.4–0.9 秒（约 100–200 KB）；完全空跑约 0.12 秒（9 字节，约 110 倍）。`all_torrents()` 保留为兜底：qB 不支持 `sync`、缓存文件损坏、SID 失效或增量缺新种完整字段时，自动退回全量列表。

同一天的后续改动把快照拆成两个文件：`qb-sync-*.torrents.json` 是基础快照（约 17 MB），`qb-sync-*.patches.json` 是自快照以来的增量补丁。日常有变更只写补丁（几十 KB 到几百 KB），补丁累计超过 4 MB 才压实成新基础快照；回包只改了 BoxSend 不关心的字段时，连补丁都不写，只推进游标。基础快照和补丁带同一代次号，代次对不上直接回退全量，不拿残缺缓存算身份。缓存版本升到 2，升级后第一次扫描会全量重建一次。

同一天的 `scan` 还补了空跑短路径：`last_seen` 每天最多刷一次，成员路径/分类/tracker 等元数据没变、也没有新种/消失/归档时，不再整份重写 22 MiB（23.6 MB）的 `coverage.json`，终端会写“索引无变化，跳过重写”。用真实索引跑 `coverage-bench`：43,275 条成员、23.6 MB，加载 85 ms、保存 125 ms、空跑合并 73 ms，`idle_changed=false`；空跑省掉保存的 125 ms 和 22 MiB 写盘。

2026-12-22 起 `ContentIndex::save` 改紧凑 JSON（不再带缩进），字段和格式仍与 `json.loads` 兼容。同一真实索引再跑 `coverage-bench`：`src_bytes=23689140 out_bytes=15447848 contents=4131 members=43288 load_ms=94 save_ms=49 merge_ms=117 idle_changed=false`，文件缩小约 8.24 MB（34.8%），保存写盘量同步下降；`set-cell-status.py`、`migrate-coverage-status-names.py`、`reclassify-old-drafts.py` 这三个整份重写脚本也统一用 `compact_json_text` 输出紧凑格式，`set-cell-note.py` 继续按原文切片只改 note、保留已有排版；`coverage.json` 仍是单文件整份读写，拆分或增量存储未做。

- 缓存目录可整个删除，下一次会重新全量；不要只删一半，也不要手工改 rid。
- `qb-sync-*.state.json` 里有 WebUI 会话 SID，按配置文件的敏感级别对待，不要贴到日志或仓库。
- `qb-sync-*.torrents.json` 和 `qb-sync-*.patches.json` 必须成对保留：只删基础快照、留着补丁，代次对不上会回退全量（不会算错，只是慢一次）。
- 第一次冷启动仍然要拉约 98 MB，这是 qB 自己的全量回包；抱怨“第一次没变快”先确认是不是刚删过缓存或 qB 重启过。
- **qB 重启后先等它加载完种子**：加载期间 `sync/maindata` 会先回一部分，程序现在会在“缓存不少于 500 条、这次少了超过 10%”时直接报错并保留旧缓存，不会拿残缺列表覆盖；确认真删了这么多条时，设 `BOX_SEND_ALLOW_QB_SHRINK=1` 再跑。同理，`doctor` 的“种子 N 条（缓存口径）”在 qB 刚启动时可能还没涨到全量，别拿这一刻的数字判断丢种。
- 不要再用单页 `limit=50000` 判断“qB 里有没有这条种子”，超过上限会漏；单条存在性检查用 `torrents/info?hashes=<hash>`。

### 4.0.2 5.3.0 与 4.6.7 双实例（2026-12-03）

5.3.0 继续承担全部种子，WebUI `127.0.0.1:9091`、BT 监听 `44091`。4.6.7 只放影站 `star-space.net` 那 4 条“5.3.0 被 tracker 判客户端版本不允许、4.6.7 可以”的种子，WebUI `127.0.0.1:9092`、BT 监听 `49823`；两套端口已错开，实测同时监听不冲突。种子数以 qB 当前列表为准。

- 4.6.7 原来的完整 `BT_backup` 没有删，改名为 `...\data\BT_backup.full-20261203-082527`；当前 `BT_backup` 只有 4 个 `.torrent` + 4 个 `.fastresume`。不要再把数万条全量种子复制回 4.6.7，启动会打满磁盘和 CPU。
- 两个版本的配置段不一样：5.3.0 的 WebUI 在 `[WebUI]`（`Enabled` / `Address` / `Port`），4.6.7 在 `[Preferences]` 用 `WebUI\Enabled`、`WebUI\Address`、`WebUI\Port`。改端口前先确认版本，别只改一边。
- 4.6.7 的 `WebUI\Password_PBKDF2` 从 5.3.0 配置复制，两个实例共用同一登录口令；不要因为 WebUI 登录失败就重置其中一个的密码。
- qB 5.3.0 在数万条种子规模下对 116GB 大种子跑 `torrents/recheck` 时崩过一次（`0xc0000005`，2026-12-03 09:46）。重启后 `.fastresume` 仍恢复到 100%；以后不要在这种规模下对大种子反复强制校验，先看 `progress` 和 `.fastresume`。

### 4.0.3 `bsend doctor`：先看日志，再怀疑站点（2026-12-09）

qB 遇到系统唤醒会把“重新向所有 Tracker 广播”写进执行日志。四万多条种子一起排队时，单条种子会长时间停在 `status=1`，和“被封”长得一样。`bsend doctor` 把这份日志和待核验种子一次列出来：

- `bsend doctor`：打印 qB 版本、缓存种子数、日志条数、警告/严重条数、系统唤醒重播次数（最近 60 分钟单列）、最近 5 条告警；再列 `published_checking_seed` / `candidate_pending`，以及已挂回 qB（有 `verify_hash`）的 `published_awaiting_review` 格子。待核验总数单独报，终端最多列 10 条；排序按“刚发布等 tracker > 候选待审 > 已发布待审”，同一优先级里刚出结论的排前面，再按最久没核验的排。没挂回的待审种不查，避免拿同内容的别的种冒充目标种；这类格子另外报“等审核或候选、种子还没挂回 qB”，不要把它们当成已核验。下载器里处于错误态的种子（`torrents/info?filter=errored`，最常见是文件被移走后 `missingFiles`）也会单独列一行：终端列前 5 条的名称、状态和保存路径，`--json` 给全量 `torrentErrorItems`（`hash`、`name`、`state`、`savePath`）；这个查询失败只记 `torrentErrorsError`，不挡整份体检。这类内容已经不可能做种，盘符没挂上要先接盘，目录真被删了只能重下或删种。
- `bsend doctor --json`：同样内容的 camelCase JSON，含 `pendingTotal`、`reviewWaiting`（所有等审核/候选格子）、`reviewWithoutSeed`（其中还没挂回 qB 的格子）、`reviewNeedsHuman`（审核没过或站上已找不到、要人处理的格子）和最多 10 条 `pendingChecks`，给脚本或 GUI 吃。`pendingTotal` 按 hash 去重，只算能查 tracker 的格子，不能拿它当全部待办数。两个“不在待核验队列”的计数另有 `reviewWithoutSeedItems` 和 `reviewNeedsHumanItems`，每条带 `name`、`site`、`status`、`url`；没有详情页链接时 `url` 是 `null`。终端在这两个计数下面逐条打印同样的内容，不必再翻覆盖记录。等审核的格子会随 `lastReviewCheck` 轮转，`doctor` 另给 `reviewWaitingItems`：按上次回访时间从旧到新取前 10 条，带 `name`、`site`、`status`、`url` 和 `lastReviewCheck`（从未回访时为 `null`），终端写成“上次回访 N 小时前”/“还没回访”，照着这份清单跑下一批回访就不会反复只看队首。这里的“上次回访”和 `followup` 选条共用 `SiteCoverage::review_check_time()`：审核相关状态在旧记录缺 `lastReviewCheck` 时退回 `lastSeedCheck`（早期两字段同值），两边排出来的下一批不会分叉。种子数读不到时（qB 还在加载、缓存缩水被拦）体检不再整条命令失败：`torrentCount` 给 `null`、原因写在 `torrentCountError`，终端显示“种子数没查到：…”，日志和报错种子等其余检查照常输出。后台回访另有一行结论：从新到旧读 `dataDir\logs` 里的 `followup-*.log`，取最近一次带实际额度的回访（`limit=0 seeding-limit=0` 的手工空跑跳过），终端写“后台回访：上次 N 小时前结束 exit=…”，`exit≠0` 或超过 12 小时没跑会直接提示；如果只有空跑记录，会明确写“最近一次是手工空跑，不能代表计划任务跑过”。JSON 对应 `followupLastExit`、`followupLastRun`（unix 秒）、`followupLog`、`followupEmptyRun`、`followupAdvice`（正常时为 `null`）。计划任务本身单独查：`doctor` 调 `Get-ScheduledTaskInfo` 读 `BoxSend Followup` 的上次运行时间、上次结果和下次运行时间，终端写“计划任务：上次 N 小时前（结果 X），下次 N 小时后”；任务从未运行写“从未运行”，没有下一次运行时间写“没有下一次”，不按 1970 年算成“两万天前”。计划任务正在运行时 Windows 返回结果 267009（0x41301），体检写“正在运行”，不按失败报。结果不是 0、从未运行、没有下一次运行时间或超过 12 小时没跑都会单独提示，日志正常也不会盖住任务本身的失败。JSON 对应 `scheduledLastRun`、`scheduledLastResult`、`scheduledNextRun`、`scheduledAdvice`；读不到任务状态时这几个字段是 `null`，终端写“读不到状态”，不影响体检其余部分。覆盖记录的自动备份只增不减，体检顺手按清理脚本同一口径统计时间戳自动命名的备份（`coverage.json.bak-YYYYmmdd-HHMMSS[-序号]`，手工命名的不计入）份数和体积：JSON 是 `coverageBackupCount`、`coverageBackupBytes`、`coverageBackupAdvice`；超过 30 份或 512 MB 时 `coverageBackupAdvice` 给清理提示（先跑 `scripts\prune-coverage-backups.py --keep 20 --older-than 7` 演练，再加 `--apply`），终端在计划任务段后多打一行，没到门槛时该行不出现、`advice` 为 `null`。
- 2026-12-13 现场：覆盖记录里有 109 个等审核/候选格子；最初 52 个还没挂回 qB，`pendingTotal` 是 59 个能查 tracker 的唯一 hash。第 98 轮用 `bsend pull` 补挂 49 个后，未挂回降到 3 个（qingwa 2、haoxue 1），`pendingTotal` 升到 106 个唯一 hash：数字变大是能查 tracker 的格子变多，不是新增积压。审核没过和站上已找不到另算 `reviewNeedsHuman`（当前 7 个），不混进等审核的数字。
- 2026-12-13 收件箱复核：`bsend inbox --limit 15 --concurrency 4` 扫 48 站，45 站正常，haoxue 跳登录页，hdbao/oshen 回 HTTP 500；332 条消息里 25 条审核拒绝都是已读旧消息，没有对应仍在等审的格子。未读里发现财神《知否知否应是绿肥红瘦》[260049](https://cspt.top/details.php?id=260049) 已被系统按“超过七天未做种”删除，详情页回“没有该ID的种子”，已用 `scripts/set-cell-status.py` 记 `gone_from_site`。
- 判读顺序：窗口内有多次唤醒重播 → 先等队列消化，不要反复重启 qB（每次重启又重播一轮）；没有唤醒重播、单条 tracker 仍 `status=1`，再按 4.0 查并发、网络和站点 tracker。
- 2026-12-09 实机：43,294 条种子、日志 20,000 条（警告 6、唤醒重播 15 次，最近 60 分钟 0 次）。早上 `status=1` 的时间段与唤醒重播吻合；`doctor` 不写覆盖记录，也不改任何 qB 参数。

### 4.1 上传回包怎么分六类

原先所有失败都笼统显示“上传失败”。现在按回包特征分六类报：

1. **请求层超时/断连** → “上传请求没通”；**不原样重投**（2026-11-28 起）。第一次 POST 可能已被站点收下，重投会回 `existed=1`，把新发误判成旧种；改为交回“未确认”，按名称+总大小站内核对，找到就挂回，找不到才落 `posted_unresolved`。hdfans 288175/288180 就是旧版重投造成的误判现场。
2. **后端空回包**（正文 0 字节，或只剩 HTML 标签没有可见文本）→ 明确写“HTTP 200 空回包，通常是站点后端处理超时或崩溃，本次未确认发布”。
3. **缺必填项拒绝**（正文出现“有项目没有填写 / 请填写必填”一类）→ “站点提示缺少必填项”并带片段。
4. **种子过大**（`torrent_too_large` / `add_offer=1`）→ 落“待走候选入口”（`pending_offers`），不自动重试。
5. **其他站点拒绝** → 取错误框原文，兜底改成“站点拒绝（回包未展开具体原因）”，不再假装是“上传失败”。
6. **登录失效、回到上传表单**：各自保留原来的判定；**HTTP 200 但页面认不出来**先不判失败，走下面的“未确认发布”核对。

**HTTP 200 未识别 / POST 网络中断先核对（2026-11-27 起，2026-11-28 扩到网络中断）**：回包是 `HTTP 200 未识别的返回`（含“回包已存 …”变体），或 POST 时连接中断、2xx 正文读到一半断连，都按发布名 + 本地总大小做站内检索；找到就把站点种子下回来、核对 pieces 并挂进 qB，找不到落 `posted_unresolved` 待人工，不记 `failed`、不进失败冷却。403/404/5xx 即使正文截断也按明确失败，空回包和明确的站点拒绝同样不伪装成未确认。一次任务最多一次 multipart POST：302/303 只转 GET，307/308 不跟随，缺必填项也不重投。

**重复回包不按失败报**（2026-11-27 起）：最终跳转带 `existed=1`、错误框里有明确重复措辞，或重填页/超过 8KB 的长页面里出现“该种子已存在！”/“该种子已经存在！”/“已存在！”精确提示时，走重复分支，不落 `failed`；上传页帮助文案里的泛化“提示种子已存在”不算，避免误判。

**回包快照要先开开关**：跑批前设环境变量 `BSEND_DUMP_UPLOAD=1` 才会把上传回包快照存到数据目录的 `upload-debug/`；不设就没有这份带请求头和字段名的快照。2026-11-26 北洋园两条非空正文的“上传失败！”就是没留快照，离线只能记原因待查。

**没解析出具体拒因时自动留一份临时回包（2026-11-27 新增能力，已落地并有单测；当天 iloli 真实拒绝回包已留档实测，现场文件名 `iloli-upload-1795736380253.html`，已随临时证据清理）**：站点没给明确原因的通用拒绝（“站点拒绝（回包未展开具体原因）”或“HTTP … 未识别的返回”）会把回包正文原样写到系统临时目录 `bsend-upload-<站点id>-<时间戳>.html`，错误信息里附上绝对路径和剥掉标签后的可见文字；HTTP 200 未识别回包在转成“未确认发布”前也先留一份。已经能解析出具体原因的失败（缺必填项、重复、种子过大、会话失效等）不写临时文件、文案不变。临时目录这份不需要开环境变量；写盘失败静默忽略，不影响原错误上报。

## 5. 只读巡检脚本

### 5.1 `scripts/seeding-audit.ps1`

不改配置、不写覆盖记录、不发站点请求；读 `coverage.json`、`reseed-log.jsonl`，并向 qB 读一次种子列表。列三类问题：

1. 卡住的处理记录：`failed / published_checking_seed / reseed_draft / manual_check_pending / other_version / same_hash_skip / wait_source`；
2. 最近 N 天 `seeded=false` 的转种记录；
3. qB 里带 `Boxsend` 标签、但进度不到 100% 的种子。

```powershell
pwsh scripts/seeding-audit.ps1
pwsh scripts/seeding-audit.ps1 -Days 14 -Limit 100 -OutFile audit.md
pwsh scripts/seeding-audit.ps1 -Json -OutFile audit.json
```

参数：

- `-ConfigPath`：配置文件，默认按标准位置找；
- `-Days`：回看天数，1–90，默认 7；
- `-Limit`：每类最多列多少条，默认 50；
- `-Json`：输出 JSON；
- `-OutFile`：写到文件。

退出码：`0` 正常（有问题也是 0，看报告内容）、`1` 脚本自身异常、`2` 参数错误。脚本只调 qB 的登录和种子列表接口，输出前会把 URL 里的 `passkey`、`torrent_pass`、`authkey`、`token` 替换成 `***`。

### 5.2 `scripts/healthcheck.ps1`

六项只读检查：

1. 配置能不能解析；
2. 覆盖记录能不能解析，有没有 `.corrupt` 残留；
3. qB 能不能连上；
4. 有没有没下完的种子；
5. 最近审计的失败率；
6. 有多少条还在失败冷却期（`assist.backoffHours` 为 0 时这一项恒为 0）。

```powershell
.\scripts\healthcheck.ps1 -Config "$env:LOCALAPPDATA\BoxSend\boxsend.json"
```

退出码：`0` 全正常、`1` 有警告、`2` 配置或覆盖记录坏了。

### 5.3 各工具分工

- `bsend sites` / `scripts/site-matrix.ps1`：看站点档案和表单情况；只有新站第一次接入才跑表单检查。
- `bsend report`：看整体覆盖率。
- `bsend autopost`：找缺口、生成待发、审阅、发布、挂回。
- `bsend preflight --draft N [--site <id>] [--only <文字>] [--json]`：真发前只读检查。复用审阅字段和官方预审，再补目标站判重、同片其他版本提示与 G1–G5 门禁，输出阻断、警告、图片数、判重结果和五项人工核对；不写覆盖记录、不上传、不自动挂回。判重除 IMDb/发布名外，还会按简介里的译名补查：大小只接受 0.01 个显示单位以内，且要制作组、视频、音频等特征一致才按判重命中阻断；制作组/编码不同或信息不足的列成“同片其他版本”只提示。站内判重没命中时，还会读本地内容索引，同站已有旧记录就把状态、内容键和详情页链接写进 `localExisting` 并阻断，不用等真发才被拦。`--json` 给脚本，字段值按字段名脱敏；判重没查完会写 `checked=false` 和原因，其他版本没查完写 `otherVersionsChecked=false` 和原因。
- `bsend reseed --draft N --auto-images`：审阅一条草稿时先跑自动截图（审阅专用开关；真实发种按最终图片缺口自动补，源图够用不抽图）；会真实上传 Pixhost 并写截图清单，但不 POST 种子。
- `bsend reseed --site <id> --only <文字>` / `bsend preflight --site <id> --only <文字>`：手动点名某个目标站时，即使它不在 `assist.autoReseedSites` 里也能选到草稿；`--only` 按名称找某一条时不先套每站每日额度，避免额度外的草稿在列表里看不见、按名字也选不到。列表预览仍按每站额度显示，真发仍要过发布前检查和人工核对。
- `seeding-audit.ps1`：看哪里卡住了。
- `scripts/live-smoke.ps1`：跑一遍真站只读巡检，核对已发种子的详情页、上传量和 tracker 回包。
- `scripts/seed-images.py`：源站简介没有图时，按内容键从本地视频抽帧（默认 3 张，可多条视频各取一帧），也可用 `--douban <条目id>` 自动取海报（先试豆影，再退回豆瓣移动接口）或传 `--poster-url`；上传 pixhost 后写 `screenshot-overrides.json`，写入用同目录临时文件 + 原子替换，不会留下半截 JSON。`--fallback-uploader gifyu` 会在 pixhost 失败时改用 gifyu；gifyu 直连会被 Cloudflare 挡，走 `--proxy` 或 `BOX_SEND_IMAGE_PROXY` 配代理后实测能上传。上传结果按「图床 + 文件内容指纹」缓存在同目录 `screenshot-uploads.json`，每传一张立即落盘；缓存带上传时间，默认保留 30 天，`--upload-cache-days` 可改，`0` 表示不按时间清理，旧纯 URL 缓存读时自动迁移；查缓存、上传、写缓存用同目录 `.lock` 串行，两个进程不会在同一个未命中窗口重复上传。中途失败重跑会沿用已上传的图，不重复上传，`--refresh-uploads` 可强制重传。`--auto` 把清单标成自动生成，发种审阅发现最终图片仍不足时会重抽覆盖；手工挑图不要加。`--dry-run` 只抽帧不上传，`--sheet <html>` 另写一张本地素材预览页。默认按 `--max-width 3840` 只缩不放，4K 保留 3840、1080p 不放大；`--max-width 0` 保留原分辨率。默认 JPG；Pixhost/imgbox 单图按 10,000,000 字节、gifyu 按 100,000,000 字节在上传前检查；手工运行超限直接报错，`--shrink-oversize` 才会转 JPG 再按 3840→640 逐级降宽；`--auto` 自动开启这套降级，仍超限才报错。`--dry-run` 会把超限项列进 `oversize`。`--replace --keep-poster` 只换截图段、保留简介第一张源图；正常发布时 `assist.autoScreenshots` 会按内容键自动做这一步，人工审阅不触发。默认会先抽 2–3 倍候选帧，按亮度、对比度、锐度和色彩打分，避开黑场和纯色，再按时间间隔取；剧集包优先 S01E01 这类正片，不拿最大文件赌花絮。`--format png|jpg` 输出真实格式，不是改后缀；HDR/杜比视界默认用 libplacebo 映射到 SDR，失败回退 zscale，再不行回退普通缩放；`--burn-subtitles` 会挑一条中文文本字幕烧进截图，PGS/VobSub 等图形字幕不做。不传 `--video` 时会从 qB 找成员种子的落地路径，蓝光原盘的 `.m2ts`/`.mts` 也算视频；一个内容有多条成员种子时会逐条试。同一部剧有多个内容键（如 HDTV 和 WEB-DL）时，用 `--also-content <内容键>` 逐个带齐，或 `--for-name <名称片段>` 在覆盖记录里找齐同名内容键；不要只补一个键。
- `scripts/bdinfo.py`：本地蓝光 BDInfo 工具，输入含 `BDMV` 的目录或 `.iso`，调用外部 `BDInfo.exe` 扫全盘，自动取时长最长的播放列表报告；`--playlist 00800.MPLS` 只扫指定播放列表，`--out` 写报告，`--json` 给摘要，`--dry-run` 只打印命令。BDInfo 可执行文件用 `--bdinfo` 或 `BDINFO` 环境变量指定；BDInfoCLI 是 LGPL-2.1，只调外部 exe，不打包进仓库。
- `scripts/preflight-pressure.py`：批量发种前只读检查可用内存和 qB 登录/读种子的耗时，按 `--base-concurrency` 给出建议的 `scanConcurrency`；内存低于阈值或 qB 响应超过阈值就建议减半，不改 qB 全局参数、不改配置。`--json` 给脚本消费，`--skip-qb` 只查内存。
- `scripts/imgbox-upload.py`：把本地海报/截图传到 imgbox，输出原图直链；匿名、无需 API key、单图 10MB。当前常规图床是 pixhost，imgbox 只作历史兼容，UBits 会把 imgbox 当死图。
- `scripts/edit-seed.py`：只改已发布种子的标题/简介；默认演练，`--apply` 才提交，其余表单原样回填。`--processing` 改文件容器（MP4/MKV）下拉，`--team` 改制作组下拉，`--append-image <url>` 在简介末尾追加一张图（已有同链接就跳过）。北洋园用 `--tjupt-finalize --mediainfo-file <文件>`：清旧 MediaInfo 块、把新块放到首图前、副标题去掉主标题片名；脚本会先拉 `showcategorydetail.php?torid=<id>` 回填动态 `cname`/`ename`/`district`，漏了 `takeedit` 会报“有项目没有填写”。站点直连不通时加 `--proxy http://127.0.0.1:7890`；LongPT 51416 补高分标签就是用这个入口提交的。
- `scripts/clean-live-descr.py`：清理已发布种子的简介残留；默认只读演练，打印将删的源站 `[quote]`、图片外 `[url]` 包裹和简介里的技术参数块，逐图报 HTTP 状态，输出到 `%LOCALAPPDATA%\BoxSend\evidence\clean-descr-<站点>-<id>.txt`；`--apply` 才交给 `edit-seed.py` 提交。技术参数独立栏不动。
- `scripts/reclassify-old-drafts.py`：把 note 命中“旧草稿 / 批量测试清理”的 `failed` 格子改成 `skipped`，一次备份。只用于早先演练草稿，不碰真实站点拒绝。
- `scripts/replay-reseed.py`：按草稿号跑一次 `bsend reseed --draft <N>`（不提交），用 `--expect` 断言必须出现的字段/图片数，用 `--reject` 断言旧问题不能回来；修完问题先跑这个，再谈上线。
- `scripts/fetch-descr.py`：读已发布种子的编辑页，把简介字段原样落到 `%TEMP%\bsend-review\`，给换图/改简介做准备；只读，不提交。
- `scripts/swap-descr-images.py`：按出现顺序把简介里的图片链接 1:1 换成新直链；BBCode 与 HTML 都支持，张数对不上直接报错不写文件。
- `scripts/set-cell-status.py`：按内容键 + 站点改覆盖记录里那一格的状态、链接、hash 和说明；真实写入先拿 `bsend-state.lock`、再读文件、备份和写回，避免和回访/发种并发覆盖；写回先写同目录临时文件再替换原文件，备份名同秒重复时自动追加序号。`--dry-run` 只预览，不拿锁、不备份、不写回，另一个长任务占锁时也能直接跑。
- `scripts/set-cell-note.py`：按内容键 + 站点改覆盖记录里那一格的说明（区间替换、保持原换行），同样先拿同一把锁，改完用同目录临时文件原子替换并自动备份；备份名同秒重复时自动追加序号。
- `scripts/coverage_lock.py`：上面两个改格子脚本共用的跨进程锁，锁文件和 bsend/GUI 同名同目录；持锁期间每 60 秒刷新锁文件时间，长任务不会因为超过 2 小时被当成崩溃残留；刷新前会复核 token，锁被接管后旧进程不再续命。行为测试在 `scripts/tests/test_coverage_lock.py`，跑 `python -m unittest discover -s scripts/tests -p "test_*.py" -v`。
- `scripts/prune-coverage-backups.py`：清理 `coverage.json.bak-*` 旧备份；默认演练不删，`--apply` 才删。只让时间戳自动命名的备份参与清理（`coverage.json.bak-YYYYmmdd-HHMMSS[-n]`），手工命名的（如 `coverage.json.bak-20261223-before-...`）默认保护，加 `--include-named` 才一并处理；`--keep N` 无条件保留最新 N 份（默认 20），`--older-than D` 要求其余备份也超过 D 天没改过才删；目录里没有 `coverage.json` 时拒绝执行，避免指错目录误删；只删普通文件，不碰 `coverage.json` 本身。2026-12-23 演练本机数据目录：152 份备份共 3.2 GB（自动命名 131、手工命名 21），`--keep 20 --older-than 7` 预计删除 111 份、释放 2.4 GB（未加 `--apply` 实删）。
- `healthcheck.ps1`：看运行健不健康。
- `scripts/requirements.txt`：维护脚本的第三方依赖清单。主发种链路是 Rust；Python 工具只依赖 `requests`，本机手工跑脚本前先执行 `python -m pip install -r scripts/requirements.txt`。CI 也用同一份清单装环境，避免“CI 能过、本机缺包”。

### 5.4 修复回放（2026-11-26 起）

发现站点字段、图片、标题或挂回问题时，先改代码或仓库脚本。人工只做只读检查，以及已经发到站上的种子紧急纠错；常规修复不靠手点表单。

改完后用同一个草稿做回放，不提交：

```powershell
python scripts\replay-reseed.py --draft 56 `
  --expect 'source_sel[4] = 10' `
  --expect 'processing_sel[4] = 11' `
  --expect 'team_sel[4] = 5' `
  --expect '注入本机视频截图 3 张' `
  --reject 'source_sel[4] = 0'

python scripts\replay-reseed.py --draft 85 --expect '注入本机视频截图 3 张' --expect '11→4' --reject '11→1'
```

回放只看“预检通过”不够，要看到会提交的具体字段、图片张数和标题。涉及已发种子时，再跑 `edit-seed.py` 的默认演练（不带 `--apply`），核对打印出的改动；确认后才加 `--apply`，提交后重新抓编辑页复核字段和图片数。

修复要留两层证据：纯逻辑补单测（例如 lajidui 的 `lajidui_quality_fields_fill_region_container_and_team`、`lajidui_unknown_team_uses_other_and_mkv`），全链路用上面的草稿回放。下一轮遇到相同现场，先跑回放，不靠记忆判断。

### 5.5 `scripts/live-smoke.ps1`：真站只读巡检

把 `bsend status`、`bsend report`、`bsend followup --dry-run` 和 qB 的 `torrents/info`、`torrents/trackers` 串成一次巡检。不发布、不挂种、不改 `coverage.json`；`followup` 一定带 `--dry-run`。

```powershell
pwsh scripts/live-smoke.ps1
pwsh scripts/live-smoke.ps1 -Sites city13,hdvideo -FollowupLimit 2
pwsh scripts/live-smoke.ps1 -SkipFollowup
```

默认核对三条真实种子：

- city13 [88467](https://13city.org/details.php?id=88467)：覆盖状态、上传量、同伴数、tracker 状态。
- hdvideo [79168](https://hdvideo.top/details.php?id=79168)：同上；`tracker` 可能同时出现 `2/4`，表示主 announce 与备用 tracker 不一致。
- pthome [285040](https://www.pthome.net/details.php?id=285040)：同上。

输出目录默认 `%LOCALAPPDATA%\BoxSend\evidence\live-smoke-<时间戳>/`，含 `status.txt`、`report.txt`、`followup.json`、`summary.json`、`summary.md`。`summary.md` 的每条种子都带详情页链接、qB hash、上传量、同伴和 tracker 状态；`followup` 的日志和 JSON 在同一文件，脚本只截取 JSON 对象解析。

退出码：`0` 全部命令成功且 followup 没有打不开的详情页；`2` 有命令失败、站点不可达或 followup 报错。站点打不开只记失败，不改覆盖格。

### 5.6 真发前人工核对：站规 + 门禁 + AI 判断（2026-11-28 起）

`dry-run` 或审阅里出现“预检通过”只说明程序没拦，不等于可以提交。每次真发前按下面三层顺序看，任何一层有异常都停下来修，不靠“先发出去再说”。

先跑只读的 `bsend preflight --draft N [--site <id>] [--json]`：它把审阅字段、目标站判重（先 IMDb，再片名 + 大小）、G1–G5 门禁和五项人工核对一次列出来。`ready=true` 只代表自动检查没有阻断项，仍然要按下面三层看；判重 `checked=false` 或 `error` 有值表示没查完，不能当成站内没有。判重没命中时，还会按发布名和简介里的译名（最多 2 个）各查一次：大小只接受 0.01 个显示单位以内（如 0.01 GB，不按百分比）；还要比对制作组、分辨率、片源、视频编码、音频编码、声道、字幕。制作组、视频、音频都已知且一致，其他已知项也不冲突，才按判重命中阻断并写“判重方式：译名”；制作组不同、编码不同或信息不足的列成“同片其他版本”（最多 5 条，只提示、不阻断，发布不看画质，但要人工确认是不是有意发另一个版本）。没本地总大小或结果行没解析出大小就不列；这一查没做完会写 `otherVersionsChecked=false` 和原因，只进警告。preflight 不写覆盖记录、不上传、不自动挂回；带 `--auto-images` 时只按审阅的截图流程写截图清单。

**第一层：站点规则和账号状态**

- 当前账号等级能不能发；发布窗口已由门禁自动看（gtk、LongPT、樱花按北京时间周六 12:00–周日 23:59，窗口外 `G1 发布窗口` 直接阻断，不需要再人工算日期）。LongPT 带有效登录态时 `upload.php` 有 `takeupload.php` 真表单，2026-11-29 已真发 [51416](https://longpt.org/details.php?id=51416)，不再按 `no-form` 中止；LongPT 还要看标签：60fps 勾「高帧」、HDR 勾「HDR」、豆瓣 8 分以上勾「高分」；51416 漏「高分」被退审，补标签后站点自动重审，08:15 页面已无审核标记、同伴表看到做种、覆盖 `reseeded`。
- LongPT、城市 13 的标题按站点习惯把地区放在片源前（`Coraline 2009 1080p USA Blu-ray …`），程序用 `region_before_source` 只对 `longpt` 和 `city13` 生效；别直接把通用顺序套上去。城市 13 的 `team_sel[4]` 留空或 0 时会回填 `Other`，不能留“请选择一项”。
- 目标站要哪些字段和图片：海报/截图是独立字段还是简介图，最低几张，是否必须 MediaInfo、IMDb/豆瓣/TMDB 链接、中字/Remux/方舟等标签。
- 站内先搜同片、同剧、同版本：`existed=1` 是“站上已有同 `info hash`”，不是“这次新发”；同名不同总大小、不同集数、不同编码/音频版本要按“其他版本可发”判断，不能只凭标题像就跳过。
- 站内搜不到时，再看本地索引有没有“同名 + 目标站已做种/已发布”的旧内容键：有就跳过上传，写 `manual_check_pending`，note 带旧内容键和旧详情页。pthome《伪装者》就是站上早有一条 `seeding` 的 `m:6670…`，草稿却用 `h:0ff0…`，只看站内搜索会漏，真发只能回 “该种子已存在”。
- 站点搜索可能不完整：sbpt 搜 `Ghajini` 没结果，但 21785 确实存在；搜不到不能当成没有。

**第二层：程序门禁和实际提交字段**

- 看审阅打印的每一个字段，不只看“预检通过”：标题技术参数顺序、分类、媒介、编码、分辨率、音频、制作组、标签值、简介首图/图片数、MediaInfo 是否在独立字段。
- 站规门禁：`titleNoCjk`、`descrOrder`、`requireLinks`、`requireMediainfo`、必填标签；财神另有 MediaInfo 独立栏、简介不含 MediaInfo、图片不包 `[url]` 三条；图片硬规则是逐图探测后剪死图，藏宝阁/优堡/太乙/麒麟至少 3 张、熊猫 4 张、财神 4 张（1 海报 + 3 截图）、ptlgs 4 张（1 海报 + 3 截图）、tjupt 至少 1 张。
- 源站残留：HTML 简介先转 BBCode 再洗 `[quote]` 里的源站广告；死图逐张剪掉；目标站自己的 `[quote]` 要保留。
- 标题角标：站点会在标题前加 `[2X 50%] 剩餘時間：…` 这类繁体促销角标，判重前要裁掉；裁不干净会把同一条误判成“标题不符”。

**第三层：AI 判断，补门禁覆盖不到的上下文**

- 这条是不是真缺口：站内已有的是同文件、同内容其他版本，还是只是标题相似；qB 里有没有目标站 tracker，不能只看日志。
- 站点表单的“请选择一项”是不是还没选：hdfans 的 `medium_sel` 没有 `Encode`/`BluRay`，x264 的 1080p 重编码应落「1080P/i压制」；程序曾留 `0` 但预检仍显示通过，真发会被站点打回。2026-11-28 已加 `pick_encode_option` 按分辨率选「1080P/i压制 / 720P压制」并补单测。
- 图片探测是否稳定：同一条审阅可能出现 7→6、7→3、甚至 0 张；0 张时门禁必须拦住（sbpt《Groundhog Day》2026-11-28 就是被 0 张图拦下），不能重试到“碰巧过”就发。
- 站点改写标题或 hash 时，只认 pieces 指纹和文件清单；标题不完全一致、hash 不同都可以挂回，pieces 或文件清单对不上就拒绝。

三层都过才加 `--yes` / 点“确认转种”。真发后记录详情页、站点 hash、构造 hash、qB 校验/tracker 状态；上传成功只算 `posted`，校验/tracker 没确认只能算 `posted_verifying`，要审的站落 `published_awaiting_review`，回包认不出且站内定位不到落 `posted_unresolved`。发现字段、图片、标题或挂回问题，先改代码或仓库脚本并补回归测试，再按 5.4 回放，不手点站点表单当常规修复。

## 6. 常用命令

```powershell
Set-Location rust
cargo test -p bsend
cargo test -p bsend --lib reseed::tests::exist_marker
cargo build --release -p bsend-cli

.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" status
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" doctor
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" doctor --json
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" report --json out.json
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" stats
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" stats --json
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" audit --days 7
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" autopost --dry-run --limit 5
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" autopost --loop-mode --interval-secs 1800
```

`bsend stats` 只读数据目录里的 `auto-audit.jsonl` 和 `reseed-log.jsonl`，不连站点、不改覆盖记录。口径是“按站点 + 内容键去重”：只算 `posted` / `posted_verifying` / `pending_review` / `posted_unresolved`；`existed_pending`（站上本来就有）、`skipped_duplicate`、`same_hash_skipped`、`other_version`、`blocked`、`failed`、`review_rejected` 都不算新发种，URL 带 `existed=1` 的历史记录也不算。同一站点 + 内容键只要出现过 `candidate_pending`，整条按候选算，不占正式发种数；这样修复前被误记成 `posted_unresolved` 的候选会被后补的纠正行压掉。最后时间取该站成功记录里最大的 `at`，按北京时间显示；最后一条种是该条记录的详情页。GUI 的「发种统计」Tab 用同一份数据，不改统计口径。

收件箱巡检用 `bsend inbox`：

```powershell
# 默认扫发种统计里有记录的站，每站最多 20 条
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" inbox

# 只看指定站，每站最多 5 条；--concurrency 控制同时打开几个站（1–12）
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" inbox --sites kufei,ptba,hdvideo --limit 5 --concurrency 4

# 脚本用：完整 JSON（camelCase）
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" inbox --json

# 顺带打开最多 5 条“审核不通过/删种/警告/下载受限”消息读正文（未读优先）
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" inbox --bodies 5

# 只看未读：先筛掉已读再决定读哪几条正文
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" inbox --unread --bodies 3
```

默认只 GET 各站 `messages.php` 列表页：不点开消息正文、不发站内信、不回信、不改 `coverage.json`。加 `--bodies N` 才会每站再 GET 最多 N 条需要看原因的消息详情页，正文抽成一行纯文本、截到 400 字，JSON 里放在 `body` 字段；审核通过和系统通知不读。加 `--unread` 时先只留未读消息再列、再读正文，终端会写“已忽略 N 条已读”，JSON 也只含未读；它同样不点“标记已读”、不回信。列表解析同时支持表格行和观众站那种 `div.pm-item-row` 布局（发件人、时间、未读状态从对应 class 读）。默认站点来自 `bsend stats` 的同一份日志（当前 48 个有发种记录的站），手动发过但日志里没有的站用 `--sites` 补。列表里的时间只认日期样式（`YYYY-MM-DD` / `YYYY/MM/DD`），发件人等级写在 `span[title]` 里时不会再串到时间列；“审核通过 / 审核不通过 / 删种断种 / 下载受限 / 警告违规”只是按标题和行文字做的粗分类，**历史消息也会被列出来，不能当成当前覆盖状态**；真要改覆盖记录仍以详情页审核标记为准（`bsend followup`）。打不开的站会把错误原文留在报告里，不能当成“没有消息”；已知 hdbao 的 `messages.php` 仍回 HTTP 500。

自动发种每轮开头也会自动跑一次只读扫描：扫本轮自动发种白名单里的站，`--sites` 会再收窄范围；结果写进发种日志；打不开或没有 Cookie 只记日志，不阻断发种。要看全量站清单或结构化 JSON，仍用上面的 `bsend inbox`。

GUI 的 exe 用 `cargo build --profile gui-release -p bsend-gui` 出，路径是 `rust/target/gui-release/bsend-gui.exe`。这个 profile 打开 debug-assertions，走 GPUI 的运行时着色器编译，不依赖 Windows SDK 的 `fxc.exe`；普通 `cargo build --release -p bsend-gui` 仍需要 `fxc.exe`，本机没装 Windows SDK 时不要用那个 profile。GUI 工具栏第 2 个 Tab「发种统计」和 `bsend stats` 用同一份本地日志、同一口径；表格和 `bsend stats` 文本输出应当一致。

### 6.1 Rust 发布门禁

推 `v*` tag 时，`.github/workflows/rust-release.yml` 在 Windows 上依次执行全 workspace 格式检查、Clippy、测试，再构建 CLI 与 `gui-release` GUI，生成 SHA256 清单并挂到 Release；手动触发只构建和留 artifact，不发布。非 `v*` tag 的 `release.yml` 是 Swift/.NET 遗留包链路，和 Rust 发布互不重复。本机没有 Swift 与 .NET SDK，遗留 ABI 只能静态核对，不能在 Windows 上实跑。

`--dry-run` 是试运行：会连站点做审阅和发布检查，但不上传、不写覆盖记录。

会写 `coverage.json` 的命令（`scan`、`run`、`prime`、`reseed --yes`、`pull`、`followup`、`autopost`）共用数据目录下的 `bsend-state.lock`。所有流程都是先拿锁、再读覆盖记录；同一时刻只允许一个进程写，第二个进程会直接报“已有长任务在跑”，不会拿启动时的旧快照把前一个进程写下的结论覆盖掉。GUI 的扫描、跑一轮、转种也走同一把锁；`scripts/set-cell-status.py`、`scripts/set-cell-note.py` 这两个手工改格子的脚本真实写入时也会先拿同一把锁；`set-cell-status.py --dry-run` 只预览，不拿锁。bsend 和 GUI 持锁期间锁文件每分钟刷新一次，超过 2 小时没有刷新才视为进程已崩溃、自动接管；锁文件里写 `pid` 和一次性 `token`，释放时只删自己 token 的那把，旧进程不会误删接管者的新锁；接管陈旧锁时先抢同目录下的 `.takeover` 边车锁，拿到后再确认主锁仍然陈旧，才把旧文件原子改名并重试创建；两个进程同时看到同一把陈旧锁也只有一个能接管，不会把对方刚建的新锁抢走。边车锁随接管结束删除；边车存在时失败关闭，即使超过 60 秒也不自动删除，避免两个进程同时清理后都进入临界区。确认没有 bsend/GUI/脚本进程后才可人工删除边车。手工脚本拿锁通常只有几秒，不做心跳。确认没有 bsend/GUI 进程时也可以手动删除锁文件再重试。预演（`run --dry-run`、GUI 的预演）一律不写覆盖记录，即使调用方误传了“要落盘”。

站上已经发了、qB 里还没有的记录，用 `bsend pull` 挂回来（不重发、不占发布额度）。原理是把站点详情页上的种子下回来，按分片（pieces）认出本地内容，再挂进 qB：

```powershell
# 详情页可下载：自动拉详情页、下载目标种、按 pieces 找本地内容并挂回
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" pull `
  --site hdvideo --url https://hdvideo.top/details.php?id=78856

# 索引里同一内容有多条、或要指定内容：加 --key
... pull --site qilin --url https://www.hdkyl.in/details.php?id=479362 --key m:5826983b00126e58

# 站点下载页能打开、但 bsend 被 Cloudflare 分块响应卡住：先用脚本下载站点生成的 .torrent，再 --file
python scripts\download-site-torrent.py sbpt.link https://sbpt.link/details.php?id=21786 "$env:TEMP\sbpt-21786.torrent"
... pull --site sbpt --url https://sbpt.link/details.php?id=21786 --file "$env:TEMP\sbpt-21786.torrent"
```

这个命令原来叫 `reattach`，2026-11-24 改成 `pull`；旧名还能用，只是不出现在 `--help` 里。

`--file` 只接受**站点生成的** `.torrent`（详情页下载下来的那一份），不是本地构造种；下载后仍由程序按 pieces 和文件清单核对，对不上直接拒绝。自动下载只在站点下载页可打开时用；如果 bsend 的 HTTP 客户端卡在 Cloudflare 分块响应上，用 `scripts/download-site-torrent.py` 先落盘再 `--file`，不要手工把种子塞进 qB。只按 pieces 和文件清单核对，允许站点改写 `info hash` 或标题；核对一致就挂回 qB，不会调用上传接口。

站点还没审完的种子由回访接着管。自动发种每轮开头会自动回访一次（只看记了审核结论的格子），也可以随时手动跑：

```powershell
# 先演练：照样打开详情页看结论，但不改覆盖记录、不往 qB 里加种子
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" followup --dry-run --sites tey,qilin,cangbao,panda

# 正式回访：页面还标着未审 / 不通过 → 改格子并记下站点原话；页面不再有审核标记 → 把站点种子下回来挂进 qB
.\target\release\bsend.exe --config "$env:LOCALAPPDATA\BoxSend\boxsend.json" followup

# 连自己发的、已经在做种的也看一遍（找出以前没记下来的“未审 / 不通过”）；--limit 限条数，--json 给脚本用
... followup --all --limit 50
```

回访每条最多两次站点请求（详情页、站点种子），照该站的请求间隔排队，不上传、不发帖。页面打不开（登录失效、限流、网络故障）不算结论，格子不动。**每站的上次请求时间、退避倍数和限流地板存在数据目录的 `throttle-state.json`，下一个命令启动时读回来**：`followup` 跑完紧接着跑 `preflight` 或 `autopost`，不会把同一个站当首访立即请求；文件损坏或写失败只当没有状态，不阻断命令；两个命令同时跑时，写盘前会合并磁盘上另一个命令新增的站点，不会把先跑的节奏整表覆盖掉。终端先报汇总，再逐条列出站点、名称、结论和详情页链接；`--json` 的 `items` 也带同样字段，不用再手翻 `coverage.json`。审核没过的要人去站上改简介或种子，程序不会重发，也不会替你给管理发站内信。`--limit` 不填默认 20（`0` = 这轮不看），分批时按 `lastReviewCheck` 轮转：结论没变（仍在审、打不开）和站点配置错误也会写这个时间，下一轮先看最久没回访的，不会反复只看队首同一批；`--dry-run` 不写。

回访还会顺带做发布后做种核验：对“已转种 / 已辅种 / 做种待确认”的格子，先看 qB 里那条挂回种子的 progress 和状态（暂停、排队、重新校验都不算正在做种），再看目标站 tracker。只有“校验 100% + 正在做种 + 只挂目标站 tracker + 目标 tracker `status=2` + 站点同伴表看到当前账号”才算确认做种。同伴表结论统一写“做种 X / 下载 Y”，不再只写做种数；rousi 这种接口只列下载者、没列本账号时，能直接看出“0 做种 / 1 下载”，不会和整个同伴表为空混在一起。普通 NexusPHP 站看详情页和 `viewpeerlist.php`；肉丝这类 `apiKeyStyle=peergo` 的 SPA 站改读 `/api/v1/torrents/{id}` 和 `/api/v1/torrents/{id}/peers`，按接口 `state`、`seeding_connections` 和会话用户名核对，不解析 SPA 外壳。只剩 `verifyHash`、没有详情 URL 的格子也走接口找回：`Verifying` 和人工 `pull` 留下的 `Seeding` 都按名称+总大小检索，下载站点种核对 info hash，一致才写回 URL；没命中或 hash 不一致就保留原状态下轮再试；找回时详情接口明确 404 或 `state` 已删除，直接落 `gone_from_site`，不再重试；200 但回包缺 id/标题算这轮没结论，不落 gone。既没有详情 URL、也没有 `verifyHash` 的 `Verifying` 格子，以及 `Reseeded`/`Assisted` 缺详情 URL 这类该查却走不了接口找回的格子，只在筛选时记一条“需人工补记录”，单独计入 `needs_manual`，不占 `pending`；`Seeding` 只有带 `verifyHash` 才进找回，不带 hash 的 `Seeding` 不在核验范围。配置里没有的站点不进 `needs_manual`，按站点聚合成一行“跳过 N 个未知站点（站点×格子数）”，每个未知站点只计 1 条 `errors`，不随格子数增长。tracker `status=1` 或 `4`、异站 tracker 回包、同伴表打不开、认不出当前账号或只看到别人，都留在 `published_checking_seed`；已经确认过的“已转种 / 已辅种”不因这一次没刷新就降级。对账后只有 tracker host 的格子会保留 `verifyHash`，下一轮按名称+大小找回详情页再核验。`--seeding-limit` 控制这轮最多核几条（默认 20，`0` = 这轮不核），按 `lastSeedCheck` 最久没核过的顺序轮转；`--seeding-only <片段>` 只筛做种核验候选（按名称、不区分大小写），审核回访照旧，人工点名复核某一条时用。这个时间和审核回访的 `lastReviewCheck` 分开，自动发种每轮开头也会核 20 条。终端在做种核验汇总后逐条列出站点、名称、结论和详情页链接；`--json` 的 `seeding.items` 带同样字段，`outcome` 用 `confirmed / pending / gone / missing / error / no_budget / needs_manual`。详情页 500、登录墙、找回接口失败这类“这轮没验出结论”的尝试也推进 `lastSeedCheck`，只改轮转时间，不改状态、备注和结论时间；否则这些格子会一直停在最旧位置，每轮都先占请求额度，健康的格子反而排不上。

**本机后台回访（2026-12-02 起）**：Windows 计划任务 `BoxSend Followup` 每 6 小时跑一次 `scripts\bsend-followup.ps1`，默认 `--limit 80 --seeding-limit 40`，日志写到 `%LOCALAPPDATA%\BoxSend\logs\followup-YYYYMMDD.log`，只留 30 天；启动前顺带清掉 1 天前残留的 `followup-*.tmp`（被外部终止的轮次走不到末尾清理，留下 `.out.tmp`/`.err.tmp`）。脚本按 `scripts/find-bsend.ps1` 找 bsend.exe（`BOX_SEND_EXE` → `.cargo/config.toml` 的 `target-dir` → `rust\target` → `Z:\rust_target` → PATH），日志开头会写实际用的 exe；找不到时也会把原因写进当天日志再退出，不再只剩一个计划任务 `exit=1`。qB 种子多时 tracker 的 `status` 更新会滞后，回访只按当时的 qB 状态和站点同伴表下结论，没看到就留 `published_checking_seed` 等下一轮，不在短时间里反复强制 announce。qB 进程在、9091 端口能连上但 WebUI 几分钟不回包的情况（2026-12-15 05:08 现场）会让一次回访直接 `exit=1`；qB 登录现在只对请求没通重试 3 次、每次间隔 15 秒（超时、连不上、连接被重置），密码错和 HTTP 错误不重试，体检也会把这种失败原因写出来。手工排查仍可随时跑上面的命令；计划任务和手工回访共用 `bsend-state.lock`，撞上只会有一个在跑。2026-12-22 11:08 计划任务撞上另一个长任务占锁，旧脚本记成 `exit=1`；现在脚本识别“已有长任务在跑”后写“回访跳过：另一个长任务正在占用运行锁，本轮不记失败”并 `exit=0`，不写“回访结束”行，体检继续看上一条真正跑完的回访。

```powershell
# 只核熊猫站一条，先演练
... followup --sites panda --seeding-limit 1 --dry-run

# 正式核验：会更新覆盖记录里的核验时间和结论，但不上传、不发帖
... followup --sites panda --seeding-limit 1
```

核验会多打一次同伴表请求；每条最多两次站点请求（详情页、同伴表），仍按站点间隔排队。qB 里找不到挂回种子、站点详情页没有这条、或站点/ tracker/同伴表打不开，都不会写成“已做种”。qB 里的失效残留交给外部清理工具，程序不手删。

回访只跑配置里有的站：不在配置里的站直接跳过，不会被回访到。AGSVPT 不在发布目标里就一直被跳过，这是它被拒后没人管、覆盖记录还能错写成 `seeding` 的原因之一（2026-11-26 核实）。

## 7. 发布相关配置

| 配置项 | 默认 | 说明 |
| --- | --- | --- |
| `assist.publishEnabled` | `false` | 总开关；关闭时只审不发 |
| `assist.autoReseedSites` | 44 站（2026-12-05 移除 cspt、iloli；当前含 agsvpt、gtk、panda、muxuege、fenghuang） | 自动发种白名单。空的时候真实发布不会发出任何站；只在演练时会覆盖全部站点做发布检查预演 |
| `assist.reseedPausedSites` | 35 站 | 只停发种，辅种照常；熊猫已撤销发种暂停、移出本名单并留在白名单 |
| `assist.pausedSites` | 8 站（hudbt、freefarm、hdclone、u2、shadow、sunny、piggo、tu88） | 整站暂停 |
| `assist.roundBudget` | 200 | 每轮每站最多处理多少条 |
| `assist.uploadBudget` | 10 | 每轮最多真正发出多少次上传请求；发出请求就算一次，站点回“重复/已存在”也一样。日限额只管 `posted` 和 `posted_verifying`，两者分开算 |
| `assist.allowOtherVersion` | `true` | 站上有同名其他版本时照样发 |
| `assist.skipKeywords` | 16 个词 | 标题黑名单，命中不占额度 |
| `assist.autoScreenshots` | `true` | 自动发种前从本地视频抽帧、传 pixhost、写截图清单；失败只记日志不阻断。源简介第一张图会先下载看宽高：竖版/方图才保留作海报，横版截图或打不开就重抽 4 张。审阅后最终图片仍低于底线时会再重抽一次；只覆盖 `auto: true` 的清单，不碰手工清单。人工审阅和 dry-run 不触发。pixhost 上传失败会自动改用 gifyu 备用图床 |
| `assist.imageProxy` | 空 | 可选。图床上传代理，例如 `http://127.0.0.1:7890`；只给 pixhost 失败后的 gifyu 备用走。gifyu 直连会被 Cloudflare 挡，配了代理才能稳定上传 |
| `assist.doubaninfoKey` | 空 | 可选。填了先走带 Key 的豆影 JSON 接口，Key 放 `X-API-KEY` 请求头；Key 失效/额度用完/没返回剧情时自动退回免 Key 网页接口。只用于补剧情和取海报 |
| `assist.doubaninfoApi` | `https://doubaninfo.com/api.php` | 豆影免 Key 网页接口；需要走自建代理或测试环境时才改 |
| `assist.doubaninfoJsonApi` | `https://doubaninfo.com/api/v1_douban.php` | 豆影带 Key 的 JSON 接口；只有配了 `doubaninfoKey` 才先试它 |
| `assist.reseedRules` | 44 条（其中 42 个站配了 `titleMaxLen`） | 站点级字段映射和下拉选项覆盖 |
| `assist.skipPostCheck` | `true` | 跳过发后自检；小批量验证时应关掉 |

`targetSites` 是旧界面留下的字段，引擎不读。

**让一个站真正参与自动发种，要同时做两件事**（2026-11-26 明确）：`sourceSites[]` 里把 `enabled` 改成 `true`，**并且**把站 id 加进 `assist.autoReseedSites`。只改前者只是进扫描范围，不进发种队列；只加后者而不启用也没用（配置加载阶段就过滤掉未启用站）。另外 `sourceSites[].managed` 是界面字段，引擎不读，改它不影响行为。

`reseedRules.<site>.selectPicks` 是**兜底**不是强制：只有当那个字段当前为空/0 时才写入，已经匹配到合适选项的不会覆盖。所以给 `team_sel` 配 Other 不会把本来能匹配驻站组的种子改成 Other；反过来，同名多候选按页面文档顺序取首个（muxuege 两个 AAC），拿不准就留空，不硬填。

`reseedRules.<site>.uploadTimeoutSec` 是上传请求的单独超时，缺省 120 秒。站点服务端解 torrent、查重特别慢时才放宽；2026-11-25 tjupt 的 25GB 单条能正常完成，274GB 合集放到 300 秒仍只回空正文，属于站点后端超时，不是超时值不够。

### 7.1 第一次向一个新站发种：先填 tracker 地址

每个站在 `sourceSites[]` 里可以写一个 `overrides.announceURL`，内容是这个站给本账号的完整 tracker 地址（含 passkey）：

```json
{
  "id": "hdsky",
  "name": "天空",
  "url": "https://hdsky.me/",
  "overrides": {
    "announceURL": "https://tracker.hdsky.me/announce.php?passkey=你的个人密钥"
  }
}
```

为什么要单独填：程序正常情况下会从 qB 里已有该站的种子中抄 tracker 地址。第一次向这个站发种时，qB 里一条该站种子都没有，抄不到，程序会停下不传。填了以后就用配置里的地址；没填仍会先尝试从 qB 抄。

填了 `announceURL` 后，该地址的主机会自动并入允许的 tracker 主机清单（和页面域名、内置别名、手写的 `overrides.announceHosts` 合并去重），通常不需要再手写 `announceHosts`；一个站有多个 announce 主机时，仍可用 `announceHosts` 追加。

地址必须属于这个站。程序会拿地址里的域名和该站登记的域名比对，对不上直接中止。不要把别的站的 passkey 填进来，也不要只填 tracker 主域名而漏掉你的个人参数。

### 7.1.1 个别站只能过本机代理：`overrides.proxy`

程序默认对站点请求直连（不读系统代理）。如果某个站本机直连不通、但浏览器走本机代理能打开（例如系统代理 `127.0.0.1:7890`，直连回 `os error 10060/10054`），可以在这个站的配置里单独填代理：

```json
{
  "id": "gtk",
  "name": "GTK",
  "url": "https://pt.gtkpw.xyz/",
  "overrides": {
    "proxy": "http://127.0.0.1:7890"
  }
}
```

- 不填或留空：维持默认直连，行为不变。
- 填了以后：只有这一个站的 HTTP 客户端走这个代理；qB 下载器、CookieCloud、其他站的客户端都仍然直连，不走代理。
- 日志里只会记代理的 `host:port`（如 `本站走代理 127.0.0.1:7890`），不回显带账号口令的代理地址。
- 代理地址填成不合法的 URL，构造站点客户端时会直接报错，不会静默退回直连。

### 7.1.2 站点要特定 UA 或系统 curl：`overrides.userAgent` / `useCurl`

有的站（2026-11-30 的 hdwing）默认全局 Mac Chrome UA 会落到 Cloudflare 挑战页，但本机 Windows Chrome UA + 已有 cookie 用系统 `curl.exe` 能正常打开。可以只给这个站覆盖：

```json
{
  "id": "hdwing",
  "name": "HDWinG",
  "url": "https://hdwing.org/",
  "overrides": {
    "userAgent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
    "useCurl": true
  }
}
```

- `userAgent` 只覆盖该站的页面请求，不影响其他站。
- `useCurl: true` 后搜索页、详情页、种子下载都走系统 `curl.exe`；上传仍走原来的 multipart，不改变“一次任务最多一次 POST”的规则。
- 两个字段都要能被 `reseed::adapter_for`（转种实际路径）和 `sites::build_adapters`（预演/巡检路径）读到，只改一边会出现“预演通、转种不通”。

### 7.1.3 只当目标站、不当源站：`overrides.sourceDisabled`

有的站站规禁止把本站种子转到其他 tracker（2026-12-08 的樱花就是这么写的）。这种站仍可以发种、审阅和挂回，但不能参与源站扫描或源种定位，否则会把它的种子传到别的站。配置里加：

```json
{
  "id": "yinghua",
  "name": "樱花",
  "url": "https://pt.yinghuapt.top/",
  "overrides": {
    "sourceDisabled": true
  }
}
```

打开后，它仍会作为目标站参与覆盖扫描和发种草稿生成，但不会出现在别的目标站的源站候选里（`source_adapters` 跳过它），避免把它的种子转到其他 tracker。这个开关只影响源站选择，不等于整站暂停；不要把 `enabled` 关掉，否则连目标站也不能发。

### 7.2 简介格式：BBCode 站要转格式

NexusPHP 的简介框是 BBCode 编辑器。源站简介里的 `<fieldset>`、`<img>` 原样提交，会被站点转义成字面标签，页面只显示 `<fieldset>…`，审核端也会判“简介未包含图片”。

程序现在**默认把 HTML 简介转成 BBCode**（`[quote]`、`[b]`、`[size]`、`[img]`、`[url]`），不需要逐站配置。只有确认某站支持 HTML、且不希望转换时，才在该站规则里显式关掉：

```json
"reseedRules": {
  "some-html-site": {
    "descrFormat": "html"
  }
}
```

藏宝阁 43994 已经用 BBCode 重新提交，详情页能正常渲染引用块和海报图。2026-11-23 抽查发现 lajidui、ptcafe、sbpt、luckpt、ptlgs、tangpt、longpt、cyanbug、kufei、xingyunge、city13、shuioudao、xdy、baozi、novahd、ptzone 等站的历史种子简介也是字面 HTML，已用 `scripts/fix-bbcode-descr.py` 批量改成 BBCode（只改简介，不换种子文件）；29 条已发布种子复查时编辑框里都不再是 HTML。

### 7.3 图片门禁与图床

站点审核会逐张打开简介图片。图片 418/HTML、TLS 失败、域名失效都算死图；只在浏览器里能看不算通过。发种前按下面执行：

- **剪死图：所有站点无条件执行**（2026-11-24 起，代码硬规则，不再读 `assist.pruneDeadImages`）。带目标站上传页 Referer 逐张 GET，非 2xx 或非图片类型剪掉；豆瓣图床裸请求 418，带 Referer 才出图，所以 Referer 必须带。
- **要图的站有硬性最低图数**：`gates::image_floor` 按站点硬编码——藏宝阁、优堡、太乙、麒麟 3 张；熊猫高清 4 张（站规更严）；财神 4 张（1 张海报 + 3 张截图）；ptlgs 4 张（1 张海报 + 3 张截图）。配置里写 `requireImages` 会被覆盖，不用再配。
- `descrOrder`：按标记检查段落顺序，缺段或倒置都拦；只对配置了的站点生效。2026-11-27 起，配了该规则的站还会在发种前自动装配分段（源简介六段齐就逐字节不动），装配后自查段序、图数下限、MediaInfo，缺任一项阻断不提交；详见 `ARCHITECTURE.md` 5.5.1。
- `titleNoCjk`：主标题含汉字直接拦，中文名放副标题。
- **杏坛封面自动转存（2026-11-28 起）**：`xingtan` 正式提交前，程序取简介第一张图；已在 `img.xingtan.one` 就跳过，否则用 `cookies.json` 里的图床登录态上传并替换简介/相关字段。登录入口是 `https://img.xingtan.one/login`；Cookie 失效时程序会明确中止，先在浏览器登录一次，再跑 `bsend cookies --from cookiecloud --write` 刷新。图床默认直连，本机直连被挡时在 `xingtan` 的 `overrides.proxy` 配代理；审阅/dry-run 不触发上传。图床自动化只解决封面，不等于杏坛影视发种。
- **独立海报/截图字段**：上传页把海报、截图单列时，在 `sourceSites[].overrides` 写 `posterField` / `screenshotField`（ptlgs 是 `cover` / `screenshots`）。程序从最终简介按顺序抽图：第一张填海报，其余一行一个填截图；字段不存在不硬塞，简介没图时清空。
- **海报/截图分开算底线（2026-11-26 起）**：除总图数底线（藏宝阁、优堡、太乙、麒麟、熊猫、财神、ptlgs），另有两条独立口径：AGSVPT 至少 1 张海报 + 1 张截图；北洋园（tjupt）至少 1 张图。有独立海报/截图字段的站按字段算，没有独立字段的按“首图算海报、其余算截图”。
- **必需标签门禁**：站点配置可以声明上传必须勾选的标签（字段名 + 值 + 文案）；构造完成后没勾上，提交前拦下并说明缺哪个。代码不预设任何站点“一律勾某标签”；AGSVPT 的方舟计划值 52（13 是杜比，51 是合并，不要混用），但入选条件未公开，当前配置没有声明必勾。

藏宝阁 43994 的两张图（豆瓣海报、`imgs.loukky.com` 截图）都不可达；用 `scripts/imgbox-upload.py` 重传后换成 `images4.imgbox.com` 直链，带 Referer 实测 200。熊猫 141276 原来没有海报/截图，重写简介时补了 1 张海报 + 3 张截图，顺序按站点要求。死图不要靠关门禁绕过；先重传，再改简介。2026-11-28 起，藏宝阁新种发后自检会抓详情页简介再逐图探测一次，打不开的图在发后警告里点名数量；只警告，不改状态、不自动换图，也没有 10 分钟定时器。

2026-11-24 又碰上三次：ubits 379266 的 9 张图全在已失效的 `i13.tietuku.com`（站内信判“海报与截图均无法访问”），同一条内容的 tey 623 带着同样的死图还没审到；麒麟 479362 被判“缺少海报或截图”，实际 7 张图全不可达（豆瓣海报裸请求 418、`img.pterclub.com` TLS 失败）。三条都按同一套流程修：`fetch-descr.py` 取原简介 → 本地备图（海报带 `Referer: https://movie.douban.com/` 取，截图用 `seed-images.py` 从正片抓）→ `imgbox-upload.py` 传图 → `swap-descr-images.py` 按顺序换链接 → `edit-seed.py` 演练再提交 → 详情页数 imgbox 张数、旧图站点应为 0。

同一内容的其余四站（crabpt 240242、hdfans 287791、qingwa 208575、luckpt 61102）也在 2026-11-24 晚用同一套脚本把 9 张 `i13.tietuku.com` 死图换成了 imgbox，复查四站都是 0 张旧图、9 张新图；sbpt 21684 那份简介本来就没有图片，不需要换。

页面仍显示“不通过”时不用重发：站点没有用户侧“重新提交审核”入口，由 `bsend followup` 接着盯；覆盖记录用 `set-cell-note.py` 写明“已换图、等复审、别重发”。

## 8. 出问题按这个顺序查

1. `healthcheck.ps1`：配置、覆盖记录、qB 连接有没有问题。
2. `bsend doctor`：qB 版本、种子数、日志告警、唤醒重播、待核验种子的 tracker 状态。
3. `bsend status`：各站已有多少、缺多少，有多少待发和待找源。
4. `bsend audit --days 3`：最近失败、拦截、重复的比例。
5. `seeding-audit.ps1`：哪些记录卡住了，哪些发完没挂上。
6. qB 里筛 `tag=Boxsend`：看进度和 tracker 数量；每份种子只能有一个 tracker。
7. 最后才看站点：用标题、上传者、发布时间核对，不要信上传回包里的 id。

**"请求没通"先分清三种情况（2026-11-26 补）**：

- 站点真挂了：首页也连不上，浏览器同样打不开。
- 只能过代理：这台机器系统代理开着（`127.0.0.1:7890`），浏览器走代理能开，而 `bsend` 默认直连（PT 站 passkey 与账号 IP 绑定，默认不走代理既避免连不上也避免算异常登录），所以报 `os error 10060 / 10054`。这类站可以在该站配置 `overrides.proxy` 显式开代理（见 7.1.1）；没配之前不算站点问题，也不算配置问题。gtk 已配该站代理、链路可达，临时加进白名单，等站点发布窗口再发。
- 人机验证拦住了：页面是 Cloudflare 挑战页或「Just a moment」，**不能当成站点关闭或没有表单**，要换真实浏览器、且标签页在前台。

表单演练的结果现在会带失败类别（`formcheck.json` 的 `errorKind`）：无权限、登录失效、2FA 中间页、人机验证、单页应用走接口、无表单。看这个字段比看笼统的"没有可解析的静态上传表单"准确。`formcheck` 和 `gatecheck` 现在用同一套逐站规则，两边结论应该一致；不一致就是 bug。配置了 `apiKeyStyle=peergo` 的 SPA 站（如肉丝）会走带配置的只读演练：只读取会话、发种权限、分类和 facet 来构造字段，不提交种子；没配或不是该接口风格的 SPA 站仍按 `[spa_api]` 失败类别提示。

## 9. 相关文档

- 判断规则、发种流程、辅种规则：`ARCHITECTURE.md`
- 站点总账、白名单、受阻原因：`SITES.md`、`SITE-DEBUG.md`
- 还没做完的事：`ROADMAP.md`
