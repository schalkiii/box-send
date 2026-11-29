# BoxSend 知识收尾（2026-11-30）

## 范围与基线

- 审计基线：`master = b1c8ded`，开始时工作区干净。
- 审计报告：`AUDIT-REPORT-2026-11-30.md`。
- 本次只修改 BoxSend 当前项目；未编辑用户级记忆或其他项目。
- 推送前状态：本地实现和验证完成，远端 CI 与生产运行态尚未验证。

## 事实矩阵

- 代码：`changed-and-verified`。核心状态机、上传、GUI、锁和维护脚本
  已按审计修复，回归测试覆盖主要副作用。
- 本地运行态：`changed-and-verified`。发布版 CLI 重建后，
  `--version` 和 `pull --help` 冒烟通过。
- 文档：`changed-and-verified`。README、AGENTS、架构、运维、测试、
  路线图、变更记录和审计报告已与当前代码对齐。
- 规则：`changed-and-verified`。本地提交/推送钩子已安装；
  提交前密钥扫描、格式和 Clippy，推送前全量与脚本测试。
- 记忆：`generated-read-only`。平台记忆索引由宿主维护，本次不手改。
- 工作区：`changed-and-verified`。只有一个主工作树和 `master` 分支；
  本次产生的 Python/Ruff 缓存已清理，未删除既有证据目录。

## 已验证门禁

- `cargo fmt --all -- --check`：通过。
- `cargo test --workspace`：705 条通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过。
- MSRV 1.88：`bsend` 与 `bsend-cli` 检查通过。
- 发布版 CLI：构建、版本号和补挂帮助冒烟通过。
- Python：9 条行为测试、Ruff、Flake8 通过。
- Shell：语法检查通过；新审计报告 Markdown 零错误。
- 本地文档链接与 `git diff --check`：通过。

## 文档改动

- `README.md`：测试基线更新为 691，增加最新审计报告入口。
- `AGENTS.md`：测试数、模块描述、上传重定向和单次 POST 规则更新。
- `doc/ARCHITECTURE.md`：严格做种证据、发布额度、`pull --file` 和
  易失效行数清理。
- `doc/OPERATIONS.md`：坏索引失败关闭、上传回包分类、锁边车规则、
  做种核验和 Rust 发布流程更新。
- `doc/TESTING.md`：压缩历史测试叙述，记录 691 条当前基线和真实缺口。
- `doc/ROADMAP.md`：记录审计收口与遗留项。
- `CHANGELOG.md`：记录用户可见修复与凭据卫生风险。

## pending 与 out-of-scope

- Markdown 存量格式债务：2,134 条，详见审计报告 E6；本轮不关闭规则
  或批量改写无关文档。
- 第三方 `proc-macro-error2` 未来兼容警告：见 E7，等待依赖链更新。
- 历史 passkey：当前 12 份夹具已脱敏；若历史值曾有效，仍需逐站轮换。
- Swift/.NET 遗留包：本机无 Swift 与 .NET SDK，只做静态核对。
- 生产站点、远端 CI 和真实 GUI 窗口：本次未执行，不能写成已上线。
- `artifacts/`、`.workbuddy/` 等既有证据和会话目录未删除，保留复核现场。

## 清场预览

- 本次可清理缓存已清理。
- 无临时 worktree、并行分支或未集成源码需要删除。
- 既有证据目录是否清理属于用户决定，本次未执行。
