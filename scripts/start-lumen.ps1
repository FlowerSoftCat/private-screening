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
# 只保留一个客户端实例；避免重复启动/管理员与普通实例同时打开导致
# Tauri dev 的 beforeDevCommand 被另一个实例的退出拖成非零。
Get-Process private-screening -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300
# 清掉旧版脚本为绕开“路径含空格”而用 subst 建出的虚拟盘映射（例如 L: => 本项目）。
# 现在改为普通目录做 CARGO_TARGET_DIR，不再创建任何盘符。
foreach ($line in @(subst)) {
    if ($line -match '^([A-Za-z]):\\: => (.+)$') {
        $drive = $Matches[1]
        $mappedPath = $Matches[2].TrimEnd([char]92)
        if ($mappedPath -ieq $ProjectRoot.TrimEnd([char]92)) {
            subst "${drive}:" /D | Out-Null
            Write-Host "[private-screening] removed old subst mapping ${drive}: => $mappedPath"
        }
    }
}
$ReleaseDir = Join-Path $ProjectRoot "src-tauri\target\release"
$ExePath = Join-Path $ReleaseDir "private-screening.exe"
$LoaderPath = Join-Path $ReleaseDir "WebView2Loader.dll"
$VitePort = 5183

function Stop-WithMessage([string]$Message) {
    Write-Host "[private-screening] ERROR: $Message" -ForegroundColor Red
    exit 1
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
# 关键：dev 的 WebView2 数据目录必须落在真实项目盘（通常是 D:），
# 不能落在 subst 映射盘（例如 L:）。管理员启动时映射盘对 WebView2 不可写，
# 会报“无法读取和写入其数据目录”。这里始终使用 $ProjectRoot 的绝对路径。
$RuntimeDir = if (-not $HasExplicitData) {
    if ($Dev) { [IO.Path]::GetFullPath((Join-Path $ProjectRoot ".runtime")) } else { $null }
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
    if ($RuntimeDir) { $env:LUMEN_DATA_DIR = $RuntimeDir } else { Remove-Item Env:LUMEN_DATA_DIR -ErrorAction SilentlyContinue }
    if ([string]::IsNullOrWhiteSpace($EffectiveWebViewArgs)) {
        [Environment]::SetEnvironmentVariable("LUMEN_WEBVIEW_ARGS", $null, "Process")
    } else {
        $env:LUMEN_WEBVIEW_ARGS = $EffectiveWebViewArgs
    }

    if ($Dev) {
        # 前端改动只走 Vite HMR：保存即生效，不重新编译 Rust，也不重新打 release。
        # 项目路径含空格时 windres 处理 target 路径有问题：用系统盘上的普通目录做
        # CARGO_TARGET_DIR，不再创建 subst 虚拟盘符（不写注册表，也不占盘符）。
        $TmpDir = Join-Path $ProjectRoot ".tmp"
        New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null
        $OldCargoTargetDir = $env:CARGO_TARGET_DIR
        $CargoTargetDir = Join-Path $env:LOCALAPPDATA "PrivateScreening\cargo-target"
        if ($CargoTargetDir -match "\s") {
            $CargoTargetDir = Join-Path $env:ProgramData "PrivateScreening\cargo-target"
        }
        New-Item -ItemType Directory -Force -Path $CargoTargetDir | Out-Null
        $env:CARGO_TARGET_DIR = $CargoTargetDir
        Write-Host "[private-screening] cargo target : $CargoTargetDir"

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