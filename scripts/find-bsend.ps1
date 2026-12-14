# 找到本机编译出来的 bsend.exe。仓库的 .cargo/config.toml 可以把 target-dir 指到别的盘
# （本机是 Z:\rust_target，避免占 C 盘），所以不能只认 rust\target。
# 查找顺序：BOX_SEND_EXE → CARGO_TARGET_DIR → .cargo/config.toml 的 target-dir
#           → rust\target → Z:\rust_target → PATH 里的 bsend.exe。
# 用法：先 `. (Join-Path $PSScriptRoot 'find-bsend.ps1')`，再 `Find-BsendExe -RepoRoot $root`。
function Find-BsendExe {
    param([string]$RepoRoot)

    if ($env:BOX_SEND_EXE) {
        if (Test-Path -LiteralPath $env:BOX_SEND_EXE) {
            return (Resolve-Path -LiteralPath $env:BOX_SEND_EXE).Path
        }
        throw "BOX_SEND_EXE 指向的 bsend.exe 不存在：$($env:BOX_SEND_EXE)"
    }

    $dirs = @()
    if ($env:CARGO_TARGET_DIR) { $dirs += $env:CARGO_TARGET_DIR }
    if ($RepoRoot) {
        $cargoConfig = Join-Path $RepoRoot '.cargo\config.toml'
        if (Test-Path -LiteralPath $cargoConfig) {
            $hit = Select-String -LiteralPath $cargoConfig -Pattern '^\s*target-dir\s*=\s*"([^"]+)"' |
                Select-Object -First 1
            if ($hit) { $dirs += ($hit.Matches[0].Groups[1].Value -replace '/', '\') }
        }
        $dirs += (Join-Path $RepoRoot 'rust\target')
    }
    # 本机惯用位置；换机器没有这个盘时 Test-Path 会直接跳过。
    $dirs += 'Z:\rust_target'

    $tried = @()
    foreach ($dir in ($dirs | Where-Object { $_ } | Select-Object -Unique)) {
        $candidate = Join-Path $dir 'release\bsend.exe'
        $tried += $candidate
        if (Test-Path -LiteralPath $candidate) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }

    $onPath = Get-Command 'bsend.exe' -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }

    $hint = if ($tried.Count -gt 0) { $tried -join '；' } else { '（没有可查的目录）' }
    throw "找不到 bsend.exe；找过：$hint；也可以设 BOX_SEND_EXE 指定完整路径"
}