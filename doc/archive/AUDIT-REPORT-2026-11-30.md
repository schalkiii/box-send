# BoxSend 项目审计报告（2026-11-30）

> 后续复核（2026-12-01）：E6 的 `.markdownlint.json` / `.markdownlintignore` 和 CI `markdown` job 已落地，E6 关闭；E7、E8、G5 仍按本文 pending 处理。当前测试基线 737 条，当前审计见 `AUDIT-REPORT-2026-12-01.md`。

## 1. 现状描述

- 审计基线：`master = b1c8ded`，审计开始时工作区干净。
- 开发主线是 Rust workspace：`bsend` 核心库、`bsend-cli`、`bsend-gui`。
- 受版本控制的 Rust 源码共 63 个文件、49,169 行，含 620 个测试注解。
- Markdown 文档 25 份、5,336 行；Python 脚本 19 个、2,558 行；
  Shell/PowerShell 脚本 13 个、2,286 行；CI 工作流 4 份、475 行。
- 核心引擎、CLI、GUI 已有模块拆分；发布、审核、做种核验、限流、锁和
  跨站判重均有自动化测试。
- 基线验证：格式检查通过；Clippy 通过；第二次全量测试 620 条通过；
  Python 行为测试 4 条通过；Shell 语法检查通过；MSRV 1.88 检查通过；
  发布版 CLI 构建和 `--version`、`pull --help` 冒烟通过。
- 第一次全量测试中，`lock::tests::heartbeat_refreshes_lock_file_while_held`
  失败 1 条；该用例单独连续 20 次通过，第二次全量也通过，确认为并行负载下的
  计时抖动。
- 文档已有明确业务红线，但部分常驻文档的测试数、模块行数、命令状态和
  做种确认口径与代码不一致。

## 2. 七维审计结论

1. **文档一致性**：发现测试数、模块行数、`pull --file`、做种确认口径和
   本地工具链说明过时。
2. **文档缺漏**：Rust 发布工作流缺少独立说明；审计报告需要记录本次修复与
   遗留债务。
3. **架构优化点**：未发现需要立即重写总体架构的问题；核心、上传、GUI 和
   维护脚本存在应统一或收敛的安全判定。
4. **代码写法**：确认核心状态机、上传重投、图片解析、GUI 状态展示和
   Python 锁存在具体缺陷。
5. **测试覆盖率**：审核回访已有假站点端到端；损坏索引备份成功、同清单不同
   pieces、qB 409、上传正文中断、手动门禁和 GUI 失败路径缺少回归覆盖。
6. **测试严谨性**：锁心跳用例依赖固定 200ms 等待；部分旧断言与当前业务红线
   相反；Markdown 检查没有仓库配置。
7. **工程规范**：发布工作流缺格式/Clippy 门禁，本地彩排默认漏 GUI，提交和
   推送钩子未安装，Swift/.NET 遗留包导出清单不一致。

## 3. 问题清单与改进建议

### C1：损坏索引备份成功后仍允许空索引覆盖主账本

- 维度：代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/index.rs:307-348`。
- 问题与影响：JSON 解析失败且 `.corrupt` 备份成功时，`load_error` 仍为空，
  后续保存会用空索引替换主账本，丢失已辅、已转和待审核结论，可能重复处理。
- 建议：所有解析失败都记录 `load_error`；保存和所有写入口拒绝继续。
- affected_files：`rust/crates/bsend/src/index.rs`。
- 验证：新增“备份成功也拒绝保存”用例；全量核心测试。
- 优先级：P0；需串行。

### C2：同文件清单但不同 pieces 被自动采纳

- 维度：代码写法、测试覆盖率。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/matcher.rs:40-60`、
  `rust/crates/bsend/src/coverage.rs:711-714,1173-1195`。
- 问题与影响：只比较路径和大小，开启 `skipHashCheck` 时可能把不同内容加入
  qB 并记成已辅种。
- 建议：自动采纳 `SameFiles` 前比较本地与站点 pieces 指纹；无法取得本地
  pieces 时转人工确认。源站 pieces 快速通道也复核实际种子。
- affected_files：`rust/crates/bsend/src/matcher.rs`、
  `rust/crates/bsend/src/coverage.rs`。
- 验证：同路径同大小不同 pieces 不自动推送；跳过哈希校验时也不推送。
- 优先级：P0；需串行。

### C3：真实上传结果漏计每日额度

