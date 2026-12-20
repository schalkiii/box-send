# 隐私与凭据

这份文档记录公开仓库的凭据和隐私风险，以及复核命令。**2026-12-20 用户明确决定：不清理 GitHub 旧对象，也不在站点轮换 haidan、hdsky、pter 的 passkey。** 以下作为已知风险保留，不再作为待办反复追问。

## 1. 已知并接受的风险

**haidan、hdsky、pter 三个站点的真实 passkey 曾出现在公开 GitHub 历史里。** 2026-12-12 已用 `git filter-repo` 改写本仓库的提交、分支和标签，并强制推送；当前树、可达历史和 `Tests/BoxSendTests/Fixtures/` 里只剩占位值。改写前的完整仓库备份在 `%TEMP%\box-send-pre-rewrite-20261212.bundle`，只作恢复用，不再上传。

现状：

1. **站点 passkey 未轮换**：三个站点的旧值按已泄漏处理；用户已决定不轮换，本机 `%LOCALAPPDATA%\BoxSend\boxsend.json` 和 qB tracker 保持现状。
2. **GitHub 旧对象未清理**：强制推送只改引用，旧提交 `75d82287ea5ec616aced9562b75564a4938234a1` 仍可按 SHA 直接访问（2026-12-20 复核 HTTP 200）；普通搜索看不到，但旧对象没有清理。用户已决定不向 GitHub Support 提交移除请求、不重建仓库。
3. **以后**：新增测试夹具先脱敏；`fixture_secrets` 测试会拦住 `Tests/BoxSendTests/Fixtures/` 里所有非占位 `passkey=`，包括二进制 `.torrent`。

## 2. 其他隐私面

- **第三方用户信息**：`Tests/BoxSendTests/Fixtures/` 下仍有文件包含 `userdetails.php?id=`，能看到其他站点的用户名、用户 ID 和勋章。不是密码或 Cookie，但属于第三方数据；后续新增夹具先替换用户名和用户 ID。
- **本机用户名**：常驻文档和脚本里的本机目录已改成 `%LOCALAPPDATA%` 或相对路径；历史报告里的旧路径只作历史记录。
- **公开 CI**：只有覆盖率 artifact，没有发现凭据；secret scanning 不能替代人工扫描。
- **本机配置**：`cookies.json`、`boxsend.json`、`.env` 不进 Git；`%LOCALAPPDATA%\BoxSend` 下的真实配置和覆盖记录也不进仓库。

## 3. 复核命令

```powershell
# 当前树：passkey 形态值是否都是已知假值
git grep -I -n -E 'passkey[=:][0-9a-fA-F]{32}' --

# 历史：可达提交里是否还有 passkey 形态值
git log --all --oneline -G 'passkey[=:][0-9a-fA-F]{32}' --format='%h %s'

# 夹具守卫：二进制 .torrent 也会读
cargo test -p bsend --test fixture_secrets

# GitHub 告警（空数组不代表自定义 passkey 安全）
gh api repos/schalkiii/box-send/secret-scanning/alerts --paginate

# 旧提交是否仍能按 SHA 访问（返回 200 说明 GitHub 还没清掉旧对象）
curl.exe -s -o NUL -w "%{http_code}`n" https://api.github.com/repos/schalkiii/box-send/commits/75d82287ea5ec616aced9562b75564a4938234a1
```

## 4. 不做什么

- 不代替用户在站点轮换 passkey；用户 2026-12-20 已明确决定不轮换 haidan/hdsky/pter。
- 不清理 GitHub 旧对象，也不在没有用户明确确认时删除/重建公开仓库或向 GitHub Support 提交会改变仓库归属和历史的请求；用户 2026-12-20 已明确决定保留旧对象。
- 不把真实页面原样提交成夹具；需要页面样本时先替换 passkey、用户名和用户 ID。
