# 后台回访：等站点审核、审核没过、站上已找不到，以及发布后的做种确认。
# 由 Windows 计划任务每 6 小时调一次；也可靠手工运行做一次。
param(
    [int]$Limit = 80,
    [int]$SeedingLimit = 40,
    [int]$TimeoutMinutes = 45
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'rust\target\release\bsend.exe'
$dataDir = Join-Path $env:LOCALAPPDATA 'BoxSend'
$logDir = Join-Path $dataDir 'logs'
$log = Join-Path $logDir ("followup-{0}.log" -f (Get-Date -Format 'yyyyMMdd'))

if (-not (Test-Path -LiteralPath $exe)) {
    throw "找不到发布版 bsend.exe：$exe"
}
New-Item -ItemType Directory -Force -Path $logDir | Out-Null

$stamp = { (Get-Date -Format 'yyyy-MM-dd HH:mm:ss') }
"[{0}] 开始回访 limit={1} seeding-limit={2} timeout={3}min" -f (& $stamp), $Limit, $SeedingLimit, $TimeoutMinutes |
    Out-File -LiteralPath $log -Append -Encoding utf8

$code = 1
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

"[{0}] 回访结束 exit={1}" -f (& $stamp), $code |
    Out-File -LiteralPath $log -Append -Encoding utf8

# 只留最近 30 天的日志，避免后台任务把数据目录撑大。
Get-ChildItem -LiteralPath $logDir -Filter 'followup-*.log' -File |
    Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-30) } |
    Remove-Item -Force

exit $code
