$ErrorActionPreference = "Stop"

$projectRoot = Split-Path -Path $PSScriptRoot -Parent
$modelsDir = Join-Path $projectRoot "src-tauri\models"
New-Item -ItemType Directory -Force -Path $modelsDir | Out-Null

$files = @(
    @{
        Name = "ch_PP-OCRv4_det_infer.onnx"
        Urls = @(
            "https://hf-mirror.com/SWHL/RapidOCR/resolve/main/PP-OCRv4/ch_PP-OCRv4_det_infer.onnx"
        )
    },
    @{
        Name = "ch_ppocr_mobile_v2.0_cls_infer.onnx"
        Urls = @(
            "https://hf-mirror.com/SWHL/RapidOCR/resolve/main/PP-OCRv1/ch_ppocr_mobile_v2.0_cls_infer.onnx",
            "https://hf-mirror.com/xberg-io/paddleocr-onnx-models/resolve/main/ch_ppocr_mobile_v2.0_cls_infer.onnx"
        )
    },
    @{
        Name = "ch_PP-OCRv4_rec_infer.onnx"
        Urls = @(
            "https://hf-mirror.com/SWHL/RapidOCR/resolve/main/PP-OCRv4/ch_PP-OCRv4_rec_infer.onnx"
        )
    }
)

foreach ($item in $files) {
    $dest = Join-Path $modelsDir $item.Name
    if ((Test-Path $dest) -and ((Get-Item $dest).Length -gt 100000)) {
        Write-Host ">>> 已存在，跳过: $($item.Name)"
        continue
    }

    $downloaded = $false
    foreach ($url in $item.Urls) {
        Write-Host ">>> 正在下载 $($item.Name) ($url) ..."
        & curl.exe -fSL --connect-timeout 20 --max-time 600 -o $dest $url
        if ($LASTEXITCODE -eq 0 -and (Test-Path $dest) -and ((Get-Item $dest).Length -gt 100000)) {
            $sizeMB = [math]::Round((Get-Item $dest).Length / 1MB, 2)
            Write-Host ">>> 下载完成: $($item.Name) ($sizeMB MB)"
            $downloaded = $true
            break
        } else {
            Remove-Item -Force -ErrorAction SilentlyContinue $dest
            Write-Host ">>> 当前源下载失败，尝试下一个镜像..."
        }
    }

    if (-not $downloaded) {
        throw "模型文件下载失败: $($item.Name)"
    }
}

Write-Host ">>> 全部 PP-OCRv4 离线模型已下载完成！"
