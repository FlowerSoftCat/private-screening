[CmdletBinding()]
param(
    [string]$LibraryRoot = "",
    [string]$DataDir = "",
    [int]$DebugPort = 0,
    [string]$WebViewArgs = "",
    [switch]$CheckOnly,
    [switch]$Dev
)

$ErrorActionPreference = "Stop"

$ProjectRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$ReleaseDir = Join-Path $ProjectRoot "src-tauri\target\release"
$ExePath = Join-Path $ReleaseDir "private-screening.exe"
$LoaderPath = Join-Path $ReleaseDir "WebView2Loader.dll"
$VitePort = 5183

function Stop-WithMessage([string]$Message) {
    Write-Host "[private-screening] ERROR: $Message" -ForegroundColor Red
    exit 1
}

# 复用已存在、且指向本项目的 subst 映射：避免每次启动都新占一个盘符，
# 也避免 cargo 因为 target 路径字符串变化而整库重编译。
function Find-ExistingMapping([string]$Target) {
    $normalized = $Target.TrimEnd([char]92)
    foreach ($line in @(subst)) {
        if ($line -match '^([A-Za-z]):\\: => (.+)$') {
            $drive = $Matches[1]
            $path = $Matches[2].TrimEnd([char]92)
            if ($path -ieq $normalized) { return $drive }
        }
    }
    return $null
}

function Find-FreeDriveLetter {
    $used = @()
    foreach ($drive in (Get-PSDrive -PSProvider FileSystem -ErrorAction SilentlyContinue)) {
        $used += $drive.Name
    }
    foreach ($letter in @("L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W")) {
        if ($used -notcontains $letter) { return $letter }
    }
    return $null
}

# 作品库路径现在优先在应用内设置（保存在运行目录 settings.json）。
# 脚本只在调用方显式传入 -LibraryRoot 时才校验并导出 LUMEN_LIBRARY_ROOT；
# 否则交给应用按“设置 → 环境变量 → 向上搜索”解析。两种模式都不再依赖写死的路径。
$HasExplicitRoot = -not [string]::IsNullOrWhiteSpace($LibraryRoot)
if ($HasExplicitRoot) {
    $hasRegistry = Test-Path -LiteralPath (Join-Path $LibraryRoot "server\data.json")
    $hasMedia = Test-Path -LiteralPath (Join-Path $LibraryRoot "media")
    if (-not $hasRegistry -and -not $hasMedia) {
        Stop-WithMessage "Library not found: $LibraryRoot (need server\data.json or media\; you can also set the library path inside the app)"
    }
    if (-not $hasRegistry) {
        Write-Host "[private-screening] WARN: data.json not found under $LibraryRoot; it will be treated as an empty library registry." -ForegroundColor Yellow
    }
}

if ($Dev) {
    if (-not (Test-Path -LiteralPath (Join-Path $ProjectRoot "node_modules"))) {
        Stop-WithMessage "Frontend dependencies not found. Run 'npm install' in $ProjectRoot first."
    }
    $CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    $MingwBin = Join-Path $ProjectRoot ".toolchain\w64devkit\w64devkit\bin"
    foreach ($path in @($MingwBin, $CargoBin)) {
        if ((Test-Path -LiteralPath $path) -and ($env:PATH -notlike "*$path*")) {
            $env:PATH = "$path;$env:PATH"
        }
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Stop-WithMessage "cargo not found. Install Rust toolchain or make sure $CargoBin is available."
    }
    $NpmCommand = Get-Command npm.cmd -ErrorAction SilentlyContinue
    if (-not $NpmCommand) { $NpmCommand = Get-Command npm -ErrorAction SilentlyContinue }
    if (-not $NpmCommand) { Stop-WithMessage "npm not found in PATH." }
} else {
    if (-not (Test-Path -LiteralPath $ExePath)) {
        Stop-WithMessage "Release executable not found: $ExePath. Run the release build first, or use -Dev."
    }
    if (-not (Test-Path -LiteralPath $LoaderPath)) {
        Stop-WithMessage "WebView2Loader.dll not found next to the executable: $LoaderPath"
    }
}

$ResolvedLibraryRoot = if ($HasExplicitRoot) { (Resolve-Path -LiteralPath $LibraryRoot).Path } else { $null }
$HasExplicitData = -not [string]::IsNullOrWhiteSpace($DataDir)
$RuntimeDir = if (-not $HasExplicitData) {
    $null
} elseif ([IO.Path]::IsPathRooted($DataDir)) {
    [IO.Path]::GetFullPath($DataDir)
} else {
    [IO.Path]::GetFullPath((Join-Path $ProjectRoot $DataDir))
}

if ($RuntimeDir) {
    New-Item -ItemType Directory -Force -Path (Join-Path $RuntimeDir "webview2") | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $RuntimeDir "thumb-cache") | Out-Null
}

$EffectiveWebViewArgs = $WebViewArgs.Trim()
if ($DebugPort -gt 0) {
    $DebugArg = "--remote-debugging-port=$DebugPort"
    if ([string]::IsNullOrWhiteSpace($EffectiveWebViewArgs)) {
        $EffectiveWebViewArgs = $DebugArg
    } elseif (-not $EffectiveWebViewArgs.Contains("--remote-debugging-port")) {
        $EffectiveWebViewArgs = "$EffectiveWebViewArgs $DebugArg"
    }
}

$Ffmpeg = if ([string]::IsNullOrWhiteSpace($env:LUMEN_FFMPEG)) {
    (Get-Command ffmpeg -ErrorAction SilentlyContinue).Source
} else {
    $env:LUMEN_FFMPEG
}

