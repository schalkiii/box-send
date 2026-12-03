# 软件改进报告（2026-12-03）

## 结论

本轮走 **测试分支**，只补与审计风险点直接相关的回归，不混做架构重写或功能性改动。基线是 799 条测试，最终 **814 条全绿**；`cargo fmt --all -- --check` 通过，`cargo clippy --workspace --all-targets -- -D warnings` 本轮已在 814 基线重跑通过。代码和文档里可控的问题已经清零；站点审核、tracker 回包、passkey 轮换、第三方夹具脱敏、本地行覆盖率属于外部或环境项，在文末单列，不冒充已清零。

## 1. 覆盖率缺口分析

本机 Windows GNU 工具链跑不了 `cargo llvm-cov`（`can't find crate for profiler_builtins`），所以这里用“测试函数数 + 具体未覆盖分支”做量化，不伪称行覆盖率。CI 仍有 77% 行覆盖率门槛，上一次是 80.33%。

| 模块 | 现有测试 | 量化缺口 | 本轮处理 |
| --- | --- | --- | --- |
| `reseed/tags.rs` | 标签判据 10 条 | 缺 `no-hdr` 否定声明、`Bluray x265` 原盘误判、旧标签字段残留、`multiPicks.tags` 绕过 4 个分支 | 补 3 条，全部通过 |
| `sites/nexusphp/detail.rs` | 详情页/账号/同伴表 11 条 | 缺 `#userlink` / `#curuser` 容器、同伴表纯文本自己 2 个分支 | 补 2 条，全部通过 |
| `lock.rs` | 锁 15 条 | 缺“持有者进程已死但锁未满 2 小时”1 个分支 | 补 1 条，通过 |
| `review.rs` | 回访 12 条 | 缺“同伴表本轮没看到自己时，已确认状态不能降级”1 个分支 | 补 1 条，通过 |
| `kimi.rs` | Kimi 5 条 | 缺后台标签 `visibilityState=hidden` 的明确报错分支 | 补 1 条，通过 |
| `bsend-cli` 冒烟 | 3 条 | 缺 `stats`、`preflight` 缺配置 2 条退出路径 | 补 2 条，全部通过 |
| `bsend-gui` | 22 条纯状态测试 | 真实窗口渲染、按钮可用性没有自动化 | 本轮不做，保留 |
| 复杂计算/golden | 已有 pieces 指纹、layout、判重等 golden | 本轮没有新增复杂算法，不需要新 golden | 不适用 |
| 随机/fuzzing | 已有 bencode 深嵌套、畸形输入等边界用例 | 本轮没有新增解析器；不为了凑数引入随机测试 | 不适用 |

## 2. 测试计划与新增用例

| 用例 | 测试目标 | 输入构造 | 预期检查点 | 状态 |
| --- | --- | --- | --- | --- |
| `tag_policy_ignores_x265_no_hdr_and_encode_for_disc_tags` | 否定词不判 HDR；重编码不判原盘 | Poirot 式 1080p Blu-ray x265 10bit，MediaInfo 带 `no-hdr` / `no-dhdr10-opt`；另加 `Coraline - BD50` 对照 | Poirot 不勾 HDR/原盘；BD50 仍勾原盘 | 通过 |
| `tag_plan_replaces_stale_tag_fields` | 旧标签字段会被清掉 | 预置一组旧 `tags...` 字段，再跑 `apply_tag_plan` | 旧值不残留，只留本次 `check` 项 | 通过 |
| `multi_picks_do_not_override_tag_policy` | `multiPicks.tags` 不能绕过判据 | 配置里放 `tags` 多选，页面标签判据为不勾 | 提交字段不被配置追加标签 | 通过 |
| `current_user_comes_from_nexusphp_userlink_container` | 无欢迎语也能认当前账号 | 南洋式 `<span id="userlink"><a>…</a></span>` 页面 | 返回当前展示名，不取上传者 | 通过 |
| `peerlist_matches_self_name_without_profile_link` | 纯文本自己也能匹配 | 做种者表第一列是纯文本 `Schalkiii`，没有 `<a>` | 识别为自己在做种 | 通过 |
| `dead_owner_pid_is_stale_before_age_timeout` | 崩溃锁不用等 2 小时 | 锁文件 mtime 很新，pid 指向不存在的进程 | 判定陈旧并允许接管 | 通过 |
| `peerlist_miss_does_not_downgrade_confirmed_seeding_status` | 同伴表未见自己不能降级 | 当前状态分别是 `reseeded`、`assisted`、`verifying`、`seeding` | 前两者保持原状态，后两者落 `Verifying` | 通过 |
| `wait_timeout_error_distinguishes_hidden_tab` | 后台标签明确报错 | `visibilityState=hidden` 的 Kimi 回包 | 报“标签页在后台”，不报普通超时 | 通过 |
| `stats_with_missing_config_exits_nonzero` | CLI 缺配置不假装成功 | 不存在的配置文件路径 | 非 0 退出，错误可读 | 通过 |
| `preflight_with_missing_config_exits_nonzero` | 预检缺配置不假装成功 | 不存在的配置文件路径 | 非 0 退出，错误可读 | 通过 |
| `prune_bluray_hotlink_on_ubits_but_keep_pixhost_poster` | UBits 只保留可用图床 | UBits 简介含 `blu-ray.com` 热链和 pixhost 海报 | UBits 剪掉热链、保留 pixhost；其他站不剪 | 通过 |
| `category_rule_cname_uses_plain_subtitle_before_descr_quote` | 无括号副标题也能取中文名 | 副标题 `坠落 / … | 4K | 类型…`，简介开头是 `[quote]` 广告 HTML | `cname=坠落`，不取广告行 | 通过 |
| `category_rule_cname_reads_only_labeled_descr_line` | 简介只读 `◎译名/◎片名` 行 | 副标题全英文，简介含引用块和 `◎译　名　坠落 / The Fall` | `cname=坠落` | 通过 |
| `hdfans_region_uses_production_country_not_mpaa_line` | 地区档不被 MPAA 分级带偏 | 简介产地意大利、MPAA 行含 `III(香港)`，地区下拉有 HK/US/EU | `processing_sel=8`（EU/欧洲），不是 4 或 2 | 通过 |

