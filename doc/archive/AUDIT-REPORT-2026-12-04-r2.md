# 项目审计报告（2026-12-04 复审 r2）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支。对象是 `audiences` 只读预览接入、`[mediainfo]` 技术块改写，以及对应文档和测试；不重新审计全仓历史结论。

## 一、现状描述

- 仓库是 Rust workspace（`bsend` 引擎、`bsend-cli`、`bsend-gui`），另有 Python 维护脚本、Swift 原版和 Windows 打包脚本。
- 本轮改动 12 个文件，新增 1 个模块：`rust/crates/bsend/src/reseed/upload_preview.rs`。代码差异集中在预览端点识别、提交前预览、audiences MediaInfo 改写和对应测试。
- 当前门禁：`cargo test --workspace` 864 条全绿（核心库 743、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 31、`cli_smoke` 5、GUI 22）；Python 81 条全绿；`cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过，仅有第三方 `proc-macro-error2 v2.0.1` future-incompat 提示。
- 真实只读预览已回放：audiences 的 `upload_preview.php` 返回 `ok=true`，唯一检查是“按当前规则，这个种子会进入候选区等待审核”；没有正式提交，也没有候选区详情页。

## 二、问题清单

| ID | 位置 | 问题描述 | 严重程度 | 影响范围 |
| --- | --- | --- | --- | --- |
| A1 | `AGENTS.md`、`doc/ARCHITECTURE.md`、`doc/TESTING.md`、`CHANGELOG.md` | 只写了“预览 error 或候选区就停”，没写清这个判断只在 `ok=true` 下生效；`ok=false` 按设计只警告。读者会以为预览服务故障也会挡发布，和代码行为不一致 | 中 | 运维和后续 Agent 会误判拦截条件，可能为了“让预览通过”去改坏掉的预览服务 |
| A2 | `rust/crates/bsend/src/reseed/tests.rs` | 已有候选区和 error 的拦截测试，但没有“预览服务自身失败仍继续提交正式种子”的回归；以后改 `blocking_reason` 很容易把整站发布挡死而 CI 不会发现 | 中 | 预览端点临时故障时全站无法发种，属于功能回归 |
| A3 | `doc/SITES.md` 的 audiences 三处条目 | 一处仍写“候选回包未实测”，一处仍写“预览未接入”，和本轮已完成的只读预览回放、`upload_preview.php` 接入矛盾 | 低 | 站点现状出现两个版本，人工核对时会按旧说法重复排查 |
| A4 | `doc/archive/NEAT-FREAK-2026-12-04.md` | 报告写“已自动清场 `full-test-20261204.log`”，但当时没有先向用户汇报并等确认；文件本身是临时输出，流程违反了 neat-freak 的清场确认要求 | 低 | 历史证据把越权删除写成正常收尾，后续会话可能照抄 |
| A5 | `rust/crates/bsend/src/reseed/upload.rs` | 预览返回的 `file.name` / `file.info_hash` 已解析但没写进日志；真实运行时只留在临时证据 JSON，排查“站点到底认了哪个种子”要多翻文件 | 低 | 发种排错成本增加，预览证据和提交日志对不上 |

七维结论：

1. 文档一致性：发现 A1、A3，已修正。
2. 文档缺漏：预览端点、`ok=true` 条件、audiences `[mediainfo]` 规则已补进 `ARCHITECTURE`、`SITES`、`TESTING`、`AGENTS`、`CHANGELOG`；没有新的缺漏。
3. 架构优化点：预览逻辑独立在 `reseed/upload_preview.rs`，通过 `submit_form_upload` 单点接入，没有把站点判断塞进 CLI 或 GUI；本维度未发现新问题。
4. 代码写法：端点识别、JSON 解析和阻断原因分层清楚；发现 A5 的证据未落日志，已补。未发现重复代码或命名问题。
5. 测试覆盖率：发现 A2，已补预览服务失败仍继续提交的 mock 站点测试；核心库从 742 增至 743，全 workspace 从 863 增至 864。
6. 测试严谨性：候选区、error、普通警告、端点覆盖、服务失败五类路径都有独立断言；mock 测试直接检查 `POST /upload_preview.php` 与 `POST /takeupload.php` 的次数，不是只看返回文字。
7. 工程规范：新文件随模块声明进入编译，fmt/clippy 通过；未发现未使用的临时文件进入 Git 索引。`target/` 和系统临时证据不在仓库内。

## 三、改进建议

### A1 文档写清 `ok=true` 前置条件

- 具体做法：在 `AGENTS.md` 的预览规则、`doc/ARCHITECTURE.md` 的只读预览段、`doc/TESTING.md` 的预览测试说明和 `CHANGELOG.md` 的本轮条目里统一写成“`ok=true` 下 error/候选区才拦；网络、非 JSON、HTTP 非 2xx 或 `ok=false` 只警告”。
- 涉及文件：`AGENTS.md`、`doc/ARCHITECTURE.md`、`doc/TESTING.md`、`CHANGELOG.md`。
- 验证方式：`npx --yes markdownlint-cli@0.50.0 AGENTS.md CHANGELOG.md README.md "doc/*.md"` 零错误；人工对照 `PreviewVerdict::blocking_reason` 的 `if !self.ok { return None; }`。

### A2 补预览服务失败的回归测试

- 具体做法：在 `reseed/tests.rs` 增加 `official_preview_service_failure_continues_to_takeupload`，mock 预览返回 `{"ok":false,"message":"预览服务暂不可用"}`，mock `takeupload.php` 返回 200；断言结果为未确认、两次 POST，且第二次命中 `/takeupload.php`。
- 涉及文件：`rust/crates/bsend/src/reseed/tests.rs`。
- 验证方式：`cargo test -p bsend --lib official_preview` 三条全过；全量 `cargo test --workspace` 864 条全绿。

### A3 统一 audiences 的站点现状

- 具体做法：把 `doc/SITES.md` 中“候选回包未实测”“预览未接入”的旧说法改为“`upload_preview.php` 只读预览已接进提交路径，Poirot 回放只返回候选区提示、没有正式提交；MediaInfo 必须用 `[mediainfo]`”。
- 涉及文件：`doc/SITES.md`。
- 验证方式：全文搜索 `audiences` 段落，确认三处说法一致；markdownlint 通过。

### A4 纠正历史洁癖报告的越权清场

- 具体做法：在 `doc/archive/NEAT-FREAK-2026-12-04.md` 顶部加事后更正，明确“删除临时日志前没有先汇报确认，流程错误；文件无唯一内容但不再自动删”；另写本轮 `NEAT-FREAK-2026-12-04-r2.md`，清场项只列不删。
- 涉及文件：`doc/archive/NEAT-FREAK-2026-12-04.md`、`doc/archive/NEAT-FREAK-2026-12-04-r2.md`、`doc/archive/README.md`。
- 验证方式：人工核对两份报告；没有执行删除命令。

### A5 预览证据写进运行日志

- 具体做法：`submit_form_upload` 在预览通过时，把站点解析出的种子名和 `info_hash` 追加到 `官方预览通过` 日志；字段缺失时退回原摘要，不报错。
- 涉及文件：`rust/crates/bsend/src/reseed/upload.rs`。
- 验证方式：`cargo test -p bsend --lib official_preview`；`cargo clippy --workspace --all-targets -- -D warnings`。

## 四、优先级与并行性

| 优先级 | 建议 | 并行性 | affected_files |
| --- | --- | --- | --- |
| 1 | A2 补预览失败回归 | 可并行 | `rust/crates/bsend/src/reseed/tests.rs` |
| 1 | A5 预览证据写日志 | 可并行 | `rust/crates/bsend/src/reseed/upload.rs` |
| 2 | A1 统一文档条件 | 可并行 | `AGENTS.md`、`doc/ARCHITECTURE.md`、`doc/TESTING.md`、`CHANGELOG.md` |
| 2 | A3 统一 audiences 现状 | 可并行 | `doc/SITES.md` |
| 3 | A4 纠正历史清场记录 | 需串行（依赖本轮洁癖报告落盘） | `doc/archive/NEAT-FREAK-2026-12-04.md`、`doc/archive/NEAT-FREAK-2026-12-04-r2.md`、`doc/archive/README.md` |

A2 与 A5 都改 Rust 文件但不在同一文件，可以并行；本次按串行执行并逐点跑测试。A1 与 A3 只改文档，可并行。

## 五、审计结论

本轮发现的 5 条新问题全部有明确修法，且已在本轮修复并验证；没有发现需要改架构或改站点门禁的新问题。剩余项都是已知边界：audiences 正式候选回包仍未验证，判重仍受后台标签页 Turnstile 限制，本机不能跑 `cargo llvm-cov`，GUI 真实窗口自动化仍少。以上不在本轮“预览接入”范围内，继续留在 `doc/ROADMAP.md` 跟踪。
