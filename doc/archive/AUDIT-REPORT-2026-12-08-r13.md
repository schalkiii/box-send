# BoxSend 第 10–12 轮改动审计（2026-12-08）

## 一、现状描述

审计范围：`8464d68..1d2e42c`，即第 10、11、12 三轮改动。共 4 个提交：

- `090beac` 第 10 轮：肉丝接口找回遇到详情 404 落 `gone_from_site`
- `a37d7a8` 第 11 轮 A2：缺 URL 的应查格子统一进 `needs_manual`
- `6a13136` 第 11 轮 A3：配置里没有的站点不再计入 `needs_manual`
- `1d2e42c` 第 12 轮：北洋园候选简介把 MediaInfo 放到截图前、副标题去重

改动规模：9 个文件，+339 / -60。代码集中在：

- `rust/crates/bsend/src/review.rs`：抽出 `collect_seeding_candidates`，改 `seeding_candidate_kind`，加未知站点过滤。
- `rust/crates/bsend/src/reseed/spa.rs`：`seeding_page_for_id` 把详情 404 转成 `NoSuchTorrent`。
- `rust/crates/bsend/src/reseed/form.rs`：新增北洋园收尾 `finalize_tjupt_fields` 及三个辅助函数。
- `rust/crates/bsend/src/reseed/tests.rs`：新增 2 条回归。
- 文档：`AGENTS.md`、`CHANGELOG.md`、`doc/SITES.md`、`doc/OPERATIONS.md`、`doc/TESTING.md`。

门禁状态：全量 Rust 测试 954 条（核心库 816、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 34、`cli_smoke` 19、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。推送后 CI 两个工作流均 success：

- rust：https://github.com/schalkiii/box-send/actions/runs/48027939558
- scripts：https://github.com/schalkiii/box-send/actions/runs/48027939678

工作区干净，HEAD 为 `1d2e42c`。

整体判断：三轮改动的主方向正确，第 10 轮修掉了“404 无限重试”，第 11 轮修掉了“该查的格子静默消失”，第 12 轮补上了北洋园这次评论要求的两条格式。当前不满足“可以收工”：第 10 轮引入了一个会把“接口回包看不懂”误判成“站上已删除”的高风险分支；第 12 轮的副标题去重只覆盖了带 `|` 尾部的一种写法，测试也没有真正压到“旧 MediaInfo 块被清掉”这条路径。

## 二、问题清单

### A1（高）详情接口 200 但解析失败，会被当成 404 落 `gone_from_site`

位置：

- `rust/crates/bsend/src/sites/peergo.rs:304-308`：`torrent_info` 返回 `Result<Option<TorrentInfo>>`。
- `rust/crates/bsend/src/sites/peergo.rs:726-734`：`torrent_info_from` 在缺少 `id` 或标题为空时返回 `None`。
- `rust/crates/bsend/src/reseed/spa.rs:438-444`：`seeding_page_for_id` 把 `None` 一律转成 `NoSuchTorrent`，`what` 写死“详情接口返回 HTTP 404”。

问题：`get_json_or_missing` 只在 HTTP 404 时返回 `Ok(None)`，但 `torrent_info` 在 HTTP 200、JSON 结构变化、标题字段为空时也会返回 `Ok(None)`。第 10 轮之后，这两种 `None` 被合并成“404 → 站上已删除”，做种核验会把仍然存在的种子写成 `gone_from_site`，并停止后续核验。

影响：接口字段改名、返回空对象、返回错误结构时，会误判种子已删除；用户可能据此删掉 qB 里还在做种的残留。文档 `doc/OPERATIONS.md`、`doc/SITES.md` 承诺的是“详情接口明确 404 才落 gone”，代码比文档更激进，属于实现与文档不一致。

建议：

1. 让 `torrent_info` 只在 HTTP 404 时返回 `Ok(None)`；200 但缺 `id`/标题时返回 `Err`，错误文案写明“详情接口回包缺少 id 或标题，不能当成 404”。
2. `seeding_page_for_id` 保持“`None` 才是 404”的语义；解析错误照常上抛，由 `check_seeding` 计入 `errors`，格子不动。
3. 增加三条测试：404 → `NoSuchTorrent`；200 空对象 → 普通错误，不是 `NoSuchTorrent`；200 有 `id` 但标题为空 → 普通错误。

涉及文件：

- `rust/crates/bsend/src/sites/peergo.rs`
- `rust/crates/bsend/src/reseed/spa.rs`
- `rust/crates/bsend/src/reseed/spa.rs` 测试模块

验证方式：在本地 mock 服务依次回 404、200 `{}`、200 `{"id":"1","title":""}`，断言只有第一条能被 `downcast_ref::<NoSuchTorrent>()` 命中；并跑 `cargo test -p bsend reseed::spa` 与全量门禁。