- 维度：代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/autopost.rs:561-578,717-730`。
- 问题与影响：`posted_unresolved` 和新发后的 `pending_review` 不计数，
  同一轮或下一轮可突破站点日限。
- 建议：统一上传额度判定，覆盖 `posted`、`posted_verifying`、
  `posted_unresolved` 和新发 `pending_review`；重复项不占额度。
- affected_files：`rust/crates/bsend/src/autopost.rs`。
- 验证：日限 1、首条未确认时发布器只调用一次；审计重载计数一致。
- 优先级：P0；需串行。

### C4：辅种臂把 qB 409 同 hash 回执记成已辅种

- 维度：代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/coverage.rs:1263-1276`。
- 问题与影响：原种可能只挂异站 tracker、暂停或未确认，却直接写终态
  `Assisted`，覆盖统计失真。
- 建议：409 保守写 `SameHashSkip`，备注要求人工核验；不补挂、不加第二条。
- affected_files：`rust/crates/bsend/src/coverage.rs`、
  `rust/crates/bsend/tests/coverage_e2e.rs`。
- 验证：异站 tracker 原种返回 409 时状态为 `SameHashSkip`，qB 无新增动作。
- 优先级：P0；需串行。

### C5：多处过早标记已做种

- 维度：文档一致性、代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/review.rs:309-323,992-1055`、
  `rust/crates/bsend/src/coverage.rs:1536-1562`。
- 问题与影响：异站 tracker、暂停态、历史 `status=2` 或仅凭同伴表都能升级
  为已做种；现有代码与仓库“目标 tracker 回包 + 正在上传 + 同伴表”规则冲突。
- 建议：确认必须同时满足目标 tracker、progress=1、活动上传态、目标
  `status=2` 和同伴表看到自己；缺证据保留 `Verifying`。
- affected_files：`rust/crates/bsend/src/review.rs`、
  `rust/crates/bsend/src/coverage.rs`、
  `rust/crates/bsend/tests/coverage_e2e.rs`。
- 验证：异站回包、目标未回包、暂停态、同伴表未见自己均不得确认。
- 优先级：P0；需串行。

### C6：旧锁持有者心跳可刷新新锁

- 维度：代码写法、测试覆盖率。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/lock.rs:84-89,150-178`。
- 问题与影响：旧进程恢复后按路径刷新新锁，削弱互斥，可能再次并发写账本。
- 建议：心跳每次打开后校验 token，只刷新仍归自己所有的锁；释放前复核
  token，并用边车锁串行化释放与接管。
- affected_files：`rust/crates/bsend/src/lock.rs`。
- 验证：替换 token 后旧心跳不改新锁时间；并发释放/接管后只剩一把有效锁。
- 优先级：P1；需串行。

### C7：草稿对账仅凭 tracker 和进度永久改为 Seeding

- 维度：代码写法、测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/report.rs:462-496`、
  `rust/crates/bsend/src/autopost.rs:213-245`。
- 问题与影响：暂停、停止或 tracker 未回包的种子被写成终态并清空 URL，
  后续做种核验不再覆盖，错误无法自愈。
- 建议：列表快照不足以确认做种；保留草稿或转 `Verifying`，实时缺口逻辑
  避免重复上传，完整核验后再迁移终态。
- affected_files：`rust/crates/bsend/src/report.rs`、
  `rust/crates/bsend/src/autopost.rs`。
- 验证：`pausedUP`、目标 tracker 未回包均不改 `Seeding`，仍可后续核验。
- 优先级：P1；需串行。

### C8：补 manifest 摘要未更新映射，同内容拆成两条

- 维度：代码写法、测试覆盖率。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/index.rs:435-442`。
- 问题与影响：同一轮先补 hash-only 占位摘要，再遇同清单异 hash 时会新建
  第二条内容，覆盖状态分裂。
- 建议：补摘要成功后立即更新 `d2k`；同摘要已有条目时合并成员及覆盖状态。
- affected_files：`rust/crates/bsend/src/index.rs`。
- 验证：占位条目与异 hash 同清单同轮扫描后只剩一条内容。
- 优先级：P1；需串行。

### U1：手动真发绕过完整发布门禁

