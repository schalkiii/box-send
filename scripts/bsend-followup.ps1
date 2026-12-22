# 后台回访：等站点审核、审核没过、站上已找不到，以及发布后的做种确认。
# 由 Windows 计划任务每 6 小时调一次；也可靠手工运行做一次。
param(
    [int]$Limit = 80,
    [int]$SeedingLimit = 40,
    [int]$TimeoutMinutes = 45
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dataDir = Join-Path $env:LOCALAPPDATA 'BoxSend'
$logDir = Join-Path $dataDir 'logs'
$log = Join-Path $logDir ("followup-{0}.log" -f (Get-Date -Format 'yyyyMMdd'))

New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$stamp = { (Get-Date -Format 'yyyy-MM-dd HH:mm:ss') }

# 启动前先清过期日志和上次被强杀/句柄占用留下的临时输出：
# 被外部终止的回访走不到末尾清理，遗留的 followup-*.tmp 会一直堆在日志目录里。
# 只删 1 天前的 .tmp 与 30 天前的 .log，今天的文件不受影响。
Get-ChildItem -LiteralPath $logDir -Filter 'followup-*.tmp' -File |
    Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-1) } |
    Remove-Item -Force -ErrorAction SilentlyContinue
Get-ChildItem -LiteralPath $logDir -Filter 'followup-*.log' -File |
    Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-30) } |
    Remove-Item -Force

# 找不到 exe 也要写进日志：以前这步在建日志目录之前抛异常，
# 计划任务只留一个 exit=1，日志里完全看不出原因。
. (Join-Path $PSScriptRoot 'find-bsend.ps1')
try {
    $exe = Find-BsendExe -RepoRoot $root
}
catch {
    "[{0}] 回访异常：{1}" -f (& $stamp), $_ | Out-File -LiteralPath $log -Append -Encoding utf8
    exit 1
}

"[{0}] 开始回访 limit={1} seeding-limit={2} timeout={3}min exe={4}" -f (& $stamp), $Limit, $SeedingLimit, $TimeoutMinutes, $exe |
    Out-File -LiteralPath $log -Append -Encoding utf8

$code = 1
$lockBusy = $false
$out = Join-Path $logDir ("followup-{0}-{1}.out.tmp" -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $PID)
$err = Join-Path $logDir ("followup-{0}-{1}.err.tmp" -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $PID)
$proc = $null
try {
    $proc = Start-Process -FilePath $exe `
        -ArgumentList @('followup', '--limit', "$Limit", '--seeding-limit', "$SeedingLimit") `
        -WorkingDirectory $dataDir -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput $out -RedirectStandardError $err
    if (-not $proc.WaitForExit($TimeoutMinutes * 60 * 1000)) {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        $code = 124
        "[{0}] 回访超过 {1} 分钟，已停止 pid={2}" -f (& $stamp), $TimeoutMinutes, $proc.Id |
            Out-File -LiteralPath $log -Append -Encoding utf8
    }
    else {
        $code = $proc.ExitCode
    }
    if ($code -ne 0) {
        $lockBusy = [bool](Select-String -LiteralPath $err -Pattern '已有长任务在跑' -SimpleMatch -Quiet -ErrorAction SilentlyContinue)
        if ($lockBusy) { $code = 0 }
    }
    Get-Content -LiteralPath $out, $err -ErrorAction SilentlyContinue |
        Tee-Object -FilePath $log -Append
}
catch {
    "[{0}] 回访异常：{1}" -f (& $stamp), $_ | Out-File -LiteralPath $log -Append -Encoding utf8
    $code = 1
}
finally {
    Remove-Item -LiteralPath $out, $err -Force -ErrorAction SilentlyContinue
}

if ($lockBusy) {
    # 不写“回访结束 exit=0”，让体检继续看上一条真正跑过的回访。
    "[{0}] 回访跳过：另一个长任务正在占用运行锁，本轮不记失败" -f (& $stamp) |
        Out-File -LiteralPath $log -Append -Encoding utf8
}
else {
    "[{0}] 回访结束 exit={1}" -f (& $stamp), $code |
        Out-File -LiteralPath $log -Append -Encoding utf8
}

exit $code
