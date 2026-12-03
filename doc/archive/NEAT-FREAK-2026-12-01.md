# 洁癖收尾报告（2026-12-01，第二轮）

## 结论

本轮把代码、运行态、文档、规则、记忆和工作区六个事实面重新对了一遍，并完成用户确认的 `artifacts/` 清场。代码和文档改动已验证；公开 Git 历史里的 passkey 风险需要用户在站点侧轮换，不能靠代码提交解决。

## 事实矩阵

| 事实面 | 状态 | 依据 |
| --- | --- | --- |
| 代码 | changed-and-verified | 脚本去绝对路径、证据目录移出仓库、Ruff 53 条清零；Rust 只改一处注释；`cargo test --workspace` 737 条全绿 |
| 运行态 | verified-current | `bsend sites` 148 个站；`bsend stats` 44 个站、161 条；配置 `sourceSites=148`、`autoReseedSites=46` |
| 文档 | changed-and-verified | 新增 `doc/README.md` 索引、第二轮审计、隐私核查、软件改进报告；`README.md`、`AGENTS.md`、`ROADMAP.md`、`OPERATIONS.md`、`SITES.md` 已同步 |
| 规则 | changed-and-verified | `AGENTS.md` 的数据目录改用 `%LOCALAPPDATA%`，收件箱扫描输出改到 `%LOCALAPPDATA%\BoxSend\evidence`；不再引用已删除的 `artifacts/` |
| 记忆 | verified-current（只读） | 现有偏好仍准确；本轮没有新增或修改长期记忆 |
| 工作区 | changed-and-verified | `artifacts/` 已按用户明确确认整目录删除（删除前 692 个文件、90.28 MB）；当前只剩 `.ruff_cache/`、`.workbuddy/`、`rust/target/` 三个忽略目录；分支只剩 `master` |

## 改了什么

- `artifacts/`：整目录删除；当前 `Test-Path artifacts` 为 `False`。
- `doc/README.md`：新增文档索引，区分现役文档、当前收尾报告、历史报告和证据目录。
- `doc/AUDIT-REPORT-2026-12-01-r2.md`：第二轮全仓审计，含八个问题、优先级、`affected_files` 和验证方式。
- `doc/PRIVACY-REVIEW-2026-12-01.md`：公开仓库隐私核查；确认历史提交里仍有真实形态 passkey，当前树已脱敏。
- `doc/SOFTWARE-IMPROVEMENT-2026-12-01.md`：代码质量分支记录，Ruff 清零并接入 CI。
- `README.md`：文档表缩成指向 `doc/README.md`，补最新审计和隐私报告。
- `AGENTS.md`：数据目录改 `%LOCALAPPDATA%\BoxSend`；收件箱扫描输出改 `%LOCALAPPDATA%\BoxSend\evidence`。
- `doc/OPERATIONS.md`：数据目录改 `%LOCALAPPDATA%`；巡检、清理、临时种子的输出路径移出仓库 `artifacts/`。
- `doc/ROADMAP.md`：P3 清场标为已完成；记录删除体积、隐私复核和当前忽略目录。
- `doc/SITES.md`：收件箱扫描输出改新证据目录；历史 iloli 回包留档标明已清理。
- `doc/SITE-REVIEW-2026-11-28.md`：顶部加历史报告标记，说明 `artifacts/` 证据已删除。
- `scripts/scan-site-messages.py`、`scripts/browser-inbox-check.py`、`scripts/clean-live-descr.py`、`scripts/live-smoke.ps1`：输出改到 `%LOCALAPPDATA%\BoxSend\evidence`，写前自动建目录。
- `doc/gui-review/tools/sync-snap.ps1`：用 `$PSScriptRoot` 推导仓库和 `guisnap`，去掉写死路径。
- `scripts/*.py`：Ruff 53 条告警清零；`.github/workflows/scripts.yml` 增加 `ruff check scripts`。
- `rust/crates/bsend-gui/src/main.rs`：只把注释里的示例用户名改成 `<name>`，不改行为。

## 验证

- `cargo test --workspace`：737 条全绿（核心库 623、`coverage_e2e` 58、`other_version` 2、`skip_keywords` 2、CLI 27、`cli_smoke` 3、GUI 22）。
- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过；仍有第三方 `proc-macro-error2 2.0.1` 未来兼容警告，按原计划不自行 patch。
- `markdownlint-cli 0.50.0`：常驻 Markdown 零错误。
- `ruff check scripts`：All checks passed。
- `python -m py_compile`：全部脚本通过。
- `python -m unittest discover -s scripts/tests -p 'test_*.py'`：10 条通过。
- 工作区：`artifacts/` 不存在；`git status --short --ignored` 只剩 `.ruff_cache/`、`.workbuddy/`、`rust/target/`。

## 需要用户决定

- **passkey 轮换**：公开 Git 历史里至少 5 个不同真实形态值，分布在 haidan、hdsky、pter 三组历史夹具；请在对应站点逐个轮换 passkey，并更新本机 `boxsend.json` 或 qB tracker。GitHub secret scanning 为空不代表安全。
- **是否重写历史**：如果要求公开历史也不可见，需要 `git filter-repo` 重写并强制推送，会改变所有提交 hash、标签和 CI 链接；本轮没有执行，等你单独确认。
- **站点侧待审**：杏坛 456304 仍是 `pending_review`，页面仍有 `title="未审"`；只能等站点审核，不需要重发。北洋园 652794 已完成，不需要重发。

## 遗留

- E7：第三方 `proc-macro-error2 2.0.1` 未来兼容警告，等上游或 `gpui` 升级后再跟进。
- E8：已从“可能”确认成“公开历史确有真实形态值”，处置见上面的 passkey 轮换。
- G5：本机仍没有 Swift 工具链，`dotnet` 只有运行时没有 SDK；Swift/.NET 遗留包的真实链路仍未跑。
- A8（第三方夹具里的其他用户名）：本轮不做大规模重写；后续新增夹具先脱敏。
- 运行态另有一项不在本次范围：MoviePilot 进程 105668 仍是临时停止状态，是否恢复等你决定。
