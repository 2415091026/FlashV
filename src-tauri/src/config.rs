use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

fn default_ocr_engine() -> String {
    "paddle".to_string()
}

fn default_vlm_base_url() -> String {
    "https://dashscope.aliyuncs.com/compatible-mode/v1".to_string()
}

fn default_vlm_model() -> String {
    "qwen-vl-ocr-latest".to_string()
}

fn default_toast_theme() -> String {
    "dark-glass".to_string()
}

fn default_toast_bg_overlay() -> u8 {
    48
}

fn default_toast_text_mode() -> String {
    "light".to_string()
}

/// FlashV 持久化偏好配置模型（落盘于 data/config.json）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// 全局框选取词快捷键（标准格式如 "Alt+C"、"Ctrl+Shift+C"）
    pub shortcut: String,
    /// OCR 引擎类型："paddle"（本地高精度）| "windows"（系统原生）| "vlm"（云端视觉大模型）
    #[serde(default = "default_ocr_engine")]
    pub ocr_engine: String,
    /// Windows 原生 OCR 优先识别语言："zh-Hans-CN" | "en-US" | "auto"
    pub ocr_language: String,
    /// 是否自动清除汉字之间多余的 OCR 分字空格
    pub clean_chinese_spaces: bool,
    /// 是否开启小字放大 + 对比度/反色多策略自适应增强
    pub enhance_small_text: bool,
    /// 是否自动合并非句末强制换行（专治 PDF 与微信小程序窄窗折行）
    #[serde(default)]
    pub merge_line_breaks: bool,
    /// 云端视觉大模型 OpenAI 兼容接口地址
    #[serde(default = "default_vlm_base_url")]
    pub vlm_base_url: String,
    /// 云端视觉大模型 API Key
    #[serde(default)]
    pub vlm_api_key: String,
    /// 云端视觉大模型名称
    #[serde(default = "default_vlm_model")]
    pub vlm_model: String,
    /// 复制结果提示位置："center" | "bottom-right" | "none"
    pub toast_position: String,
    /// 提示浮窗停留时长（毫秒，范围 1500 ~ 6000）
    pub toast_duration_ms: u32,
    /// 提示浮窗主题："dark-glass" | "light-frost" | "cyber-neon" | "warm-amber" | "custom-image"
    #[serde(default = "default_toast_theme")]
    pub toast_theme: String,
    /// 自定义背景图本地绝对路径（空串表示未上传）
    #[serde(default)]
    pub toast_bg_image: String,
    /// 自定义背景图蒙层浓度（0 ~ 85）
    #[serde(default = "default_toast_bg_overlay")]
    pub toast_bg_overlay: u8,
    /// 自定义背景图文字风格："light"（白字）| "dark"（黑字）
    #[serde(default = "default_toast_text_mode")]
    pub toast_text_mode: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            shortcut: "Alt+C".to_string(),
            ocr_engine: default_ocr_engine(),
            ocr_language: "zh-Hans-CN".to_string(),
            clean_chinese_spaces: true,
            enhance_small_text: true,
            merge_line_breaks: false,
            vlm_base_url: default_vlm_base_url(),
            vlm_api_key: String::new(),
            vlm_model: default_vlm_model(),
            toast_position: "center".to_string(),
            toast_duration_ms: 3200,
            toast_theme: default_toast_theme(),
            toast_bg_image: String::new(),
            toast_bg_overlay: default_toast_bg_overlay(),
            toast_text_mode: default_toast_text_mode(),
        }
    }
}

impl AppConfig {
    /// 规范化字段边界，防止异常值导致运行时错误
    pub fn sanitize(&mut self) {
        if self.shortcut.trim().is_empty() {
            self.shortcut = "Alt+C".to_string();
        }
        if !matches!(self.ocr_engine.as_str(), "paddle" | "windows" | "vlm") {
            self.ocr_engine = "paddle".to_string();
        }
        if !matches!(
            self.ocr_language.as_str(),
            "zh-Hans-CN" | "en-US" | "auto"
        ) {
            self.ocr_language = "zh-Hans-CN".to_string();
        }
        if self.vlm_base_url.trim().is_empty() {
            self.vlm_base_url = default_vlm_base_url();
        }
        if self.vlm_model.trim().is_empty() {
            self.vlm_model = default_vlm_model();
        }
        if !matches!(
            self.toast_position.as_str(),
            "center" | "bottom-right" | "none"
        ) {
            self.toast_position = "center".to_string();
        }
        self.toast_duration_ms = self.toast_duration_ms.clamp(1500, 6000);
        if !matches!(
            self.toast_theme.as_str(),
            "dark-glass" | "light-frost" | "cyber-neon" | "warm-amber" | "custom-image"
        ) {
            self.toast_theme = default_toast_theme();
        }
        self.toast_bg_overlay = self.toast_bg_overlay.min(85);
        if !matches!(self.toast_text_mode.as_str(), "light" | "dark") {
            self.toast_text_mode = default_toast_text_mode();
        }
    }

    /// 从本地目录加载配置，文件不存在或解析失败时安全回退默认配置
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("config.json");
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&content) {
            Ok(mut cfg) => {
                cfg.sanitize();
                cfg
            }
            Err(_) => Self::default(),
        }
    }

    /// 将当前配置序列化保存至本地 data/config.json
    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(data_dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
        let path = data_dir.join("config.json");
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("序列化配置文件失败: {e}"))?;
        fs::write(&path, json).map_err(|e| format!("写入配置文件失败: {e}"))
    }
}