### A2（中）副标题没有 `|` 尾部时，去重直接不执行

位置：`rust/crates/bsend/src/reseed/form.rs:501-524`。

问题：`tjupt_subtitle_without_main_names` 先找 `|` / `｜`，找不到就直接 `return subtitle.to_string()`。如果副标题只有名称、没有 `| 4K | 类型 | 导演` 这类尾部，管理员要求的“副标题不要重复主标题已有的中英文名”完全不会生效。

同一函数还有第二个回退：`kept.is_empty()` 时返回原副标题。也就是说，名称区全是主标题同名时，反而把重复名全部保留。

影响：北洋园这次 654512 有尾部，所以表面通过；换一条只有名称的候选就会漏。测试只覆盖了带 `|` 且有别名可保留的情况，没有覆盖这两种分支。

建议：

1. 没有 `|` / `｜` 时，把整段当作名称区处理，尾部为空。
2. `kept.is_empty()` 时返回尾部（去掉前导空白）；没有尾部就返回空串，让站点/门禁决定是否允许空副标题，不要回退到原文。
3. 名称分隔同时接受 `/` 和全角 `／`。
4. 增加三条测试：无尾部且含重复名；无尾部且全部重复；全角分隔符。

涉及文件：

- `rust/crates/bsend/src/reseed/form.rs`
- `rust/crates/bsend/src/reseed/tests.rs`

验证方式：`cargo test -p bsend tjupt`，并检查生成字段里不再出现主标题中英文名。

### A3（中）英文主标题推导只认点号和下划线，数字片名和空格标题会失效

位置：`rust/crates/bsend/src/reseed/form.rs:527-539`。

问题：`main_english_name` 只按 `.`、`_` 切，遇到第一个四位纯数字就停。以下情况会得不到正确英文名：

- 发布名用空格分隔，如 `The Fall 2006 2160p WEB-DL...`：整段被当成一个 part，年份不会截断，得到整条发布名，和副标题里的 `The Fall` 不相等。
- 片名本身是四位数字，如 `1917.2019.2160p...` 或 `2012.2009.1080p...`：第一个 part 就是四位数字，`take_while` 直接返回空，英文名为 `None`。
- 发布名保留中文前缀，如 `坠入.The.Fall.2006...`：得到 `坠入 The Fall`，和副标题里的 `The Fall` 不相等。

影响：英文主标题重复名会留在副标题里，管理员可能再次退回候选。

建议：

1. 按 `.`、`_`、空格、`-` 统一切词。
2. 跳过开头连续的中文/日文/韩文词，只从第一个含 ASCII 字母的词开始收集。
3. 四位年份只在“已经收集到至少一个含字母的词”之后才作为截断点；这样 `1917` 这种数字片名不会被当成空标题。
4. 增加三条测试：空格分隔、数字片名、中文前缀发布名。

涉及文件：

- `rust/crates/bsend/src/reseed/form.rs`
- `rust/crates/bsend/src/reseed/tests.rs`

验证方式：直接对 `main_english_name` 做表驱动单测；再跑 `tjupt_candidate_puts_mediainfo_before_images_and_dedupes_subtitle`。

### A4（中）`strip_tjupt_mediainfo` 没有被测试真正压到

位置：

- 实现：`rust/crates/bsend/src/reseed/form.rs:543-567`
- 测试：`rust/crates/bsend/src/reseed/tests.rs:419-454`

问题：测试里的 `descr` 只有一张海报和一张截图，没有旧 `[mediainfo]` 块，也没有 `[quote][b]MediaInfo[/b]` 块。测试断言 `!descr.contains("[quote][b]MediaInfo[/b]")` 是空断言，因为输入里本来就没有。`CHANGELOG.md` 写的“已有的 `[mediainfo]` 或通用块先移除，避免重复”目前没有回归保护。

另外两种分支也没有测试：简介里没有图片时追加到末尾；图片用 HTML `<img>` 而不是 `[img]`。

影响：以后改 `strip_tjupt_mediainfo` 或插入位置时，容易出现两份 MediaInfo、旧块残留、或图片被误删，现有测试不会红。

建议：在现有测试里补一个旧的 `[quote][b]MediaInfo[/b]\n[code]旧内容[/code][/quote]` 和一个旧 `[mediainfo]旧内容[/mediainfo]`，断言：

- 输出只剩一个 `[mediainfo]` 块；
- 旧内容不出现；
- 两张图片都还在；
- `[mediainfo]` 在第一张图之前。

再补一条无图片、追加到末尾的测试，和一条 `<img>` 图片的测试。

涉及文件：

- `rust/crates/bsend/src/reseed/tests.rs`

