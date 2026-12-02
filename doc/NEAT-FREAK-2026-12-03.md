# 洁癖收尾报告（2026-12-03）

## 结论

本轮做了两遍知识收尾：第一遍在标签判据改动后，第二遍在 Project Audit、修复和软件改进之后，收尾自查时又发现并修了“做种回访把已确认状态打回待确认”的降级问题。最终基线是 **810 条测试全绿**，`bsend stats` 为 **44 个站、去重后 197 条**，`manual_check_pending` 已归 0；代码、运行态、文档、规则和记忆已经对过一遍。当前还有 4 条做种待确认、6 条失败记录、1 条候选入口和 2 条站上已消失，属于站点/客户端或人工决定项，不能靠代码清零；本轮新发 ptzone《妇女参政论者》和 panda《侠女》，并复核了 qB 5.3.0 被 ptzone、凤凰、pthome 拒绝的现场。

## 事实矩阵

| 事实面 | 状态 | 依据 |
| --- | --- | --- |
| 代码 | verified-current（待提交） | 当前 HEAD 仍是 `fix: 修标签判据、账号识别与做种回访降级`；UBits 图床拦截和本轮文档在本轮工作区，尚未提交；810 条测试、格式检查、Clippy 全部通过 |
| 运行态 | verified-current | 配置 148 个源站、46 个自动发种站；`bsend stats` 44 个站、197 条；`reseeded=176`、`published_awaiting_review=64`、`published_checking_seed=4`、`pending_offers=1`、`manual_check_pending=0`、`failed=6`、`gone_from_site=2` |
| 文档 | 已同步，待提交 | `README.md`、`AGENTS.md`、`doc/README.md`、`ROADMAP.md`、`TESTING.md`、`SITES.md`、`ARCHITECTURE.md`、`CHANGELOG.md` 已同步 810 条、197 条、本轮新发和 qB 5.3.0 拒绝原因；三份新报告已落盘 |
| 规则 | verified-current | `AGENTS.md` 已补账号识别、同伴表纯文本、已确认做种不降级、HDR 否定词、原盘结构、`existed` 候选区六条规则，并把凤凰加入 qB 5.3.0 拒绝名单；与 `tags.rs`、`nexusphp/detail.rs`、`review.rs` 的实际行为一致 |
| 记忆 | verified-current（只读） | 现有偏好仍准确；本轮没有新增或修改长期记忆 |
| 工作区 | dirty（仅本轮改动） | `master...origin/master [ahead 1]`；未提交 `reseed/form.rs`、`reseed/tests.rs` 和本轮文档；无 `bsend-state.lock` |

## 这轮经验

1. **“想勾列表”不能当完整规则。** 匹配不到就静默留空，会把站点要求的标签漏掉；标签必须逐个给出“自动判断”或“明确不勾 + 理由”，没映射就阻断。
2. **解析页面文案要按控件边界，不要按固定字符数截。** 麒麟的 `input + <img>`、文字在控件前的 `<label>`、换行说明和密集网格都会把半截 HTML 或空文案带进来。
3. **演练报表和真实提交必须共用同一个判定结果。** 报表再按原始文案二次匹配，会出现“判定有、报表显示 unknown”的假象；现在 `formcheck` 直接输出 `tag_decisions`。
4. **多标签组只能按站点当前分类组勾。** 页面上同时出现有声书、网文、影视等组时，猜错组等于给种子打错标签；没有配置当前组就落未知并阻断。
5. **全量只读演练是发现结构差异的手段，不是发布证据。** 46 站里 5 站当次取不到上传页，只能记为未覆盖；不能因为其余站通过就推断这几站没有标签问题。
6. **“没有 HDR”也可能带 `hdr` 字样。** x265 的 `Encoding settings` 会写 `no-hdr`、`no-dhdr10-opt`；判断 HDR 前要先剔除否定声明，不能做全字符串包含。
7. **带 `Bluray` 不等于原盘。** `Bluray x265` 是重编码；原盘要有 BD25/BD50/BDMV/ISO/原盘等结构标记，或 MediaInfo 的 BDMV/Blu-ray Video。
8. **当前账号不一定在“欢迎回来”后面。** NexusPHP 的 `#userlink`、`#curuser` 都可能包当前账号；同伴表里自己也可能没有主页链接，只剩纯文本显示名。
9. **`existed` 不一定是正式种子。** pthome 的候选区也会回“该种子已存在”；先查 `offers.php` 和 `details.php`，候选也要下载、核对 pieces、挂回 qB，不能停在 `manual_check_pending`。
10. **“本轮没看到”不等于“已经掉种”。** 站点同伴表有统计延迟，回访不能把上一轮已确认的 `reseeded` / `assisted` 无条件改回 `Verifying`；状态收尾要保留已有证据。sbpt 21667 就是被旧逻辑误降级的现场，已按备份恢复。
11. **tracker `status=1` 不一定是没回包，可能是客户端被拒。** qB 5.3.0 在 ptzone、凤凰回 `Banned Client`，在 pthome 回 `Anti-Cheater: You may use Aria2`；种子已挂回、校验 100% 也不能写已做种。先直接请求 announce，确认原因后再决定换客户端，不能反复重投。
12. **图床规则要落到站点边界。** UBits 只认 pixhost，`blu-ray.com` 热链海报即使本机能打开也要剪；这条只在 UBits 生效，不能扩大到所有站，否则会误删正常海报。

