# BoxSend 还要做什么

这份文档只记“现在做到哪、下一步做什么、有什么风险”。已完成的历史流水不再展开。判断规则见 `ARCHITECTURE.md`，运行排障见 `OPERATIONS.md`。

## 1. 当前主线

把“逐个站点搜索判断有没有”改成“以 qB 的 tracker 为准”，并保证一个种子只挂一个站点。

要达成四件事：

1. 判断阶段不再请求站点，只读 qB；
2. 待发清单从 qB 的实时缺口生成，不再依赖旧的“没有”记录；
3. 上传前从 qB 导出源种子，改写 tracker 和目标站专属来源标记，让新 hash 唯一；
4. 发布后从目标站下载种子，独立挂回 qB，不和源种子混在一起。

## 2. 已经做完的

### 2.1 判断与报表

- 覆盖报表新增“qB 里有没有”的统计：`qbCovered`、`qbMissing`、`qbRatio`。
- `bsend status` 的单站表改成“已有 / 缺口 / 覆盖率”三列，直接看 qB 里的实际情况。
- `bsend report` 的主表也加了这三列，旧的“已判记录 / 判定覆盖 / 全库覆盖”保留作历史对比。
- 有单元测试覆盖：qB 里有 tracker 就算已有，子域名也算；没有记录也能算出覆盖率；全库为空不会出现除零或 NaN。
- 2026-11-23 补齐 7 个 announce 别名：`baozi`、`novahd`、`xingyunge`、`ptlgs`、`pthome`、`agsvpt`、`cspt`，并把 `www.` 与裸域归一化（`tjupt`）。qB 覆盖率不再把已做种的内容算成缺口；例如 agsvpt 从 0 → 757、baozi 0 → 569、novahd 0 → 601、xingyunge 0 → 566、pthome 0 → 566、ptlgs 0 → 584，cspt、tjupt 也补回真实值。

### 2.2 待发清单

- `autopost` 不再要求覆盖记录里先有 `reseed_draft` 条目。
- 每一轮读 qB 的实时种子列表，找出“白名单站点没有 tracker、源种子已定位、内容还在 qB、没有禁止转载”的组合。
- 同名内容对同一个站只生成一条；按内容体积从大到小排，每站按当天额度截断。
- 内容类型黑名单、白名单、暂停站、失败冷却（默认关闭）、日限额仍然在发布前检查。
- 已经有单元测试覆盖：qB 已有目标站 tracker 时不生成；源站不转自己；下载器里已有的站会跳过。

### 2.3 文档

- 原来 17 份分散文档合并成 5 份：`ARCHITECTURE.md`、`OPERATIONS.md`、`SITES.md`、`SITE-DEBUG.md`、`ROADMAP.md`。
- 文档改成白话叙述，先说“为什么”，再说“怎么做”，最后说“出问题看哪里”。
- 删除 `work/expand/`、`work-site-json.txt` 和空目录 `work/`。

### 2.4 桌面界面

- 概览表改成六列：站点 / 已有 / 缺口 / 覆盖率 / 草稿 / 已跳过；表头和数据行共用同一组列宽，窄窗口不再错位。
- 默认按覆盖率降序；最小窗口 1060×720。
- 改前/改后截图在 `doc/gui-review/compare-*.png`，设计口径在 `doc/gui-review/DESIGN-SPEC.md`。

### 2.5 2026-11-30 审计收口

- 损坏索引、同清单不同 pieces、日限额、qB 409、做种证据、锁失锁和索引合并已修复并补回归测试。
- 上传最多一次 POST；手动、GUI 和自动发布共用完整门禁；GUI 确认复用当前审阅字段。
- 上传结果分类已拆开：本地构造错误、DNS 失败和连接被拒明确判失败，只有超时、断连和正文写一半才算“站点可能已收下”；multipart 测试服务器补了 chunked / 100-continue 读取，并在 Windows 上关掉 accept 继承的非阻塞标志，307/308、零字节回包、403/404 截断等用例的偶发失败已消除。
- Cookie 保存前先校验当前文件；当前 `cookies.json` 损坏时拒绝备份和覆盖，上一份 `.bak` 不会被坏字节替换。新增 `bsend cookies --restore`：只在当前文件缺失或损坏时从 `.bak` 恢复，当前文件还能解析会拒绝覆盖，损坏文件改名留证，GUI/CLI 不用再靠手工修。
- Python 改格子脚本的跨进程锁补上心跳：持锁每 60 秒刷新锁文件时间，超过 2 小时的长任务不会被别的进程当成崩溃残留；刷新前复核 token，锁被接管后旧进程不再续命。
- 常驻 Markdown 文档接入 `markdownlint-cli 0.50.0`，`.markdownlint.json` / `.markdownlintignore` 把中文长行、历史日期报告等原有写法固定为例外；CI 新增 `markdown` job。
- `haoxue`（FluxTorrent/Next.js）详情页不再只认 NexusPHP 的 `download.php` 锚点：从 `h1.td-head__name` 取标题，下载地址按 `/api/v1/torrents/<id>/download` 拼；审核角标从详情主体读，不再被 `<script>` 里的转义副本带偏。待审期回访从“打不开”改为“仍在等审核”。
- 当时全 workspace 713 条测试、格式、Clippy、MSRV 1.88 和发布版 CLI 冒烟通过；`48fe79a` 之后的 `1999ebc` 远端 rust 四个 job 和 scripts 的 syntax + markdown 均 success。
- 保留并记录的行为：
  - `form_action` 继续拒绝跨 origin 的绝对提交地址；当前 13City、城市等站的表单都在本站域名下，没有实例被破坏。以后真遇到独立上传域名，先加显式白名单，不放宽默认。
  - `resolver.rs` 的名字检索仍把 `SameFiles`（文件清单全等、pieces 未核对）当源种草稿；这条只生成转种草稿，必须人工确认，最终 `push_target_torrent` / `matching_local_member` 还会按 pieces 和文件清单复核，不会自动发布。彻底收紧要另加“无法核对 pieces 就转人工”的结果类型，暂不作为本轮阻断项。
- 遗留：
  - E7：`gpui 0.2.2` 仍依赖 `stacksafe 0.1.x`，其内部 `proc-macro-error2 2.0.1` 会报未来兼容警告；上游 `stacksafe 1.0.3` 与 `0.1` 不同主版本，不能直接替换，等 `gpui` 升级后再跟进，不自行为第三方打补丁。
  - E8：历史提交里若出现过真实 passkey，必须由用户在对应站点逐个轮换；当前夹具和公开文件已脱敏。
  - G5：本机没有 Swift 和 .NET SDK，Swift/.NET 遗留包只做了静态核对，真实链路未跑。
  - Ruff/Flake8 对 `scripts/` 的存量告警已在 2026-12-01 清零并接入 CI；本条是当时的遗留记录。

### 2.6 2026-12-01 审计与代码质量收口

- 当前基线：配置 148 个站、自动发种白名单 46 个、`bsend stats` 44 个站去重后 202 条、全 workspace 819 条测试；`README.md`、`AGENTS.md`、本文件已同步。
- E6 已复核关闭：`.markdownlint.json`、`.markdownlintignore` 和 CI 的 `markdown` job 都已落地；E7、E8、G5 仍按 11-30 报告的 pending 处理，不重复登记。
- 代码质量：`index.rs` 去掉刚赋值后的 `unwrap`，`report.rs` 把跨段 `expect` 改成显式跳过，`form.rs` 把 `SpecificCat` / `District` 的兜底抽成 `region_or_default`；`region_from_metadata` 补了 `United Kingdom`、`United States`、`New Zealand`、`Mainland China` 的回归用例。行为不变，737 条测试、fmt、Clippy 均通过。
- P3 清场已完成（2026-12-01）：`artifacts/` 按用户明确确认整目录删除，删除前 692 个文件、90.28 MB；当前 `artifacts/` 不存在，忽略目录只剩 `.ruff_cache/`、`.workbuddy/`、`rust/target/`。三个 `reseed.rs` 备份、根目录 47 个一次性文件和 `main`/`rust/coverage` 分支此前已经不存在。
- 隐私复核新增：当前工作树的 passkey 形态值全部是假值，但公开 Git 历史里仍有至少 5 个不同真实形态值，分布在 haidan、hdsky、pter 三组历史夹具；需要在对应站点轮换 passkey，详见 `PRIVACY-REVIEW-2026-12-01.md`。GitHub 自带 secret scanning 为空，不代表自定义 passkey 安全。
- 未做：G5 的 Swift/.NET 真实链路（本机仍无 Swift，`dotnet` 只有运行时没有 SDK）。`scripts/` 的 53 条 Ruff 告警已于 2026-12-01 清零并接入 `scripts` workflow。

### 2.7 2026-12-02 发种前结构化预检

- 新增只读命令 `bsend preflight --draft N [--site <id>] [--only <文字>] [--auto-images] [--json]`：复用审阅的源页解析、上传表单构造和官方预审，再补目标站判重（先 IMDb，再片名 + 大小）和发布门禁（G1–G5）。
- 文本报告在审阅字段后追加判重结果、逐条门禁、结论和五项人工核对；`--json` 输出 camelCase 结构，字段值按字段名脱敏，`checked=false` / `error` 表示判重没查完，不冒充站内没有。
- 只读边界：不写覆盖记录、不上传、不自动挂回；`--auto-images` 仍会按既有截图流程写截图清单，和审阅的边界一致。真实 LuckPT 草稿回放：`About.Kim.Sohee` 判重没有命中，`ready=false` 只因官方预审的“未选择任何标签”；字段、图片 5 张、门禁和五项人工核对都正常输出。
- 全 workspace 758 条测试、格式检查、Clippy 通过；发布版 CLI 已重建。文档同步 `README.md`、`AGENTS.md`、`doc/OPERATIONS.md`、`doc/TESTING.md`。

### 2.8 2026-12-02 tracker 拒绝客户端提示

- `tracker_status_note` 接上原先只写了单测、生产没用到的 `tracker_is_banned`：qB tracker message 是 `Banned Client` / `Anti-Cheater` / “客户端被禁用/禁止”时，覆盖 note 直接写“tracker 拒绝当前客户端（原因），换站点允许的客户端后再试”，不再只写“tracker 报错”。
- `status=2` 仍优先；别站 tracker 的拒绝字样不会盖过目标站已回包。这类格子仍不能算已做种，也不触发重投。
- 扩展原有 tracker 快照单测覆盖拒绝文案和混合 tracker；全 workspace 仍 758 条。站点侧剩下的 SPA 上传表单自动提交仍未做。

### 2.9 2026-12-02 preflight 同片其他版本提示与译名判重