## 3. 测试结果

- `cargo test --workspace`：**814 条全绿**，0 失败、0 忽略。
  - 核心库 694
  - `coverage_e2e` 59
  - `other_version` 2
  - `skip_keywords` 2
  - CLI 单测 30
  - `cli_smoke` 5
  - GUI 22
- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过；只有第三方 `proc-macro-error2 2.0.1` 的未来兼容提示。
- 定向回归：`tag_policy` 8 条、`nexusphp::detail::tests` 13 条、`lock` 16 条、`review::tests` 13 条、`cli_smoke` 5 条全部通过。
- 真实发布回放：ptzone《下一个素熙》《妇女参政论者》、凤凰《金枝欲孽》、panda《侠女》均发布成功并挂回 qB；pthome 候选 285413 补挂；前四条因 qB 5.3.0 被目标 tracker 拒（`Banned Client` 或 `Anti-Cheater`）仍是 `published_checking_seed`，panda 页面标「未审」已落 `published_awaiting_review`；UBits《绝世天劫》被站点 `Disallowed Content Detected` 拒绝，落 `failed`，没有挂回。

## 4. 覆盖率提升

- 测试函数从 **799** 到 **814**，净增 **15 条**（标签 3、账号/同伴表 2、锁 1、Kimi 1、CLI 冒烟 2、做种回访 1、UBits 图床 1、北洋园 `cname` 2、hdfans 地区档 1、账号识别失败保留做种 1）。
- 本轮没有本地行覆盖率数字；不能把“多 15 条”当成行覆盖率提升。CI 的 `--fail-under-lines 77` 仍是硬门槛，下一次 CI 结果才是行覆盖率的权威数字。
- 新增用例都可独立运行，无顺序依赖；`cargo test --workspace` 一键执行。

## 5. 发现并修复的真实问题