## 改动

- `rust/crates/bsend/src/sites/nexusphp/detail.rs`：`page_current_user` 认 `#userlink a` / `#curuser a`；`parse_peerlist` 按第一列纯文本匹配当前展示名；新增 2 条回归。
- `rust/crates/bsend/src/reseed/tags.rs`：新增 `hdr_hay` 剔除 `no-hdr` 等否定声明；新增 `is_bluray_disk`，`BluRayDisk` / `BluRayDiy` 改用；标签字段先清后写。
- `rust/crates/bsend/src/reseed/tests.rs`：新增 `tag_policy_ignores_x265_no_hdr_and_encode_for_disc_tags`、`tag_plan_replaces_stale_tag_fields`、`multi_picks_do_not_override_tag_policy`。
- `rust/crates/bsend/src/lock.rs`：`is_stale_with_liveness` 按 PID 存活性提前接管崩溃锁；新增 `dead_owner_pid_is_stale_before_age_timeout`。
- `rust/crates/bsend/src/kimi.rs`：后台标签页 `visibilityState=hidden` 的明确提示和测试。
- `rust/crates/bsend-cli/tests/cli_smoke.rs`：补 `stats`、`preflight` 缺配置两条。
- `rust/crates/bsend/src/review.rs`：新增 `unconfirmed_status`，同伴表本轮没看到自己时保留已确认的 `reseeded` / `assisted`；新增 `peerlist_miss_does_not_downgrade_confirmed_seeding_status`；按备份恢复 sbpt 21667《坠入》。
- `rust/crates/bsend/src/reseed/form.rs`、`reseed/tests.rs`：UBits 的 `blocked_image_host` 增加 `blu-ray.com` 拦截；新增 `prune_bluray_hotlink_on_ubits_but_keep_pixhost_poster`。
- 文档：`README.md`、`AGENTS.md`、`doc/README.md`、`ROADMAP.md`、`TESTING.md`、`SITES.md`、`ARCHITECTURE.md`、`CHANGELOG.md` 同步 810 条测试、197 条发种、本轮 ptzone/凤凰/pthome/panda 新发、qB 5.3.0 拒绝原因和星陨阁 403 复测。
- 报告：`doc/AUDIT-REPORT-2026-12-03.md` 增加 A11–A14 和执行记录；`doc/SOFTWARE-IMPROVEMENT-2026-12-03.md` 记录测试分支的问题清零；本报告重写为最终版。

## 遗留

- **提交状态**：`HEAD` 仍是 `5953ed6 fix: 修标签判据、账号识别与做种回访降级`；UBits 图床拦截、本轮站点结果和文档尚未提交；`master...origin/master [ahead 1]`，推送仍受代理/网络阻塞。
- **`published_awaiting_review=64`**：等站点审核，当前不能用代码强制收口；panda [142727](https://pandapt.net/details.php?id=142727)《侠女》已加入，下一轮按站点回访。
- **`published_checking_seed=4`**：
  - ptzone [198693](https://ptzone.xyz/details.php?id=198693)：tracker 直接回 `Banned Client`，qB 5.3.0 不在允许列表。
  - ptzone [198707](https://ptzone.xyz/details.php?id=198707)：同上，新发《妇女参政论者》。
  - 凤凰 [39719](https://pt.521.best/details.php?id=39719)：同上，新发《金枝欲孽》。
  - pthome [285413](https://www.pthome.net/details.php?id=285413)：tracker 直接回 `Anti-Cheater: You may use Aria2`，候选补挂。
- **已收口**：sbpt 21690、sbpt 21653、novahd 229162、dragonhd 49362、railgun 61140、kufei 142798、pthome 285413 以外的一批已在 2026-12-03 批量回访确认做种；`reseeded` 从 171 升到 176。
- **`failed=6`**：lajidui《迷失》Too many pieces、haoxue 检索 404、sbpt《星战前传2》本地清单读不到、xingyunge《伪装者》上传 403、luckpt/ptba《脱罪大师》源站没有；其中 xingyunge 本轮复测仍 403，不继续重投，其余保留现场原因。
- **`pending_offers=1`**：青蛙 Poirot 294GB 合集，站点要求走 `offers.php` 候选入口；程序没有自动提交候选页，青蛙 cookies 访问 `offers.php` 回登录页。
- **`gone_from_site=2`**：熊猫 [141276](https://pandapt.net/details.php?id=141276)、麒麟 [479362](https://www.hdkyl.in/details.php?id=479362)；qB 里仍挂该站 tracker，删不删由人决定。
- **公开 Git 历史 passkey**：haidan、hdsky、pter 的历史夹具仍有真实形态值，需要用户在三个站点轮换；历史重写要单独确认。
- **第三方夹具**：`Tests/BoxSendTests/Fixtures/` 下 76 个含 `userdetails.php?id=` 的页面快照未大规模脱敏；后续新增夹具先脱敏。
- **本地覆盖率**：Windows GNU 工具链跑不了 `cargo llvm-cov`，只能依赖 CI 的 77% 门槛。
- **A7 未覆盖站**：`cspt` 无发布权限、`hdbao` HTTP 500、`gtk` 不在发布窗口、`hdfans` 502、`sbpt` timeout；下一轮按站点重抓上传页。
- **GUI 真实窗口**：按钮可用性和真实渲染仍没有自动化，只保留纯状态测试。