- 维度：代码写法、测试覆盖率。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/reseed.rs:3117-3121`、
  `rust/crates/bsend-cli/src/commands.rs:613`。
- 问题与影响：`bsend reseed --yes` 只查预检和 `required_gaps`，最低图数、
  标题禁词等完整规则可能被绕过。
- 建议：抽取自动发种的门禁组装，在提交前由手动和自动入口共同执行。
- affected_files：`rust/crates/bsend/src/reseed.rs`、
  `rust/crates/bsend/src/gates.rs`、`rust/crates/bsend/src/autopost.rs`、
  `rust/crates/bsend/src/reseed/tests.rs`。
- 验证：低图数、禁中文标题样本在 POST 前阻断，请求计数为 0。
- 优先级：P0；需串行，且与 C3/C7 同属 `autopost.rs`。

### U2：上传正文读取中断被误判为空回包失败

- 维度：代码写法、测试覆盖率。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/sites/nexusphp.rs:378`、
  `rust/crates/bsend/src/reseed/upload.rs:294-315`。
- 问题与影响：HTTP 200 正文读一半断连被吞成空串，可能下一轮重发。
- 建议：保留正文读取错误并转“发布结果未确认”；真正成功的零字节正文才按
  空回包处理。
- affected_files：`rust/crates/bsend/src/sites/nexusphp.rs`、
  `rust/crates/bsend/src/reseed/upload.rs`。
- 验证：截断响应只 POST 一次，结果 `uncertain=true`，不落明确失败。
- 优先级：P0；需串行。

### U3：缺必填项回包仍触发第二次上传

- 维度：代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/reseed/upload.rs:195-315`。
- 问题与影响：原样重投可能把刚收下的新种误判为 `existed=1`。
- 建议：删除上传重投循环，一次发布任务最多一次 multipart POST。
- affected_files：`rust/crates/bsend/src/reseed/upload.rs`、
  `rust/crates/bsend/src/reseed/tests.rs`。
- 验证：缺必填项回包请求计数为 1，不产生 duplicate 结论。
- 优先级：P0；需串行。

### U4：搜索找回新种后旧下载链接覆盖新详情地址

- 维度：代码写法、测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed.rs:3471,3545`。
- 问题与影响：挂回的是新种，账本和 followup 却指向旧详情页。
- 建议：搜索命中后同步更新详情页和下载地址，优先使用搜索命中的新地址。
- affected_files：`rust/crates/bsend/src/reseed.rs`、
  `rust/crates/bsend/src/reseed/tests.rs`。
- 验证：旧下载 id 与搜索新 id 不同，最终地址必须为新 id。
- 优先级：P1；需串行。

### U5：独立图片字段漏掉 `[img=尺寸]`

- 维度：代码写法、测试覆盖率。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed/form.rs:548-579`。
- 问题与影响：ptlgs 独立封面/截图被清空，杏坛误报无图。
- 建议：图片提取同时支持 `[img]`、`[img=...]` 和 HTML，并去重。
- affected_files：`rust/crates/bsend/src/reseed/form.rs`、
  `rust/crates/bsend/src/reseed/tests.rs`。
- 验证：尺寸 BBCode、混合语法、重复图均按顺序提取。
- 优先级：P1；可并行（上传组）。

### U6：杏坛图床策略解析失败静默使用 1

- 维度：代码写法、测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/imagebed.rs:344-369`。
- 问题与影响：可能向错误存储策略上传，违背失败即中止约定。
- 建议：策略解析返回 `Option`，缺失或非法时上传前明确报错。
- affected_files：`rust/crates/bsend/src/imagebed.rs`。
- 验证：缺失、单引号、非法值失败；合法 hidden/select/option 取真实值。
- 优先级：P1；可并行（上传组）。

### U7：相对表单 action 按站点根目录解析

- 维度：代码写法、测试覆盖率。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed/upload.rs:40`、
  `rust/crates/bsend/src/reseed/form.rs:2066`。
- 问题与影响：`action="?"` 或子目录相对路径可能 POST 到错误页面。
- 建议：以当前上传页为基准；空 action、`?`、`#` 均保留当前页。
- affected_files：`rust/crates/bsend/src/reseed/upload.rs`、
  `rust/crates/bsend/src/reseed/form.rs`。
- 验证：根目录、子目录、`?`、相对路径和站外 action。
- 优先级：P1；可并行（上传组）。

### U8：标题含方括号就跳过技术参数重排

