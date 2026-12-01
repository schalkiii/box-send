# 洁癖收尾报告（2026-12-01）

## 结论

本轮把代码、运行态、文档、规则、记忆和工作区六个事实面重新对了一遍。代码和文档已改完并验证；清场候选只做了只读盘点，没有删除任何文件或分支，等用户看完这份汇报后确认。

## 事实矩阵

| 事实面 | 状态 | 依据 |
| --- | --- | --- |
| 代码 | changed-and-verified | `index.rs` 去掉刚赋值后的 `unwrap`，`report.rs` 把跨段 `expect` 改成显式跳过，`region_from_metadata` 补了四个英文地区别名用例；`cargo test --workspace` 737 条全绿 |
| 运行态 | verified-current | `bsend sites` 148 个站；`bsend stats` 44 个站、161 条；当前配置 `sourceSites=148`、`autoReseedSites=46` |
| 文档 | changed-and-verified | `README.md`、`AGENTS.md`、`doc/ROADMAP.md`、`doc/AUDIT-REPORT-2026-11-30.md` 已同步；新增 `doc/AUDIT-REPORT-2026-12-01.md` 和本报告 |
| 规则 | changed-and-verified | `AGENTS.md` 测试基线从 713 改为 737；其余规则未发现死引用或自相矛盾 |
| 记忆 | verified-current（只读） | 现有偏好仍然准确，没有新增或修改记忆；本轮没有产生需要跨会话保留的新教训 |
| 工作区 | pending（待用户确认清场） | 工作区只有本轮改动；分支只剩 `master`；`artifacts/` 约 90.28 MB、6 个含 passkey 的 torrent；没有 `reseed.rs` 备份，也没有 `main` / `rust/coverage` 分支 |

## 改了什么

- `README.md`：当前基线改为 2026-12-01、148 个站、46 个白名单、44 个站 161 条、737 条测试；补了“书籍/PDF 只能手动发种”的说明；文档表补了 2026-12-01 审计报告。
- `AGENTS.md`：全量测试注释从 713 改为 737，仍注明“数量以 `doc/TESTING.md` 为准”。
- `doc/ROADMAP.md`：`SITES.md` 的站点数改为 148；新增 2.6 节记录本轮审计、E6 关闭、代码质量收口和清场候选实际值；P3 的 `unwrap/expect` 标为已完成，清场候选按当前实测改写。
- `doc/AUDIT-REPORT-2026-11-30.md`：顶部加后续复核说明，E6 标为已关闭；E7、E8、G5 继续 pending，不改写当时的判断。
- `doc/TESTING.md`：补一句“2026-12-01 新增的是地区别名断言，不新增测试函数，总数仍是 737”，避免下次把断言数当成测试数。
- `doc/AUDIT-REPORT-2026-12-01.md`：本轮完整审计报告，含七个维度、问题清单、改进建议、优先级和并行性。
- `rust/crates/bsend/src/index.rs`：先用 `fetched` 算指纹，再移进 `files`，不再对刚赋值的 `Option` 做 `unwrap`。
- `rust/crates/bsend/src/report.rs`：候选循环改为 `let Some(src) = ... else { continue; }`，把跨段隐式约定变成显式兜底。
- `rust/crates/bsend/src/reseed/form.rs`：补充 `alias_position` 的输入说明，明确传入的是已去掉空白的行。
- `rust/crates/bsend/src/reseed/tests.rs`：地区别名用例补 `United Kingdom`、`United States`、`New Zealand`、`Mainland China` 和 `Ukraine` 负例。

## 验证

- `cargo test --workspace`：737 条全绿（核心库 623、`coverage_e2e` 58、`other_version` 2、`skip_keywords` 2、CLI 27、`cli_smoke` 3、GUI 22）。
- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过；仍有 E7 的 `proc-macro-error2 2.0.1` 未来兼容警告，按原计划不自行 patch 第三方。
- `markdownlint-cli 0.50.0`：常驻 Markdown 零错误。
- 提交与远端：代码和文档提交 `9aad92c` 已推送 `origin/master`；本轮 CI 的 rust 四个 job 和 scripts 的 syntax + markdown 都是 success。
  rust：https://github.com/schalkiii/box-send/actions/runs/46550515800
  scripts：https://github.com/schalkiii/box-send/actions/runs/46550515877

## 需要用户决定

- **清场候选**：`artifacts/` 约 90.28 MB 历史证据，里面有 6 个含 passkey 的 torrent：`hdvideo-26007.torrent`、`hdvideo-74646.torrent`、`pthome-285043.torrent`、`sbpt-21692.torrent`、`sbpt-21693.torrent`、`sbpt-21786.torrent`。这些是巡检证据，也可能是凭据形态；未确认前一个都没删。可以全留、只删旧日志和重复页面，或全删，等你明确说。
- **站点侧待审**：杏坛 456304 仍是 `pending_review`，页面仍有 `title="未审"`；只能等站点审核，不需要重发。北洋园 652794 已完成，不需要重发。

## 遗留

- E7：第三方 `proc-macro-error2 2.0.1` 未来兼容警告，等上游或 `gpui` 升级后再跟进。
- E8：历史提交里若出现过真实 passkey，需要你在对应站点逐个轮换；当前受控夹具已脱敏。
- G5：本机仍没有 Swift 工具链，`dotnet` 只有运行时没有 SDK；Swift/.NET 遗留包的真实链路仍未跑。
- A7：`SpecificCat` / `District` 的兜底已抽成 `region_or_default`，本轮已修，不再列为遗留。
- A8：`scripts/` 仍有 53 条 Ruff 告警，未进 CI；按存量债务分批处理，不一次性塞进门禁。
- 运行态另有一项不在本次范围：MoviePilot 进程 105668 仍是临时停止状态，是否恢复等你决定。

复核现场仍保留，等待用户确认后再清场。
