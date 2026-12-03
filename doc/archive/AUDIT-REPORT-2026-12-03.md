# BoxSend 项目审计报告（2026-12-03）

> 2026-12-03 后续：lajidui 8 MiB 重建把测试基线加到 817；`published_checking_seed` 的 qB 版本结论已按种子修正，只有 star-space 4 条明确是 5.3.0 / 4.6.7 版本差异。本文保留审计时快照。

## 1. 现状描述

- 审计基线：`master = c01b83d feat: 上传页标签逐个判据与未知阻断`，父提交 `7910ac6`。收尾时已到 `e3fd4a0 fix: hdfans 地区档只认产地行` 并推送 `origin/master`；A18 是 2026-12-03 06:01 回访后追加的修复，审计开始时工作区干净，本轮修复和文档都已提交。
- 仓库是公开仓库；受版本控制文件 442 个，Rust 源码 65 个文件、57,434 行，Markdown 33 份，Python 脚本 26 个，PowerShell 脚本 10 个。
- 开发主线是 Rust workspace：`bsend` 核心库、`bsend-cli`、`bsend-gui`。`Sources/`、`Tests/`、`windows/` 是早期存档或打包目录，不作为主线。
- 运行态：配置 148 个源站、自动发种白名单 46 个；`bsend stats` 44 个站、去重后 **202 条**发种记录；`bsend status` 覆盖记录里 `reseeded=176`、`published_awaiting_review=68`、`published_checking_seed=5`、`pending_offers=1`、`manual_check_pending=0`、`gone_from_site=2`、`failed=6`、`skipped=25`、`reseed_draft=52`、`other_version=22`、`same_hash_skip=1`、`assisted=5`。
- 本轮新发：ptzone [198693](https://ptzone.xyz/details.php?id=198693)、凤凰 [39719](https://pt.521.best/details.php?id=39719)、muxuege [60659](https://pt.muxuege.org/details.php?id=60659)、tey [628](https://pt.tey.cc/details.php?id=628)、tjupt [654512](https://www.tjupt.org/details.php?id=654512)、itzmx [13159](https://pt.itzmx.com/details.php?id=13159)、hdfans [288564](http://hdfans.org/details.php?id=288564)；pthome 历史 `manual_check_pending` 定位为候选 [285413](https://www.pthome.net/details.php?id=285413)，已补挂回 qB。
- 质量基线：审计开始时 `cargo test --workspace` 799 条全绿；收尾时 **814 条全绿**（核心 694、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 30、`cli_smoke` 5、GUI 22），`cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- CI 已有 Linux/Windows 测试、MSRV 1.88、`cargo llvm-cov --workspace --exclude bsend-gui --fail-under-lines 77` 覆盖率门槛；`scripts.yml` 有 `py_compile`、`ruff check scripts`、Python unittest、Markdown lint；`rust-release.yml` 在 `v*` tag 构建 CLI/GUI。
- 本机已装 `cargo-llvm-cov` 和 `llvm-tools`，但 Windows GNU 工具链此前报 `can't find crate for profiler_builtins`，所以本轮没有本地跑出行覆盖率；上一次 CI 行覆盖率基线是 80.33%，门槛 77%。
- 站点侧遗留：`published_awaiting_review=68` 等站点审核，`published_checking_seed=5` 部分卡在 tracker 未回包，部分被特定种子/入口拒绝当前客户端（控制对比只有 star-space 4 条明确是 5.3.0 / 4.6.7 版本差异）；`pending_offers=1` 是青蛙 Poirot 294GB 合集，站点要求走 `offers.php` 候选入口。

## 2. 问题清单

### A1：旧的 `multiPicks.tags` 可以绕过标签逐项判据

- 维度：代码写法、架构优化点。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/reseed/form.rs` 的 `apply_site_rules_tail`；`rust/crates/bsend/src/reseed/tags.rs` 的 `apply_tag_plan`；本机配置 `%LOCALAPPDATA%\BoxSend\boxsend.json` 的 `reseedRules.gtk.multiPicks.tags`。
- 问题描述：真实上传先用 `tags::plan_tags` 逐个复选框判定，但随后 `apply_site_rules` 调 `apply_site_rules_tail`，里面的 `multiPicks` 分支会把配置里的 `tags` 再追加进 `fields`。`apply_tag_plan` 原先只追加、不删除已有标签字段，于是 `gtk` 配置的 `["国语","中字"]` 可以在没有内容判据、或判据判定不勾的情况下强行勾上；`FormDrill.picked_tags` 与 `tag_decisions` 也可能不一致。这正是“想勾列表不能当完整规则”的旧问题在配置层的残留。
- 影响范围：标签勾错会被站点审核退回，严重时会把没有国语/中字的种子标成有；`formcheck` 看到的标签结论和真实提交字段不一致，演练失去证据价值。
- 改进建议：标签字段只由 `tags.rs` 决定；`apply_site_rules_tail` 遇到 `tags...` 的 `multiPicks` 项只记提示、不写字段；`apply_tag_plan` 写之前先清掉页面标签组里的旧值，防止旧配置或上一次构造残留。`requiredTags` 是站点级显式必勾规则，保留按配置强制勾的能力，但页面没有控件时仍记缺口阻断。
- affected_files：`rust/crates/bsend/src/reseed/form.rs`、`rust/crates/bsend/src/reseed/tags.rs`、`rust/crates/bsend/src/reseed/tests.rs`、`%LOCALAPPDATA%\BoxSend\boxsend.json`（复核 `gtk.multiPicks.tags` 是否还需要保留）。
- 验证方式：新增 `tag_plan_replaces_stale_tag_fields` 和 `multi_picks_do_not_override_tag_policy` 两条单测；`cargo test -p bsend --lib tag_` 19 条全过；真实 `prepare_upload` 的 `picked_tags` 与页面 `tag_decisions` 一致。

### A2：`wanted_tags` / `wanted_tags_for_site` 仍是一套生产标签口径

- 维度：架构优化点、代码写法。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed.rs` 的 `wanted_tags`、`wanted_tags_for_site`；`rust/crates/bsend/src/reseed.rs` 的 `run_reseed_impl`。
- 问题描述：真实上传已经改用 `tags::plan_tags`，但 `run_reseed_impl` 仍用 `wanted_tags_for_site` 生成 `Vec<String>` 传给 `preflight`。LongPT 的高帧/HDR/高分/英字/特效/高码、熊猫的 DIY 在两套逻辑里各写了一遍；改了一边、漏了另一边就会出现“预检说该勾、表单判据说不勾”或反过来。
- 影响范围：标签规则漂移；维护时要同时改两处；预检结果不能代表最终提交字段。
- 改进建议：`wanted_tags*` 退出生产，只保留在测试里做历史对照；`preflight` 不再接收标签列表，中文字幕只给提示，最终由 `prepare_upload` 的 `picked_tags`、`enforce_chinese_sub_tag` 和 `required_gaps` 硬拦。
- affected_files：`rust/crates/bsend/src/reseed.rs`、`rust/crates/bsend/src/reseed/tests.rs`。
- 验证方式：`cargo check -p bsend --all-targets` 无未使用告警；`preflight` 4 条测试全过；全量 809 条测试全绿。

### A3：LuckPT 中字“预检硬错误”依赖旧标签列表，和真实表单脱节

- 维度：代码写法、测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed.rs` 的 `preflight`；`rust/crates/bsend/src/reseed/form.rs` 的 `enforce_chinese_sub_tag`。
- 问题描述：`preflight` 原先用 `tags.iter().any(|t| t.contains("中字"))` 判断“有没有想勾中字”，但这里并不检查上传页有没有「中字」复选框、勾选是否成功；LuckPT 的硬错误会在表单构造前发生，和最终提交字段不是同一份数据。
- 影响范围：预检可能误拦或漏拦；读者容易把“预检通过”当成标签一定勾上。
- 改进建议：预检只提示“检测到中文字幕，提交前按上传页标签判据检查「中字」”；硬拦放到 `enforce_chinese_sub_tag` 按最终 `picked_tags` 检查；官方 LuckAudit 仍是最终证据。
- affected_files：`rust/crates/bsend/src/reseed.rs`、`rust/crates/bsend/src/reseed/form.rs`、`rust/crates/bsend/src/reseed/tests.rs`、`doc/ARCHITECTURE.md`、`doc/SITES.md`、`AGENTS.md`。
- 验证方式：`preflight` 测试全过；LuckPT 草稿演练仍会在 `prepare_upload` 后因缺「中字」写 `required_gaps`；真实发种前 LuckAudit 仍必须 100/100。

### A4：`prepare_category_fields` 返回 `Result` 但所有错误都被吞掉

- 维度：代码写法。
- 严重程度：低。
- 位置：`rust/crates/bsend/src/reseed/form.rs` 的 `prepare_category_fields`；调用点 `rust/crates/bsend/src/reseed/audit.rs`、`rust/crates/bsend/src/reseed/post.rs`、`rust/crates/bsend/src/reseed.rs`、`rust/crates/bsend-cli/src/commands.rs`。
- 问题描述：函数声明返回 `Result<()>`，但内部把拉取失败等错误都转成 `required_gaps` 后返回 `Ok(())`，实际不会 `Err`；`audit.rs` 和 `commands.rs` 用 `let _ =` 忽略，`post.rs` 和 `reseed.rs` 用 `?`。未来若真的返回错误，演练路径会静默忽略，和真实发种路径不一致。
- 影响范围：目前不是线上 bug，但会留下“诊断路径和真实路径行为不同”的维护陷阱。
- 改进建议：改成返回 `()`，所有缺口统一走 `required_gaps`；调用点去掉 `let _ =` 和 `?`。
- affected_files：`rust/crates/bsend/src/reseed/form.rs`、`rust/crates/bsend/src/reseed/audit.rs`、`rust/crates/bsend/src/reseed/post.rs`、`rust/crates/bsend/src/reseed.rs`、`rust/crates/bsend-cli/src/commands.rs`。
- 验证方式：`cargo check --workspace --all-targets` 通过；`formcheck` / `gatecheck` / 真实发种三条路径都编译通过。

### A5：常驻文档有过期数字、旧审计指针和旧标签函数名

- 维度：文档一致性、文档缺漏。
- 严重程度：中。
- 位置：`doc/TESTING.md` 的 CLI 测试数和“当前审计结论”；`README.md` 文档表；`doc/README.md` 当前报告区；`AGENTS.md` 的 LongPT/熊猫标签段；`doc/SITES.md` 的标签章节；`doc/ARCHITECTURE.md` 的 LuckPT 中字段。
- 问题描述：`doc/TESTING.md` 仍写“CLI 单测 26 + `cli_smoke.rs` 3 条”，实际 CLI 30 条；末尾仍指向 `AUDIT-REPORT-2026-12-01-r2.md`；`README.md` 和 `doc/README.md` 也没有 12-03 审计和洁癖报告。`AGENTS.md`、`doc/SITES.md` 仍把 `wanted_tags_for_site` 当成生产标签入口，实际已退出生产；`doc/ARCHITECTURE.md` 没有“标签逐项判据/未知阻断”的架构段落。
- 影响范围：新 Agent 会按旧函数名找错位置，或把 774/26 这类旧数字当当前值；交接时重复排查。
- 改进建议：统一当前基线为 809 条测试、44 站 195 条；CLI 30 条；文档表加入 `AUDIT-REPORT-2026-12-03.md`、`SOFTWARE-IMPROVEMENT-2026-12-03.md` 和 `NEAT-FREAK-2026-12-03.md`；把标签入口改成 `tags.rs` / `prepare_upload` / `apply_tag_plan`，并补一段架构说明。
- affected_files：`README.md`、`AGENTS.md`、`doc/README.md`、`doc/TESTING.md`、`doc/SITES.md`、`doc/ARCHITECTURE.md`、`CHANGELOG.md`。
- 验证方式：`git grep -n '774\\|161 条\\|CLI 单测 26\\|wanted_tags_for_site' -- README.md AGENTS.md doc` 只命中历史报告或“已退出生产”的说明；Markdown 本地链接 0 死链；`markdownlint` 通过。

### A6：标签结构测试仍缺两条关键回归，CLI/GUI/Kimi 覆盖不完整

- 维度：测试覆盖率、测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed/tests.rs`、`rust/crates/bsend-cli/tests/cli_smoke.rs`、`rust/crates/bsend/src/kimi.rs`、`rust/crates/bsend-gui/src/`。
- 问题描述：标签测试覆盖了标签复选框解析、未知阻断、多组只勾当前组、熊猫 DIY、LuckPT 文案等，但没有专门测“`apply_tag_plan` 会清掉预先存在的旧标签字段”和“`multiPicks.tags` 不会再给标签字段加值”；这两条正是 A1 的回归点。`kimi.rs` 的 40 轮等待和后台标签 `visibilityState=hidden` 分支仍缺测试；CLI 集成冒烟仍只有版本号、缺配置、坏配置三条；GUI 真实窗口渲染和按钮可用性没有自动化。
- 影响范围：A1 这类回归可以再次静默发生；Kimi 后台标签页问题只能靠现场排查；CLI/GUI 的启动级错误可能逃过单测。
- 改进建议：保留本轮新增的两条标签回归；后续给 `kimi.rs` 补“后台标签不发请求、明确报需要切前台”的单元测试；CLI 冒烟逐步补 `stats`、`status`、`preflight` 的坏输入；GUI 至少补按钮状态纯逻辑测试，不追求真实窗口截图。
- 本轮执行：两条标签回归已补；`kimi.rs` 已补 `wait_timeout_error_distinguishes_hidden_tab`；CLI 冒烟已补 `stats`、`preflight` 缺配置两条，`cli_smoke` 从 3 条到 5 条；CLI 单测从 26 到 30。GUI 真实窗口自动化仍未做，保留为后续项。
- affected_files：`rust/crates/bsend/src/reseed/tests.rs`、`rust/crates/bsend/src/kimi.rs`、`rust/crates/bsend-cli/tests/cli_smoke.rs`、`rust/crates/bsend-gui/src/`。
- 验证方式：新增测试先红后绿；全量 809 条测试通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过。

### A7：3 个自动发种站的上传页/标签清单当次没有覆盖

- 维度：工程规范、运行态。
- 严重程度：低。
- 位置：`cspt`、`hdbao`、`gtk`；`%TEMP%\bsend-formcheck-all-final.log`；`%LOCALAPPDATA%\BoxSend\formcheck.json`。
- 问题描述：46 个自动发种站里 43 个取到上传页；`cspt` 明确无发布权限，`hdbao` 返回 HTTP 500，`gtk` 代理/隧道失败；同一轮 `hdfans` 回 HTTP 502、`sbpt` 超时，后两者可能是临时网络。`gtk` 还有 User 等级周六 12:00–周日 23:59 的发布窗口限制，当前 2026-12-03 是周四，不在窗口内。未覆盖的站不能从 730 项的总数里推断它们没有未知标签。
- 影响范围：这 3 个站下一次真实发种前仍要单独抓上传页确认标签；`gtk` 的旧 `multiPicks.tags` 也需要在能打开页面后复核是否保留。
- 改进建议：`hdbao` 换时间/代理重试上传页；`cspt` 等发布权限恢复；`gtk` 在周六窗口内重抓上传页并复核标签，确认 `multiPicks.tags` 是否删除。打不开时保留错误证据，不写成“没有标签”。
- affected_files：`%LOCALAPPDATA%\BoxSend\formcheck.json`、`%LOCALAPPDATA%\BoxSend\boxsend.json`、`doc/SITES.md`。
- 验证方式：3 个站都能取到上传页并生成 `tagOptions`；`tagUnknown` 为 0 或有明确补表记录；`gtk` 在窗口内做一次只读 `formcheck`。

### A8：公开 Git 历史里仍有真实形态的站点 passkey

- 维度：工程规范、隐私与凭据卫生。
- 严重程度：高。
- 位置：历史提交中的 `Tests/BoxSendTests/Fixtures/haidan*.html`、`hdsky-detail.html`、`pter-detail.html`、`pter-freed-response.html`。
- 问题描述：当前工作树的值已换成 `0123456789abcdef` 开头的假值，但历史提交里还能扫到至少 5 个不同的 32 位十六进制值，分布在 haidan、hdsky、pter 三组真实页面夹具中。仓库是公开仓库，这些历史提交可以被任何人克隆。GitHub secret scanning 为空不代表安全，它不认识 NexusPHP 自定义 passkey。
- 影响范围：如果这些值仍有效，拿到历史的人可以构造对应站点的 tracker 地址；轮换前风险持续存在。
- 改进建议：用户在 haidan、hdsky、pter 三个站点逐个轮换 passkey，轮换后更新本机 `boxsend.json` 或 qB tracker；若要求历史也不可见，用 `git filter-repo` 重写历史并强制推送，这会改变所有提交 hash、标签和 CI 链接，必须单独确认后执行。以后新增夹具先脱敏再提交。
- affected_files：历史 `Tests/BoxSendTests/Fixtures/haidan*.html`、`hdsky-detail.html`、`pter-detail.html`、`pter-freed-response.html`；`%LOCALAPPDATA%\BoxSend\boxsend.json`；`doc/PRIVACY-REVIEW-2026-12-01.md`。
- 验证方式：以用户在三个站点完成轮换、旧值请求返回未授权或 tracker 拒绝为准；历史重写需单独确认，本轮不做。

### A9：第三方用户数据夹具仍未脱敏

- 维度：隐私、测试数据管理。
- 严重程度：低。
- 位置：`Tests/BoxSendTests/Fixtures/` 下 76 个含 `userdetails.php?id=` 的 HTML/JSON 夹具。
- 问题描述：这些夹具是真实站点页面快照，包含其他用户的显示名、用户 ID、勋章等；不含密码或 cookie 值，但属于第三方数据。公开仓库会长期保留这些快照。
- 影响范围：第三方用户信息暴露；不影响程序功能。
- 改进建议：本轮不做大规模重写，避免破坏解析测试；以后新增夹具先替换用户名和用户 ID，或只保留解析必需的最小 HTML；隐私说明继续留在 `doc/PRIVACY-REVIEW-2026-12-01.md`。
- affected_files：后续新增夹具；`doc/PRIVACY-REVIEW-2026-12-01.md`。
- 验证方式：新增夹具的 diff 中不再出现真实用户名或 `userdetails.php?id=` 的个人 ID；现有测试仍全绿。

### A10：本机无法跑行覆盖率，只能依赖 CI

- 维度：工程规范、测试覆盖率。
- 严重程度：低。
- 位置：本机 Rust 工具链；`.github/workflows/rust.yml`。
- 问题描述：`cargo-llvm-cov` 和 `llvm-tools` 已安装，但 Windows GNU 工具链报 `can't find crate for profiler_builtins`，本地跑不出行覆盖率；CI 的 Ubuntu job 有 77% 门槛，上一次 80.33%。本地只能跑测试条数和 Clippy，不能提前看到覆盖率变化。
- 影响范围：改核心模块时，覆盖率下降要到 CI 才暴露；本地无法快速定位未覆盖行。
- 改进建议：保持 CI 覆盖率门禁；需要本地覆盖时改用 MSVC 工具链或 Linux 容器/WSL 跑 `cargo llvm-cov`，不为了本地覆盖改生产代码。
- affected_files：`.github/workflows/rust.yml`；本机工具链配置。
- 验证方式：CI 覆盖率 job 通过；本地若切 MSVC/WSL，`cargo llvm-cov --workspace --exclude bsend-gui --fail-under-lines 77` 能产出报告。

### A11：NexusPHP 当前账号认不出 `#userlink` / `#curuser`，同伴表漏判纯文本自己

- 维度：代码写法、测试严谨性、运行态。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/sites/nexusphp/detail.rs` 的 `page_current_user`、`parse_peerlist`。
- 问题描述：`page_current_user` 只认“欢迎回来 / 歡迎回來”后的第一个用户链接，或带“用户信息/个人资料”标题的链接。南洋 PT 的页眉没有欢迎语，当前账号在 `<span id="userlink">`，点赞区在 `<span id="curuser">`；麒麟也有同类结构。`parse_peerlist` 只遍历每行第一个 `<a>`；UBits 给当前账号 `Schalkiii` 不挂主页链接，只有纯文本，所以一直“没看到自己”。结果是种子明明校验 100%、tracker 已回包，仍被留在 `published_checking_seed`。
- 影响范围：做种确认永远差最后一步；南洋 5 条、麒麟 3 条、pthome 7 条、UBits 3 条被卡；用户会以为种子没挂好，反复重投。
- 改进建议：`page_current_user` 增加 `#userlink a, #curuser a` 选择器；`parse_peerlist` 先找带用户主页链接的锚点，再读第一列 `td` 的纯文本，按当前展示名精确匹配。当前展示名从页面账号识别结果传入，不能写死 `Schalkiii`。
- affected_files：`rust/crates/bsend/src/sites/nexusphp/detail.rs`、`rust/crates/bsend/src/review.rs`、`doc/ARCHITECTURE.md`、`AGENTS.md`。
- 验证方式：新增 `current_user_comes_from_nexusphp_userlink_container`、`peerlist_matches_self_name_without_profile_link`；`nexusphp::detail::tests` 13 条全过；南洋、麒麟、pthome、UBits 真实回访全部确认。

### A12：标签判据把 `no-hdr` 误判成 HDR、把 `Bluray x265` 误判成原盘

- 维度：代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/reseed/tags.rs` 的 `has_hdr_any`、`has_hdr10`、`has_hdr10_plus`、`BluRayDisk`、`BluRayDiy`。
- 问题描述：Poirot 1080p Blu-ray x265 10bit 没有 HDR，MediaInfo 的 x265 `Encoding settings` 里有 `no-hdr / no-hdr-opt / no-dhdr10-opt`；旧 `has_hdr_any` 只要看到字符串 `hdr` 就判真，连“no-hdr”也算命中。`has_hdr10` 也可能命中 `no-dhdr10-opt`。标题是 `Bluray x265` 属于重编码，旧 `BluRayDisk` 只判断 `is_bluray_source && !remux`，把任何带 `Bluray` 的标题都算原盘。`muxuege` 和 `tjupt` 的 Poirot 合集 dry-run 显示“预检通过、门禁通过”，实际会勾错两个标签。
- 影响范围：站点审核会退回或改标签；`preflight` 的“通过”不可信；低发种站测试会被错误标签带偏。
- 改进建议：新增 `hdr_hay`，先剔除 `no-hdr`、`no-hdr-opt`、`no-hdr10`、`no-hdr10+`、`no-dhdr10` 等否定声明，再做 HDR 判断；新增 `is_bluray_disk`，要求标题/内容名有 `BD25/BD50/BD66/BD100/BDMV/ISO/原盘` 等结构标记，或 MediaInfo 有 BDMV/Blu-ray Video，同时排除 `remux/bdrip/brrip/web-dl/webrip/x264/x265/h264/h265/hevc/avc`；`BluRayDisk`、`BluRayDiy` 改用这个判据，`BluRay` 源标签保留宽口径。
- affected_files：`rust/crates/bsend/src/reseed/tags.rs`、`rust/crates/bsend/src/reseed/tests.rs`、`doc/ARCHITECTURE.md`、`AGENTS.md`。
- 验证方式：新增 `tag_policy_ignores_x265_no_hdr_and_encode_for_disc_tags`；`cargo test -p bsend --lib tag_policy` 8 条全过；重建发布版后 `preflight --site muxuege --only Poirot` 不再出现「HDR 真彩」「原盘」。

### A13：`existed` 可能是候选区条目，历史 `manual_check_pending` 停在人工

- 维度：运行态、工程规范。
- 严重程度：中。
- 位置：pthome 285413；`coverage.json` 的 `manual_check_pending`；`bsend pull`。
- 问题描述：pthome 的“该种子已存在”不是正式种子，而是 `offers.php` 候选区条目 285413；旧记录一直停在 `manual_check_pending`，没有挂回 qB。候选规则要求成功候选 5 个后才能直接发布，候选 72 小时未通过会删，发布候选后要立即做种；只记“已存在”不处理会被清掉。
- 影响范围：候选种子被判“人工待核对”后没人跟进；qB 里没有做种，候选可能过期。
- 改进建议：遇到 `existed` 先查 `offers.php?search=` 和 `details.php?id=`，区分正式种子和候选；候选也要下载目标种、核对 pieces 后挂回 qB，覆盖从 `manual_check_pending` 改为 `published_checking_seed`。候选不是失败，不重投。
- affected_files：`coverage.json`、`doc/SITES.md`、`AGENTS.md`。
- 验证方式：pthome 285413 已下载、pieces 核对一致、加入 qB、progress=1；`manual_check_pending` 当前为 0。

### A14：做种回访把已确认状态打回“做种待确认”

- 维度：代码写法、测试严谨性、运行态。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/review.rs` 的 `check_seeding` 同伴表未见自己分支。
- 问题描述：`check_seeding` 在 `peers.self_seeding == false` 时无条件写入 `CoverageStatus::Verifying`，不看当前状态。已经确认过 `reseeded` / `assisted` 的种子，只要某一轮同伴表统计延迟或页面暂时没显示自己，就会被打回 `published_checking_seed`。2026-12-03 21:41 回访 sbpt [21667](https://sbpt.link/details.php?id=21667)《坠入》就是现场：备份记录显示此前已确认做种（校验 100% + tracker 回包 + 同伴表看到当前账号），回访却改成了待确认。
- 影响范围：覆盖统计虚增待确认、已确认做种被反复回访；用户会以为种子掉种。这个降级还会掩盖真实的 tracker/同伴表问题。
- 改进建议：新增 `unconfirmed_status`，`reseeded` / `assisted` 保持原状态，只有本来在 `verifying` 的继续留 `Verifying`；note 明确写“保留此前已确认状态，下一轮复核”。被误降级的格子按备份证据恢复，不凭印象手改。
- affected_files：`rust/crates/bsend/src/review.rs`、`coverage.json`、`AGENTS.md`、`doc/ARCHITECTURE.md`。
- 验证方式：新增 `peerlist_miss_does_not_downgrade_confirmed_seeding_status`；`review::tests` 13 条全过；sbpt 21667 已按 `coverage.json.bak-20261202-224627` 恢复 `reseeded`。

### A15：北洋园 `cname` 会取到简介引用块

- 维度：代码写法、测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed/form.rs` 的 `ChineseName` 派生分支。
- 问题描述：tjupt《坠入》副标题是 `坠落 / … | 4K | 类型…`，没有 `【】`；旧逻辑按 `●/◎/\n` 切简介后取第一段含汉字的行，结果把 `[quote]` 里的 `ARDTU工具自动发布` HTML 当成 `cname`。真发前人工核对才暴露。
- 改进建议：先取副标题 `|` 前的名称段，再只认 `◎译名/◎中文名/◎片名` 行；不扫描任意含汉字的行。
- affected_files：`reseed/form.rs`、`reseed/tests.rs`、`AGENTS.md`、`SITES.md`。
- 验证方式：新增 `category_rule_cname_uses_plain_subtitle_before_descr_quote`、`category_rule_cname_reads_only_labeled_descr_line`；复审判 tjupt 的 `cname=坠落`。

### A16：后台回访没有总超时，卡死会占锁

- 维度：运行态、工程规范。
- 严重程度：高。
- 位置：`scripts/bsend-followup.ps1`。
- 问题描述：计划任务 2026-12-03 05:08 启动 `followup --limit 80 --seeding-limit 40`，卡在一个网络请求上 16 小时，只写了“开始回访”一行日志；运行锁一直被 pid=117712 占着，后续真发被拦。
- 改进建议：脚本增加总超时，超时杀掉 bsend 并记 exit=124；不要靠“锁 mtime 超过 2 小时”兜底。
- affected_files：`scripts/bsend-followup.ps1`、`AGENTS.md`。
- 验证方式：停掉卡死进程后，用 `-TimeoutMinutes 10` 跑完 20 条审核 + 20 条做种核验，正常退出。

### A17：hdfans 地区档被 MPAA 分级行带偏

- 维度：代码写法、测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed/form.rs` 的 `fill_hdfans_quality_fields`。
- 问题描述：`processing_sel` 用整段简介匹配地区，《最佳出价》的 `◎MPAA评级　R(美国) / T(Italy) / III(香港)` 先命中“香港”，把产地意大利的片选成 `HK/香港`。人工预检时拦下，没有提交。
- 改进建议：地区只取 `region_from_metadata` 的产地/国家行；意大利、西班牙等欧洲国家归到 `EU/欧洲`；产地行认不出才退回标题+全文。
- affected_files：`reseed/form.rs`、`reseed/tests.rs`、`AGENTS.md`、`SITES.md`。
- 验证方式：新增 `hdfans_region_uses_production_country_not_mpaa_line`，断言 `processing_sel=8`（EU/欧洲）；全量 814 条通过。

### A18：页面认不出当前账号时把已确认做种降级

- 维度：代码写法、测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/review.rs` 的 `check_seeding` 账号识别分支。
- 问题描述：A14 只修了“同伴表没看到自己”的分支；同一函数里“页面上认不出当前账号”仍无条件写 `CoverageStatus::Verifying`。2026-12-03 06:01 回访爱萝莉 [56513](https://mua.xloli.cc/details.php?id=56513) 时，qB 校验 100%、tracker 已回包，但页面认不出账号，格子从 `reseeded` 被打回 `published_checking_seed`，`reseeded` 从 176 变 175。
- 改进建议：账号识别失败和同伴表打不开都只算“本轮没结论”，用 `unconfirmed_status(current)` 保留此前已确认的 `reseeded / assisted`；只有本来就在 `published_checking_seed` 的才继续留这个状态。
- affected_files：`review.rs`、`coverage.json`、`ARCHITECTURE.md`。
- 验证方式：新增 `e2e_missing_current_account_keeps_confirmed_seeding`，页面故意不写当前账号，断言 `reseeded` 不被降级、note 包含“保留此前已确认”；回访后按备份恢复爱萝莉 56513 的 `reseeded`，`bsend status` 回到 `reseeded=176 / published_checking_seed=5`；全量 814 条通过。

## 3. 改进建议汇总

| 编号 | 优先级 | 建议 | affected_files | 并行性 |
| --- | --- | --- | --- | --- |
| A1 | P0 | 标签字段只由 `tags.rs` 决定；`multiPicks.tags` 不写字段；`apply_tag_plan` 先清后写 | `reseed/form.rs`、`reseed/tags.rs`、`reseed/tests.rs`、`boxsend.json` | 与 A2/A3/A4 串行（同一标签链路） |
| A2 | P1 | `wanted_tags*` 退出生产，预检不再接收标签列表 | `reseed.rs`、`reseed/tests.rs` | 与 A1/A3 串行 |
| A3 | P1 | LuckPT 中字硬拦放到最终 `picked_tags`，预检只提示 | `reseed.rs`、`reseed/form.rs`、`reseed/tests.rs`、3 份文档 | 与 A1/A2 串行 |
| A4 | P2 | `prepare_category_fields` 改成返回 `()`，去掉被忽略的 `Result` | `reseed/form.rs`、`reseed/audit.rs`、`reseed/post.rs`、`reseed.rs`、`bsend-cli/commands.rs` | 与 A1/A2/A3 文件重叠，串行 |
| A5 | P2 | 更新 809 条基线、195 条发种、CLI 30 条、12-03 报告指针和标签架构段 | `README.md`、`AGENTS.md`、`doc/README.md`、`doc/TESTING.md`、`doc/SITES.md`、`doc/ARCHITECTURE.md`、`CHANGELOG.md` | 与代码改动串行（文档写集重叠） |
| A6 | P2 | 标签回归、Kimi 后台标签、CLI `stats`/`preflight` 缺配置已补；GUI 真实窗口仍缺 | `reseed/tests.rs`、`kimi.rs`、`cli_smoke.rs`、`bsend-gui/src/` | 已完成的与 A11/A12 并行 |
| A7 | P3 | 重抓 `cspt`、`hdbao`、`gtk`、`hdfans`、`sbpt` 上传页；`gtk` 等周六窗口 | `formcheck.json`、`boxsend.json`、`doc/SITES.md` | 只能按站点时间窗串行 |
| A8 | P0 | 轮换 haidan、hdsky、pter 的 passkey；历史重写单独确认 | 历史夹具、`boxsend.json`、隐私报告 | 需用户操作，不能与代码改动并行完成 |
| A9 | P3 | 后续新增夹具先脱敏 | 后续夹具、隐私报告 | 本轮不做 |
| A10 | P3 | 本地覆盖改用 MSVC/WSL，保持 CI 门槛 | CI 配置、本机工具链 | 可与 A6/A7/A9 并行 |
| A11 | P0 | 当前账号认 `#userlink`/`#curuser`；同伴表匹配纯文本自己 | `sites/nexusphp/detail.rs`、`review.rs`、文档 | 已修，新增 2 条回归 |
| A12 | P0 | HDR 先剔除 `no-hdr`；原盘认 BD 结构，`Bluray x265` 不算原盘 | `reseed/tags.rs`、`reseed/tests.rs`、文档 | 已修，新增 1 条回归 |
| A13 | P1 | `existed` 先区分候选区；候选也下载挂回 | `coverage.json`、`SITES.md`、`AGENTS.md` | 已补挂 pthome 285413 |
| A14 | P0 | 同伴表本轮没看到自己时，已确认的 `reseeded` / `assisted` 不能降级 | `review.rs`、`coverage.json`、`AGENTS.md`、`ARCHITECTURE.md` | 已修，新增 1 条回归并恢复 sbpt 21667 |
| A15 | P1 | `cname` 先取副标题名称段，再只读 `◎译名/◎中文名/◎片名` 行 | `reseed/form.rs`、`reseed/tests.rs`、`AGENTS.md`、`SITES.md` | 已修，新增 2 条回归 |
| A16 | P0 | 后台回访加总超时，超时杀 bsend 并记 exit=124 | `scripts/bsend-followup.ps1`、`AGENTS.md` | 已修，卡死进程已停止 |
| A17 | P1 | hdfans 地区只取产地行；欧洲国家归 EU/欧洲 | `reseed/form.rs`、`reseed/tests.rs`、`AGENTS.md`、`SITES.md` | 已修，新增 1 条回归 |
| A18 | P0 | 账号识别失败时保留已确认的 `reseeded / assisted`，不降级 | `review.rs`、`coverage.json`、`ARCHITECTURE.md` | 已修，恢复爱萝莉 56513 |

## 4. 优先级与并行性

- **P0（先处理）**：A1、A8、A11、A12、A14、A16、A18。A1 是标签字段能被旧配置绕过；A8 是公开仓库历史里的真实形态凭据，代码改动无法替代站点轮换；A11 会让已做种种子永远停在待确认；A12 会把没有 HDR 的重编码勾成 HDR/原盘；A14、A18 会把已确认做种打回待确认；A16 会让后台回访占锁不释放。
- **P1（随后做）**：A2、A3、A13、A15、A17。先把旧标签列表退出生产，再把 LuckPT 中字硬拦放到最终字段；A13 是候选区条目的挂回流程；A15 是中文名字段取到广告行；A17 是地区字段被分级行带偏。
- **P2（并行做）**：A4、A5、A6、A10。A4 只改分类字段调用链；A5 只改文档；A6 的标签/Kimi/CLI 部分已完成，GUI 真实窗口保留；A10 只动 CI/本机工具链。四者文件基本不重叠。
- **P3（按站点时间窗）**：A7、A9。A7 的 `gtk` 必须等周六 12:00 后的发布窗口；A9 只约束后续新增夹具。

## 5. 执行记录（2026-12-03）

- A1：`apply_tag_plan` 改为先清标签字段再写 `check` 项；`apply_site_rules_tail` 遇到 `tags...` 的 `multiPicks` 只记提示、不写字段。新增 `tag_plan_replaces_stale_tag_fields`、`multi_picks_do_not_override_tag_policy` 两条回归。
- A2：`wanted_tags` / `wanted_tags_for_site` 加 `#[cfg(test)]`，退出生产；`run_reseed_impl` 不再生成标签列表；`preflight` 去掉 `tags` 参数。
- A3：`preflight` 对中文字幕只给提示；LuckPT 的硬拦由 `enforce_chinese_sub_tag` 按最终 `picked_tags` 执行。
- A4：`prepare_category_fields` 改为返回 `()`；四个调用点去掉 `let _ =` 和 `?`。
- A5：本轮已更新 `AGENTS.md`、`README.md`、`doc/README.md`、`doc/ROADMAP.md`、`doc/TESTING.md`、`doc/SITES.md`、`doc/ARCHITECTURE.md`、`CHANGELOG.md`；待提交。
- A6：标签两条回归已补；Kimi `wait_timeout_error_distinguishes_hidden_tab` 已补；CLI 冒烟补 `stats`、`preflight` 缺配置两条，`cli_smoke` 从 3 到 5；CLI 单测从 26 到 30。GUI 真实窗口自动化仍未做。
- A7：本轮未重抓 3 个站；`gtk` 不在发布窗口，`hdfans`/`sbpt` 当次分别 502/timeout，保留为待跟进。
- A8：本轮未轮换 passkey；需要用户在三站操作，历史重写未执行。
- A9：本轮不做大规模夹具重写。
- A10：本轮未本地跑覆盖率；CI 门槛保持。
- A11：`page_current_user` 增加 `#userlink a, #curuser a`；`parse_peerlist` 增加第一列纯文本账号名匹配。南洋、麒麟、pthome、UBits 真实回访已确认；新增 2 条回归。
- A12：`hdr_hay` 剔除 `no-hdr` 等否定声明；`is_bluray_disk` 只认 BD 结构或 MediaInfo BDMV，`Bluray x265` 不算原盘。`tag_policy` 8 条全过；重建发布版后 `preflight --site muxuege --only Poirot` 复查通过。
- A13：pthome 285413 已定位为候选，下载目标种、核对 pieces 后挂回 qB；`manual_check_pending` 从 1 变 0。
- A14：`check_seeding` 增加 `unconfirmed_status`，同伴表本轮没看到自己时不再把 `reseeded` / `assisted` 打回 `Verifying`；新增 `peerlist_miss_does_not_downgrade_confirmed_seeding_status`。按备份恢复 sbpt 21667《坠入》的 `reseeded`，并在 note 写明恢复依据。
- A15：`ChineseName` 增加 `chinese_name_from_plain_subtitle` 和 `chinese_name_from_descr`；tjupt《坠入》复审判 `cname=坠落`，不再取 `[quote]` 里的广告行；新增 2 条回归。
- A16：`scripts/bsend-followup.ps1` 增加 `TimeoutMinutes=45`，用 `Start-Process` + `WaitForExit` 限时；停掉凌晨卡死 16 小时的 pid=117712，释放运行锁。
- A17：`fill_hdfans_quality_fields` 的地区线索改为 `region_from_metadata(&info.descr)`，意大利等欧洲国家归 `EU/欧洲`；新增 `hdfans_region_uses_production_country_not_mpaa_line`，全量 814 条通过。
- A18：`check_seeding` 的“页面上认不出当前账号”分支改用 `unconfirmed_status(current)`，和同伴表打不开的分支一样保留已确认状态；回访爱萝莉 56513 后按备份恢复 `reseeded`，`bsend status` 回到 176 / 5。
- 追加真发：muxuege 60659、tey 628、tjupt 654512、itzmx 13159、hdfans 288564，均按 pieces + 文件清单核对后挂回 qB，校验 100%。
- 真实发种：ptzone 198693、凤凰 39719 已发布并挂回；两条仍是 `published_checking_seed`，tracker 未回包。

## 6. 七维结论

1. **文档一致性**：发现问题 A5；当前基线、CLI 条数、审计指针和标签函数名有过期，已在本轮同步。
2. **文档缺漏**：发现问题 A5；`doc/ARCHITECTURE.md` 补了标签逐项判据、HDR/原盘否定词和账号识别/同伴表说明。
3. **架构优化点**：发现问题 A1、A2；标签字段的单一事实来源已收口到 `tags.rs`，旧列表退出生产。
4. **代码写法**：发现问题 A1、A3、A4、A11、A12、A14；绕过、预检口径、`Result` 误用、账号识别、标签误判和做种状态降级已修。
5. **测试覆盖率**：发现问题 A6、A10；标签关键回归、Kimi 后台标签、CLI 缺配置冒烟已补，GUI 真实窗口和本地覆盖率仍有缺口，已登记。
6. **测试严谨性**：发现问题 A3、A6、A11、A12、A14；演练和真实提交现在共用同一份标签判据，账号/同伴表新增真实页面结构回归；做种回访新增“已确认不降级”回归；没有发现“跑通即通过”的新用例。
7. **工程规范**：发现问题 A7、A8、A9、A13；5 个站未覆盖、公开历史 passkey、第三方夹具隐私、候选区挂回都在报告里保留；CI 门禁本身完整。