验证方式：`cargo test -p bsend tjupt`；故意删掉 `strip_tjupt_mediainfo` 调用时测试必须变红。

### A5（中）未知站点在 `limit` 之前逐格打日志、逐格加 `errors`，旧站点多格子会刷屏

位置：`rust/crates/bsend/src/review.rs:894-940`，截断在 `:964`。

问题：`collect_seeding_candidates` 在 `items.truncate(limit)` 之前遍历全部内容。配置里已经删掉的旧站点，只要还有多个 `Verifying`/`Seeding` 格子，就会每个格子打一条“跳过 {site}：配置里没有这个站点”，并 `summary.errors += 1`。`--seeding-limit` 只限制后续核验条数，限制不了这段日志和计数。

影响：旧站点有几十上百条残留时，`followup` 输出会被同一句话刷满，`errors` 也会虚高，真正的“打不开详情页”被淹没。

建议：按站点聚合。

1. 用一个 `BTreeMap<String, usize>` 统计每个未知站点的格子数。
2. 每个未知站点只打一条日志，例如“跳过 ghost：配置里没有这个站点，共 12 个格子”。
3. `summary.errors` 每个未知站点只加 1，不要每个格子加 1；或者新增 `unknown_sites` 字段，避免和“请求打不开”混在一起。
4. 测试构造同一未知站点两个格子，断言只打一条日志、`errors == 1`。

涉及文件：

- `rust/crates/bsend/src/review.rs`

验证方式：`cargo test -p bsend review::tests::unknown_site`，再加一条双格子用例。

### A6（低）`Seeding + verifyHash` 本来可以走找回，却被归为人工补记录

位置：`rust/crates/bsend/src/review.rs:761-775`。

问题：现在只有 `Verifying + verifyHash` 返回 `Recover`；`Seeding + verifyHash`、`Reseeded/Assisted + verifyHash` 没有 URL 时都返回 `NeedsManual`。但找回逻辑用的是“名称 + 总大小 + verifyHash 核对”，并不依赖状态；这些格子同样具备自动找回条件。

影响：能自动找回的格子被推给人工，`needs_manual` 数量偏高，和“尽量自动收口”的方向相反。

建议：把 `Recover` 条件放宽为“没有非空 URL 且 `verifyHash` 非空”，不再限定 `Verifying`；仍然保留 `NeedsManual` 给“没有 URL 也没有 hash”的格子。加测试：`Seeding + hash`、`Reseeded + hash` 都返回 `Recover`。

注意：这会增加站点检索请求，仍受 `--seeding-limit` 和站点节流约束；如果担心量太大，可以只在人工 `pull` 留下的 `Seeding` 格子上启用（该状态本来就有 `verifyHash`）。

涉及文件：

- `rust/crates/bsend/src/review.rs`

验证方式：更新 `seeding_candidate_kind_separates_url_recover_and_manual` 的期望，并跑 `cargo test -p bsend review::tests`。

### A7（低）北洋园收尾没有检查独立 MediaInfo 字段，未来加字段会出现两份

位置：

- `rust/crates/bsend/src/reseed/form.rs:471-496`
- `rust/crates/bsend/src/reseed/upload.rs:82-105`

问题：通用构造器会先找 `technical_info` / `media_info` / `media_bdinfo` / `mediainfo` 独立字段；找到就把 MediaInfo 填进独立字段，并且不再内嵌简介。随后 `finalize_tjupt_fields` 无条件把 `info.mediainfo` 再插进 `descr`。当前北洋园上传页没有这个独立字段，所以没有现场问题；一旦站点改版加了独立栏，就会同时出现“独立栏 + 简介块”两份。

影响：当前低；属于防护缺口，站点改版时才会暴露。

建议：`finalize_tjupt_fields` 先检查 `fields` 里是否存在上述独立字段且值非空；存在就跳过简介插入，或者按北洋园站规明确“清空独立字段、只留简介块”，二选一写进注释和测试。

涉及文件：

- `rust/crates/bsend/src/reseed/form.rs`
- `rust/crates/bsend/src/reseed/tests.rs`

验证方式：构造一个带 `mediainfo` 独立字段的 tjupt 表单，断言不会出现两份；再跑现有无独立字段用例，行为不变。

### A8（低）第 10 轮 mock 测试没有校验请求路径

位置：`rust/crates/bsend/src/reseed/spa.rs:1117-1150`。

问题：测试用 `TcpListener` 按顺序回两个响应，但不读请求行、不校验路径。它能证明“第二个响应 404 会变成 `NoSuchTorrent`”，但不能证明第二个请求真的是 `/api/v1/torrents/{id}`；如果客户端顺序或端点变了，测试仍可能通过。

影响：测试保护力偏弱，属于测试严谨性问题，不是线上 bug。