1. **标签字段可被旧配置绕过**：`multiPicks.tags` 会追加标签，`apply_tag_plan` 只追加不删除；已改为先清后写，旧配置只记提示。
2. **HDR/原盘误判**：`no-hdr` 被当成 HDR，`Bluray x265` 被当成原盘；已加否定词剔除和 BD 结构判据。
3. **账号识别缺失**：`#userlink` / `#curuser` 认不出，导致南洋、麒麟、pthome 一直“认不出账号”。
4. **同伴表纯文本自己漏判**：UBits 的 `Schalkiii` 没有主页链接，导致一直“没看到自己”。
5. **崩溃锁要等 2 小时**：进程已死但锁 mtime 新，旧逻辑不接管；已加 PID 存活性判断。
6. **候选区被当正式种子**：pthome 285413 的 `existed` 是候选，不是正式种子；已下载、核对 pieces、挂回 qB。
7. **做种回访会降级已确认状态**：同伴表某一轮没看到自己时无条件写 `Verifying`，把 sbpt 21667《坠入》从 `reseeded` 打回待确认；已改成保留已确认状态，并按备份恢复。**这个回归是在收尾自查时发现的，不是站点侧问题。**
8. **北洋园 `cname` 取到简介引用块**：tjupt《坠入》副标题没有 `【】`，旧逻辑扫简介第一段含汉字的行，把 `[quote]` 里的 `ARDTU工具自动发布` HTML 当成中文名。已改成先取副标题 `|` 前的名称段，再只认 `◎译名/◎中文名/◎片名` 行；补 2 条回归。
9. **后台回访没有总超时**：计划任务凌晨 5:08 的 `followup` 卡在一个网络请求上 16 小时，占着运行锁；`scripts/bsend-followup.ps1` 已加 `TimeoutMinutes=45`，超时杀 bsend 并记 exit=124。
10. **低发种站候选被大体积排序挡住**：`reseed` 按体积优先、每站只取 `dailyLimit` 条，小站默认只看到 200GB+ 合集；用临时配置放大 `dailyLimit` 找候选，真实配置未改，最终真发 5 条小种。
11. **hdfans 地区档被 MPAA 分级带偏**：`processing_sel` 用整段简介匹配，`III(香港)` 先于 `◎产　　地　意大利` 命中，导致《最佳出价》被选成 HK/香港；已改成只取产地行，并把意大利等欧洲国家归到 `EU/欧洲`。**这次在真发前人工核对时拦下，没有提交。**
12. **认不出账号把已确认做种降级**：`check_seeding` 的“页面上认不出当前账号”分支无条件写 `Verifying`；爱萝莉 [56513](https://mua.xloli.cc/details.php?id=56513) 在 qB 校验 100%、tracker 已回包时从 `reseeded` 被打回。已改用 `unconfirmed_status(current)` 保留已有确认，并按备份恢复该格；`bsend status` 回到 176 / 5。

## 6. 问题清零矩阵

| 项 | 状态 | 说明 |
| --- | --- | --- |
| A1 旧 `multiPicks.tags` 绕过 | 已清零 | 代码修复 + 2 条回归 |
| A2 `wanted_tags*` 双口径 | 已清零 | 退出生产，只留测试 |
| A3 LuckPT 中字预检脱节 | 已清零 | 硬拦移到最终 `picked_tags` |
| A4 `prepare_category_fields` 假 `Result` | 已清零 | 改返回 `()` |
| A5 文档过期数字/指针 | 已清零 | 814 条、202 条、报告指针已同步 |
| A6 测试缺口 | 代码侧已清零 | 标签/Kimi/CLI/`cname` 已补；GUI 真实窗口保留 |
| A7 上传页未覆盖 | 未清零（外部） | cspt 无权限、hdbao 500、gtk 窗口、hdfans 已恢复、sbpt 超时 |
| A8 历史 passkey | 未清零（需用户） | haidan/hdsky/pter 轮换；历史重写未执行 |
| A9 第三方夹具 | 未清零（本轮不做） | 76 个页面快照保留，后续新增先脱敏 |
| A10 本地行覆盖率 | 未清零（环境） | Windows GNU 跑不了 llvm-cov，依赖 CI |
| A11 账号识别/同伴表 | 已清零 | 2 条回归 + 真实回访 |
| A12 HDR/原盘误判 | 已清零 | 1 条回归 + 发布版复查 |
| A13 候选区挂回 | 已清零 | pthome 285413 已挂回 qB |
| A14 做种回访降级 | 已清零 | 保留已确认状态 + 1 条回归；sbpt 21667 已按备份恢复 |
| A15 北洋园 `cname` 取到引用块 | 已清零 | 副标题/`◎译名` 行取法 + 2 条回归 |
| A16 后台回访无总超时 | 已清零 | 脚本 45 分钟超时；卡死进程已停止 |
| A17 hdfans 地区档被 MPAA 行带偏 | 已清零 | 只取产地行；欧洲国家映射 EU/欧洲；1 条回归 |
| A18 认不出账号降级已确认做种 | 已清零 | 账号识别失败沿用 `unconfirmed_status`；爱萝莉 56513 已恢复 |
| `manual_check_pending` | 已归 0 | 候选补挂后从 1 变 0 |
| `published_awaiting_review` | 68 条（等站点） | 不是代码问题，按轮回访；本轮新增 muxuege、tey、tjupt、hdfans 四条 |
| `published_checking_seed` | 5 条（等 tracker/站点） | ptzone 198693、ptzone 198707、凤凰 39719、pthome 285413、itzmx 13159；qB 5.3.0 被 tracker 拒或 tracker 未回包，明细见洁癖报告，不写成已做种 |
| `pending_offers` | 1 条（青蛙 Poirot） | 站点要求 `offers.php` 候选，程序不自动提交 |

## 7. 完成判据自查

- [x] 逐模块覆盖率缺口分析已给出量化数字（按测试函数和分支）
- [x] 测试计划每条含目标 / 输入构造 / 检查点
- [x] 关键模块已增加边界与异常用例
- [x] 复杂计算模块的 golden 没有新增需求，本轮不适用
- [x] 没有为了凑数引入不受约束的随机测试
- [x] 用例无顺序依赖，可一键执行
- [x] 测试全绿且为独立调试收敛
- [x] 最终报告已输出
- [ ] GUI 真实窗口自动化（保留）
- [ ] 本地行覆盖率（环境限制，依赖 CI）
