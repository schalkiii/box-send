# 隐私与凭据核查（2026-12-01）

## 结论

**公开 GitHub 仓库的 Git 历史里存在真实形态的站点 passkey，属于需要处理的隐私/凭据泄漏风险。**

当前工作树已经脱敏；问题在历史提交，不在当前文件。GitHub 自带 secret scanning 返回空数组，但它不认识 NexusPHP 的自定义 passkey，不能当作“没有泄漏”的证据。

## 仓库状态

- 仓库：`https://github.com/schalkiii/box-send`
- 可见性：公开（`visibility=public`）
- 当前分支：`master`
- 核查时 HEAD：`0b4c80f`（处理后已推送 `940b8b9`；历史风险不因新提交消失）
- 受版本控制文件：426 个
- GitHub secret scanning alerts：`[]`（空）
- Issues：仓库已关闭 Issues；无公开 PR；无 Release 资产
- 公开 Actions artifacts：仅有 `coverage-lcov`，未发现凭据文件

## 当前工作树

以下检查均针对 `git ls-files` 的受版本控制文件：

| 检查项 | 结果 |
| --- | --- |
| `passkey=` 形态值 | 60 个文件命中；25 个可解析的 32 位值全部以 `0123456789abcdef` 开头，属于已知确定性假值 |
| `github_pat_` | 唯一命中是 `Sources/BoxSendKit/Web/UI.swift` 的输入框占位符 `github_pat_...`，不是真实令牌 |
| qB 密码 `5329800` | 当前受控文件 0 命中 |
| `BEGIN RSA/OPENSSH/EC/DSA PRIVATE KEY` | 当前受控文件 0 命中 |
| `PHPSESSID` / `cf_clearance` | 只作为 Cookie 名称出现在 `doc/SITE-DEBUG.md`、`doc/SITES.md` 和测试代码说明里；未发现真实 Cookie 值 |
| `cookies.json` / `boxsend.json` / `.env` | 未被 Git 跟踪；`git log --all -- cookies.json boxsend.json` 为空 |
| 本机用户目录 | 当时出现在 `AGENTS.md`、`doc/OPERATIONS.md`、两个维护脚本和 `doc/gui-review/tools/sync-snap.ps1`；属于本机用户名暴露，已在本轮文档/脚本整理中改为 `%LOCALAPPDATA%` 或相对路径 |

## Git 历史

用 `git log --all -G 'passkey[=:][0-9a-fA-F]{32}'` 找到 8 个历史提交；其中 7 个提交的真实页面夹具里能扫到**至少 5 个不同**的 32 位十六进制值，不以已知假值前缀开头：

- `Tests/BoxSendTests/Fixtures/haidan*.html`
- `Tests/BoxSendTests/Fixtures/hdsky-detail.html`
- `Tests/BoxSendTests/Fixtures/pter-detail.html`
- `Tests/BoxSendTests/Fixtures/pter-freed-response.html`

这些文件是当时从真实站点页面保存的夹具。当前版本已替换成假值，但历史提交仍保留旧值；仓库公开，任何人都能克隆历史。

### 影响

NexusPHP 的 `passkey` 是个人 tracker 凭据。拿到它的人可以构造该站的 announce 地址，冒充账号做种或下载。是否仍有效取决于站点是否已经轮换；在轮换前应按“可能有效”处理。

### 建议处置

1. **必须做**：在 haidan、hdsky、pter 三个站点逐个轮换 passkey；轮换后更新本机 `%LOCALAPPDATA%\BoxSend\boxsend.json` 或 qB 里的 tracker 地址。
2. **可选，需单独确认**：如果要求公开历史也不可见，用 `git filter-repo` 把这些历史值替换成假值，再强制推送。这会改写所有提交 hash、标签和 CI 链接，属于破坏性操作，本轮没有执行。
3. **以后**：新增测试夹具先脱敏；提交前保留现有 `pre-commit` 的 passkey 扫描，不把真实页面原样提交。

## 其他隐私面

- **第三方用户信息**：`Tests/BoxSendTests/Fixtures/` 下有 76 个文件包含 `userdetails.php?id=`，能看到其他站点的用户名、用户 ID 和勋章。这些不是密码或 Cookie，但属于第三方数据。本轮不做大规模重写，后续新增夹具应先替换。
- **本机用户名**：常驻文档和脚本里的本机用户目录已在本轮改为 `%LOCALAPPDATA%` 或相对路径；历史报告中的旧路径保留作历史记录。
- **公开 CI**：仅有覆盖率 artifact，没有发现凭据；GitHub secret scanning 对自定义 passkey 无告警，不能替代人工扫描。

## 复核命令

```powershell
# 当前树：passkey 形态值是否都是已知假值
git grep -I -n -E 'passkey[=:][0-9a-fA-F]{32}' --
# 历史：哪些提交出现过 passkey 形态值
git log --all --oneline -G 'passkey[=:][0-9a-fA-F]{32}' --format='%h %s'
# GitHub 告警（空数组不代表自定义 passkey 安全）
gh api repos/schalkiii/box-send/secret-scanning/alerts --paginate
```

## 本轮不做什么

- 不自动改写 Git 历史，不强制推送。
- 不代替用户在站点轮换 passkey。
- 不批量重写现有真实页面夹具，避免破坏解析测试。
