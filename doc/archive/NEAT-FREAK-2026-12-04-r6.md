# 洁癖收尾（2026-12-04 r6）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支。完整路径：项目有远端 CI、历史报告索引和跨会话规则文件。本轮只同步文档、规则和证据，没有删除任何文件。

## 一、六面状态

| 事实面 | 状态 | 证据 |
| --- | --- | --- |
| 代码 | `changed-and-verified` | 测试提交 `0cdc2fe`：`spa.rs` 新增 5 条纯函数测试，并补 422/500/503 错误分类断言。产品代码零改动。`cargo test --workspace` **894 条**全绿（核心库 763、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 14、GUI 22）；fmt、clippy 通过。 |
| 运行态 | `not-applicable` | 本轮没有部署服务、没有改真实站点、没有改 qB 状态；`bsend` 是本地 CLI。audiences 候选仍等站点审核，没有新的真实批准样本。 |
| 文档 | `changed-and-verified` | `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md` 统一到 894 条；`doc/TESTING.md` 记录 CI 行覆盖 80.32%；`doc/archive/README.md` 加 r6 三行索引；r6 审计和软件改进报告已落盘。 |
| 规则 | `changed-and-verified` | `AGENTS.md` 的全量门禁数字从 889 改成 894；没有新增规则、没有改命令示例、没有改站点边界。 |
| 记忆 | `not-applicable` | `.workbuddy/memory/README.md` 明确写“测试数会变，以 `doc/TESTING.md` 为准”，不抄进度数字；本轮没有新的长期机制或反复教训需要写入，未改记忆。 |
| 工作区 | `changed-and-verified` | 测试提交 `0cdc2fe` 已推送；文档和本报告随本次收尾提交。提交后 `git status` 干净，没有 worktree、临时库或未跟踪产物进入仓库。 |

## 二、验证

- Rust：`cargo test --workspace` **894 条**全绿；`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过，仅第三方 `proc-macro-error2 v2.0.1` future-incompat 提示。
- Python：`python -m unittest discover -s scripts/tests -p 'test_*.py'` **83 条**全绿。
- 文档：`npx --yes markdownlint-cli@0.50.0 AGENTS.md CHANGELOG.md README.md "doc/*.md"` 零错误；`git diff --check` 无空白错误。
- CI：Rust run [47274258638](https://github.com/schalkiii/box-send/actions/runs/47274258638) 四个 job 全绿；覆盖率 job 行覆盖 **27,280 / 33,963 = 80.32%**；`spa.rs` 从 **47.5%** 升到 **61.5%**（598 / 972）。r5 收尾提交 `dc2b08c` 的 scripts run [47273356186](https://github.com/schalkiii/box-send/actions/runs/47273356186) 通过。

## 三、改了什么

- `rust/crates/bsend/src/reseed/spa.rs` — 新增 `pick_search_hit`、`external_id`、`torrent_file_name`、`spa_work_dir`、`screenshot_urls` 五条纯函数测试；既有重复/HTTP 错误测试补 422、500、503 边界。
- `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/TESTING.md`、`doc/ROADMAP.md` — 894 条基线和 80.32% 行覆盖；`CHANGELOG.md` 记录 SPA 测试和覆盖率提升；`doc/TESTING.md` 补 SPA 纯函数覆盖点。
- `doc/archive/AUDIT-REPORT-2026-12-04-r6.md` — r6 七维审计，S1 测试缺口、S2 IMDb URL 提取、S3 临时文件名/目录加固。
- `doc/archive/SOFTWARE-IMPROVEMENT-2026-12-04-r6.md` — 测试分支缺口分析、五条用例、实施调试和 80.32% 结果。
- `doc/archive/README.md` — 加 r6 审计、测试、洁癖三行索引。

## 四、待确认与遗留

- 自动清场：无。没有空目录、零引用静态资源或可机械删除的残留。
- 删除候选：无。没有一次性计划文档、旧副本或调试脚本进入仓库。
- 未决：审计 S2（`external_id` 从完整 IMDb URL 取 id 会先命中 `https` 里的 `tt`）和 S3（Windows 保留名、临时目录同秒碰撞）仍在，属于低优先级代码质量项，留到下一轮单独处理；当前调用方传的是已归一化的 `tt...`，不是现网故障。
- 未决：候选审核通过后的自动挂回仍没有真实批准样本（audiences 候选页仍是“候选种子”）；这是外部站点审核等待项，不用假数据补。
- 未决：`imagebed.rs` 51.9%、`tags.rs` 55.5%、`post.rs` 57.0% 的行覆盖仍是后续测试缺口；本轮只做 SPA，不混做多个模块。
- 未决：本机 `cargo llvm-cov` 不可用，覆盖率以 CI artifact 为准；本报告记录本次 80.32%，不在文档里追每次历史 run。
