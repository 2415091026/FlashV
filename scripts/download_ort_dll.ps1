$ErrorActionPreference = "Stop"

$projectRoot = Split-Path -Path $PSScriptRoot -Parent
$modelsDir = Join-Path $projectRoot "src-tauri\models"
$workspaceRoot = Split-Path -Path $projectRoot -Parent
$tempDir = Join-Path $workspaceRoot ".devtools\temp\ort_maven"

New-Item -ItemType Directory -Force -Path $modelsDir, $tempDir | Out-Null

$targetDll = Join-Path $modelsDir "onnxruntime.dll"
if ((Test-Path $targetDll) -and ((Get-Item $targetDll).Length -gt 1000000)) {
    Write-Host ">>> onnxruntime.dll 已存在，跳过下载"
    exit 0
}

$zipPath = Join-Path $tempDir "ort.zip"
Write-Host ">>> 正在从阿里云 Maven 镜像下载 onnxruntime-1.22.0.jar ..."
& curl.exe -fSL --connect-timeout 20 --max-time 240 -o $zipPath "https://maven.aliyun.com/repository/public/com/microsoft/onnxruntime/onnxruntime/1.22.0/onnxruntime-1.22.0.jar"
if ($LASTEXITCODE -ne 0) {
    throw "从阿里云 Maven 镜像下载 onnxruntime-1.22.0.jar 失败"
}

$extractDir = Join-Path $tempDir "extracted"
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $extractDir
Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force

$dllFile = Get-ChildItem -Path $extractDir -Recurse -Filter "onnxruntime.dll" | Where-Object { $_.FullName -like "*win-x64*" } | Select-Object -First 1
if (-not $dllFile) {
    $dllFile = Get-ChildItem -Path $extractDir -Recurse -Filter "onnxruntime.dll" | Select-Object -First 1
}
if (-not $dllFile) {
    throw "压缩包中未找到 onnxruntime.dll"
}

Copy-Item -Path $dllFile.FullName -Destination $targetDll -Force
$sharedDll = Get-ChildItem -Path $extractDir -Recurse -Filter "onnxruntime_providers_shared.dll" | Where-Object { $_.FullName -like "*win-x64*" } | Select-Object -First 1
if ($sharedDll) {
    Copy-Item -Path $sharedDll.FullName -Destination (Join-Path $modelsDir "onnxruntime_providers_shared.dll") -Force
}

Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tempDir
$sizeMB = [math]::Round((Get-Item $targetDll).Length / 1MB, 2)
Write-Host ">>> onnxruntime.dll 已提取完成 ($sizeMB MB)"
