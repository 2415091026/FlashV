# FlashV（秒取）

基于 **Tauri 2 + Vue 3 + TypeScript + Rust** 开发的 Windows 极速轻量桌面工具——**在屏幕任何地方，随时拉框即可复制文字**。

无论是图片、视频字幕、PDF 扫描件、软件报错弹窗，还是禁止选中复制的微信小程序与桌面客户端，按下快捷键瞬间定格画面、框选松手即自动提取文字写入系统剪贴板。

---

## 核心特性

- **毫秒级零延迟呼出**：采用 Win32 GDI 原生虚拟全屏截取 + 无压缩 32-bit BMP 内存直写，支持多显示器与高 DPI 缩放，按下快捷键瞬间定格画面（动态视频字幕也能从容框选）。
- **三引擎可切换 OCR 架构**：
  - **本地高精度 PaddleOCR（默认）**：内置 PP-OCRv4 ONNX 离线推理，专治中文细体字、微信小程序、网页表格与中英混排，全程本地运行零隐私泄露。
  - **Windows 原生 OCR**：零模型内存占用，内置小图 2x～3x 智能放大、同色留白、对比度拉伸/反色多策略重试及中文冗余空格自动清洗。
  - **云端视觉大模型（VLM）**：支持任意 OpenAI 兼容多模态接口（阿里云百炼 `Qwen-VL`、OpenAI、本地 `Ollama` 等），应对手写体、公式与复杂排版。
- **精致无打扰交互**：
  - 后台静默驻留系统托盘，不监听也不存储剪贴板历史；
  - 识别成功后在屏幕正中（可自定义右下角或静默）弹出非抢焦点毛玻璃 HUD 卡片，支持渐入渐出动画、底部流光倒计时及鼠标悬停原地冻结。
- **独立偏好设置窗口**：右键托盘图标即可打开，支持全局快捷键自由录制热更新、Windows 开机自启、OCR 引擎与提示浮窗个性化配置（本地 `data/config.json` 持久化）。

---

## 直接下载安装（推荐）

前往 [GitHub Releases](https://github.com/2415091026/FlashV/releases) 下载最新版的简体中文安装程序 `FlashV_x.x.x_x64-setup.exe`（已内置 PP-OCRv4 离线模型与运行时，安装即可开箱使用，支持自由选择非 C 盘安装路径）。

---

## 从源码构建（Windows）

### 环境要求
- Node.js >= 20 & pnpm
- Rust 工具链（`stable-x86_64-pc-windows-msvc`）与 Visual Studio C++ 生成工具

### 构建步骤

```powershell
# 1. 安装前端依赖
pnpm install

# 2. 下载本地离线 PP-OCRv4 模型与 onnxruntime.dll 至 src-tauri/models/
.\scripts\download_models.ps1
.\scripts\download_ort_dll.ps1

# 3. 启动开发调试模式
.\dev.ps1

# 4. 打包正式简体中文 NSIS 安装程序
.\build.ps1
```

---

## 开源协议

本项目基于 [MIT License](./LICENSE) 开源。