- 维度：代码写法、测试覆盖率。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/reseed.rs:815-829`。
- 问题与影响：`[中字]` 等标签导致 `Complete` 不删、技术参数不重排。
- 建议：方括号作为不透明片段保留，只重排其外技术词并继续删 `Complete`。
- affected_files：`rust/crates/bsend/src/reseed.rs`、
  `rust/crates/bsend/src/reseed/tests.rs`。
- 验证：尾标签、前缀标签、倒序参数和 `Complete` 组合。
- 优先级：P1；需串行（上传组）。

### G1：GUI 把成功和待跟进结果显示成发布失败

- 维度：文档一致性、代码写法、测试覆盖率。
- 严重程度：高。
- 位置：`rust/crates/bsend-gui/src/jobs.rs:224-254`。
- 问题与影响：`posted_verifying`、`posted_unresolved`、`pending_review` 等
  落入“发布失败”兜底，诱导误操作。
- 建议：显式覆盖全部审计结果；未知结果显示“未知结果，勿重发”。
- affected_files：`rust/crates/bsend-gui/src/jobs.rs`。
- 验证：表驱动测试全部结果文案，成功/待跟进不含“失败”。
- 优先级：P0；可并行（GUI 组）。

### G2：覆盖记录读取失败显示成空快照

- 维度：代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend-gui/src/jobs.rs:21-29`。
- 问题与影响：权限或 I/O 失败时显示 0 内容、0 草稿，掩盖历史记录消失。
- 建议：构造报告前检查 `load_error()` 并返回错误，保留上次有效快照。
- affected_files：`rust/crates/bsend-gui/src/jobs.rs`。
- 验证：目录冒充 `coverage.json` 时快照失败，不产生空报告。
- 优先级：P0；可并行（GUI 组）。

### G3：CookieCloud 合并可能覆盖损坏 Cookie 文件

