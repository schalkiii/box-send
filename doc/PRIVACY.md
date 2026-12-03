# 隐私与凭据

这份文档只记现在还需要处理的凭据和隐私风险，以及复核命令。结论按“可能仍有效”处理，直到站点完成轮换。

## 1. 需要用户处理

**公开 GitHub 仓库的历史提交里仍有真实形态的站点 passkey。** 当前工作树已经脱敏，问题在历史，不在当前文件。GitHub 自带 secret scanning 返回空，不代表 NexusPHP 的自定义 passkey 安全。

涉及的历史页面夹具：

- `Tests/BoxSendTests/Fixtures/haidan*.html`
- `Tests/BoxSendTests/Fixtures/hdsky-detail.html`
- `Tests/BoxSendTests/Fixtures/pter-detail.html`
- `Tests/BoxSendTests/Fixtures/pter-freed-response.html`

处置顺序：

1. **必须做**：在 haidan、hdsky、pter 三个站点逐个轮换 passkey；轮换后更新本机 `%LOCALAPPDATA%\BoxSend\boxsend.json` 或 qB 里的 tracker 地址。
2. **可选，需单独确认**：如果要求公开历史也不可见，用 `git filter-repo` 把历史值替换成假值并强制推送。这会改写所有提交 hash、标签和 CI 链接，属于破坏性操作，不能顺手做。
3. **以后**：新增测试夹具先脱敏；保留提交前的 passkey 扫描，不把真实页面原样提交。

## 2. 其他隐私面

- **第三方用户信息**：`Tests/BoxSendTests/Fixtures/` 下有 76 个文件包含 `userdetails.php?id=`，能看到其他站点的用户名、用户 ID 和勋章。不是密码或 Cookie，但属于第三方数据；后续新增夹具先替换用户名和用户 ID。
- **本机用户名**：常驻文档和脚本里的本机目录已改成 `%LOCALAPPDATA%` 或相对路径；历史报告里的旧路径只作历史记录。
- **公开 CI**：只有覆盖率 artifact，没有发现凭据；secret scanning 不能替代人工扫描。
- **本机配置**：`cookies.json`、`boxsend.json`、`.env` 不进 Git；`%LOCALAPPDATA%\BoxSend` 下的真实配置和覆盖记录也不进仓库。

## 3. 复核命令

```powershell
# 当前树：passkey 形态值是否都是已知假值
git grep -I -n -E 'passkey[=:][0-9a-fA-F]{32}' --
# 历史：哪些提交出现过 passkey 形态值
git log --all --oneline -G 'passkey[=:][0-9a-fA-F]{32}' --format='%h %s'
# GitHub 告警（空数组不代表自定义 passkey 安全）
gh api repos/schalkiii/box-send/secret-scanning/alerts --paginate
```

## 4. 不做什么

- 不自动改写 Git 历史，不强制推送。
- 不代替用户在站点轮换 passkey。
- 不批量重写现有真实页面夹具，避免破坏解析测试。
