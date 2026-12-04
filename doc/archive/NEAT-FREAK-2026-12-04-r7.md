# 洁癖收尾（2026-12-04 r7）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支。完整路径：项目有远端 CI、历史报告索引和跨会话规则文件。本轮只同步文档、规则和证据，没有删除任何文件。

## 一、六面状态

| 事实面 | 状态 | 证据 |
| --- | --- | --- |
| 代码 | `changed-and-verified` | 修复提交 `5d0d015`：`spa.rs` 的 IMDb id 提取支持完整 URL，临时文件名避开 Windows 保留名/结尾点，临时目录加进程 id + 进程内序号。`cargo test --workspace` **894 条**全绿（核心库 763、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 14、GUI 22）；fmt、clippy 通过。 |
| 运行态 | `not-applicable` | 本轮没有部署服务、没有改真实站点、没有改 qB 状态；`bsend` 是本地 CLI。audiences 候选仍等站点审核，没有新的真实批准样本。 |
| 文档 | `changed-and-verified` | `CHANGELOG.md` 记录 SPA 加固和 80.35%；`doc/TESTING.md` 记录 80.35%、`spa.rs` 63.0% 和三条新边界；`doc/archive/README.md` 加 r7 三行索引；r7 审计和修复记录已落盘。 |
| 规则 | `not-applicable` | `AGENTS.md` 的 894 条基线在 r6 已写好，本轮无规则变化；没有改命令示例、站点边界或候选规则。 |
| 记忆 | `not-applicable` | `.workbuddy/memory/README.md` 明确写“测试数会变，以 `doc/TESTING.md` 为准”，不抄进度数字；本轮没有新的长期机制或反复教训需要写入，未改记忆。 |
| 工作区 | `changed-and-verified` | 修复提交 `5d0d015` 已推送；文档和本报告随本次收尾提交。提交后 `git status` 干净，没有 worktree、临时库或未跟踪产物进入仓库。 |

## 二、验证

- Rust：`cargo test --workspace` **894 条**全绿；`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过，仅第三方 `proc-macro-error2 v2.0.1` future-incompat 提示。
- Python：`python -m unittest discover -s scripts/tests -p 'test_*.py'` **83 条**全绿。
- 文档：`npx --yes markdownlint-cli@0.50.0 AGENTS.md CHANGELOG.md README.md "doc/*.md"` 零错误；`git diff --check` 无空白错误。
- CI：Rust run [47275492772](https://github.com/schalkiii/box-send/actions/runs/47275492772) 覆盖率、Ubuntu、MSRV 1.88 已通过，Windows 收尾中；覆盖率 job 行覆盖 **27,318 / 33,997 = 80.35%**，`spa.rs` 从 **61.5%** 升到 **63.0%**（634 / 1,006）。

## 三、改了什么

- `rust/crates/bsend/src/reseed/spa.rs` — 新增 `imdb_id` 扫描；`torrent_file_name` 去结尾点、避开 Windows 保留名；`spa_work_dir` 加进程 id + `AtomicU64` 序号。补三条失败断言后再修，SPA 单测 18 条全绿。
- `CHANGELOG.md` — 记录 SPA 加固和 80.35%。
- `doc/TESTING.md` — 记录 80.35%、`spa.rs` 63.0% 和完整 IMDb URL/保留名/同秒目录边界。
- `doc/archive/AUDIT-REPORT-2026-12-04-r7.md` — r7 七维审计，S1–S3 和修复结果。
- `doc/archive/SOFTWARE-IMPROVEMENT-2026-12-04-r7.md` — 失败测试、最小修复、894 条和 80.35% 结果。
- `doc/archive/README.md` — 加 r7 审计、修复、洁癖三行索引。

## 四、待确认与遗留

- 自动清场：无。没有空目录、零引用静态资源或可机械删除的残留。
- 删除候选：无。没有一次性计划文档、旧副本或调试脚本进入仓库。
- 未决：候选审核通过后的自动挂回仍没有真实批准样本（audiences 候选页仍是“候选种子”）；这是外部站点审核等待项，不用假数据补。
- 未决：`imagebed.rs` 51.9%、`tags.rs` 55.5%、`post.rs` 57.0% 的行覆盖仍是后续测试缺口；本轮只修 SPA，不混做多个模块。
- 未决：本机 `cargo llvm-cov` 不可用，覆盖率以 CI artifact 为准；本报告记录本次 80.35%，不在文档里追每次历史 run。