Write-Host "[private-screening] mode         : $(if ($Dev) { 'dev (Vite HMR + cargo debug)' } else { 'release' })"
Write-Host "[private-screening] project root : $ProjectRoot"
if ($Dev) {
    Write-Host "[private-screening] dev url      : http://localhost:$VitePort"
} else {
    Write-Host "[private-screening] executable   : $ExePath"
}
Write-Host "[private-screening] library root : $(if ($HasExplicitRoot) { $ResolvedLibraryRoot } else { '(unset - choose it inside the app, or pass -LibraryRoot)' })"
Write-Host "[private-screening] runtime dir  : $(if ($RuntimeDir) { $RuntimeDir } else { 'auto (config/ + data/ next to exe)' })"
Write-Host "[private-screening] ffmpeg       : $(if ($Ffmpeg) { $Ffmpeg } else { 'not found (video thumbnails will fall back)' })"
if ($EffectiveWebViewArgs) {
    Write-Host "[private-screening] webview args : $EffectiveWebViewArgs"
}

if ($CheckOnly) {
    Write-Host "[private-screening] check only: OK"
    exit 0
}

if ($Dev) {
    # strictPort 的 Vite 不会自动换端口；端口被上次残留的 dev server 占住时，
    # tauri dev 会打开一个连不上 Vite 的空白窗口，这里提前给出可读的失败原因。
    $listener = Get-NetTCPConnection -LocalPort $VitePort -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($listener) {
        $ownerName = (Get-Process -Id $listener.OwningProcess -ErrorAction SilentlyContinue).ProcessName
        Stop-WithMessage "Port $VitePort is already in use (PID $($listener.OwningProcess), $ownerName). Close the leftover Vite / tauri dev window and retry."
    }
}

$OldLibraryRoot = $env:LUMEN_LIBRARY_ROOT
$OldDataDir = $env:LUMEN_DATA_DIR
$OldWebViewArgs = $env:LUMEN_WEBVIEW_ARGS
$OldTmp = $env:TMP
$OldTemp = $env:TEMP
$ExitCode = 0

try {
    if ($HasExplicitRoot) {
        $env:LUMEN_LIBRARY_ROOT = $ResolvedLibraryRoot
    }
    if ($HasExplicitData) { $env:LUMEN_DATA_DIR = $RuntimeDir } else { Remove-Item Env:LUMEN_DATA_DIR -ErrorAction SilentlyContinue }
    if ([string]::IsNullOrWhiteSpace($EffectiveWebViewArgs)) {
        [Environment]::SetEnvironmentVariable("LUMEN_WEBVIEW_ARGS", $null, "Process")
    } else {
        $env:LUMEN_WEBVIEW_ARGS = $EffectiveWebViewArgs
    }

    if ($Dev) {
        # 前端改动只走 Vite HMR：保存即生效，不重新编译 Rust，也不重新打 release。
        # 关键：Vite 从真实路径启动，只有 cargo 的 target 目录放到无空格的映射盘上。
        # 早先整个进程 chdir 到 subst 盘，模块解析的 realpath 会把符号链接还原成真实 D:\ 路径，
        # Vite 误判自己在被重启，陷入 "Failed to scan for dependencies" 循环；
        # 而 Rust 的 windres 又处理不了带空格的 target 路径。两者拆开即可。
        $MappedDrive = $null
        $TmpDir = Join-Path $ProjectRoot ".tmp"
        New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null
        $OldCargoTargetDir = $env:CARGO_TARGET_DIR

        if ($ProjectRoot -match "\s") {
            $letter = Find-ExistingMapping $ProjectRoot
            $CreatedMapping = $false
            if (-not $letter) {
                $letter = Find-FreeDriveLetter
                if (-not $letter) {
                    Stop-WithMessage "No free drive letter for space-free build path. Free one, or move the project to a path without spaces."
                }
                subst "${letter}:" $ProjectRoot | Out-Null
                if ($LASTEXITCODE -ne 0) {
                    Stop-WithMessage "subst ${letter}: '$ProjectRoot' failed."
                }
                $CreatedMapping = $true
            }
            $MappedDrive = "${letter}:"
            $env:CARGO_TARGET_DIR = "$MappedDrive\src-tauri\target"
            Write-Host "[private-screening] path mapping : $MappedDrive => $ProjectRoot (CARGO_TARGET_DIR only; Vite stays on the real path)"
        }

        $env:TMP = $TmpDir
        $env:TEMP = $env:TMP

        try {
            Write-Host "[private-screening] starting tauri dev; edit src/** and the window hot-reloads."
            Push-Location $ProjectRoot
            try {
                & $NpmCommand.Source run desktop:dev
                $ExitCode = $LASTEXITCODE
            } finally {
                Pop-Location
            }
        } finally {
            if ($MappedDrive -and $CreatedMapping) {
                subst "$MappedDrive" /d | Out-Null
            }
            $env:CARGO_TARGET_DIR = $OldCargoTargetDir
        }
    } else {
        Push-Location $ProjectRoot
        try {
            & $ExePath
            $ExitCode = $LASTEXITCODE
        } finally {
            Pop-Location
        }
    }
} finally {
    [Environment]::SetEnvironmentVariable("LUMEN_LIBRARY_ROOT", $OldLibraryRoot, "Process")
    [Environment]::SetEnvironmentVariable("LUMEN_DATA_DIR", $OldDataDir, "Process")
    [Environment]::SetEnvironmentVariable("LUMEN_WEBVIEW_ARGS", $OldWebViewArgs, "Process")
    $env:TMP = $OldTmp
    $env:TEMP = $OldTemp
}

exit $ExitCode
