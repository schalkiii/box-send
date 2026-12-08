# 项目审计报告（2026-12-08 r8）

范围：`C:\Users\Schal\WorkBuddy\2026-11-17-20-52-34`，`master` 分支，HEAD `8ae9145`。本轮只审计 `4495708..8ae9145` 这 6 个提交里的做种核验、缺 URL 找回、候选筛选和输出改动，以及同步文档；只读审计，不改代码。第 9 轮任务 #233。

## 一、现状描述

- 改动面：10 个文件，`+290 / -47`；核心是 `review.rs` 的筛选/找回/计数、`reseed/spa.rs` 的 PeerGo 接口详情与找回、`commands.rs` 和 `autopost.rs` 的输出，另加 5 份文档。
- 行为：肉丝这类 `apiKeyStyle=peergo` 的站，做种核验改走 `/api/v1/torrents/{id}` 和 `/api/v1/torrents/{id}/peers`；缺详情 URL 的格子按名称+总大小检索，下载站点种核对 info hash 后写回 URL；找回时 `state` 为 `deleted/removed/gone` 落 `gone_from_site`；既没 URL 也没 `verify_hash` 的 `Verifying` 格子单独计入 `needs_manual`。
- 基线：Rust 全 workspace **951 条**（核心库 813），Python **83 条**；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 均通过。最近四轮 CI：`d855cdc` rust [47985615083](https://github.com/schalkiii/box-send/actions/runs/47985615083) / scripts [47985615038](https://github.com/schalkiii/box-send/actions/runs/47985615038)；`78eaab1` [47988219796](https://github.com/schalkiii/box-send/actions/runs/47988219796) / [47988220885](https://github.com/schalkiii/box-send/actions/runs/47988220885)；`6fe190a` [47989410040](https://github.com/schalkiii/box-send/actions/runs/47989410040) / [47989410036](https://github.com/schalkiii/box-send/actions/runs/47989410036)；`8ae9145` [47990509983](https://github.com/schalkiii/box-send/actions/runs/47990509983) / [47990510002](https://github.com/schalkiii/box-send/actions/runs/47990510002)。
- 工作区干净，HEAD 与远端一致。

## 二、七维结论

1. **文档一致性**：发现一处明确矛盾。`doc/OPERATIONS.md:413` 和 `doc/SITES.md:300` 都写“找回时详情接口明确 404 或 `state` 已删除，直接落 `gone_from_site`”，但代码的接口找回路径在详情接口 404 时返回 `Ok(None)`，调用方把它当成“还没找回”，继续保留 `Verifying`。其余计数 951/813 与 `AGENTS.md`、`doc/TESTING.md`、`CHANGELOG.md` 一致。
2. **文档缺漏**：新增的 `needs_manual` 口径已写进 `OPERATIONS.md` 和 `SITES.md`；`ARCHITECTURE.md` 没有单独解释这个桶，但同段已说明筛选路径，不构成关键缺漏。
3. **架构优化点**：未发现需要拆分的耦合。`spa.rs` 仍只负责 PeerGo/SPA 适配；这次把 `TorrentPage` 构造抽成 `torrent_page_from_info` 是合理的小函数，没有职责扩散。`review.rs` 和 `spa.rs` 各有一个找回结果类型别名（`RecoveredSeedingPage` / `RecoveredSeeding`），命名略重复，但不影响行为，暂不值得为它改结构。
4. **代码写法**：发现 1 个高严重度逻辑缺口、1 个中严重度静默筛选问题、1 个低严重度统计顺序问题，见问题清单 A1–A3。其余改动没有明显冗余或命名问题。
5. **测试覆盖率**：新增了 `seeding_candidate_kind` 的 6 分支单测和 `gone_note_from_recovery` 单测，但缺少“接口找回详情 404 → `gone_from_site`”的回归测试；`needs_manual` 只有筛选函数测试，没有 `check_seeding` 级别的计数/输出断言。当前 951 条全绿，但上述缺口意味着 A1 的行为没有被测试锁住。
6. **测试严谨性**：已有测试都有明确输入和断言，dry-run 也回放过“无 URL 无 hash”“404”“找回成功”等场景；问题在于 A1 的测试只覆盖了 `state=deleted` 的 `Err(NoSuchTorrent)`，没有覆盖 404 的 `Ok(None)`，属于“分支没测到”，不是“跑通即通过”。A2 的测试还把 `Seeding + hash + 无 URL` 断言成 `None`，等于把静默丢掉固定成了预期，建议随修复一起改。
7. **工程规范**：未发现新问题。提交按功能拆分，fmt、clippy、全量测试和两个 CI workflow 全绿，工作区干净，没有把临时回放数据或 `target` 产物带进仓库。

## 三、问题清单

| 编号 | 位置 | 问题描述 | 严重程度 | 影响范围 |
| --- | --- | --- | --- | --- |
| A1 | `rust/crates/bsend/src/reseed/spa.rs:409-444`、`rust/crates/bsend/src/review.rs:1042-1048`、`doc/OPERATIONS.md:413`、`doc/SITES.md:300` | 接口找回时，`seeding_page_for_id` 对详情接口 404 返回 `Ok(None)`；`recover_seeding_url` 把它原样返回；调用方进入 `Ok(None)` 分支，只记“还没找回”，保留 `Verifying`，不会落 `gone_from_site`。只有 `state=deleted/removed/gone` 走 `Err(NoSuchTorrent)` 才会落。文档却承诺 404 也落。 | 高 | 站上已删除但接口回 404 的格子会每轮回访都重新检索、下载、请求详情，永远不会收口；`summary.gone` 少计，`Verifying` 越积越多；文档与行为不一致。 |
| A2 | `rust/crates/bsend/src/review.rs:760-779`、`:1383-1414` | `seeding_candidate_kind` 对 `Seeding + verify_hash + 无 URL` 返回 `None`，对 `Reseeded/Assisted + 无 URL` 也返回 `None`；但 `should_check_seeding_cell` 明确说带 hash 的 `Seeding` 要补一次站点核验。结果是这类格子被静默跳过，也不进 `needs_manual`。当前 coverage 实测为 0 条，属于潜在缺口，不是已发生故障。 | 中 | 未来人工 `pull` 只留下 hash、或历史数据缺 URL 时，格子不会进任何计数，输出里完全看不到；与第 6 轮“不能静默丢掉”的目标相反。 |
| A3 | `rust/crates/bsend/src/review.rs:904-929` | `needs_manual` 的筛选发生在 `known` 站点校验之前。配置里已删除的旧站点，只要还有 `Verifying` 且无 URL/无 hash 的格子，就会被计入 `needs_manual` 并打日志；它也不会像普通候选那样走“配置里没有这个站点”的 `errors` 分支。 | 低 | 旧站点残留会让“需人工补记录”数量偏大、日志噪音；不影响写盘和发种。 |
| T1 | `rust/crates/bsend/src/review.rs:1383-1449`、`rust/crates/bsend/src/reseed/spa.rs` 测试模块 | 缺少接口找回 404 的回归测试；`gone_note_from_recovery` 只测了直接构造的 `NoSuchTorrent`，没有测找回路径的 `Ok(None)`；`needs_manual` 没有 `check_seeding` 级计数断言。 | 中 | A1 修复后仍可能被下次重构改回去；A2/A3 的边界没有测试保护。 |

## 四、改进建议

### A1（先做，单独一个代码质量分支）

- 具体做法：在 `spa::recover_seeding_url` 里，检索命中且下载种子的 info hash 已经核对一致后，如果 `seeding_page_for_id` 返回 `None`，不要返回 `Ok(None)`，改为返回 `Err(anyhow::Error::new(NoSuchTorrent { detail_url: detail.clone(), what: "详情接口返回 HTTP 404".into() }))`。这样调用方现有的 `gone_note_from_recovery` 分支会统一落 `GoneFromSite`，并写“qB 里的残留由人决定删不删”。
- 或者更明确：让 `seeding_page_for_id` 返回 `Result<SeedingPage>`，把 404 映射成 `NoSuchTorrent`；`seeding_page` 已有同样的映射，两个入口保持一致。
- 修改文件：`rust/crates/bsend/src/reseed/spa.rs`、`rust/crates/bsend/src/review.rs`（只在需要调整错误文案时）；同步 `doc/OPERATIONS.md:413`、`doc/SITES.md:300`，把“404 也落 gone”改成与代码一致。
- 验证方式：新增一个纯函数/假客户端测试，构造“检索命中 + 下载 hash 一致 + 详情 404”，断言返回 `NoSuchTorrent` 或调用方落 `GoneFromSite`；再用临时数据副本做一次 `followup --sites rousi --dry-run` 回放 404 场景，确认输出“站上已找不到”且不保留 `Verifying`；最后跑 `cargo test --workspace`、fmt、clippy。

### A2（A1 之后再做一个筛选分支）

- 具体做法：把 `seeding_candidate_kind` 的规则改成“只要 `should_check_seeding_cell` 为真、没有非空 URL、也不是可找回的 `Verifying + hash`，就返回 `NeedsManual`”，不要只对 `Verifying` 返回。这样 `Seeding + hash + 无 URL`、`Reseeded/Assisted + 无 URL` 都会出现在“需人工补记录”，而不是静默消失。
- 如果产品上认为 `Reseeded/Assisted` 缺 URL 属于数据损坏、不该混进人工补记录，就在 `should_check_seeding_cell` 里明确排除，并同步注释和文档，避免“函数说该查、筛选却不查”的两套口径。
- 修改文件：`rust/crates/bsend/src/review.rs`（`seeding_candidate_kind`、对应测试）、`doc/OPERATIONS.md` 的 `needs_manual` 说明。
- 验证方式：把现有测试里 `Seeding, None, Some("hash")` 的期望改成 `NeedsManual`（或按明确排除方案改断言）；新增 `Reseeded/Assisted 无 URL` 用例；跑全量测试。

### A3（低优先级，可跟 A2 同分支）

- 具体做法：在 `check_seeding` 的格子循环里，先判断 `known.contains(site)`，不在配置里的站点直接记 `errors` 并 `continue`，再进入 `seeding_candidate_kind`；或者在 `needs_manual` 分支前补同样的 `known` 检查。
- 修改文件：`rust/crates/bsend/src/review.rs`。
- 验证方式：构造一个不在配置里的站点 + `Verifying` 无 URL 无 hash 的格子，断言 `needs_manual == 0` 且 `errors == 1`；跑全量测试。

### T1（跟 A1/A2 一起补）

- 具体做法：在 `review.rs` 的测试模块补“找回 404 映射为 `gone`”的纯函数测试；如果 `PeergoClient` 不易注入，就把“详情 404 → 错误”的判断抽成小函数，单测这个小函数；再补 `check_seeding` 级别的 `needs_manual` 计数测试（可用现有临时索引/假配置）。
- 修改文件：`rust/crates/bsend/src/review.rs`、`rust/crates/bsend/src/reseed/spa.rs` 的 `mod tests`。
- 验证方式：新增测试先在旧代码上失败、修复后通过；全量 951+ 条全绿。

## 五、优先级与并行性

| 顺序 | 建议 | 优先级 | 并行性 | affected_files |
| --- | --- | --- | --- | --- |
| 1 | A1：接口找回 404 落 `gone_from_site`，同步文档 | 高 | 不可并行（与 A2/A3 都改 `review.rs`/`spa.rs`，写集重叠） | `rust/crates/bsend/src/reseed/spa.rs`、`rust/crates/bsend/src/review.rs`、`doc/OPERATIONS.md`、`doc/SITES.md` |
| 2 | A2：缺 URL 的应查格子统一进 `needs_manual` | 中 | 不可并行（同 `review.rs`） | `rust/crates/bsend/src/review.rs`、`doc/OPERATIONS.md` |
| 3 | A3：`needs_manual` 先过滤未知站点 | 低 | 不可并行（同 `review.rs`） | `rust/crates/bsend/src/review.rs` |
| 4 | T1：补 404 与 `needs_manual` 回归测试 | 中 | 不可并行（测试与 A1/A2 同文件） | `rust/crates/bsend/src/review.rs`、`rust/crates/bsend/src/reseed/spa.rs` |

结论：本轮不满足 golden。A1 是高严重度逻辑缺口，A2/T1 是中严重度，A3 是低严重度；下一轮应只做 A1 一个代码质量分支，修完补 T1 的 404 测试并同步文档，再复审。A2/A3 留到 A1 复审通过后的下一轮，不要混在一个提交里。
