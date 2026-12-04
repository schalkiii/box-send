# 缺陷修复记录（2026-12-04 r7）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`。本轮处理 r7 审计的 S1–S3，都是 `rust/crates/bsend/src/reseed/spa.rs` 的小范围缺陷。

## 一、为什么没走 software-improvement 代码质量分支

`software-improvement` 的代码质量分支只允许等价变换，不改变有效功能行为。r7 的三条会改变运行结果（IMDb URL 能取到 id、Windows 保留名不再写失败、同秒目录不再碰撞），属于缺陷修复，不是风格/注释/命名/死代码清理。按测试分支“发现真实 bug 先报告、不要为迁就用例静默改实现”的纪律，先补失败用例，再做最小修复；没有把功能变化混进代码质量分支。

## 二、先写失败测试

在 `spa.rs` 的 `mod tests` 里补断言，不先改实现：

- `external_id`：完整 `https://www.imdb.com/title/tt1234567/` 应取到 `tt1234567`；`https://example.com/title/` 应返回 `None`。
- `torrent_file_name`：`CON` → `_CON.torrent`，`con.txt` → `_con.txt.torrent`，`Movie.` → `Movie.torrent`。
- `spa_work_dir`：同一文件名连续调用 50 次，目录名必须全部不同。

运行 `cargo test -p bsend reseed::spa::tests`，三条都按预期失败：

- `external_id` 返回 `None`，期望 `tt1234567`；
- `torrent_file_name("CON")` 返回 `CON.torrent`，期望 `_CON.torrent`；
- `spa_work_dir` 50 次只得到 1 个不同目录。

这证明三条不是“看着可能有问题”，而是可复现的缺陷。

## 三、最小修复

1. **IMDb id**：新增 `imdb_id`，按 `tt` + 5–13 位数字扫描；遇到 `https` 里的 `tt` 不满足数字位数就跳过，继续找后面的 `tt1234567`。`external_id` 改为调用它，不再用 `find("tt")`。
2. **Windows 文件名**：`torrent_file_name` 先 `trim` 再去结尾点；首段（第一个点之前）命中 `CON`/`PRN`/`AUX`/`NUL`/`COM1–9`/`LPT1–9` 时加 `_` 前缀；空标题仍落 `upload.torrent`。
3. **临时目录唯一**：`spa_work_dir` 的目录名从 `stem-{秒}` 改成 `stem-{秒}-{进程 id}-{进程内序号}`，序号用 `AtomicU64`；同一进程连续调用、跨进程同秒调用都不会撞同一目录。

没有改标题、简介、门禁、候选状态或站点规则；只改 SPA 临时文件和外部 id 的健壮性。

## 四、结果

- `cargo test -p bsend reseed::spa::tests`：**18 条**全绿。
- `cargo test --workspace`：**894 条**全绿（核心库 763、`coverage_e2e` 59、`other_version` 2、`skip_keywords` 2、CLI 32、`cli_smoke` 14、GUI 22）；没有新增测试函数，只给既有三条测试补了断言。
- Python 仍 **83 条**全绿；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。
- CI Rust run [47275492772](https://github.com/schalkiii/box-send/actions/runs/47275492772) 的覆盖率、Ubuntu、MSRV 1.88 job 已通过，Windows job 收尾中；覆盖率 job 行覆盖 **27,318 / 33,997 = 80.35%**，`spa.rs` 从 **61.5%** 升到 **63.0%**（634 / 1,006）。
- 提交 `5d0d015`（`fix(spa): harden imdb id and temp file naming`）已推送。

## 五、完成判据

- [x] 三条缺陷都有失败用例复现
- [x] 修复只动 `spa.rs`，没有混入无关改动
- [x] 修复后 SPA 单测、Rust 全量、Python 全量全绿
- [x] fmt、clippy 通过
- [x] CI 覆盖率上升并记录
- [x] 改动清单已输出
