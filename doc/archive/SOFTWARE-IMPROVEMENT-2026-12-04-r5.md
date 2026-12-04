# 软件改进报告（2026-12-04 r5，测试分支）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`。只走测试分支，不改产品逻辑、不改站点规则、不改 GUI 布局。基线是 r4 的 Rust 885 条 / Python 83 条 / CI 行覆盖 79.02%。

## 一、覆盖率缺口分析

CI lcov 按文件统计（`cargo llvm-cov --workspace --exclude bsend-gui`）：

| 文件 | 已覆盖 / 可计行 | 行覆盖 | 缺口 |
| --- | --- | --- | --- |
| `bsend-cli/src/commands.rs` | 752 / 2,067 | 36.4% | `cmd_sites` 0/164、`cmd_cookies` 0/92、`cmd_inbox` 0/108、`cmd_followup` 0/71、`cmd_preflight` 0/49、`cmd_reseed` 0/60、`cmd_formcheck` 0/81、`cmd_layoutcheck` 0/63、`cmd_autopost` 0/63、`cmd_scan` 0/43、`cmd_stats` 0/30 |
| `bsend-cli/src/main.rs` | 25 / 105 | 23.8% | 参数分派和错误出口；已有少量 `cli_smoke` |
| `bsend/src/reseed/spa.rs` | 416 / 875 | 47.5% | 肉丝 SPA 的异常分支 |
| `bsend/src/imagebed.rs` | 221 / 426 | 51.9% | 图床上传失败/重试分支 |
| `bsend/src/reseed/tags.rs` | 283 / 510 | 55.5% | 标签组边界 |
| `bsend/src/reseed/post.rs` | 576 / 1,011 | 57.0% | 发后定位/挂回异常 |
| `bsend/src/review.rs` | 849 / 1,132 | 75.0% | 候选批准后的真实样本 |
| 候选核心其他文件 | — | `audit.rs` 85.0%、`upload.rs` 80.2%、`nexusphp.rs` 82.6% | 候选逻辑本身已高于总覆盖 |

本轮选 S1：先补无网络依赖、用户可见的 CLI 命令，收益最大、不会碰生产逻辑。`spa`、`imagebed`、`tags`、`post` 的异常分支需要真实站点或复杂 mock，留到后续轮次，不在本轮混做。

## 二、测试计划

| 用例 | 测试目标 | 输入构造 | 预期检查点 |
| --- | --- | --- | --- |
| `sites_renders_json_markdown_and_human_tables` | 覆盖 `cmd_sites` 的 JSON/Markdown/人读三种输出、排序、状态和 cookie 计数 | 临时配置：alpha 启用且 fail，beta 停用且 paused/reseedPaused；`formcheck.json` 带 `error`，`pieces-cache.json` 带 ok/fail，`cookies.json` 给 alpha 一条未过期 cookie | JSON 字段逐项相等；Markdown 表头正确、`|` 转成 `/`；人读输出含“站点档案（2 个）” |
| `stats_excludes_candidate_pending_from_formal_posts` | 覆盖 `cmd_stats` 的人读表和 `--json`，并证明候选不算正式发种 | 临时 `auto-audit.jsonl`：一条 `posted`、一条同 key 的旧 `posted_unresolved`、一条 `candidate_pending` | 人读只算 1 条且只显示正式 URL；JSON 长度 1、`posted=1`、`lastUrl` 指向正式详情页 |
| `cookies_reports_auth_expiry_and_missing_site` | 覆盖 `cmd_cookies` 的默认站点视图、`--all`、过期标记、鉴权列和非法 `--from` | 临时配置 alpha/beta 两个站；`cookies.json` 给 alpha 一条未过期鉴权 cookie + 一条已过期 cookie，另给 extra 一条会话级 token | 默认视图 alpha 显示“有”“已过期”，beta 显示“缺”；`--all` 显示两个域名和“会话级”；非法 `--from` 非零退出并提示 `--from 只支持` |
| `report_renders_one_index_entry_and_writes_json` | 覆盖 `cmd_report` 的空索引提示和单条内容报表/JSON 落盘 | 临时配置先不写 `coverage.json`，跑一次 `report`；再写入一条 `seeding` 内容，跑 `report --top 5 --json` | 第一次输出“索引是空的”“bsend scan”；第二次输出“覆盖报告”、站点行和“qB覆盖率”，JSON 含 `siteId=mock`、`contents=1` |

四条用例都走真实 `bsend` 二进制，不连 qB、不请求外网，使用 `std::env::temp_dir()` + PID 的独立目录，可单独运行、无顺序依赖。

## 三、实施与调试

- 在 `rust/crates/bsend-cli/tests/cli_smoke.rs` 追加四组测试，复用现有 `bsend()` 和 `temp_path()` 辅助函数。
- 第一次运行 `cargo fmt --all -- --check` 报两处格式差异（`cookies --from nope` 参数换行、文件末尾空行）；执行 `cargo fmt --all` 后复跑通过。
- `cargo test -p bsend-cli --test cli_smoke`：14 条全绿；新增 4 条中，`report` 第一次因断言“stdout 必须出现内容名”失败，实际报告只列站点行、内容名只在未覆盖列表里；改成断言“覆盖报告 + qB覆盖率 + JSON 的 siteId/contents”后通过。
- `cargo test --workspace`：889 条全绿；核心库 758、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 14、GUI 22。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过，仅第三方 `proc-macro-error2 v2.0.1` future-incompat 提示。
- Python 83 条：全绿。

## 四、结果

- 新增 4 条 CLI 冒烟，`cli_smoke` 从 10 条增至 14 条，Rust 全 workspace 从 885 条增至 889 条。
- CI run [47272651168](https://github.com/schalkiii/box-send/actions/runs/47272651168) 的覆盖率 job 通过，行覆盖从 **79.02%** 升到 **80.02%**（27,098 / 33,866），越过 80% 目标。
- 未改任何产品代码；`cmd_sites`、`cmd_stats`、`cmd_cookies`、`cmd_report` 的现有行为被测试固定，后续重构输出格式会直接红。

## 五、完成判据

- [x] 逐模块覆盖率缺口分析，量化到文件/函数
- [x] 测试计划每条含目标 / 输入构造 / 检查点
- [x] 关键模块增加边界与异常用例（过期 cookie、缺失站点、候选同 key 纠正、Markdown 竖线）
- [x] 用例无顺序依赖，可一键执行
- [x] 测试全绿且为独立调试收敛
- [x] 最终报告已输出
- [x] 覆盖率提升数字已回填：79.02% → 80.02%