- 维度：代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend/src/config.rs:613-645,704-715`。
- 问题与影响：读取或解析失败静默降为空集合，部分 host 拉取后覆盖原文件，
  未涉及站点的 Cookie 丢失；备份失败也被忽略。
- 建议：区分不存在与存在但损坏；损坏和中止备份失败时拒绝写回。
- affected_files：`rust/crates/bsend/src/config.rs`。
- 验证：非法 Cookie 文件保持原字节；备份失败不覆盖主文件。
- 优先级：P0；可并行（GUI 组）。

### G4：GUI 确认转种绕过当前草稿审阅

- 维度：代码写法、测试严谨性。
- 严重程度：高。
- 位置：`rust/crates/bsend-gui/src/main.rs:257-359`、
  `rust/crates/bsend-gui/src/views/drafts.rs:148-160`。
- 问题与影响：审阅和确认独立，确认时重新构造字段，绕过“真发前核对当前
  提交字段”的硬步骤。
- 建议：只有当前草稿审阅通过后才允许确认；提交复用同一 `ReviewReport`，
  配置或草稿变化使审阅失效，确认后消费凭据。
- affected_files：`rust/crates/bsend-gui/src/main.rs`、
  `rust/crates/bsend-gui/src/types.rs`、
  `rust/crates/bsend-gui/src/views/drafts.rs`。
- 验证：未审阅、审阅失败、配置变化、重复确认均不能发布。
- 优先级：P0；可并行（GUI 组）。

### G5：遗留 Windows 包漏导出 SSH 回调符号

- 维度：工程规范、代码写法。
- 严重程度：高。
- 位置：`Package.swift:5-8`、`windows/build.ps1:82-84`。
- 问题与影响：WPF 启动必调 `boxsend_set_ssh_exec`，DLL 导出表没有该符号，
  包会启动失败；只影响 Swift/.NET 遗留打包链路。
- 建议：两份导出清单加入该符号，ABI 冒烟覆盖非空回调构造。
- affected_files：`Package.swift`、`windows/build.ps1`、
  `windows/abi-probe/Program.cs`。
- 验证：导出表检查与 ABI 真实构造覆盖第 8 个符号。
- 优先级：P1；可并行（工程组）。

### E1：Python 锁未同步 Rust 接管保护

- 维度：工程规范、测试严谨性。
- 严重程度：高。
- 位置：`scripts/coverage_lock.py:54-68`。
- 问题与影响：两个脚本同时接管时可能移走对方刚创建的新锁，造成并发写。
- 建议：移植边车锁、二次确认和 token 保护；边车存在即失败关闭，不自动删除过期边车。
- affected_files：`scripts/coverage_lock.py`、
  `scripts/tests/test_coverage_lock.py`。
- 验证：新增“变新锁不抢”和双进程并发接管测试。
- 优先级：P0；可并行（工程组）。

### E2：Rust 发布工作流缺格式和 Clippy 门禁

- 维度：工程规范、文档缺漏。
- 严重程度：高。
- 位置：`.github/workflows/rust-release.yml:37-45`。
- 问题与影响：tag 发布可绕过仓库声明的基本质量门禁。
- 建议：测试前增加 fmt 与全 workspace Clippy；运维文档补充发布流程。
- affected_files：`.github/workflows/rust-release.yml`、
  `doc/OPERATIONS.md`。
- 验证：`actionlint`；本地执行同样三条门禁。
- 优先级：P0；可并行（工程组）。

### E3：本地彩排默认排除 GUI

- 维度：工程规范、文档一致性。
- 严重程度：中。
- 位置：`scripts/ci-check.sh:11-28`、`rust/README.md:68`。
- 问题与影响：Windows GNU 已能跑全 workspace，本地脚本仍默认漏 GUI。
- 建议：Windows 默认全量；仅显式参数或已知链接失败时降级。
- affected_files：`scripts/ci-check.sh`、`rust/README.md`。
- 验证：Windows GNU 运行脚本，确认包含 GUI 的 Clippy 与测试。
- 优先级：P1；可并行（工程组）。

### E4：提交和推送钩子未安装

- 维度：工程规范。
- 严重程度：中。
- 位置：`.git/hooks/pre-commit`、`.git/hooks/pre-push`。
- 问题与影响：本地提交和推送没有密钥扫描、lint 与测试门禁。
- 建议：安装仓库批准的本地钩子，先密钥扫描和 lint，再在推送前测试。
- affected_files：`.git/hooks/pre-commit`、`.git/hooks/pre-push`，
  不纳入版本控制。
- 验证：钩子存在且可执行；受控失败输入被拦截。
- 优先级：P1；收尾阶段串行。

### E5：常驻文档基线过时

- 维度：文档一致性。
- 严重程度：低。
- 位置：`README.md`、`AGENTS.md`、`doc/TESTING.md`、
  `doc/ARCHITECTURE.md`、`doc/ROADMAP.md`。
- 问题与影响：591/620 测试数混用、脚本测试缺口过时、`pull --file` 被写成
  已移除、手写模块行数失效，误导后续维护。
- 建议：以本次实测更新测试基线；删除常驻文档易失效行数；统一 `pull --file`
  为“允许站点已下载种子，不允许本地构造种”。
- affected_files：上述五份文档。
- 验证：全文核对测试数、命令帮助、文件行数与当前代码。
- 优先级：P2；文档收尾串行。

### T1：锁心跳测试固定等待导致抖动

- 维度：测试严谨性。
- 严重程度：中。
- 位置：`rust/crates/bsend/src/lock.rs:292-308`。
- 问题与影响：全量并行时 200ms 内线程可能未获得调度，测试偶发失败。
- 建议：改为条件轮询，设置明确超时，不靠固定睡眠猜线程调度。
- affected_files：`rust/crates/bsend/src/lock.rs`。
- 验证：定向重复 20 次、全量重复 3 次通过。
- 优先级：P1；与 C6 同文件，需串行。

### E6：Markdown 静态检查缺少仓库配置

- 维度：工程规范。
- 严重程度：低。
- 位置：仓库根目录与全部 25 份 Markdown。
- 问题与影响：默认 `markdownlint` 报告 2,134 条既有错误，其中长行 1,248、
  表格列风格 562、裸 URL 202；没有项目规则和 CI 入口，无法稳定回归。
  本次新增审计报告自身为零错误。
- 建议：登记为既有债务；先制定符合现有文档风格的配置并接入 CI，再分批
  机械清理，不在本轮假装零告警。
- affected_files：后续 `.markdownlint.json`、`.github/workflows/scripts.yml`、
  全部 Markdown。
- 验证：配置明确每条豁免理由；新增/修改文档零 error，存量错误有清零计划。
- 优先级：P2；本轮登记 pending，不在代码修复中扩大范围。

### E7：第三方过程宏未来兼容性警告

- 维度：工程规范。
- 严重程度：低。
- 位置：`rust/Cargo.lock` 中 `proc-macro-error2 2.0.1`，经
  `stacksafe-macro 0.1.4` 引入。
- 问题与影响：未来 Rust 会把 `proc_macro` 私有重导出变成硬错误。
- 建议：登记 pending；待上游或依赖链发布兼容版本后升级，不自行 patch 第三方。
- affected_files：后续 `rust/Cargo.toml`、`rust/Cargo.lock`。
- 验证：升级后 Clippy 与 `cargo report future-incompatibilities` 无该警告。
- 优先级：P2；本轮登记 pending。

### E8：旧测试夹具包含 passkey 形态的真实数据风险

- 维度：工程规范、代码写法。
- 严重程度：高（凭据卫生）；是否仍有效需用户在各站点确认。
- 位置：`Tests/BoxSendTests/Fixtures/` 下 12 个 HTML/种子夹具。
- 问题与影响：发现 7 个独立 passkey 形态值，来自真实站点页面快照；一旦曾
  有效，即使当前文件删除也不能消除公开历史泄露风险。
- 建议：当前夹具统一替换为等长确定性假值；本地钩子扫描真实令牌并放行明确
  假值。若这些值曾有效，用户必须在对应站点轮换，不能只依赖本次脱敏。
- affected_files：`Tests/BoxSendTests/Fixtures/` 中命中的 12 个文件、
  `.git/hooks/pre-commit`。
- 验证：全仓受控文件扫描只剩确定性假值；Swift 夹具测试不断言具体 passkey。
- 优先级：P0；当前文件脱敏已完成，历史凭据轮换待用户确认。

## 4. 优先级与并行性

### P0：先修数据安全与误发布风险

- C1、C2、C3、C4、C5、U1、U2、U3、G1、G2、G3、G4、E1、E2、E8。
- C3/C7 与 U1 同属 `autopost.rs`，C5 与 C4 同属核心状态测试文件，
  必须由核心组统一处理，不能并行写同一文件。

### P1：再修锁、状态收敛、解析与工程链路

- C6、C7、C8、T1、U4、U5、U6、U7、U8、G5、E3、E4。

### P2：文档与既有债务

- E5 在 `neat-freak` 阶段完成。
- E6、E7 本轮登记 pending，不通过关闭规则或忽略告警伪装通过。

### 可并行写组

- 核心组：`index.rs`、`matcher.rs`、`coverage.rs`、`autopost.rs`、
  `report.rs`、`review.rs`、`lock.rs`、`coverage_e2e.rs`。
- 上传组：`reseed.rs`、`reseed/upload.rs`、`reseed/form.rs`、
  `imagebed.rs`、`sites/nexusphp.rs`、`reseed/tests.rs`。
- GUI 组：`bsend-gui/src/jobs.rs`、`bsend-gui/src/main.rs`、
  `bsend-gui/src/types.rs`、`bsend-gui/src/views/drafts.rs`、
  `bsend/src/config.rs`。
- 工程组：`scripts/coverage_lock.py`、`scripts/tests/test_coverage_lock.py`、
  `scripts/ci-check.sh`、`.github/workflows/rust-release.yml`、
  `Package.swift`、`windows/build.ps1`、`windows/abi-probe/Program.cs`。

四组源码写集合两两交集为空；测试命令由主 Agent 串行执行，避免争用 Cargo
构建目录。文档统一由主 Agent 在代码验证后收尾。

### 最终交叉审查补缺

- `autopost.rs`：新上传后返回 `SameHashSkip` 也消耗日限额；补日限 1 回归。
- `index.rs`：不可证明 pieces 的同清单异 hash 保持分离；正面确认证据不被
  临时状态覆盖；resolved 源种优先于 miss；重新校验成员不归档。
- `coverage.rs` / `review.rs`：qB 伪 tracker 不算异站；补挂来源用持久标记
  保留，不在备注替换后猜成新发种。
- `lock.rs` / `scripts/coverage_lock.py`：主锁和边车 token 写入失败均清理本次
  新建文件；Python 释放与接管共用边车，避免检查后删除竞态。
- `sites/nexusphp.rs` / `reseed/upload.rs`：搜索和详情正文截断不再当空页面；
  回包相对链接按最终 URL 解析；非 2xx 先失败，成功文案不再绕过状态码。
- `bsend-gui/src/jobs.rs`：任务结束后的快照失败会明确写日志，不再静默忽略。

## 5. 执行状态

- 审计：完成。
- 修复：C1–C8、T1、U1–U8、G1–G4、E1–E5 已完成；E8 当前文件已脱敏。
- 验证：全 workspace 705 条测试、格式、Clippy、MSRV 1.88、发布版 CLI
  冒烟通过；Python 9 条行为测试、Ruff、Flake8、Shell 语法通过。
- 限制：G5 的 Swift/.NET 实链因本机无 Swift 与 .NET SDK，仅完成静态核对。
- pending：E7 第三方未来兼容警告、E8 历史 passkey 若曾有效需逐站轮换；E6 已于 2026-12-01 复核关闭。
- 文档收尾：常驻文档已按当前代码更新。
- 提交推送：进行中；提交后先完成推送前安全审查，再推远端。