- 判重没命中时，`bsend preflight` 按发布名和简介里的译名（`◎译名/又名/别名`，最多 2 个）各查一次结果页：大小明显不同的条目列成“同片其他版本”（最多 5 条），文本和 `--json` 都输出，只提示、不阻断；发布不看画质，是否要发另一个版本仍由人判断。
- 译名命中后不再只按“大小接近”拦截：大小只认 **0.01 个显示单位**以内（如 0.01 GB），还要从标题和 MediaInfo 比对制作组、分辨率、片源、视频编码、音频编码、声道、字幕；只有制作组、视频、音频都已知且一致，其他已知项也不冲突，才按判重命中阻断，写“判重方式：译名”。制作组不同、编码不同或信息不足的，只列成“同片其他版本”，不阻断。
- 中文短名（4–6 个字）按“整段包含”匹配，不受发布名 8 字下限影响；只认结果行解析出大小的条目，没有本地总大小、检索预算用完或请求失败都写 `otherVersionsChecked=false` 和原因，只进警告，不冒充“站内没有其他版本”。
- LuckPT 卡片式结果页：标题锚后的 `</tr>` 在大小列之前，改为先认 `data-col="size"` 单元格；`</td>` 相邻会把 `5.1` 和 `2.00 GB` 粘成 `5.12.00`，剥标签前补空格。
- LuckPT 上传页的 `team_sel[4]` 留 0（请选择）会被站点打回，程序在源组不是驻站组时回填「Other」=5；没有可如实匹配的内容标签时只写提示，不硬勾「中字/原创/DIY」。
- 全 workspace **774 条**测试、格式检查、Clippy 通过；真实 LuckPT 草稿回放 `About.Kim.Sohee`：按译名 `Next Sohee` 查到 41.46 GB 的 [2139](https://pt.luckpt.de/details.php?id=2139) 和 8.88 GB WiKi 重编码版 [12598](https://pt.luckpt.de/details.php?id=12598)，两条都只列“同片其他版本”，不再误判成重复；`ready=false` 只因官方预审“未选择任何标签”。

### 2.10 运行环境观察：qB 4.2 万种子的 tracker 排队

- 2026-12-02 复核 LuckPT `Murder.by.Death` 时，qB 里 tracker 一直 `status=1`（未联系），直接请求站点 announce 正常回包（complete 0 / incomplete 6），换正确端口 44091 后不再出现 6881 黑名单提示。
- 同一台 qB 里大量 LuckPT 老种子也是 `status=1`，只有部分 `status=2`；qB 当前 42,651 条种子，判断是重启后 announce 队列还没轮完，不是站点拒绝、也不是挂回链接错误。
- 处理口径不变：`status=1` 只写“tracker 还没回包”，不算已做种，不重投，下一轮继续核；不要把队列问题当成站点故障去改配置。

### 2.11 preflight 后续（按优先级）

1. **译名、大小和制作组/编码都一致时，下载站点种子核对 pieces 和文件清单**：现在已从“只看大小”改成比对制作组、视频、音频等特征，能挡住 Psaro vs Fury@HDSky 这类误判；但同组同编码仍可能不是同一份文件。下一步复用挂回时的分片核对，确认 pieces 和文件清单一致才阻断，不同就降级成“同片其他版本”；站点种子下载失败时保留“疑似重复”并交人工。
2. **LuckPT 无匹配标签的种子要人工定**：LuckPT 影视只有 17 个内容标签，没有“其他”；`About.Kim.Sohee` 这类韩语音轨、法语字幕的片子没有可如实勾选的标签，不能凭空勾“首发/原创/DIY”。要么不勾标签提交、走站点人工复核，要么暂不发；等明确口径后再动。
3. **图床和表单遗留**：手工 4K PNG 超限已补 `--shrink-oversize`（默认仍报错，显式加才转 JPG/降宽）；旧自动清单缺少 `auto: true` 的迁移/标记仍只能人工确认，不能按旧格式猜；Pixhost 孤儿图清理仍缺图床删除接口，当前只能靠上传缓存和清单对账；SPA 上传表单自动提交已接进 `reseed`/`preflight`，肉丝 Bitter Moon 真实提交 201（[10571](https://rousi.pro/torrents/10571)，待审），Coraline/Kim/Poirot 的 409 是站内已有同 swarm/原始对象，待人工核对。

### 2.12 2026-12-03 肉丝 SPA 上传接口

- `SiteConf` 补上 `usesAPIKey`、`apiKeyStyle`、`apiBase`、`uploadPath`、`uploadActionPath` 五个字段，肉丝配置能把 `apiKeyStyle=peergo` 和接口地址读出来。
- 新增 `sites/peergo.rs`：会话拿 CSRF、权限检查、分类/facet 拉取、本地硬校验（私有纯 v1、≤16 MiB、截图 1–6 张、文本上限）和 multipart 构造。
- `facet_selections` 按前端真实写法改成重复分片，每片一个 `{"facet_id":"genre","option_keys":["科幻"]}`；不是把所有选择合成一个 JSON。
- 新增 `bsend upload-api`：默认只读检查，`--apply` 才 POST。真实只读演练通过（会话、`torrent.submit`、11 类分类、facet 和本地种子检查）；独立入口没有执行 `--apply`。
- 已接进 `reseed`/`autopost`：新增 `reseed/spa.rs`，按 `apiKeyStyle=peergo` 走 SPA 准备/提交，不再落 `[spa_api]`。分类按标题/简介推断（电影/电视剧/纪录片/综艺）；必填 facet 从豆瓣类型行、制片国家行、标题/MediaInfo 分辨率推断，电影另有 `requirement_group=source` 必选组，按标题/简介补 `source-medium` / `release-type`；最终简介里的图片全部按顺序落本地 `screenshots`（最多 6 张，第一张就是封面，不删），提交时写临时 `.torrent` 并跑本地硬校验。发后用接口 id 生成详情页和下载地址。
- 2026-12-03 用临时配置对 Poirot 草稿跑真实 `preflight`：分类=电视剧、类型=剧情/悬疑/犯罪、地区=英国、分辨率=1080p，8 个接口字段，只读通过。
- 真实 POST 的 400 根因最终定在电影分类的“来源/发布类型”必选组：`source-medium` / `release-type` 各自 `required=false`，但整组必须选一个；前端会拦，接口回 HTTP 400 `invalid_torrent_submission`。补 `infer_source_requirement` 后，Bitter Moon 草稿真实提交 HTTP 201，站点 id [10571](https://rousi.pro/torrents/10571)，state=`pending_review`，4 张截图、29 文件、40.3 GB；qB 已加入并校验 100%，tracker 还没回包。
- 配套结构要求也定型：上传种子只保留 `announce` + 两级 `announce-list`（HTTPS + WSS）+ `info`；`info` 删 `entropy` / `ttg_tag` / `x_cross_seed`；标题直接用 `info.name` 原样（`5.1`、`H.265` 不能拆）；`info.source=ROUSI`；分片按 16 MiB 重建。
- Coraline、Kim Sohee、Poirot 的 409 `torrent_already_exists` 是站内已有同 swarm/原始对象，公开搜索和当前账号 `/me/torrent-submissions` 都找不到，落待人工核对，不再重投。审核回访已按 SPA 接口 `state` 接入 `followup`：10571 当前仍识别为等审核，`published` 后才下载接口种子挂回。正式配置里 rousi 仍暂停；下一步是等 10571 审核通过后回访挂回并核做种，再决定是否把 rousi 加进自动发种白名单。

## 3. 正在做的

### 3.1 单种子单站点上传

代码已经接入了大部分：

- 从 qB 导出源种子；
- 保留文件清单、分片、名称和分片长度；
- 把 tracker 换成目标站地址；
- 第一次向某站发种时，可以在该站配置 `overrides.announceURL` 里填完整 tracker 地址，解决“qB 里还没有该站种子、抄不到 passkey”的问题；填了配置优先，没填才从 qB 现有 tracker 里找；
- 写入目标站专属的 `info.source`；
- 计算新 hash，确认不在 qB 现有集合里；
- 上传后优先从回包正文、最终跳转或 `submit_upload` 已解析的详情 id 取目标种；回包没有链接时，按发布名 + 本地总大小站内检索，并核对详情页大小；
- 从目标站下载种子，只核对 pieces 指纹和文件清单（比较时忽略首段根目录名）；站点改写 hash/标题都放行，pieces 或文件清单对不上才拒绝；不拿本地构造种顶替；
- 站点侧已发布、但下载目标种或挂回 qB 失败时，记 `ReviewPending`、note 前缀 `posted_unresolved` / `existed_unresolved`，不记失败、不进失败冷却；新发后的 `posted_unresolved` 占发布额度，旧条目 `existed_unresolved` 不占；
- 手工挂回：只拉详情页、下载站点生成的 `.torrent`，按 pieces 找本地内容后走同一条挂回逻辑（命令 `bsend pull --site <id> --url <详情页>`，2026-11-24 由 `reattach` 改名）；不接受本地构造种，`--file` 只接受已从站点下载的种子。

已通过：`coverage_e2e` 27 条全部通过；真实发种 luckpt、sbpt 各一条并挂回校验；hdvideo 78856、panda 141276、qilin 479362 三条历史种子已补挂，qB 校验 100%、tracker 正常。2026-11-23 又首次向 `ptba`、`cspt`、`dubhe`、`ptsbao`、`crabpt`、`hdbao`、`tey`、`oshen`、`ptfans`、`itzmx`、`railgun`、`lemonhd` 发种（hdbao 2 条，其余各 1 条），十二站都出现“站上 hash 与构造 hash 不同”，已按 pieces/标题校验补挂成功，并把十二站加入 hash 改写白名单；ptsbao 的 `source_sel` 二级分类也已按 type 父类 + 标题自动填对；hdbao 首次实发还暴露 `autopost --limit` 只数 Posted、不数 `posted_unresolved` 的问题，已修；itzmx 的 torrent 文件上限为 `266,240 bytes`，改用《Liar Game》小种后才打通。2026-11-23 发布检查新增 `titleNoCjk`、`requireImages`、`descrOrder`，并让门禁读最终提交的简介（剪死图/转 BBCode 之后），藏宝阁、熊猫高清已启用；2026-11-24 ubits、tey、麒麟因审核退回补开 `pruneDeadImages` + `requireImages=2`。

还没完成：

- 用更多真实站点跑完整链路，覆盖“站上已有 / existed / 下载被拒 / 校验失败”等分支；
- **三条“站上已发、qB 未挂回”已补齐**（2026-11-24，详见 `SITES.md` 2.3）：pthome `284701`、nanyang `226159`、ubits `379266` 三站加入 hash 改写白名单后，用 `bsend pull` 把站点种子下回来挂进 qB，qB 校验 100%、只挂单站 tracker、状态 `seeding`。站上 hash 与构造 hash 的不同点（具体改了哪个 info 字段）仍未逐字节核对。
- **hdfans `287791` 已核实**（2026-11-24）：就是《伪装者》同一条，qB 里 `b1e600a6…` 校验 100%，覆盖记录 `reseeded`，没有重发。
- **tjupt 已实发**（2026-11-25）：announce 地址定案 `tracker-public.tjupt.org`（https、带 passkey，已写进 `overrides.announceURL`）。CookieCloud 拉到的 `access_token`（2027-01-15 到期）恢复登录态，`gatecheck` 通过；真发《我们的父辈》25GB 成功，详情页 `https://www.tjupt.org/details.php?id=652794`，站上改写 hash/标题，按 pieces + 文件清单核对后挂回 qB，校验 100%，页面等审核。同批 274GB《波洛全季》合集上传 120 秒超时、放宽到 300 秒仍回 HTTP 200 空正文（站上无新条目），属于 tjupt 后端处理超时，重试仍会空回包，要发得先拆小或换内容。站上已有 `416154`（FLAC/DDP5.1）与 `236519`（同名 FRDS 合集，pieces 与本地不同），属实不同内容，不算重复。
- **audiences**：判重检索被人机验证拦住，程序按“未确认重复不上传”中止。浏览器里过了验证也救不了无头请求：cookie 里没有 `uid/pass` 类鉴权字段，直连会被跳 `login.php`。2026-11-24 晚 Kimi WebBridge 可行性实验通过：驱动本机真实浏览器，audiences 已登录 `Schalkiii`；页面内 `fetch('/torrents.php?search=…')` 返回 200、命中 2 个 `details.php?id=`、无人机验证。代码已接入程序。2026-11-25 实测卡点：Kimi 能选中已打开的 audiences 标签页，但浏览器把页面判为 `document.visibilityState=hidden`，Turnstile 不生成 iframe、token 一直为空；显式 `turnstile.render` 也没有 token。需要把该标签页切到前台让页面可见后重试，程序会明确报“标签页在后台”，不把验证页当站内没有。
- **qingwa 的 Poirot 合集**：不是“回包未识别”，回包是 `torrent_too_large` 表单（自动 submit 到 `offers.php?add_offer=1`），站点要求改走候选入口；程序记 `pending_offers`（待走候选入口），不算失败、不自动重试，`bsend status` 单列“待跟进”，等人去候选页提交（2026-11-24 已真跑复现，覆盖记录与审计都落这个新状态）。
- 站点审核的结论已由回访落进覆盖记录（2026-11-24 晚，`bsend followup --all` 限定五站实跑，14 条详情页全部打开、0 条打不开）：藏宝阁 43994 详情页审核图标已标“通过”，审核已过，格子仍是 `reseeded`，不用动；tey 623 仍标 `title="未审"` → `pending_review`；麒麟 479362 横幅仍写“审核不通过，原因：缺少海报或截图（图片少于 2 张）” → `review_rejected`；熊猫 141276 详情页报“没有该ID的种子” → `gone_from_site`，重提的那版没留在站上，qB 里那条还挂着 tracker。之后不用人工盯：自动发种每轮开头会回访（已用 `autopost --limit 0` 实跑验证，看了 3 条、没发任何东西），审完自动挂回。
- **图片类的审核退回已处理（2026-11-24 深夜）**：ubits 379266 站内信判“海报与截图均无法访问”，简介 9 张图全是已失效的 `i13.tietuku.com`；同一条内容的 tey 623 带着同样的死图、只是还在“未审”；麒麟 479362 判“缺少海报或截图”，实际 7 张图全不可达（豆瓣海报防盗链 418 + `img.pterclub.com` TLS 失败）。三条都已换成 imgbox 新图并提交（ubits 1 海报 + 8 截图、tey 同一条 9 张、麒麟 1 海报 + 6 截图），详情页复查旧图站点 0 处、imgbox 张数对上；ubits/麒麟页面仍挂着“不通过”，站点没有用户侧重提入口，等管理复审，程序不重发、不私信。覆盖记录对应用 `scripts/set-cell-note.py` 写明了“已换图、等复审、别重发”，回访继续盯。
- 死图重传现在是半自动流水：`scripts/fetch-descr.py`（取原简介）→ 本地备图（海报带豆瓣 Referer、截图用 cv2 从正片抓）→ `scripts/imgbox-upload.py`（传图拿直链）→ `scripts/swap-descr-images.py`（按出现顺序 1:1 换链接，BBCode/HTML 都支持）→ `scripts/edit-seed.py`（演练后提交）；发布前门禁会先剪死图/拦残图。尚未接成发布前自动重传（要能自动找海报才行）。
- **图门禁改成代码硬规则（2026-11-24 晚）**：剪死图不再读配置，所有站点上传前无条件逐图探测、剪掉死图；要图的站有硬性最低图数（`gates::image_floor`：藏宝阁/优堡/太乙/麒麟 3 张，熊猫 4 张，2026-11-25 新增 ptlgs 4 张 = 1 张海报 + 3 张截图），配置里写 `requireImages` 也会被覆盖。真实配置里的 `pruneDeadImages` / `requireImages` 键已删。单测改成验证硬编码与配置不可覆盖。
- **熊猫 141276 查清（2026-11-24）**：《星球大战9：天行者崛起》UHD BluRay 1080p 单文件 11.56G（https://pandapt.net/details.php?id=141276 ）。站内信两条：第一次被 NoCaps 判主标题含中文、简介顺序不合规；重提的那版被系统当“候选种子”，24 小时内没做种自动删除——不是审核不过被删。qB 里那条还挂着（tracker 报 `torrent not registered`）。2026-11-24 晚曾暂停熊猫发种；**2026-11-27 已闭环跑通并恢复**：141840 真发一条、挂回 qB 校验 100%，见 7.9。
- **上传后立刻挂回改成硬步骤（2026-11-24 晚）**：上传成功后立即下载站点 `.torrent` / 核对分片 / 挂进 qB，站点刚建种时常见的 `torrent not registered` 固定重试 4 轮、每轮 15 秒，仍失败才落待人工；这条没有配置开关，适用于所有站点。

### 3.2 文档里的站点数据

`SITES.md` 的 148 站表来自配置和上一次表单检查，不是实时状态。站点改版、关站、权限变化后要重新生成，不要拿旧表当现在能不能发的依据。

## 4. 还没做的

### 4.1 发布前再确认一次（已完成 2026-11-25）

真要发某一条之前，程序的 `reseed.rs` 第 2.5 步会先查一次目标站：

- 只对“这一轮真要发”的条目查；
- 每条最多查一次；
- 查到站上已有，不重复上传，改为下载目标种子挂回 qB；
- 搜索本身失败（网络、登录、限流）就中止这条，按失败冷却设置决定要不要下一轮再试，不盲发。

`e2e_duplicate_hit_pushes_target_torrent_to_downloader` 已经覆盖“命中后下载目标种、pieces 比对、挂回 qB”这条路径。2026-11-25 真实命中已出现：sbpt 七条经 `existed` 路径处理，其中 21764 先被旧同 hash 判断误记、后按 qB progress/tracker 复核为做种，其余下载目标种并校验 pieces 后挂回；详情页作者都是本站账号 `Schalkiiii`，不是别人发的可辅种（见 `SITES.md` 2.5.1）。这条“真实命中样本待跑”可以勾掉。

### 4.2 上传额度按结果分开算（已完成 2026-11-23）

原问题：旧口径下“站上已有”“重复”“失败”也可能消耗当轮上传次数，热门站查 10 次全是重复，一条也发不出去。

现在 `autopost` 在 `posted`、`posted_verifying`、`posted_unresolved` 和本次新上传后的 `pending_review` 上都会 `posted_today += 1`；旧条目判重、`blocked`、`failed`、`pending_offers` 等不计入。`parse_audit` 用同一口径，日限额只算真正发出上传请求的条目。

注意：这里的“额度”是**发布额度**，不是上传请求总预算；全局 `roundBudget/uploadBudget` 仍会拦截所有真正的上传动作，两者不冲突。

### 4.3 判重和发后定位

- 上传回包里的详情页 id 不可信，已经出过“站上已发、本地判失败”。
- 发后定位缺陷已修（2026-11-23）：`extract_posted_links` 不再取第一条链接，而是按 id 配对详情/下载；最终跳转是详情页时优先用它；多个链接对不上时两个都不用，转 `posted_unresolved`；`userdetails.php` 不再被当成种子详情。无链接时再按名称 + 总大小检索，避免同名不同版本抓错。
- 挂回前校验已补（2026-11-23）：新发种下载回来的 `.torrent` 默认必须与上传构造的新 hash 相同，pieces 必须与本地源种一致，否则拒绝挂回；下载/挂回失败不再记失败，落 `posted_unresolved`，判重路径落 `existed_unresolved`。
- 站点改写种子元信息的例外（2026-11-23）：ptba、cspt、dubhe、ptsbao、crabpt、hdbao、tey、oshen、ptfans、itzmx、railgun、lemonhd 实机确认站上 hash 与构造 hash 不同，pieces 和 `info.name` 一致；当时按白名单放行。2026-11-24 又加入 pthome、nanyang、ubits。**现行放行条件已改成 pieces + 文件清单一致，不再要求 hash 或标题相等，也不再看白名单**；白名单只用于日志标注“已实测改写”，补挂命令不设期望 hash。
- announce 别名已补（2026-11-23）：baozi、novahd、xingyunge、ptlgs、pthome、agsvpt、cspt、tey 加了站点别名，`www.` 与裸域也归一化；cspt 的 `tracker.cspt.cc`、tey 的 `tracker.tey.cc` 都是“页面域和 tracker 域后缀不同”的例子，tey 不补别名会被误判成 qB 覆盖 0。2026-11-24 又补了 qingwa 的 `tracker.qingwapt.org`。
- 详情页大小解析纠偏（2026-11-24）：`4e3a8b1` 为了补 0.01 显示余量，把大小解析放宽成“任意位置的数字都试”，又留着缺单位按 B 算的旧逻辑，结果“上传于 2026.11.23”“做种 12”这类计数被当成字节数；标准 NexusPHP 的大小又和类型、媒介挤在同一格（超过 40 字）根本取不到。两条路都指向同一个后果：发后定位、源站检索把正确候选判成“大小不符”跳过。现在只认“数字 + 显式单位”，优先取以“大小 / Size”开头的单元格，再退回“整格只有一个带单位大小”的短单元格，MediaInfo、文件列表、页眉账户统计都跳过；取不到就不参与大小比对。用 `Tests/BoxSendTests/Fixtures/` 里 7 张真实详情页做了断言。
- 详情页标题比对前先裁掉站点角标（2026-11-24）：`[免费] 剩余时间：23时59分钟` 这类后缀不是标题正文，不裁会把真重复判成“标题不符”。同日又修了裁的位置：原来按内置角标表的顺序裁，`X [2X] [Free]` 会留下 `X [2X]`；现在裁在标题里最早出现的那个角标上。
- 选 announce 与校验 `overrides.announceURL` 的 host 口径统一（2026-11-24）：这两处原来写的是“相等或以 `.host` 结尾”，和“已在做种预筛”的 `host_matches` 不是一套；站点地址带 `www.` 时（如 `www.pthome.net`）会把自己的 `t.pthome.net` 当成别站，没内置别名就报“不在 announceHosts 里”。现在三处都走 `host_matches`。
- 新站字段补齐（2026-11-24）：tjupt 剧集分类的 `cname/ename/specificcat`（上传页静态 HTML 里没有，是分类页动态插入的）、ubits 的 `source_sel[4]`（地区）/`team_sel[4]`（`Other`）都能自动填；不补会被 `takeupload.php` 直接拒绝。2026-12-01 又补了 `specificcat` 的国家推断：先认站点快捷标签，再按简介“产地/国家/地区”行取国家，最后才落“其他”；同天补上电影分类 `401` 的必填 `district`，只按简介产地行取值。
- 站点判定“种子过大”有了明确归宿（2026-11-24）：青蛙（qingwa）的 Poirot 合集回包不是未知页面，而是 `torrent_too_large` 表单自动 submit 到 `offers.php?add_offer=1`，即站点要求改走候选入口。`extract_upload_error` 现在识别这类回包并给出中文原因，`submit_upload` 命中时把覆盖记录落 `pending_offers`（待走候选入口）而不是记失败或当已跳过：不入队重试，但 `status` / `audit` 单列出来给人跟进；候选表单不代填。
- 上传步骤单独放宽超时（2026-11-24）：所有站点共用的 30s 超时对 `takeupload.php` 不够（北洋园连挂两次），现在只给上传这一步 120s，列表/检索仍保持 30s，避免把整站超时整体拉长。
- “等站点侧动作”不再当已跳过（2026-11-24）：新增覆盖状态 `pending_offers`（待走候选入口）与审计词 `pending_offers`；`bsend status` 单列“待跟进（等站点侧动作，程序不自动重试）”，`bsend audit` 合计带“待走候选”数量。这类记录不入队重试、也不算失败。
- 发种失败冷却默认关闭（2026-11-24）：`CoverageSettings.backoff_hours` 默认 0，可由 `assist.backoffHours` 显式打开；拦截与失败共用一个窗口，日志与 GUI 诊断页同步改成“冷却”口径。默认关闭的理由：手动跑一轮由人决定重试，机器不该替人压着。
- 文档口径统一（2026-11-24）：正文不再把命令名当动词/术语，先讲做什么再给命令；AGENTS.md 补了这条规则。同日把 `bsend reattach` 改名为 `bsend pull`，旧名留作隐藏别名。
- 手工挂回入口：`bsend pull --site <id> --url <详情页>`，可用 `--key` 指定内容；不接受本地构造的 `.torrent`，`--file` 只接受已经从站点下载的种子，避免挂上站点没通过的废种。
- “等站点审核”做成机器可跟踪（2026-11-24）：新增覆盖状态 `pending_review`（等站点审核）、`review_rejected`（站点审核没过）、`gone_from_site`（站上已找不到）；发种时站点不给下载且提示是审核没放行、或页面标着未审 / 不通过，就落对应格子，不做站内检索兜底、不记失败、不重发。新命令 `bsend followup` 回访详情页，自动发种每轮开头也跑一次：审完了自动把站点种子下回来挂进 qB，没过就记原因，站上没了就记下来。页面标记按真实页面样本写（tey `title="未审"`、麒麟“审核不通过，原因：缺少海报或截图”、藏宝阁 `title="通过"`、熊猫“没有该ID的种子”），五张真实页面离线核对全部识别正确；判断顺序改成“明写的压过含糊的”，导航项“审核中心”不再被当成“审核中”。`bsend status` 的待跟进按类逐条点名，`bsend audit` 带“待跟进”一行，GUI 图例补齐。
- hdvideo 78856、qilin 479362、panda 141276 三条历史结果已补挂完成，qB 校验 100%；qilin 站点仍显示审核不通过，2026-11-24 已把简介里 7 张不可达图换成 imgbox 图并提交，等复审（不影响做种）。

### 4.4 旧“没有”记录不再新增（已完成 2026-11-27）

新流程已经不依赖这些记录，旧扫描路径的“不落结论”分支也已停写 `miss`：

- `coverage.rs` 的 `reseed_arm` 里，转种臂关闭、站点暂停、源种带禁转标记三种情况改发 `Event::ItemSkipped`，不再写 `CoverageStatus::Miss`；理由写清“本轮不落站点结论（不新增没有记录）”。
- 源种检索本身确实找不到（`ResolveOutcome::Miss`）仍写 `SourceRecord::miss` 并落 `WaitSource`，这是“源种负缓存”，不是“内容 × 站点没有”；旧记录保留，不主动清空。
- 回归：`cargo test -p bsend --lib coverage::` 26 条通过；全量 527 条通过。

### 4.5 拆分 `reseed.rs`（已完成 2026-11-27）

`reseed.rs` 从 11,889 行降到 3,585 行，只保留共享类型、标题/简介解析和主流程编排；按职责拆成：

```text
reseed/form.rs      上传表单解析、字段构造、分类/图片/区域/站点规则（2,485 行）
reseed/audit.rs     发布前检查、官方预审、审阅结论（753 行）
reseed/upload.rs    构造并提交上传、上传失败回包解析
reseed/post.rs      发后定位、详情页核对、挂回结论
reseed/tests.rs     原 168 条 reseed 测试整体移出（3,433 行）
reseed/title.rs     标题角标裁剪与标题归一化
```

CLI 侧 `main.rs` 从 2,380 行降到 129 行，只留 `main`、连接 qB、构建适配器；`cli.rs` 放参数定义，`commands.rs` 放全部 `cmd_*` 和格式化辅助（1,998 行）。拆分只移动代码，不改行为；当时全量 533 条通过，后续新增语义修复用例后到 535，当时为 536 条；`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。`reseed.rs` 剩余 3.6k 行是主流程编排和共享解析，继续硬拆收益低于回归成本，暂不再拆。

### 4.6 MSRV 与覆盖率 CI（已完成 2026-11-27）

- `rust/Cargo.toml` 声明 `rust-version = "1.88"`。1.82 会撞上依赖的 edition 2024（`cpufeatures 0.3.1`），1.85 又不够 `cookie_store`、`icu_*`、`time` 的 1.86/1.88 要求；1.88 是当前依赖树的真实下限。
- 本地 `cargo +1.88.0-x86_64-pc-windows-gnu check -p bsend` 通过。Windows MSVC 工具链在本机没有 `link.exe`/Windows SDK，1.88 的 MSVC 目标无法链接；CI 的 MSRV job 跑在 Ubuntu，不依赖本机 MSVC。
- `.github/workflows/rust.yml` 新增 `msrv` job（1.88.0，`cargo check -p bsend -p bsend-cli`）和 `coverage` job（stable + `llvm-tools-preview` + `cargo-llvm-cov --workspace --exclude bsend-gui --lcov`，上传 `lcov.info`）。本地 Windows GNU 仍缺 profiler runtime，不能跑 `cargo llvm-cov`；覆盖数字以 CI artifact 为准，不伪造百分比。2026-11-27 从 CI artifact 读到行覆盖 79.87%，门槛设为 77；同日晚 qB 分页补丁后 run #115 为 17,058/21,235 = 80.33%。

### 4.7 拆分 `sites/nexusphp.rs`（已完成 2026-11-27）

`sites/nexusphp.rs` 从 2,886 行降到 1,834 行，保留站点定义、`impl NexusPhp`、复审逻辑和测试；按职责拆出：

```text
sites/nexusphp/text.rs    文本工具、实体解码、下载提示表单（231 行）
sites/nexusphp/search.rs  查询词逐级放宽、名称判定、归一化（235 行）
sites/nexusphp/detail.rs  结果页/详情页解析、大小/上传者/审核标记（1,127 行）
sites/nexusphp/upload.rs  页面请求重试、限流/拦截页识别、站点提示页（119 行）
```

拆分只移动代码，不改行为；拆分时全量 565 条、`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。

### 4.8 后续优化（r3 审计给出；P1、P2 已完成，P3 代码项已完成，清场待确认）

- **P1 qB 种子列表分页（已完成）**：`qbittorrent.rs` 新增 `all_torrents()`，按 `limit=50000&offset=` 满页继续取，`list_torrents`、`existing_hashes`、`announce_for_hosts`、`all_tracker_urls` 全部改走分页；新增假服务端 50,001 条用例 `existing_hashes_pages_past_the_50000_item_limit`。当前 42,470 条真实 `bsend status` 已跑通；当时 536 条测试、fmt/clippy 记录见 2026-11-27 测试报告，证据日志已随 `artifacts/` 清场删除。
- **P2 真站只读巡检脚本（已完成）**：新增 `scripts/live-smoke.ps1`，只读查 city13/hdvideo/pthome 的详情页、tracker、上传量、审核标记，不发布、不挂种；配合 `doc/OPERATIONS.md`。详见 r3 S2。
- **P2 覆盖率落盘基准（已完成，2026-11-29 复测）**：用 `rust/crates/bsend/examples/coverage-bench.rs` 测真实 `coverage.json`。2026-11-29 文件 23,032,563 bytes、3,388 段内容，三次测得 `load_ms` 64–77、`save_ms` 61–77，峰值仍按 11-27 实测约 81.2 MB 量级；加载加保存远低于一轮总时长的 5%，**不分片、不改增量写**。初测数据、再分片阈值见 `doc/COVERAGE-BENCH-2026-11-27.md`，当时证据日志已随 `artifacts/` 清场删除。
- **P3 剩余生产路径 `unwrap/expect`（已完成，2026-12-01 复核）**：r3 S5 列出的生产路径已清理；本轮又去掉 `index.rs` 刚赋值后的 `unwrap` 和 `report.rs` 的跨段 `expect`。剩下的是固定选择器 `Selector::parse("a").expect(...)`、GUI 启动失败提示和示例程序，属于已知且可接受的边界，不再重复排期。
- **P3 清场与分支（已完成，2026-12-01）**：`artifacts/` 按用户明确确认整目录删除；当前只剩 `.ruff_cache/`、`.workbuddy/`、`rust/target/` 三个忽略目录。删除前 692 个文件、90.28 MB；三个 `reseed.rs` 备份、根目录 47 个一次性文件和 `main`/`rust/coverage` 分支此前已经不存在。历史证据引用保留在按日期报告里，不再当作现役路径。

## 5. 已知问题

### 5.1 站点适配

- **ptlgs**：上传页把海报、截图放在独立字段 `cover` / `screenshots`，页面写明“至少需要 3 张原始截图”。2026-11-25 查看已发布 `115117`、`115313`，详情页 `ktorrentcover` 是 `<img src=''/>`、简介 0 张图，说明旧版 Rust 没填独立字段；已补 `posterField` / `screenshotField`，从最终简介按顺序抽图填字段，并把 ptlgs 最低总图数设为 4 张（1 海报 + 3 截图）。2026-11-25 用《苦月亮》真发一条 `115350`（https://ptlgs.org/details.php?id=115350 ）验证：详情页 `ktorrentcover` 有海报、`ktorrentscreenshots` 有 3 张截图，qB 校验 100%，站点标“未审”；这条是有图源的真实样本，不是只跑单测。
- **sbpt**：2026-11-25 核实 21764、21767、21768、21780、21782、21783、21784 七条详情页作者都是本站账号 `Schalkiiii`。`existed=1` 只证明同 `info hash` 判重，不能说明是谁先发；21764 曾被旧同 hash 判断误记，后按 qB tracker/progress 复核为做种，其余已下载目标种、校验 pieces 后挂回。Aquarela、The Intern 仍缺“中字”标签，需人工补。
- **hdvideo**：必填项已补（`region_sel[4]=2`、`style_sel[4][]=6`），站上已发布 78856；发后定位取错旧种 14469（缺陷已修）。2026-11-23 已手工补挂 78856，qB hash `dd7f6097…` 校验 100%。2026-11-27 晚实发 79168（《人民的名义》），挂回 100%；2026-11-27 21:00 复查主 announce `status=2`、`tracker.hdvideo.top` `status=4`（stream truncated），0 peers/0 上传，站点未审；覆盖格按新发种语义记为 `reseeded`。
- **luckpt**：2026-12-01 自动截图用真实草稿验过两条：`Murder.by.Death` 保留源站首图作海报、另抽 3 张 4K 截图，Pixhost 直链可访问，LuckAudit 预审 100/100；`About.Kim.Sohee` 源简介没有可用首图，豆影海报 + 4 张截图，图片正常，但 LuckAudit 报“未选择任何标签”未通过，说明这条缺的是站点标签不是截图。BDRip 的媒介档仍是 `Encode(7)`。旧结论“截图数量不足”已不成立。
- **qingwa**：未覆盖的是成人合集和多片合集，属于内容黑名单范围，不是适配器故障。
- **haitang**：只有曲艺、有声书类目，和影视范围不匹配，已移出白名单。
- **haoxue**：Next.js/Flux 单页应用，静态上传页拿不到，需要按前端接口重做，已移出白名单。2026-11-27 走站点接口真发一条 23943（待审，见 7.9）；长期维护浏览器流程还是每次人工，待决定。
- **agsvpt**：2026-11-23 当时提交域和登录域不一致，返回“你没有该权限”；2026-11-26 复核上传页表单完整、无权限拒绝字样，2026-11-27 已启用并进白名单（`team_sel` 兜底 Other=22）；546963 修海报顺序后 2026-11-29 页面已无禁止/审核标记、确认做种，覆盖 `reseeded`。
- **ptba / cspt / dubhe / ptsbao / crabpt / hdbao / tey / oshen / ptfans / itzmx / railgun / lemonhd**：2026-11-23 首次实发（hdbao 2 条，其余各 1 条）并挂回成功；十二站都会改写种子元信息，站上 hash 与构造 hash 不同，已加入 hash 改写白名单。cspt 另有 `tracker.cspt.cc` 别名，tey 另有 `tracker.tey.cc` 别名；dubhe 判重搜索偶发 30 秒超时；ptsbao 的 `source_sel` 是二级分类，已按 type 父类 + 标题自动填；crabpt 此前候选源站 `hdfans` 502，被失败冷却挡住，改走 `hdsky` 源后成功；hdbao 的 `autopost --limit` 计数缺陷已修；tey 表单没有 Blu-ray 媒介档，蓝光/Remux 源会被门禁拦，HDTV/WEB-DL 可发；oshen 前两次站点抖动，第三次才恢复；ptfans 此前上传页/判重超时，恢复后一次通过；railgun、lemonhd 上传回包都没给详情链接，按详情页补挂成功。
- **itzmx**：站点 torrent 文件上限 `266,240 bytes`，大合集/大剧包会被拒；改用 `ubits` 源的《Liar Game》小种（源种 96,934 bytes）首次实发 `13134` 并挂回，qB 校验 100%。后续给该站选种先看 `.torrent` 文件大小，不要只看内容体积；详情页没有“完结/中字”标签，发布后人工补。
- **pthome / nanyang / ubits**：2026-11-24 首次上传成功（`284701` / `226159` / `379266`），站上 hash 与构造的不同，三站已加入 hash 改写白名单，把站点种子下回来挂进 qB，校验 100%。ubits 的 `source_sel[4]`、`team_sel[4]` 不补会被拒，现已自动填。
- **hdfans**：`287791` 已核实是《伪装者》同一条，qB `b1e600a6…` 校验 100%，覆盖记录 `reseeded`，未重发。
- **tjupt**：动态字段已能填；announce 定案 `tracker-public.tjupt.org`（写进 `overrides.announceURL`）；CookieCloud 拉到的 `access_token` 已恢复登录态（2027-01-15 到期），`gatecheck` 通过。2026-11-25 真发 25GB《我们的父辈》`652794` 成功并挂回 qB（校验 100%）；2026-11-29 管理员审核通过，并把主标题 `[其他]` 改成 `[德国]`；根因是 `specificcat` 旧逻辑落兜底“其他”，2026-12-01 已改为按简介产地行取国家并补回归测试，覆盖 `reseeded`；同天把电影分类 `401` 的必填 `district` 也接进规则。274GB《波洛全季》合集 5 分钟仍空回包、站上无条目，重试仍会空回包，要发得先拆小或换内容。
- **audiences**：判重检索被人机验证拦住，且无头 HTTP 复用不了浏览器会话；Kimi WebBridge 复用浏览器登录态已接入程序，但 2026-11-25 实测浏览器把标签页判为 hidden，Turnstile 不渲染 iframe、token 为空。需把标签页切到前台再试，不盲发。
- **qingwa**：announce 别名已补；《知否》回包“已存在！”且 qB 已在做种；Poirot 合集被站点判 `torrent_too_large`（要求走 `offers.php` 候选），记 `pending_offers`（待走候选入口），不自动重试、`status` 单列待跟进；《伪装者》发 `208575` 并挂回，校验 100%。

### 5.2 工程

- ~~配置测试的临时目录按进程号共用，偶尔互相干扰~~（2026-11-27 已修：按测试线程隔离，同一测试内多次 `write_temp` 仍共享目录）。
- ~~部分临时目录只用进程号做前缀，同一进程并发跑测试可能撞名~~（同上，`write_temp_isolated` 改成 `test_dir().join(tag)`）。
- 界面的自动化测试仍偏少：13 条纯状态测试已覆盖状态文案、配色、计数和配置路径（见 `AUDIT-REPORT-2026-11-27.md` S7）；按钮可用性和真实窗口渲染仍靠手工。
- 旧版 `startup.log` 已没有程序写，文件也已不存在（2026-11-27 复核）；`rust-embed 8.7.0` 是 GPUI 的传递依赖（`gpui_util`），不是本项目主动降级，Cargo.toml 没有它的版本声明，不需要恢复或补降级说明。

## 6. 风险

- **qB 有 tracker 不代表站上一定还在**：站点删种、账号被禁都会出现。发布前再确认一次是兜底。
- **qB 没 tracker 不代表一定没发过**：站上可能有，只是本地没挂。确认命中后要转人工核对，不能当失败。
- **改写种子可能泄露 passkey**：tracker 只能取目标站配置里的地址，日志要脱敏。
- **旧“没有”记录可能误导**：新流程不读它们；迁移期不要拿旧覆盖率高低下结论。
- **并发改同一批发种逻辑会互相覆盖**：`reseed.rs` 已拆开，单种子/单站点改造主要落在 `reseed/form.rs`、`reseed/upload.rs`、`sites/nexusphp/`（`search.rs`、`detail.rs`、`upload.rs`）。这些文件同一时间只让一个执行者改；并行任务先按 `affected_files` 查交集，有交集就串行。

## 7. 全部站点全自动差距评估（2026-11-26 实测）

### 7.1 口径与证据来源

- 证据：`bsend-batch-2026-11-26.md`（74 次真实上传尝试、覆盖 37 站）、当天 `auto-audit.jsonl` 与 `reseed-log.jsonl`、`boxsend.json` 的白名单/暂停名单、`SITES.md` 历史记录。本轮没有再跑会写覆盖记录的命令，结论只对上述只读材料负责。
- **"能全自动"必须有完整链路证据**：上传成功 → 从站点把种子下载回来 → 按 pieces 指纹和文件清单核对 → 挂进 qB 校验 100%。页面还标"未审"的算 `pending_review`，由 `bsend followup` 机器回访收尾，不算人工兜底。
- 没有本轮或历史完整链路证据的，一律标"未验证"，不按"代码看起来支持"推断。
- 配置现状（2026-11-27）：白名单 `autoReseedSites` 46 站（gtk 临时加入等发布窗口）；`sourceSites` 里启用扫描 101 站；其余是源站、暂停站、无权限站、动态表单站、连不通站、类目不符站、关站站和还没接适配器的外文站。

### 7.2 白名单 46 站逐站矩阵

> 下面这张表是 2026-11-26 批次的逐站结论；2026-11-27 新进白名单的 panda、iloli、muxuege、fenghuang 与临时加入的 gtk 见 7.9，agsvpt 见 7.8。

判定分四档：**能全自动**（链路已打通）、**需补适配**（代码/配置缺口，修了能发）、**站点侧限制**（程序改不了，只能半自动或人工兜底）、**未验证**（没有完整链路证据）。

| 站点 | 本轮实际结果 | 判定 | 判定依据（可核对的证据） |
| --- | --- | --- | --- |
| baozi | 2 条已提交、已挂回，等审核 | 能全自动 | 83868 https://p.t-baozi.cc/details.php?id=83868 ；83869 https://p.t-baozi.cc/details.php?id=83869 ；均 `pending_review`，回访收尾 |
| cangbao | 1 条已挂回等审核；1 条已有条目复核 404 | 能全自动 | 44240 https://cangbao.ge/details.php?id=44240 已挂回；1674 下载种子 HTTP 404，未判其他版本 https://cangbao.ge/details.php?id=1674 |
| dragonhd | 1 条已做种；1 条判重检索超时 | 能全自动（超时重试已落地，真站未复测） | 49038 https://www.dragonhd.xyz/details.php?id=49038 已做种；War 检索 `torrents.php?search=…` 30 秒超时后中止，未盲发；2026-11-27 已加自动重试，单测过，真站复测未做 |
| hdtime | 2 条已做种 | 能全自动 | 239557 https://hdtime.org/details.php?id=239557 ；239558 https://hdtime.org/details.php?id=239558 |
| hdvideo | 1 条已挂回等审核；1 条 `existed=1` 线索未核实；1 条被 G2 拦 | 能全自动 | 79086 https://hdvideo.top/details.php?id=79086 已挂回；74646 线索 https://hdvideo.top/details.php?id=74646&existed=1 未能定位核对 |
| kufei | 2 条已做种；1 条被 G2 拦 | 能全自动 | 142311 https://kufei.org/details.php?id=142311 ；142312 https://kufei.org/details.php?id=142312 ；被拦条目的 `medium_sel` 选档待补 |
| lemonhd | 2 条已做种 | 能全自动 | 49207 https://lemonhd.net/details.php?id=49207 ；49208 https://lemonhd.net/details.php?id=49208 |
| ptcafe | 2 条已做种 | 能全自动 | 137339 https://ptcafe.club/details.php?id=137339 ；137340 https://ptcafe.club/details.php?id=137340 |
| ptlgs | 1 条已挂回等审核 | 能全自动 | 115362 https://ptlgs.org/details.php?id=115362 ；历史 115350 已验证独立 `cover`/`screenshots` 字段填得对 |
| ptsbao | 1 条已做种；1 条被 G2 拦 | 能全自动 | 135848 https://ptsbao.club/details.php?id=135848 ；被拦条目 `medium_sel` 选档待补 |
| pthome | 1 条已有并做种；1 条"已存在！"旧版记失败 | 能全自动（回包识别已落地，待实测） | 272549 https://www.pthome.net/details.php?id=272549 已自己做种；War 回包"已存在！"旧版落 `failed`，2026-11-27 已补精确提示识别，真实回包未复测 |
| qingwa | 1 条已挂回，后续审核通过 | 能全自动（大合集走候选入口属站点侧限制） | 208804 https://qingwapt.com/details.php?id=208804 ；Poirot 合集 `torrent_too_large`，记 `pending_offers`，候选表单不代填 |
| sbpt | 1 条命中已有 | 能全自动 | 21768 https://sbpt.link/details.php?id=21768 ；历史七条详情页作者均为本站账号，已做种或校验 100%（见 `SITES.md` 2.5.1） |
| shuioudao | 2 条已挂回等审核 | 能全自动 | 72641 https://sewerpt.com/details.php?id=72641 ；72642 https://sewerpt.com/details.php?id=72642 |
| tangpt | 2 条已挂回等审核 | 能全自动 | 74000 https://www.tangpt.top/details.php?id=74000 ；74001 https://www.tangpt.top/details.php?id=74001 |
| xdy | 2 条已做种 | 能全自动 | 8073 https://xdypt.vip/details.php?id=8073 ；8074 https://xdypt.vip/details.php?id=8074 |
| crabpt | 2 条已挂回等审核 | 能全自动 | 241256 https://crabpt.vip/details.php?id=241256 ；241257 https://crabpt.vip/details.php?id=241257 |
| cyanbug | 2 条已挂回等审核；首轮 TLS 断连后重试成功 | 能全自动（偶发连接抖动） | 105724 https://cyanbug.net/details.php?id=105724 ；105725 https://cyanbug.net/details.php?id=105725 |
| dubhe | 2 条已做种 | 能全自动 | 55806 https://dubhe.site/details.php?id=55806 ；55807 https://dubhe.site/details.php?id=55807 |
| hdbao | 1 条已做种；1 条命中已有 | 能全自动 | 54876 https://hdbao.cc/details.php?id=54876 ；54657 https://hdbao.cc/details.php?id=54657&existed=1 |
| nanyang | 2 条已做种 | 能全自动 | 226318 https://nanyangpt.com/details.php?id=226318 ；226319 https://nanyangpt.com/details.php?id=226319 |
| novahd | 2 条已做种 | 能全自动 | 227797 https://pt.novahd.top/details.php?id=227797 ；227798 https://pt.novahd.top/details.php?id=227798 |
| oshen | 2 条已做种 | 能全自动 | 57273 http://www.oshen.win/details.php?id=57273 ；57274 http://www.oshen.win/details.php?id=57274 |
| railgun | 2 条已做种 | 能全自动 | 60808 https://bilibili.download/details.php?id=60808 ；60809 https://bilibili.download/details.php?id=60809 |
| ubits | 1 条已做种 | 能全自动 | 379934 https://ubits.club/details.php?id=379934 ；图床黑名单（imgbox 拒、必须 pixhost）规则已落地 |
| xingyunge | 2 条已挂回等审核 | 能全自动 | 192758 https://pt.xingyungept.org/details.php?id=192758 ；192759 https://pt.xingyungept.org/details.php?id=192759 |
| ptba | 本轮无缺口条目，没有可发内容 | 能全自动（历史证据） | 历史 106718 https://1ptba.com/details.php?id=106718 已发布并挂回、校验 100%；本轮源站本身，缺口已被覆盖 |
| audiences | 2 次上传失败，通用"上传失败！" | 需补适配（叠加站点侧人工依赖） | 上传页是自定义 JS 表单，`type` 以隐藏值 `0` 提交，程序没有对应选档逻辑；判重检索还依赖真实浏览器前台渲染 Turnstile，后台标签页 token 为空（`kimi.rs` 已报"标签页在后台"） |
| longpt | 2026-11-29 已真发 51416，审核与做种均已确认 | 入口缺口已解决，51416 覆盖 `reseeded` | 旧审计“表单 action 落到 `bonusrain.php`”是抓页没带有效登录态；带登录态 `upload.php` 同时有捐款表单和 `takeupload.php` 真表单，已按程序新发 [51416](https://longpt.org/details.php?id=51416)，qB 校验 100%。站点自动审核因豆瓣 8.5 分未勾「高分」退审，已补标签 13；2026-11-29 08:15 页面无审核标记、同伴表看到 `Schalkiii` 做种、qB 累计上传约 4.75 GB，覆盖 `reseeded` |
| ptfans | 本轮未发：分类归到 H 漫区；源站详情页超时 | 需补适配 | Coraline 被自动归到"H漫(动漫、漫画)"区，分类映射错误；另一条源站 `carpt.net/details.php?id=198553` 请求超时 |
| ptzone | 1 条被 G2 拦（`audiocodec_sel` 未选）；1 条详情页复核超时 | 需补适配（超时重试已落地） | 112597 https://ptzone.xyz/details.php?id=112597 复核请求超时；2026-11-27 已加自动重试，单测过，真站复测未做；历史 190916 五项检查全过、发成过 |
| city13 | 2 条 HTTP 200 未识别失败；2 条被 G2 拦 | 需补适配 | 回包既不是详情页也不是错误框，程序认不出；历史 88256 https://13city.org/details.php?id=88256 是靠站内搜索人工兜底确认已发 |
| qilin | 1 条已发布但挂回失败；1 条同分片跳过 | 需补适配 | 480763 https://www.hdkyl.in/details.php?id=480763 站点种子带 `hdkylin.top` 非目标 tracker，按单站策略拒绝补挂，落 `posted_unresolved`；418978 https://www.hdkyl.in/details.php?id=418978 同分片跳过 |
| lajidui | 2 条已挂回等审核，但属安全集外误发 | 需补适配（候选范围失守） | 85084 https://pt.lajidui.top/details.php?id=85084 （人民的名义）、85085 https://pt.lajidui.top/details.php?id=85085 （伪装者）；批次备注：不在安全集内，未做人工核对 |
| luckpt | 1 条命中已有；2 条官方预审未过被拦 | 站点侧限制（半自动） | 61704 https://pt.luckpt.de/details.php?id=61704 ；G5 LuckAudit 官方预审未清零不发，程序代过不了预审，只能等条目自身过审 |
| cspt | 4 条中止：账号无发布权限 | 站点侧限制（权限缺失） | 审计 error："该账号无发布权限（页面提示含「没有发布种子的权限」）：https://cspt.top/upload.php" |
| itzmx | 2 次失败：通用上传失败；HTTP 403 | 站点侧限制（文件大小上限，403 待查） | 历史 13134 https://pt.itzmx.com/details.php?id=13134 小种发成；站点 `.torrent` 上限 266,240 bytes，大合集普遍被拒；本轮 Coraline 回 HTTP 403 是新现象 |
| tey | 1 条已挂回等审核；3 条被 G2 拦（蓝光/Remux） | 站点侧限制（HDTV/WEB-DL 可自动，蓝光不行） | 624 https://pt.tey.cc/details.php?id=624 已挂回；`medium_sel` 只有 WEB-DL/HDTV/DVDR/CD/Track，没有 Blu-ray，不能硬填 HDTV |
| tjupt | 2 次失败：大种子上传空回包 | 站点侧限制（体积门槛） | 历史 652794 https://www.tjupt.org/details.php?id=652794 25GB 单条发成并挂回；274GB 合集上传 5 分钟回 HTTP 200 空正文、站上无条目，重试仍空回包 |
| hdfans | 1 条被 G2 拦（`medium_sel` 未选） | 未验证 | 本轮没有新上传成功证据；287791、287874 是原种挂目标站 tracker、progress=1，不算程序发布；选档缺口待补后再验证 |

**矩阵小结（2026-11-26 批次口径）**：当时白名单 40 站里，26 站本轮链路打通、1 站有历史完整链路证据（ptba）；7 站需补适配；5 站受站点侧限制；1 站未验证。2026-11-27 新增四站结论见 7.9。

### 7.3 白名单之外的站点（101 站，按没启用的原因分组）

| 分组 | 站点 | 为什么没启用 / 能不能自动 |
| --- | --- | --- |
| 账号没有发布权限（站点侧，程序改不了） | btschool、carpt、chdbits、cmct、daxiangjiao、discfan、dstudio、ggpt、hdarea、hdhome、hdsky、hhanclub、hitpt、kamept、keepfrds、march、njtupt、okpt、playlet、pt52、pter、ptskit、siqi、tccf、tokyo、ultrahd、wtsakura、xingwan、zmpt | 上传页明示"没有发布种子的权限"；只有账号升级权限后才谈得上适配 |
| 权限待实证（旧"无权限"结论可能过时） | ~~agsvpt~~ | 2026-11-26 GET `upload.php` 返回完整上传表单、没有权限拒绝字样；2026-11-27 已启用并进白名单，见 7.8 |
| 动态/JS 上传界面，当前程序不支持 | hddolby、mypt、ptt、ttg、haoxue | 拿不到可解析的静态表单（自定义 JS、SPA、隐藏字段）；haoxue 是 Next.js/Flux 单页应用，要按前端接口重做。rousi 已单独接入 SPA 接口并实发 10571，见 2.12；iloli、muxuege、fenghuang 2026-11-27 已落地并实发，见 7.9；iloli 已定为二次元站，`allowedTypes=["动画"]` 硬拦，非动画不发；aling 源站 500、hdu 全站过载、xingtan 类目不符，见下两组 |
| 连不通 / 超时 / 403（网络或登录态） | hdclone、hudbt、u2、shadow、sunny、piggo、tu88 | 域名、TLS、连接超时或跳登录页；整站暂停，不写"站上没有"的记录。freefarm 的 `pt.0ff.cc` 与 `farmm.cc` 是镜像，维持 `pt.0ff.cc`，见 7.9；gtk 已配按站代理、临时进白名单等窗口，见 7.9 |
| 类目不符（不转影视） | haitang、kelu、vclib、nicept、ziran、soulvoice、musopia、dicmusic、xingtan | 只有曲艺、有声书、音乐、电子书类目；xingtan 是学术教材方向，影视无处归档（书籍/PDF 类目 11-27 手动发成一条 456304，见 7.9） |
| 已关站或换形态 | momentpt、ptlao、movie52、yinghua | 告别页、404 或域名解析失败 |
| 其他站点程序，适配器未接入、未验证 | aither、alpharatio、animez、anthelion、azusa、beyondhd、bitporn、blutopia、brokenstones、byr、clearjav、empornium、exoticaz、fappaizuri、filelist、generationfree、gpw、haidan、happyfappy、hdspace、hdtorrents、huno、iptorrents、jpopsuki、lst、milkie、monika、mteam、myanonamouse、nebulance、oldtoons、opencd、orpheus、ourbits、ptneko、sjtu、sportscult、tlf、torrentleech、yemapt、yzyy、zhuque | Gazelle / Unit3D / Blu / XBTIT / custom / Discuz / TNode / YemaPT / Haidan 等程序，当前只有 NexusPHP 上传链路；未测过，不推断能不能发 |
| 源站故障/过载 | aling、hdu | aling 三页全 HTTP 500（`cfOrigin;dur` 241/238/234 ms、`cfEdge;dur` 3–8 ms，源站报错，非 WAF）；hdu 四页都回 200 但都是 253–264 字节负载刷新壳；待站点恢复后复测 |

### 7.4 "需补适配"站按缺口类型归类

| 缺口类型 | 涉及站点 | 本轮证据 | 修一次能覆盖几站 |
| --- | --- | --- | --- |
| 上传表单结构不支持（自定义 JS 表单、隐藏字段、action 落到别处） | audiences | audiences：`type` 隐藏值 0，无选档逻辑；longpt 已在 2026-11-29 确认 `takeupload.php` 真表单并新发 51416，不再是缺口 | 白名单 1 站；同一套表单解析改造还能给 hddolby、mypt、ptt、rousi、ttg 等动态站打底 |
| 判重/详情页检索超时，或回包认不出来 | dragonhd、ptzone、pthome、city13、hdvideo、cyanbug | dragonhd 检索超时（已加重试，真站未复测）；ptzone 详情页超时（同上）；pthome"已存在！"已补识别（真实回包未复测）；city13 HTTP 200 未识别；hdvideo `existed=1` 线索定位不到；cyanbug 首轮 TLS EOF | 6 站（统一加检索重试 + 错误文案/回包分类 + 站内搜索兜底确认）；2026-11-27 已部分落地 |
| G2 选档下拉匹配不上（`medium_sel`/`audiocodec_sel` 未选） | hdfans、kufei、hdvideo、ptsbao、city13、ptzone | 今日被 G2 拦下的条目，片源/音频 token 对不上站点真实选项；同站另有条目发成，说明是偶发或单类型映射缺口 | 6 站（补选档映射和 `selectPicks`；匹配不上仍落人工，不硬填） |
| 分类映射错误 | ptfans | Coraline 被归到"H漫(动漫、漫画)"区 | 1 站；分类文案映射表是全站共用，修正后其他站同类问题一并受益 |
| 挂回时 tracker 别名识别不全 | qilin | 480763 站点种子带 `hdkylin.top` announce，和页面域 `hdkyl.in` 是同站别名，被单站策略当非目标 tracker 拒绝 | 1 站；别名归一逻辑可复用给其他多 announce 站 |
| 候选范围/安全集校验失守 | lajidui | 恢复禁转标记后按全量候选生成草稿，把安全集外的人民的名义、伪装者发了上去 | 1 站；编排层校验，白名单/安全集范围对所有站生效 |
| 发布前自动补图没接进流水 | sbpt、hdbao、hdfans（续测预检发现） | 白色巨塔在 sbpt 7 张图全死、剪完 0 张；伪装者在 hdbao 9 张全死；Liar Game 在 hdfans 只剩 1 张海报；目前补图是半自动脚本流水，发布前不会自动找海报/抽帧 | 所有要图站（藏宝阁/优堡/太乙/麒麟/熊猫/ptlgs 等）共性问题 |

### 7.5 下一步最值得做的 5 件事（按影响面排序）

1. **修回包识别和检索超时重试**（解锁 dragonhd、ptzone、pthome、city13、hdvideo、cyanbug 6 站）
   - 把"已存在！"这类站点明文判重归入重复，不再记失败；检索/详情页 30 秒超时允许重试 1–2 次；HTTP 200 但页面认不出来时，先站内搜索或看账号上传列表确认到底发没发，再决定重试。
   - **2026-11-27 代码已落地**：`exist_marker` 认“该种子已存在！”/“该种子已经存在！”精确完整句，重填页（仍带 multipart 表单）和超过 8KB 的长页面都能识别；只写“已存在！”的长页面也兜底认。错误框原有口径不变，帮助文案反例有单测。检索、详情页、上传页抓取遇到超时/连接重置/连接关闭/管道断开时最多再试 2 次，403/登录墙/限流不重试。HTTP 200 未识别回包不再直接记失败，先按名称 + 总大小站内核对，核对不到落 `posted_unresolved`。`cargo test -p bsend --lib` 当时 440 条通过，`cargo clippy -D warnings` 通过；当时全量 536 条见 `TEST-REPORT-2026-11-27.md`。2026-11-27 下午已用真实回包补测 pthome `285040` 和 city13 `88464`：pthome 发布后挂回成功、tracker 在 16:32 变成 `status=2`；city13 发布后挂回成功但 tracker 长时间 `status=1`，恢复 qB 诊断配置后变 `status=4`，手动 announce 被 TLS 连接重置，站点页 `0 个做种者 / 2 个下载者`，属于 tracker 链路阻塞，不是回包识别问题。晚场又用重构后的二进制实发 city13 `88467`、hdvideo `79168`，两条都完成“上传回包 → 站内定位 → 下载站点种子 → qB 校验 100%”；city13 在 19:52 tracker 转 `status=2`、上传 71.1 MB、2 个下载者，实际做种确认；hdvideo 强制 reannounce 后主 announce 也转 `status=2`，但 `tracker.hdvideo.top` 仍 `status=1`、0 peers/0 上传，只能写“已发布、已挂回、tracker 已确认，暂无流量”，见 `SITES.md` 2.11。期间发现“100% 但 tracker 未确认”的格子没落 `verifyHash`，下一轮收尾会永久跳过；已修 `push_target_torrent` 并在 `collect_verifying` 加旧数据回填，hdvideo 现有格用 `run --sites hdvideo --limit 0` 自动补凭据；后又按“新发种落 `Reseeded`、补挂才落 `Assisted`”的语义人工纠正为 `reseeded`。pthome《Black》上传回包“该种子已存在！”走通重复分支。qingwa 真实回包、dragonhd/ptzone 真站超时复测仍未完成：dragonhd 的通用样本已从 error 变 block（只剩样本无图），ptzone 真实候选被源站 hdsky 连接重置/超时挡住，qingwa 真实候选 ubits/1ptba 源也连不上。这属于外部站点链路，不是本项目的回包识别 bug。
   - 验收：city13 一条演练回包能正确归类；dragonhd、ptzone 检索超时自动重试后拿到结果；pthome"已存在！"落重复而不是失败；有单测覆盖这几类回包，一轮 dry-run 没有未识别回包。
2. **补 G2 选档映射**（hdfans、kufei、hdvideo、ptsbao、city13、ptzone 6 站）
   - 把今日被拦条目的片源、音频 token 对到站点真实选项；站点列表里没有的选项落人工，不硬填。
   - **2026-11-27 已完成**：六站 `gatecheck` 的 G2 全部 pass，只剩“简介图片全被剪掉 0 张”的 G3 block；新增 Remux 专用选档，hdfans 草稿 78 落 `medium_sel[4]=23`（BD Remux）、kufei 79 落 `6`（BD Remux）、ptsbao 82 落 `medium_sel[1]=1`（BluRay）+ processing=Remux + source=电影-Remux。hdvideo、ptzone、city13 的真实下拉已逐站核对（分别有 `Remux` 档 12/3/3），选档单测覆盖。
3. **修表单入口识别和隐藏/JS 字段解析**（longpt 已解决；audiences 仍待做）
   - ~~longpt 的 `upload.php` 只有 `bonusrain.php` 捐款表单，`takeupload.php` GET 只回“上传失败！”页；程序按 `no-form` 中止，真实入口仍未定位。~~ **2026-11-29 已解决**：带有效登录态 `upload.php` 有 `takeupload.php` 真表单（file input + textarea），旧 `no-form` 是抓页没带登录态；已真发 [51416](https://longpt.org/details.php?id=51416)。audiences 隐藏 `type=0` 字段要有选档逻辑；提交链路仍标注需要浏览器前台 Turnstile。
   - 验收：longpt 已用真实种子走完上传、下载站点种子、pieces/文件清单核对、挂回 qB；不再出现 `bonusrain.php` action。audiences 表单能构造出 `type` 选值；audiences 判重仍走真实浏览器，后台标签页明确报"标签页在后台"。
4. **修分类映射和候选安全集范围**（解锁 ptfans、lajidui 2 站）
   - ptfans 影视条目不再落到 H 漫/动漫区；候选生成只走白名单和安全集，恢复禁转标记后不扩大范围。
   - 验收：Coraline→ptfans 分类落到电影/剧集；lajidui 候选里不再出现安全集外的人民的名义、伪装者；用回放脚本复现同两条问题条目。
5. **挂回前归一 tracker 别名 + 发布前自动补图**（解锁 qilin 1 站，并消除要图站的死图退回）
   - 挂回前把同站 announce 别名归一（如 `hdkylin.top` ↔ `hdkyl.in`），只有真的别的站 tracker 才拒绝；发布前死图剪完不足时，自动从正片抽帧或取海报、传 pixhost 再写回简介，接进自动流水而不是靠手工脚本。
   - **2026-12-01 进度**：自动截图已接进自动发种真实轮次。原先只在 `screenshot-overrides.json` 里没有该内容键时触发；现已补上按最终缺口重抽：审阅构造完提交字段后数最终简介图片，低于站点硬性底线或自动截图目标 3 张，就再抽一次并重建字段。只覆盖带 `"auto": true` 的自动清单，手工清单永远保留。本地视频发现从“任意第一条成员种子”改为逐条试，第一条路径失效不再误报没有视频；`seed-images.py` 的 qB 路径补认 `.m2ts`/`.mts`，清单写入改成临时文件 + 原子替换。源简介首图先按目标站 Referer 下载，既探活也读宽高：竖版或方图才保留作海报，横版截图或打不开就重抽 4 张（有豆瓣条目时优先取海报），宽高读不出来时仍按可保留处理。失败只记日志，不阻断发布。已用两条真实草稿跑通：`Murder.by.Death` 走保留首图分支，3 张本机截图，LuckAudit 100/100；`About.Kim.Sohee` 走豆影海报 + 4 张截图分支，图片直链 200，但 LuckAudit 因站点标签未选未通过。2026-12-01 又用隔离配置把 `Murder.by.Death` 的自动清单压到 1 张后回放：日志报“最终 2 张（自动补图目标 3 张）”，重抽 3 张并重建字段，LuckAudit 仍 100/100；真实数据目录的清单没有被改动。同轮回放日志是“源简介首图是竖版/方图且可访问，保留作海报”，宽高判断没有把正常海报误判成横图。2026-12-01 又补了三处：自动截图上传按「图床 + 文件内容指纹」写 `screenshot-uploads.json`，每传一张立即落盘，中途失败重跑不会重复上传；`--auto` 模式下超过图床上限的图自动转 JPG 并按 3840→640 逐级降宽，手工运行仍报错；首图宽高判断补了 WebP 有损、无损和扩展格式，不再把横版 WebP 当海报。豆影免 Key 接口也加了 429/5xx 重试，403/404 不重试。
   - **豆影兜底（2026-12-01）**：源简介正文仍是底稿；只有正文没有像样剧情时，才用豆影补一段。默认走免 Key 网页接口 `https://doubaninfo.com/api.php`，配了 Key 才走 JSON 接口。海报也先试豆影，失败退回豆瓣。接口失败或返回空只记日志，不挡发布；真实发种和站点审核还没做，只在 LuckPT 草稿上跑到官方预审。
   - 验收：qilin 480763 按别名核对后能挂回；sbpt/hdbao/hdfans 死图条目 dry-run 能补足图数，补不足的明确落人工；补图动作在自动发种流程里自动触发。

### 7.6 只能半自动 + 人工兜底的站及原因

| 站点 | 原因 | 程序现在能做到哪一步 |
| --- | --- | --- |
| cspt 及其余无权限站（名单见 7.3 第一组） | 账号没有发布权限，站点侧限制 | 只能辅种；发布要等账号权限变化 |
| luckpt | 站点官方 LuckAudit 预审，预审不过不发 | 预审通过的条目能自动发；预审本身程序代过不了 |
| tey（蓝光/Remux 部分） | 媒介下拉没有 Blu-ray 档 | HDTV/WEB-DL 能自动发；蓝光/Remux 只能人工或不发 |
| itzmx（大种部分） | `.torrent` 文件上限 266,240 bytes | 小种能自动发；大合集被业务错误框拒绝，本轮 Coraline 还回了 403，原因待查 |
| tjupt（超大合集部分） | 站点后端处理大种子超时，空回包 | 25GB 左右单条能自动发；几百 GB 合集要拆小或换内容 |
| qingwa（大合集） | `torrent_too_large`，站点要求走 `offers.php` 候选入口 | 记 `pending_offers`，候选表单不代填，等人去候选页提交 |
| audiences | 判重依赖真实浏览器前台渲染 Turnstile；上传页是自定义 JS 表单 | 检索走 Kimi WebBridge；后台标签页明确报错，不盲发；表单选档未接 |
| panda | 2026-11-27 闭环已跑通并恢复发种 | 141840 上传后立刻挂回 qB 校验 100%、只挂单站 tracker，等站点审核；旧账 141276 已删，残留 `3f8ed774…` 由外部清理工具处理，不列本项目人工待办 |
| hddolby、mypt、ptt、rousi、ttg、haoxue 等动态表单站 | 静态表单拿不到，适配器形态不支持 | 只能记录站点形态，要按前端接口重做；rousi 接口已确认，客户端、`upload-api` 和转种流水线 SPA 准备/提交都已接，2026-12-03 Bitter Moon 真实提交 201（[10571](https://rousi.pro/torrents/10571)，待审），Coraline/Kim/Poirot 的 409 是站内已有同 swarm/原始对象；haoxue 2026-11-27 已走站点接口发一条，长期是否维护浏览器流程见 7.9 待办 |
| 连不通站（hdclone、hudbt、u2、shadow、sunny、piggo、tu88） | 网络/TLS/登录态不通 | 整站暂停，连通后再测；freefarm 的 `pt.0ff.cc` 与 `farmm.cc` 是镜像，维持 `pt.0ff.cc`，见 7.9 |
| 类目不符站（haitang、kelu、vclib、nicept、ziran、soulvoice、musopia、dicmusic、xingtan） | 没有影视类目 | 影视只做提示，不转种；xingtan 书籍/PDF 类目手动发成一条 456304，见 7.9 |
| 已关站（momentpt、ptlao、movie52、yinghua） | 告别页/404/域名失效 | 暂停并记 `statusNote` |
| 外文程序站（Gazelle/Unit3D/Blu/XBTIT/Discuz/TNode 等） | 适配器未接入 | 未验证，不在自动发种范围 |

### 7.7 与 `SITES.md` 实测对不上的地方（待另一处统一修订，本节不改 `SITES.md`）

1. **cspt**：`SITES.md` 2.1、2.5、第 3 节表标"可发，259870 已挂回"；今日审计 4 条都是"该账号无发布权限"。权限疑似被收回，状态需要改。
2. **ptfans**：`SITES.md` 2.1 标"可发 11111"，2.5 行只记了 `medium_sel=8` 选档；今日分类被归到 H 漫/动漫区，源详情页还超时；配置 note 写着 `publishEnabled 仍 false`，文档没反映分类映射问题。
3. **longpt**：`SITES.md` 2.2 表旧写“可发 51065”，2.5 行备注 action 可能误配；2026-11-29 已确认带登录态 `upload.php` 有 `takeupload.php` 真表单并真发 51416，旧“只有捐款表单、按 `no-form` 中止”结论作废。
4. **audiences**：`SITES.md` 2.5 行只记了 Turnstile/后台标签页；今日两次失败在上传表单结构（自定义 JS、`type` 隐藏值 0，程序不支持），这个表单缺口文档没记。
5. **city13**：`SITES.md` 2.4 记 88256 靠站内搜索确认已发；今日 2 条仍 HTTP 200 未识别，回包缺口还在。
6. **itzmx**：`SITES.md` 2.1 标"可发（限小种）"；今日出现 HTTP 403（Coraline）和通用上传失败（War），403 是新现象，文档未记。
7. **hdfans**：`SITES.md` 2.3 只记 287791、287874 已核实做种；今日 A Touch 被 G2 `medium_sel` 拦，选档缺口未记。
8. **ptzone**：`SITES.md` 2.2 标"可发 190916"；今日详情页复核超时、`audiocodec_sel` 未选被拦，稳定性和选档缺口未记。
9. **扫描站数**：2026-11-27 配置实测 `enabled=true` 是 101 个，`SITES.md` 第 1 节已同步为 101。
10. **cangbao 43994**：`SITES.md` 记审核图标已标"通过"；今日批次备注页面仍标"未审"，qB 已校验 100%。
11. **lajidui**：`SITES.md` 2.4 记 4 条等审核、三项下拉已核对；今日 85084、85085 是安全集外误发，候选范围失守问题文档未记。
12. **qilin**：`SITES.md` 2.5 行只记缺图/换图等复审；今日 480763 挂回被非目标 tracker 拒（`posted_unresolved`），挂回 tracker 别名识别缺口未记。

### 7.8 2026-11-26 复核后的修正（本节覆盖 7.3、7.6 里过时的说法）

上一轮差距评估之后，把 47 个未启用站、13 个暂停站、6 个动态界面站、7 个表单缺口站全部实测了一遍，结论有变动：

- **未启用 47 站里只有 agsvpt 真能启用，已经启用**：`sourceSites.enabled=true` + 进 `autoReseedSites` + `team_sel` 兜底 Other=22；`gatecheck` 全绿（17 字段 / 9 下拉 / 7 项检查）；qB 里 806 条该站 tracker 种子可抄 passkey（tracker 主机 `tracker.agsvpt.cn`）。它不再是"权限待实证"，而是"已启用、546963 已收口"。
- **剩下 46 个未启用站的原因收窄成四类**：差登录 3（azusa、tlf、generationfree）；校外被拦 1（byr，CERNET IPv6 + wengine 网关 403）；已关站 1（yinghua）；其余是**框架不支持**——Unit3D 13 / custom 8 / Gazelle 6 / XBTIT 5 / Blu 2 / Haidan 1 / YemaPT 1 / Discuz 1 / TNode 1。代码 `search_capable()` 只对 NexusPHP 为真，配置加载阶段就过滤，改 `enabled` 没用。要解锁这批等于新增框架适配器，属新能力，不是配置活。
- **整站暂停从 13 降到 8**：保留 hudbt、hdclone（无发布权限）、freefarm（`pt.0ff.cc` 与 `farmm.cc` 是镜像，维持 `pt.0ff.cc`，见 7.9）、u2（登录墙 + 两步验证）、shadow（cookie 失效）、sunny（改版 SPA 走 JSON 接口）、piggo（WAF + 会话失效）、tu88（cookie 失效 + 图形验证码）；摘掉 gtk 与四个已关站（momentpt、movie52、ptlao、yinghua）。
- **gtk 的卡点已用按站代理解决（2026-11-27）**：站点实测可用（登录态有效、共享 tracker `t.myaltbox.com` 有 170 条可抄 passkey，`overrides.announceURL` 已填）。配置 `overrides.proxy=http://127.0.0.1:7890` 后走代理链路可达；两条候选都停在提交前——波洛合集站内真重复不重发，知否字段补齐但 User 等级限发布窗口。已临时加进 `autoReseedSites`，等窗口，见 7.9。
- **6 个"动态界面"站里只有 3 个真动态**：hddolby 其实标准静态表单（17 字段 / 9 下拉，只是要过 2FA）；hdcity 两段式（首段 5 字段，二段编辑页要真实上传后才拿得到）；mypt 时段禁传 + Cloudflare；rousi 是 SPA 需逆建种接口；ptt、ttg 是账号/板块没权限。
- **7 个表单缺口站里 3 个已落地配置并实发**：iloli（team Other=5）、muxuege（team Other=52 + 普通 AAC=6）、fenghuang（team other=1）；代码侧补了通用地区匹配、同名候选取首个、年代档匹配、分类联动行不计缺口。2026-11-27 复核：xingtan 影视类目不收、书籍/PDF 手动发成一条；haoxue 单页应用走站点接口发一条；hdu 全站过载；aling 源站 500。
- **熊猫已闭环并恢复（2026-11-27）**：141840《Liar Game S01 2007 2160p WEB-DL》上传后立刻挂回 qB 校验 100%、只挂单站 tracker，7 图逐张 200、简介六段齐全，`pending_review` 等审核；已从 `reseedPausedSites` 移出并留在白名单。旧账 141276 已删，残留 `3f8ed774…` 由外部清理工具处理，不列本项目人工待办。

下一步优先级（在前面的 5 件之后）：

1. ~~**扩失败分类，别把"站侧阻塞"当失败**~~（2026-11-27 已完成）：`no_permission` / `two_fa` / `challenge_gate` / `spa_api` 单列审计分类，不进失败冷却，覆盖记录落 `skipped` 中性终态，`bsend audit` 合计单列"站侧阻塞"行。
2. ~~**按站代理开关**~~（2026-11-27 已完成）：`sourceSites[].overrides.proxy`，空/缺省直连行为不变，填了只有该站客户端走代理；gtk 已用上。
3. **hdcity 二段编辑页字段 + rousi 真发**：hdcity 要真实浏览器，真发一条后核对；rousi 的客户端、`upload-api` 和转种流水线都已接，2026-12-03 Bitter Moon 真实提交 201（[10571](https://rousi.pro/torrents/10571)，待审），Coraline/Kim/Poirot 的 409 是站内已有同 swarm/原始对象；下一步是等 10571 审核通过后回访挂回并核做种，再决定是否把 rousi 加进自动发种白名单。
4. ~~**xingtan 两级分类驱动**~~（2026-11-27 复核取消）：该站无电影/剧集类目，影视无处归档，已移出白名单，不再投入适配。
5. ~~**熊猫闭环**~~（2026-11-27 已完成）：141840 真发一条并挂回校验 100%，等站点审核收尾。

### 7.9 2026-11-27 实测结论与新增待办

**本轮实发五条**（详情页与 hash 见 `SITES.md` 2.8）：panda 141840、muxuege 59990、fenghuang 39168、xingtan 456304 已挂回 qB 100%、只挂目标站一个 tracker；haoxue 23943 走站点接口发，待审期下载接口 404，没挂回，审核通过后由回访挂回。panda、muxuege、haoxue、xingtan 仍在等审核，fenghuang 已做种。

**代码能力与口径变化**：

- 发种前按 `descrOrder` 自动装配简介分段（只在配了该规则的站生效；源简介六段齐就逐字节不动；装配后自查段序、图数下限、MediaInfo，缺任一项阻断）。
- 按站代理 `overrides.proxy`；站侧阻塞四类从失败口径拆出；`announceURL` 主机自动并入允许清单；上传被拒又解析不出原因时把回包正文落临时目录（已落地并有单测，2026-11-27 iloli 真实拒绝回包已留档实测，见 `OPERATIONS.md` 4.1）。

**待办（还没决定怎么做）**：

1. ~~**手动发布要不要进审计**~~（2026-11-27 已完成）：手动 `bsend reseed --yes` 成功后往 `auto-audit.jsonl` 追加 `manual=true` 的记录，并计入日限额；重复/被拦/失败也落审计。`OPERATIONS.md` 4 已同步。
2. **iloli 定位二次元站（已定）**：站点只收动画/漫画/CG/动漫杂志，配置已加 `allowedTypes=["动画"]` 硬拦，电影/电视剧不再套 `type=405`。账号浓度门槛是站侧规则：发非二次元时，二次元条数须 ≥50%、体积须 ≥40%；2026-11-27 发出 Ghiblies 动画后，发布记录里已有二次元素材，基数不再是 0，但按“二次元特色站”的定位仍不拿非二次元去占额度，`reseed --site iloli` 只选动画内容。
3. ~~**iloli 的 AC3 同名候选**~~（2026-11-27 已完成）：在 `audio_alias` 补 `AC3/DD`，真实表单值 13；单测 `ac3_slash_dd_label_maps_to_ac3_option` 通过。Ghiblies 的 DD5.1 已按这条选上。
4. **望雪这类"引擎走不了、只能走站点接口/浏览器"的站**：要长期维护一套浏览器提交流程，还是每次人工处理，待决定。
5. **freefarm 镜像入口（已定）**：`pt.0ff.cc` 和 `farmm.cc` 是同一站点的镜像；配置维持 `pt.0ff.cc`，不切 `farmm.cc`，也不再为切域补 cookie。该站仍在 `pausedSites`，本轮不动。
6. **gtk 知否等窗口 + 判重风险**：账号是 User 等级，站规限周六 12:00–周日 23:59 发布，本次周五早上不能发；站内已有 5 个其他版本《知否》（18185 UBWEB、13068 DBTV、9015 QHstudIo、8611 HHWEB、5230 OurTV，都 78 集），本条 73 集 119.58GB，窗口内提交前要再核一次是否判重。
7. ~~**city13 的 tracker 链路**~~（2026-11-27 已闭环，但有尾差）：`88464` 已发布、已挂回 qB 校验 100%；17:20 `tracker.13city.org` 仍 `status=4`、站点页 0 做种者；17:50 强制 reannounce 后 tracker 仍 `status=4 stream truncated`，但站点页出现自己 1 个做种者、上传 70.08 MB、45.33 KB/s、连接 30:24，按站点页人工证据改成 `reseeded`。尾差是 qB tracker 状态没到 2，自动判定仍会保守留在 verifying；后续如果持续 `status=4` 但仍真实做种，再评估要不要加“站点页/上传量”兜底，不要现在放宽。

### 7.10 2026-11-28 站内信与规则收敛待办

本轮读到 48 个曾发种站点中的 **47 个**收件箱；只有 `hdbao` 仍 `ERR_CONNECTION_TIMED_OUT`/HTTP 500，不能当成“没有消息”。详细证据见 `doc/SITE-REVIEW-2026-11-28.md`。本轮已完成：凤凰 [39168](https://pt.521.best/details.php?id=39168) 的 1PTBA 免责声明和 11 张死图已清理，换成 4 张 pixhost 图；代码新增 `strip_cross_site_boilerplate`，并把“跨站复制简介先洗源站残留”写进 `AGENTS.md`。杏坛 456304 的封面已从 imgbox 转到官方图床 `img.xingtan.one` 并替换简介首图（上传 id 91772，1080×1503），编辑返回“编辑成功”、标签「确认 修正」；页面仍是 `[免费]` 剩余 1 天 15 时、`title="未审"`，审核另算。

同日收尾：杏坛封面已接进程序，正式提交前自动转存，登录态失效会中止而不是静默留外链；`bsend stats` 和 GUI「发种统计」Tab 已落地，按站点 + 内容键去重，URL 带 `existed=1` 的旧记录不计，当前 44 站 157 条。GUI exe 用 `gui-release` profile 构建，不依赖 Windows SDK；详细口径见 `doc/OPERATIONS.md` 第 6 节。

新增待办：

1. ~~**收件箱巡检进程序**：`bsend followup` 目前只读详情页审核标记；先补只读 `messages.php` 巡检，至少能列出审核拒绝/删种/管理员警告，不自动回信。~~ **2026-11-28 已完成**：新增 `bsend inbox`，只 GET 各站 `messages.php` 列表页，不点消息、不回信、不改覆盖记录；默认扫发种统计里的 44 个站，支持 `--sites` / `--limit` / `--concurrency` / `--json`。真站只读扫 44 站：41 站成功、hdbao 仍 HTTP 500、hdtime 和 ptcafe 连接被重置；列出 19 条审核不通过历史消息和 1 条断种提醒，分类只作线索、不替代详情页结论。全量测试 565 条（当时）、fmt、clippy 全绿；用法见 `doc/OPERATIONS.md` 第 6 节。**2026-12-01 又补一步**：`autopost` 每轮真实发种开头自动对本轮自动发种白名单里的站（`--sites` 会再收窄）做只读扫描，结果写进发种日志；打不开或没有 Cookie 只记日志，不挡发种。不按“有没有草稿”筛，因为审核拒绝常发生在种子发出去之后。全量站清单仍由 `bsend inbox` 跑。新增 1 条站点选择测试，全 workspace **754 条**。
2. ~~**发布后持续做种核验**：qilin 479362 审核通过后因断种被系统删除，熊猫 141276 是候选 24 小时没做种被删；需要在每轮回访里核对站点同伴表、qB tracker 和 progress，不能只验发布当天。发布状态分 `uploaded`、`pending_seed`、`seeded_confirmed`；qB 里的失效残留交给外部清理工具，不手删。~~ **2026-11-28 已完成**：`bsend followup` 新增发布后做种核验，自动发种每轮开头也跑 20 条。对“已转种 / 已辅种 / 校验中”的格子，先查 qB progress 和状态（只认 `uploading / stalledUP / forcedUP`，暂停、排队、重新校验都不算正在做种），再只看目标站 tracker 的 `status=2`；tracker 确认后打开详情页和 `viewpeerlist.php` 同伴表，认当前账号在不在做种者列表里。只有“progress 100% + 正在做种 + 目标站 tracker 回包 + 同伴表看到当前账号”才确认做种；同伴表打不开、认不出当前账号、只看到别人都留在“校验中”，不硬写已做种。现有状态沿用中文标签：`校验中` 对应待站点确认，`已转种` / `已辅种` 对应已确认；没有再加一套英文枚举，避免同一件事两套状态。新增 `coverage.lastSeedCheck` 记录核验时间，按最久没核过的顺序轮转，默认每轮 20 条，`--seeding-limit 0` 可关。真站验证：熊猫 141840 演练和正式各一次，qB tracker 回包、同伴表 8 个做种者并看到 `Schalkiii`，结论落 `reseeded`；AGSVPT 546963 演练通过，页眉图标链接认出当前 uid、同伴表 2 个做种者看到自己。hdvideo 6 条演练里 4 条详情页仍标“未审”，核验会改回“等站点审核”，不再把已转种当审核通过。2026-11-28 晚再核 141840 时，qB 状态 `stalledUP`、tracker 顶层 `status=2`，第一次打开同伴表只有 7 个做种者（其中 2 个匿名，客户端 qBittorrent/5.0.4，不是本机 5.3.0），实名列表没看到 `Schalkiii`，按规则本应留“校验中”；紧接着正式回访又显示 8 个并看到自己，结论仍是 `reseeded`。说明站点同伴表有统计延迟，不能凭一次结果硬写。稍晚复测 AGSVPT 详情页返回 HTTP 530，按“打不开不算结论”处理，没有改格子。
3. ~~**财神结构门禁**：MediaInfo 放独立栏、简介不带 MediaInfo、图片外不包 `[url]`、海报 + 3 张有效截图；先把 259870 这类旧重复草稿和 211128 的拒绝原因做成回放用例。~~ **2026-11-28 已完成（代码与单测）**：`SiteRules` 新增 `separateMediainfo` / `descrNoMediainfo` / `descrNoLinkedImages`，只有财神默认打开；`image_floor_detail("cspt")` 给 4 张 = 1 张海报 + 3 张截图；`GateInput.mediainfo_field` 记录独立栏，`descr_has_mediainfo_block` 扫 code/quote/pre/fieldset 块和正文，`has_url_wrapped_image` 扫 `[url]…[img]` 与 `<a>…<img>`；`reseed::form::enforce_structural_rules` 在最终简介装配后把同样三条写进 `required_gaps`，手动 `reseed` 和自动发种都硬拦。单测覆盖“MediaInfo 内嵌简介 + 图片包 URL + 没有独立栏”全红、“独立栏 + 4 张裸图”全绿。真站只读演练没走通：2026-11-28 晚带登录态访问 `upload.php` 仍明确回“你没有发布种子的权限，普通会员请到候选区提交”，收件箱 211299/211298 只是两条种子审核通过、不等于上传权限恢复；没有构造提交字段，也没硬发。
4. ~~**幸运中字标签（已核对 2026-11-28）**：LuckAudit 会查「中字」；`wanted_tags` 已有中字推导。61102 编辑页实际已勾「中字」（值 6），23 是「原创」，旧拒绝里的“中字未选”不再成立；后续只在预审里保留“有中文字幕必须勾中字”的断言。~~ **2026-11-28 已完成**：`preflight` 对 `luckpt` 把「有中文字幕但没勾中字」从提示改成硬错误；`reseed::form::enforce_chinese_sub_tag` 按最终 `picked_tags` 再查一次，表单实际没勾上「中字」就写 `required_gaps`，上传前中止。只读回放《人民的名义》草稿时，LuckAudit 报「中文字幕未选择中字标签」并让程序中止；这条标题/简介没有「中字」等标记、生成的 MediaInfo 也没有 Text 段，本地 `has_chinese_subs()` 没识别出来，最终靠官方预审拦住。不要把“预检通过”当成 LuckAudit 通过。
5. ~~**藏宝阁图片复核**：提交前逐图探测还不够，站点审核时会再查一次；先记录图床稳定性，再决定是否把“提交后 10 分钟再探一次”做成可选步骤。~~ **2026-11-28 已完成发后即时复探**：`reseed::post::verify_posted` 抓到新种详情页后，对 `cangbao` 额外解析页面简介，再逐图探测；有打不开的图就追加警告“新种页简介有 N 张图片复探打不开（藏宝阁审核会再查图）”。只警告，不改覆盖状态、不自动换图，也没有新增定时器；10 分钟定时复探暂不做，等图床稳定性有更多记录再决定。只读审阅《大侦探波洛》草稿时，12 张源图剪到 3 张仍达到藏宝阁 3 张底线，说明剪死图和最低图数在真实源上按预期工作。
6. **AGSVPT「方舟计划」与 LongPT 发布条件**：方舟是 `tag_id=52` 标签/专区，规则页和 FAQ 没写入选条件，不能自动勾所有种子。~~LongPT 只有授权用户能发、`User` 仅周六 12:00–周日 23:59 可发，真实上传入口仍未定位，程序继续按 `no-form` 中止。~~ **2026-11-29 已解决入口与 51416 收口**：带有效登录态 `upload.php` 有 `takeupload.php` 真表单，已真发 [51416](https://longpt.org/details.php?id=51416)；仍保留 `User` 周末窗口检查。站点自动审核因豆瓣 8.5 分未勾「高分」退审，已补标签 13；08:15 页面无审核标记、同伴表看到 `Schalkiii` 做种、qB 累计上传约 4.75 GB，覆盖 `reseeded`。**AGSVPT [546963](https://www.agsvpt.com/details.php?id=546963) 2026-11-29 已无 `( 禁止 )`/审核横幅、显示 `2 个做种者 | 0 个下载者`，`followup --all` 判页面正常并确认做种，覆盖 `reseeded`；旧的“等管理重审”收口。** 同日又新发 [51425](https://longpt.org/details.php?id=51425)《Liar Game》37.31 GB、7 图、标签「中字 高分 完结」，页面已无审核标记；qB 目标种 `28ca9d48…` 校验 100%，tracker 还没回包，覆盖 `verifying`。同日 [51424](https://longpt.org/details.php?id=51424) 补「英字」「特效」「高码」后页面也已无审核标记；qB 目标种 `b0152473…` 校验 100%，tracker 还没回包，覆盖 `verifying`。两个站的旧阻塞都不在了；方舟入选条件仍没摸清。
7. **hdbao 收件箱仍打不开**：浏览器 `ERR_CONNECTION_TIMED_OUT`、直连 500、代理连接重置；保留错误证据，不当作“没有消息”，也不为扫消息改站点配置。
8. ~~**LongPT 51424 补标签后没有自动重审**：自动审核退回的三标签「英字」「特效」「高码」已用 `scripts/edit-seed.py` 补齐，页面标签正确，但 `approval_status` 仍是 2（拒绝），`approval_status=0` 队列里没有它。~~ **2026-11-29 上午复核已收口**：补标签后页面先短暂留在拒绝队列，随后详情页已无“审核不通过 / 未审 / 待审 / 禁止”任何标记，自动重审最终通过；qB 目标种已校验 100%，tracker 仍 `status=1`，覆盖 `verifying`，等站点 tracker 回包后再确认做种。没有发站内信/申请复审。

### 7.11 2026-11-28 站点推进优先级

`autoReseedSites` 里没有新发种记录的站已缩小到 `audiences`、`sbpt`、`agsvpt`；`gtk`、`hdfans` 已有新发。 “没记录”不等于“能发”，按下面的阻塞逐项处理。`reseedPausedSites` 里的 35 个站是暂停转种，不是没支持；不要把它们当成“待补支持”。

| 优先级 | 站点 | 现状 | 下一步 | 结论 |
| --- | --- | --- | --- | --- |
| 1 | gtk | **2026-11-28 已真发** [56069](https://pt.gtkpw.xyz/details.php?id=56069)《知否》73 集 119.58GB；站点改写标题/hash，pieces 和文件清单一致；qB 校验 100%，tracker 已回包 | 已按 tracker endpoint `status=2`、做种 1、站点同伴表 1 个做种者改 `reseeded` | 已补第一条新发 |
| 2 | hdfans | **2026-11-28 已新发两条**：[288175](http://hdfans.org/details.php?id=288175)《A Touch of Zen》31.24GB、[288180](http://hdfans.org/details.php?id=288180)《Ghajini》18.00GB；详情页作者都是 `Schalkiii`，目标种内嵌源文件名，确认是新发，不是历史补挂 | 两条 tracker 已回包、站点同伴表各有 1 个做种者，已改 `reseeded` | 首次 POST 已建种，旧版因链路中断重投回 `existed=1` 误判；已按新发纠正 |
| 3 | sbpt | 21785 是 3 天前自己发的 Ghajini，历史漏挂已补回；《Groundhog Day》真发被 0 张图门禁拦下，没发 | 补可达海报/截图或换候选；`The Residence` 标题顺序可疑，先不碰 | 历史补挂完成，新发仍缺 |
| 4 | xingtan | 不在自动名单；站内只有书籍/PDF 等类目，没有影视；封面图床已自动化，真实上传 id 91773 返回 200 | 若要自动发书籍，需要补 ISBN/出版社/年份/目录等字段抽取和书籍类目判定；影视仍不发 | 封面已完成，书籍自动化另做 |
| 5 | haoxue | 不在自动名单；Next.js 单页应用，静态表单走不了；2026-11-27 已走 `POST /api/v1/torrents` 真发 23943 待审；2026-11-30 详情页和审核角标已能解析，回访不再报“打不开” | 上传仍走站点接口；审核通过后由回访按 `/api/v1/torrents/<id>/download` 下载挂回 qB | 详情页已收口，上传自动化另做 |
| — | audiences | 已在自动名单，0 条；判重和 Turnstile 走 Kimi WebBridge，上传表单是自定义 JS | 先把浏览器标签页切前台让 Turnstile 渲染；要全自动得找站点 API 或补浏览器提交流程 | 当前不能全自动 |
| — | longpt | **2026-11-29 已真发** [51416](https://longpt.org/details.php?id=51416)《Coraline 1080p BD50》，43.71 GB、5 图；带登录态 `upload.php` 有 `takeupload.php` 真表单，旧 `no-form` 结论作废；qB 已挂回、校验 100% | 站点自动审核因豆瓣 8.5 分未勾「高分」退审，已补标签 13；08:15 页面无审核标记、同伴表看到 `Schalkiii` 做种、qB 累计上传约 4.75 GB，覆盖 `reseeded` | 入口缺口和审核/做种阻塞均已收口 |
| — | agsvpt | 已在自动名单；546963 2026-11-29 已无 `( 禁止 )`/审核横幅，页面 `2 个做种者 \| 0 个下载者`，`followup --all` 判页面正常并确认做种，覆盖 `reseeded` | 方舟计划入选条件仍未摸清，不自动勾 52；旧“等管理重审”已收口 | 已收口 |
| — | 35 个暂停站 | `reseedPausedSites` 里已有适配但暂停转种，如 hdsky、chdbits、hdhome、cmct、pter | 按站点恢复情况和缺口逐站解冻，不要一次全开 | 支持在，先别误判成缺口 |

2026-11-28 下午低发种站点试跑：`ptzone` 的《绝世天劫》仍被 MediaInfo 不完整挡下；《伪装者》已补上“标题缺年份、`team_sel=0`”这两个缺口，真发 [194730](https://ptzone.xyz/details.php?id=194730)，详情页作者 `Schalkiii`、创建时间 `2026-11-28 13:59:41`。回包是 `existed=1`，旧逻辑拿没有年份的原始标题比对页面标题，误判成“站点已有”；现已把发后定位、自检和审阅统一到按站点标题比对，并补了回归测试。种子已挂回 qB、校验 100%，tracker 仍 `status=1`，覆盖记 `verifying`，不能写成“站点已看见做种”。

`itzmx` 的《大侦探波洛合集》294GB / 155 文件，qB 16MB 分片导出的 `.torrent` 是 371,586 bytes，超过站点 266,240 bytes 上限；8MB/4MB/2MB 分片只会更大。要压进上限约需 32MB 分片并重新读取、哈希 294GB 文件。`torrent_rewrite.rs` 现在已支持“目标站片数超限时按 8 MiB 重建”（lajidui 实测），但 itzmx 卡的是 `.torrent` 文件字节上限，重分片不会解决，仍记 `skipped`，不自动重发，后续选种先看 `.torrent` 大小、优先换小种。`hdfans` 的 Ghajini 已修好中文压制档，重试后实际新发 `288180`；同时确认此前 `288175` 也是新发，不是补挂。`iloli` 仍受二次元浓度门槛限制；`fenghuang`、`muxuege`、`qilin`、`tjupt` 本轮没有新的成功发种。

2026-11-28 晚回访又收口三条：city13 [88464](https://13city.org/details.php?id=88464)、[88256](https://13city.org/details.php?id=88256) 和 hdvideo [79086](https://hdvideo.top/details.php?id=79086) 页面已无审核标记，qB 分别上传 5.6GB / 1.4GB / 227MB，已改 `reseeded`。剩下 8 条 `verifying`（现名 `published_checking_seed`）不是漏挂：直接请求 announce 时，特定种子/入口回 `Banned Client`（hdvideo、ptzone、sbpt）和 `Anti-Cheater`（pthome）；这只说明那一次、那个种子/入口被拒，不能写成这些站整体禁用 qBittorrent 5.3.0。2026-12-03 做 5.3.0 / 4.6.7 控制对比后，只有 star-space 4 条明确是版本差异，hdvideo、ptzone、sbpt、凤凰没有复现，pthome 对两个客户端都回 `Anti-Cheater`。cspt 259870 审核结束，qingwa 208692 / 208575 已按站规改完并记 `published_awaiting_review`，`published_review_rejected` 清零。

## 8. 相关文档

- 为什么这样判断、怎么发一条种子：`ARCHITECTURE.md`
- 数据文件、命令、巡检、排障：`OPERATIONS.md`
- 站点清单和受阻原因：`SITES.md`、`SITE-DEBUG.md`
