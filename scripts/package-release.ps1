[CmdletBinding()]
param([switch]$SkipBuild)

$ErrorActionPreference = "Stop"
$ProjectRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $ProjectRoot

# npm run desktop:build calls cargo; make sure the Rust toolchain is on PATH.
$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path -LiteralPath $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
    $env:PATH = "$CargoBin;$env:PATH"
}

if (-not $SkipBuild) {
    & npm.cmd run desktop:build
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed (exit $LASTEXITCODE)" }
}

$version = (Get-Content -LiteralPath "package.json" -Raw | ConvertFrom-Json).version
$releaseDir = Join-Path $ProjectRoot "src-tauri\target\release"
$setup = Join-Path $releaseDir "bundle\nsis\Private Screening_${version}_x64-setup.exe"
$exe = Join-Path $releaseDir "private-screening.exe"
$loader = Join-Path $releaseDir "WebView2Loader.dll"
foreach ($f in @($setup, $exe, $loader)) {
    if (-not (Test-Path -LiteralPath $f)) { throw "missing build output: $f" }
}

$out = Join-Path $ProjectRoot "release\PrivateScreening-$version"
if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out -Recurse -Force }
$portable = Join-Path $out "portable"
New-Item -ItemType Directory -Force -Path $portable | Out-Null
Copy-Item -LiteralPath $setup -Destination (Join-Path $out "Private Screening_${version}_x64-setup.exe")
Copy-Item -LiteralPath $exe -Destination (Join-Path $portable "private-screening.exe")
Copy-Item -LiteralPath $loader -Destination (Join-Path $portable "WebView2Loader.dll")

$usage = @("Private Screening $version 绿色版", "", "1. 解压整个文件夹，private-screening.exe 与 WebView2Loader.dll 必须放在同一目录。", "2. 双击 private-screening.exe 即可运行。", "3. 首次启动后会在程序目录创建 config、data、identities、media。", "4. 需要系统已有 WebView2 Runtime（Windows 11 和较新的 Windows 10 自带）。", "") -join "`r`n"
Set-Content -LiteralPath (Join-Path $portable "使用说明.txt") -Value $usage -Encoding UTF8
$installNote = @("Private Screening $version 安装包", "", "默认安装目录：D:\Program Files\Private Screening", "若电脑没有 D 盘，则从 C 盘之后按顺序寻找第一个存在的盘符，安装到该盘的 Program Files\Private Screening。", "安装时会请求管理员权限（写入 Program Files 需要）。", "") -join "`r`n"
Set-Content -LiteralPath (Join-Path $out "安装说明.txt") -Value $installNote -Encoding UTF8

$zip = Join-Path $ProjectRoot "release\PrivateScreening-${version}-portable.zip"
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Compress-Archive -Path (Join-Path $portable "*") -DestinationPath $zip -CompressionLevel Optimal

$hashFiles = @($zip, (Join-Path $out "Private Screening_${version}_x64-setup.exe"), (Join-Path $portable "private-screening.exe"), (Join-Path $portable "WebView2Loader.dll"))
$sums = foreach ($f in $hashFiles) { $h = Get-FileHash -LiteralPath $f -Algorithm SHA256; "$($h.Hash.ToLower())  $([IO.Path]::GetFileName($f))" }
$sums | Set-Content -LiteralPath (Join-Path $out "SHA256SUMS.txt") -Encoding UTF8

Write-Host "[package] installer: $out\Private Screening_${version}_x64-setup.exe"
Write-Host "[package] portable : $zip"
