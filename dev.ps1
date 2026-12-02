$ErrorActionPreference = "Stop"

$projectRoot = $PSScriptRoot
$workspaceRoot = Split-Path -Path $projectRoot -Parent
$devtoolsDir = Join-Path $workspaceRoot ".devtools"
$localCargoBin = Join-Path $devtoolsDir "rust\cargo\bin"

# 若检测到本地独立工具链目录则自动挂载，否则直接使用系统默认 Rust 环境
if (Test-Path (Join-Path $localCargoBin "cargo.exe")) {
    $env:RUSTUP_HOME = Join-Path $devtoolsDir "rust\rustup"
    $env:CARGO_HOME = Join-Path $devtoolsDir "rust\cargo"
    $env:TEMP = Join-Path $devtoolsDir "temp"
    $env:TMP = Join-Path $devtoolsDir "temp"
    $env:PATH = "$localCargoBin;$env:PATH"
}

Set-Location $projectRoot
pnpm tauri dev
