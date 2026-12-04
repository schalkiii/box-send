# 洁癖收尾报告（2026-12-04 r2）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支。对象是 audiences 只读预览、`[mediainfo]` 改写和本轮文档/测试收尾。按轻量路径执行。

## 事实面状态

| 事实面 | 状态 | 证据 |
| --- | --- | --- |
| 代码 | `changed-and-verified` | `cargo test --workspace` 864 条全绿（核心库 743）；`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过，仅第三方 `proc-macro-error2 v2.0.1` future-incompat。 |
| 运行态 | `changed-and-verified`（只读） | audiences `upload_preview.php` 真实只读回放返回 `ok=true`，唯一检查“按当前规则，这个种子会进入候选区等待审核”；没有正式发布，没有候选区详情页。证据：`%LOCALAPPDATA%\BoxSend\evidence\audiences-preview-20261204.json`。另验证带/不带 `X-Requested-With` 都返回 `application/json`，Rust 的 `post_upload` 不加该头也能拿到 JSON。 |
| 文档 | `changed-and-verified` | `README.md`、`AGENTS.md`、`CHANGELOG.md`、`doc/ARCHITECTURE.md`、`doc/SITES.md`、`doc/ROADMAP.md`、`doc/TESTING.md` 已同步 864/743、只读预览、`ok=true` 条件、audiences `[mediainfo]`；测试条数不再写 857/863。 |
| 规则 | `changed-and-verified` | `AGENTS.md` 新增只读预览规则：`ok=true` 下 error/候选区才拦，预览服务失败只警告；audiences MediaInfo 用 `[mediainfo]`，只改这一站。 |
| 记忆 | `changed-and-verified` | `.workbuddy/memory/README.md` 增加两条可复用经验：预览不替代 `existed` 判重；audiences 的 `[code]` 会被预览判错。 |
| 工作区 | `verified-current` | 已提交并推送 `bf2d63d`，`git status --short --branch` 显示 `## master...origin/master`，工作区干净；提交内只有本轮预期改动和新增 `upload_preview.rs`，没有调试脚本、旧副本或临时日志进入仓库。`.pytest_cache`、`.ruff_cache` 是工具缓存，未动。 |

## 改动 / 新建

- `rust/crates/bsend/src/reseed/upload_preview.rs` — 新模块：端点识别、只读预览请求、JSON 解析、候选/错误阻断。
- `rust/crates/bsend/src/reseed/upload.rs` — 正式 POST 前调用预览；预览通过时把站点识别的种子名和 `info_hash` 写进日志。
- `rust/crates/bsend/src/reseed/form.rs` — audiences 专用 `[mediainfo]` 改写。
- `rust/crates/bsend/src/reseed/tests.rs` — 候选、error、预览服务失败三条 mock 站点回归，以及 audiences 标签测试。
- `doc/archive/AUDIT-REPORT-2026-12-04-r2.md` — 本轮五条新问题的审计报告。
- `doc/archive/SOFTWARE-IMPROVEMENT-2026-12-04-r2.md` — 测试分支报告：新增 1 条，累计本轮 7 条。
- `doc/archive/NEAT-FREAK-2026-12-04.md` — 加事后更正：上一轮删除临时日志前没有先汇报确认。
- 现役文档 — 同步预览、`ok=true` 条件、`[mediainfo]`、测试基线和站点现状。

## 待你确认

- 已自动清场：无。本轮没有删除任何文件。
- 删除候选：无。`1.webp` 已被 Git 跟踪，`.screenshots/` 和 `doc/archive/` 历史报告都保留；`.pytest_cache`、`.ruff_cache` 是工具缓存，不在本轮清场范围。
- 无法裁决：无。

## 遗留

- `done`：本轮改动已提交并推送 `bf2d63d`。GitHub Actions `rust` run [47250208009](https://github.com/schalkiii/box-send/actions/runs/47250208009) 成功：ubuntu、MSRV 1.88、windows、覆盖率四 job 全绿，覆盖率门槛 `--fail-under-lines 77` 通过；`scripts` run [47250207972](https://github.com/schalkiii/box-send/actions/runs/47250207972) 成功。
- `pending`：audiences 正式候选回包仍未验证。只读预览已证明会进候选区；要拿候选详情页和覆盖状态，只能人工在站点提交，或先改 `G1 发布入口` 门禁再做受控真发。
- `pending`：audiences 判重仍受 Kimi 浏览器标签页 `visibilityState=hidden` 影响，Turnstile 不渲染；需要在页面前台时再跑。
- `pending`：`gatecheck` 完整 CLI 端到端仍缺；当前有共享门禁和候选区 CLI 回归，没有假站点跑完整 `cmd_gatecheck`。
- `out-of-scope`：本机 Windows GNU 工具链不能跑 `cargo llvm-cov`；覆盖率以 CI 的 77% 行覆盖率门槛为准。
- 未消除 warning：`proc-macro-error2 v2.0.1` 的 future-incompat，来自第三方依赖。

## 门禁记录

- Rust：`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过；`cargo test --workspace` 864 条全绿。
- Python：`python -m compileall -q scripts` 通过；`python -m unittest discover -s scripts/tests -p 'test_*.py'` 81 条全绿。本机没有安装 `ruff`，静态检查交给 CI 的 `scripts.yml`。
- Markdown：本轮现役文档用 `npx --yes markdownlint-cli@0.50.0` 检查通过；归档报告按 `.markdownlintignore` 不参与。