建议：在 mock 里读取请求行，断言包含 `/api/v1/torrents/404`；或至少把请求行收集到 `Vec<String>`，测试结束后检查。

涉及文件：

- `rust/crates/bsend/src/reseed/spa.rs`

验证方式：请求行断言失败时测试必须变红。

## 三、改进建议与优先级

按“先修正确性，再修覆盖面，最后做体验优化”排序。

1. **A1（高，先做）**：修 `torrent_info` 的 404/解析失败混淆。这是唯一会误写 `gone_from_site` 的问题，优先级最高。只动 `peergo.rs`、`spa.rs` 和对应测试，可与其它项并行。
2. **A2 + A3（中，串行）**：都在 `form.rs` 的副标题处理段，放同一分支改，避免两次改同一函数；先补测试再改逻辑。
3. **A5（中，可并行）**：只动 `review.rs` 的未知站点聚合，和 A2/A3 文件不重叠。
4. **A4（中，跟 A2/A3 同分支）**：补 `strip_tjupt_mediainfo` 测试，和 A2/A3 共用 `tests.rs`，不要单独开并行线。
5. **A6（低，跟 A5 同文件）**：`review.rs` 的状态判定，和 A5 串行。
6. **A7（低，跟 A2/A3 同文件）**：`form.rs` 的独立字段防护，和 A2/A3 串行。
7. **A8（低，可随时做）**：只动 `spa.rs` 测试，和 A1 同文件，建议并进 A1 的测试改动。

建议拆成三个执行批次：

- 批次 1：A1 + A8（`peergo.rs`、`spa.rs`）
- 批次 2：A2 + A3 + A4 + A7（`form.rs`、`tests.rs`）
- 批次 3：A5 + A6（`review.rs`）

三个批次的文件写集不重叠，可以并行；每批单独提交、单独跑门禁，不要混在一个提交里。

## 四、七个维度结论

1. **文档一致性**：发现一处明确矛盾。`doc/OPERATIONS.md`、`doc/SITES.md` 写“详情接口明确 404 才落 `gone_from_site`”，但 A1 让 200 解析失败也走同一条路。其余第 10–12 轮文档与代码一致；`CHANGELOG.md` 的 951/952/953/954 是各轮历史口径，不是错误，但读者容易误读，建议以后只保留最终基线。
2. **文档缺漏**：第 12 轮的“旧 MediaInfo 块先移除”只写在 `CHANGELOG.md`，没有在 `doc/SITES.md` 的北洋园段写清“会移除旧块并重排”，也没有写“无 `|` 尾部时怎么处理”。属于说明不足，不构成关键缺口。
3. **架构优化点**：`build_upload_fields_for_site` 里的站点特判继续增加，北洋园这次又加了一段。当前与既有 `luckpt`、`ubits`、`qingwa` 等特判同层，未发现必须拆分的耦合；如果北洋园规则继续增长，建议收进站点规则表，不要继续堆 `if site_id == ...`。
4. **代码写法**：A1 是语义混淆，A2/A3 是边界漏判，A5 是循环内逐条副作用。未发现重复代码、命名混乱或明显的生命周期问题。`strip_tjupt_mediainfo` 的 `to_ascii_lowercase` 索引在 UTF-8 下是安全的，因为只改写 ASCII 字节，未发现越界风险。
5. **测试覆盖率**：第 10–12 轮新增 3 条测试，覆盖了 404 映射、缺 URL 分类、未知站点计数、北洋园主路径。缺口是 A1 的 200 解析失败、A2 的无尾部/全重复、A3 的空格标题/数字片名/中文前缀、A4 的旧块清除/无图/HTML 图、A5 的多格子聚合。
6. **测试严谨性**：第 12 轮测试的 `!descr.contains("[quote][b]MediaInfo[/b]")` 是空断言；第 10 轮 mock 不校验请求路径。两条都属于“跑通但没真正压住目标行为”，建议按 A4、A8 补强。
7. **工程规范**：提交粒度清楚，三轮各自独立提交；fmt、clippy、全量测试、CI 都过；工作区干净。未发现构建脚本、目录结构或版本管理问题。唯一建议是 `CHANGELOG.md` 不要把每轮的历史测试数都留在同一段，容易让后来者以为当前基线在反复变化。

## 五、结论

第 10–12 轮不是“可以收工”的状态。A1 必须先修：它会把接口返回结构变化误判成站点删种，影响覆盖账本和 qB 残留判断。A2/A3 决定北洋园这条评论要求能否在别的候选上稳定复现，A4 决定这段逻辑以后改坏时测试能不能发现。A5 是运行体验问题，放在 A1 之后处理。

本次审计只读代码和文档，没有修改任何文件。
