$ErrorActionPreference = "Stop"

$projectRoot = Split-Path -Path $PSScriptRoot -Parent
$workspaceRoot = Split-Path -Path $projectRoot -Parent
$devtoolsDir = Join-Path $workspaceRoot ".devtools"
$localCargoBin = Join-Path $devtoolsDir "rust\cargo\bin"

$cargoExe = "cargo"
if (Test-Path (Join-Path $localCargoBin "cargo.exe")) {
    $env:RUSTUP_HOME = Join-Path $devtoolsDir "rust\rustup"
    $env:CARGO_HOME = Join-Path $devtoolsDir "rust\cargo"
    $env:TEMP = Join-Path $devtoolsDir "temp"
    $env:TMP = Join-Path $devtoolsDir "temp"
    $env:PATH = "$localCargoBin;$env:PATH"
    $cargoExe = Join-Path $localCargoBin "cargo.exe"
}

$manifestPath = Join-Path $projectRoot "src-tauri\Cargo.toml"
& $cargoExe build --offline --manifest-path $manifestPath
