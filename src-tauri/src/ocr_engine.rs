use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use base64::Engine as _;
use image::imageops::FilterType;
use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba, RgbaImage};
use paddle_ocr_rs::ocr_lite::OcrLite;
use serde_json::{json, Value};

/// PP-OCRv4 离线模型文件名常量
const DET_MODEL_NAME: &str = "ch_PP-OCRv4_det_infer.onnx";
const CLS_MODEL_NAME: &str = "ch_ppocr_mobile_v2.0_cls_infer.onnx";
const REC_MODEL_NAME: &str = "ch_PP-OCRv4_rec_infer.onnx";

/// 全局缓存的本地 PaddleOCR 引擎实例（懒加载，常驻内存避免重复加载模型）
static PADDLE_ENGINE: OnceLock<Mutex<Option<OcrLite>>> = OnceLock::new();

/// 识别结果类型：二维码或普通文字
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecognizeKind {
    QrCode,
    Text,
}

/// 统一识别输出结构
#[derive(Debug, Clone)]
pub struct RecognizeOutcome {
    pub kind: RecognizeKind,
    pub text: String,
}

/// 三引擎统一 OCR 配置参数
#[derive(Debug, Clone)]
pub struct OcrOptions {
    /// 引擎类型："paddle" | "windows" | "vlm"
    pub engine: String,
    /// Windows 原生 OCR 优先语言："zh-Hans-CN" | "en-US" | "auto"
    pub language: String,
    /// 是否自动清除汉字间的 OCR 多余空格
    pub clean_chinese_spaces: bool,
    /// 是否开启小图自动放大与对比度/反色多策略增强
    pub enhance_small_text: bool,
    /// 云端视觉大模型接口地址
    pub vlm_base_url: String,
    /// 云端视觉大模型 API Key
    pub vlm_api_key: String,
    /// 云端视觉大模型名称
    pub vlm_model: String,
    /// 本地离线 PaddleOCR 模型目录
    pub models_dir: PathBuf,
}

/// 检查本地 PP-OCRv4 三个 ONNX 模型文件是否均已就绪
pub fn check_paddle_models_ready(models_dir: &Path) -> bool {
    let det = models_dir.join(DET_MODEL_NAME);
    let cls = models_dir.join(CLS_MODEL_NAME);
    let rec = models_dir.join(REC_MODEL_NAME);
    det.exists() && cls.exists() && rec.exists()
}

/// 判断字符是否为 CJK 汉字或全角中文标点符号
fn is_cjk_or_cn_punct(ch: char) -> bool {
    matches!(
        ch,
        '\u{4E00}'..='\u{9FFF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{3000}'..='\u{303F}'
            | '\u{FF00}'..='\u{FFEF}'
    )
}

/// 智能合并段落强制换行（专治 PDF 分栏与微信小程序窄窗口折行）：
/// 保留明确句末标点与列表项的分段，其余折行按中英文规则平滑拼接
pub fn merge_paragraph_lines(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();

    if lines.len() <= 1 {
        return lines.join("");
    }

    let mut merged = String::with_capacity(text.len());
    for (idx, line) in lines.iter().enumerate() {
        if idx == 0 {
            merged.push_str(line);
            continue;
        }

        let prev_last = merged.chars().last();
        let next_first = line.chars().next();

        // 上一行以明确句末标点结尾，或下一行像列表项开头，保留自然段换行
        let is_sentence_end = matches!(
            prev_last,
            Some('。' | '！' | '？' | '；' | '：' | '.' | '!' | '?' | ';' | ':')
        );
        let is_list_start = line.starts_with("- ")
            || line.starts_with("* ")
            || line.starts_with("•")
            || line.starts_with("· ");

        if is_sentence_end || is_list_start {
            merged.push_str("\r\n");
            merged.push_str(line);
        } else {
            // 若衔接处两端均为 ASCII 字母/数字，补一个空格防止英文单词粘连
            let need_space = matches!(
                (prev_last, next_first),
                (Some(p), Some(n)) if p.is_ascii_alphanumeric() && n.is_ascii_alphanumeric()
            );
            if need_space {
                merged.push(' ');
            }
            merged.push_str(line);
        }
    }

    merged
}

/// 智能清洗 Windows OCR 输出文本：
/// 消除汉字之间以及汉字与中文标点之间被 OCR 多余插入的空格，保留英文单词间正常空格
pub fn clean_ocr_text(raw: &str) -> String {
    raw.lines()
        .map(|line| {
            let chars: Vec<char> = line.trim().chars().collect();
            let mut result = String::with_capacity(line.len());

            for i in 0..chars.len() {
                let c = chars[i];
                if c == ' ' {
                    let prev = if i > 0 { Some(chars[i - 1]) } else { None };
                    let next = if i + 1 < chars.len() {
                        Some(chars[i + 1])
                    } else {
                        None
                    };

                    if let (Some(p), Some(n)) = (prev, next) {
                        if is_cjk_or_cn_punct(p) && is_cjk_or_cn_punct(n) {
                            continue;
                        }
                    }
                }
                result.push(c);
            }
            result
        })
        .filter(|l| !l.is_empty())
        .collect::<Vec<String>>()
        .join("\r\n")
}

/// 将原始 BGRA 字节流转换为 RgbaImage
fn bgra_to_rgba_image(width: u32, height: u32, bgra: &[u8]) -> Result<RgbaImage, String> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for px in bgra.chunks_exact(4) {
        rgba.push(px[2]);
        rgba.push(px[1]);
        rgba.push(px[0]);
        rgba.push(255);
    }
    ImageBuffer::from_raw(width, height, rgba)
        .ok_or_else(|| "转换选区像素为 RGBA 图像失败".to_string())
}

/// 将 RgbaImage 转回 BGRA 字节流供 Windows.Media.Ocr 消费
fn rgba_image_to_bgra(img: &RgbaImage) -> Vec<u8> {
    let raw = img.as_raw();
    let mut bgra = Vec::with_capacity(raw.len());
    for px in raw.chunks_exact(4) {
        bgra.push(px[2]);
        bgra.push(px[1]);
        bgra.push(px[0]);
        bgra.push(255);
    }
    bgra
}

/// 采样图像四边像素的平均色，用作外扩留白背景色
fn sample_border_color(img: &RgbaImage) -> Rgba<u8> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Rgba([255, 255, 255, 255]);
    }

    let mut sum_r: u64 = 0;
    let mut sum_g: u64 = 0;
    let mut sum_b: u64 = 0;
    let mut count: u64 = 0;

    for x in 0..w {
        for &y in &[0, h - 1] {
            let p = img.get_pixel(x, y);
            sum_r += p[0] as u64;
            sum_g += p[1] as u64;
            sum_b += p[2] as u64;
            count += 1;
        }
    }
    for y in 0..h {
        for &x in &[0, w - 1] {
            let p = img.get_pixel(x, y);
            sum_r += p[0] as u64;
            sum_g += p[1] as u64;
            sum_b += p[2] as u64;
            count += 1;
        }
    }

    if count == 0 {
        return Rgba([255, 255, 255, 255]);
    }
    Rgba([
        (sum_r / count) as u8,
        (sum_g / count) as u8,
        (sum_b / count) as u8,
        255,
    ])
}

/// 为图像四周扩展同色留白，防止贴边文字被检测器裁丢
fn add_border_padding(img: &RgbaImage, pad: u32) -> RgbaImage {
    let bg = sample_border_color(img);
    let (w, h) = img.dimensions();
    let mut padded = ImageBuffer::from_pixel(w + pad * 2, h + pad * 2, bg);
    image::imageops::overlay(&mut padded, img, pad as i64, pad as i64);
    padded
}

/// 小图智能上采样放大 + 同色留白（专治 Windows 原生 OCR 小字号）
fn upscale_and_pad(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let scale: u32 = if h < 60 || w < 180 {
        3
    } else if h < 160 || w < 420 {
        2
    } else {
        1
    };

    let resized = if scale > 1 {
        image::imageops::resize(img, w * scale, h * scale, FilterType::CatmullRom)
    } else {
        img.clone()
    };

    add_border_padding(&resized, 28)
}

/// 灰度自适应对比度拉伸（支持反色模式）
fn enhance_grayscale_contrast(img: &RgbaImage, invert: bool) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut lumas = Vec::with_capacity((w * h) as usize);
    let mut min_luma: u8 = 255;
    let mut max_luma: u8 = 0;

    for p in img.pixels() {
        let luma = ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8;
        if luma < min_luma {
            min_luma = luma;
        }
        if luma > max_luma {
            max_luma = luma;
        }
        lumas.push(luma);
    }

    let range = (max_luma.saturating_sub(min_luma)).max(1) as f32;
    let mut out = ImageBuffer::new(w, h);
    for (idx, p) in out.pixels_mut().enumerate() {
        let norm =
            ((lumas[idx].saturating_sub(min_luma)) as f32 / range * 255.0).clamp(0.0, 255.0) as u8;
        let val = if invert { 255 - norm } else { norm };
        *p = Rgba([val, val, val, 255]);
    }
    out
}

/// 引擎 1：本地离线 PaddleOCR (PP-OCRv4 ONNX) 高精度识别
fn recognize_with_paddle(raw_img: &RgbaImage, models_dir: &Path) -> Result<String, String> {
    if !check_paddle_models_ready(models_dir) {
        return Err(format!(
            "未找到本地 PP-OCRv4 模型文件（目录: {}）",
            models_dir.display()
        ));
    }

    let lock = PADDLE_ENGINE.get_or_init(|| Mutex::new(None));
    let mut guard = lock
        .lock()
        .map_err(|_| "获取 PaddleOCR 引擎互斥锁失败".to_string())?;

    if guard.is_none() {
        // 动态加载随安装包分发的微软官方 onnxruntime.dll
        let dll_path = models_dir.join("onnxruntime.dll");
        if dll_path.exists() {
            let _ = ort::init_from(dll_path.to_string_lossy().as_ref()).commit();
        }

        let mut engine = OcrLite::new();
        let det = models_dir.join(DET_MODEL_NAME);
        let cls = models_dir.join(CLS_MODEL_NAME);
        let rec = models_dir.join(REC_MODEL_NAME);

        engine
            .init_models(
                det.to_string_lossy().as_ref(),
                cls.to_string_lossy().as_ref(),
                rec.to_string_lossy().as_ref(),
                4,
            )
            .map_err(|e| format!("初始化本地 PaddleOCR 模型失败: {e}"))?;
        *guard = Some(engine);
    }

    let engine = guard
        .as_mut()
        .ok_or_else(|| "PaddleOCR 引擎尚未就绪".to_string())?;

    // 四周加适当同色留白，防止紧贴文字边缘漏检
    let padded = add_border_padding(raw_img, 24);
    let rgb = DynamicImage::ImageRgba8(padded).to_rgb8();

    let result = engine
        .detect(&rgb, 50, 1024, 0.5, 0.3, 1.6, true, false)
        .map_err(|e| format!("PaddleOCR 推理执行失败: {e}"))?;

    let lines: Vec<String> = result
        .text_blocks
        .into_iter()
        .map(|b| b.text.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    Ok(lines.join("\r\n"))
}

/// 引擎 2：云端视觉大模型（兼容 OpenAI 多模态接口，如通义千问 Qwen-VL / Ollama）
fn recognize_with_vlm(raw_img: &RgbaImage, options: &OcrOptions) -> Result<String, String> {
    let api_key = options.vlm_api_key.trim();
    let base_url = options.vlm_base_url.trim().trim_end_matches('/');
    let model = options.vlm_model.trim();

    if api_key.is_empty() && !base_url.contains("localhost") && !base_url.contains("127.0.0.1") {
        return Err("请先在偏好设置中填写云端视觉模型的 API Key".to_string());
    }

    // 编码裁剪选区为内存 PNG 并转 Base64
    let mut png_bytes = Vec::new();
    DynamicImage::ImageRgba8(raw_img.clone())
        .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .map_err(|e| format!("编码选区图片为 PNG 失败: {e}"))?;

    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    let data_url = format!("data:image/png;base64,{b64}");

    let endpoint = format!("{base_url}/chat/completions");
    let body = json!({
        "model": model,
        "temperature": 0,
        "messages": [
            {
                "role": "system",
                "content": "你是一个高精度 OCR 文字提取引擎。请原样提取图片中的所有文字内容，严格保持原有的标点、数字和换行，禁止输出任何解释说明或 Markdown 代码块标记。若图片中没有任何文字，仅返回空字符串。"
            },
            {
                "role": "user",
                "content": [
                    {
                        "type": "image_url",
                        "image_url": { "url": data_url }
                    },
                    {
                        "type": "text",
                        "text": "请准确提取图中的所有文字。"
                    }
                ]
            }
        ]
    });

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let mut req = client.post(&endpoint).json(&body);
    if !api_key.is_empty() {
        req = req.bearer_auth(api_key);
    }

    let resp = req
        .send()
        .map_err(|e| format!("请求云端视觉模型失败（请检查网络与接口地址）: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err_body = resp.text().unwrap_or_default();
        return Err(format!("云端模型返回错误 ({status}): {err_body}"));
    }

    let json_val: Value = resp
        .json()
        .map_err(|e| format!("解析云端模型返回 JSON 失败: {e}"))?;

    let content = json_val["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
        .trim();

    // 剥离模型偶发包裹的 ``` 代码围栏
    let stripped = content
        .trim_start_matches("```text")
        .trim_start_matches("```plaintext")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim()
        .replace('\n', "\r\n");

    Ok(stripped)
}

/// 单次调用 Windows.Media.Ocr 识别指定语言
#[cfg(windows)]
fn run_windows_ocr_once(
    width: u32,
    height: u32,
    bgra: &[u8],
    lang_tag: Option<&str>,
    clean_spaces: bool,
) -> Result<String, String> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    let writer = DataWriter::new().map_err(|e| format!("初始化图像缓冲写入器失败: {e}"))?;
    writer
        .WriteBytes(bgra)
        .map_err(|e| format!("写入选区图像像素失败: {e}"))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|e| format!("分离图像缓冲区失败: {e}"))?;

    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )
    .map_err(|e| format!("构造 OCR 位图对象失败: {e}"))?;

    let ocr_bitmap = SoftwareBitmap::ConvertWithAlpha(
        &bitmap,
        BitmapPixelFormat::Bgra8,
        BitmapAlphaMode::Premultiplied,
    )
    .unwrap_or(bitmap);

    let engine = match lang_tag {
        Some(tag) => Language::CreateLanguage(&HSTRING::from(tag))
            .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
            .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages()),
        None => OcrEngine::TryCreateFromUserProfileLanguages(),
    }
    .map_err(|e| format!("初始化 Windows 原生 OCR 引擎失败: {e}"))?;

    let ocr_result = engine
        .RecognizeAsync(&ocr_bitmap)
        .map_err(|e| format!("启动 OCR 识别任务失败: {e}"))?
        .get()
        .map_err(|e| format!("等待 OCR 识别结果失败: {e}"))?;

    let lines = ocr_result
        .Lines()
        .map_err(|e| format!("读取 OCR 文本行失败: {e}"))?;

    let mut raw_lines = Vec::new();
    for line in lines {
        if let Ok(text) = line.Text() {
            raw_lines.push(text.to_string());
        }
    }

    let joined = raw_lines.join("\n");
    if clean_spaces {
        Ok(clean_ocr_text(&joined))
    } else {
        Ok(joined
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<&str>>()
            .join("\r\n"))
    }
}

/// 引擎 3：Windows 原生离线多策略 OCR
#[cfg(windows)]
fn recognize_with_windows(
    width: u32,
    height: u32,
    bgra: &[u8],
    raw_img: &RgbaImage,
    options: &OcrOptions,
) -> Result<String, String> {
    let primary_lang = match options.language.as_str() {
        "zh-Hans-CN" => Some("zh-Hans-CN"),
        "en-US" => Some("en-US"),
        _ => None,
    };
    let fallback_lang = match primary_lang {
        Some("zh-Hans-CN") => Some("en-US"),
        Some("en-US") => Some("zh-Hans-CN"),
        _ => Some("en-US"),
    };

    if !options.enhance_small_text {
        return run_windows_ocr_once(
            width,
            height,
            bgra,
            primary_lang,
            options.clean_chinese_spaces,
        );
    }

    let enhanced_base = upscale_and_pad(raw_img);
    let (ew, eh) = enhanced_base.dimensions();

    let base_bgra = rgba_image_to_bgra(&enhanced_base);
    if let Ok(text) =
        run_windows_ocr_once(ew, eh, &base_bgra, primary_lang, options.clean_chinese_spaces)
    {
        if !text.trim().is_empty() {
            return Ok(text);
        }
    }

    let contrast_img = enhance_grayscale_contrast(&enhanced_base, false);
    let contrast_bgra = rgba_image_to_bgra(&contrast_img);
    if let Ok(text) = run_windows_ocr_once(
        ew,
        eh,
        &contrast_bgra,
        primary_lang,
        options.clean_chinese_spaces,
    ) {
        if !text.trim().is_empty() {
            return Ok(text);
        }
    }

    let invert_img = enhance_grayscale_contrast(&enhanced_base, true);
    let invert_bgra = rgba_image_to_bgra(&invert_img);
    if let Ok(text) = run_windows_ocr_once(
        ew,
        eh,
        &invert_bgra,
        primary_lang,
        options.clean_chinese_spaces,
    ) {
        if !text.trim().is_empty() {
            return Ok(text);
        }
    }

    for candidate in [&base_bgra, &contrast_bgra, &invert_bgra] {
        if let Ok(text) = run_windows_ocr_once(
            ew,
            eh,
            candidate,
            fallback_lang,
            options.clean_chinese_spaces,
        ) {
            if !text.trim().is_empty() {
                return Ok(text);
            }
        }
    }

    Ok(String::new())
}

/// 尝试从灰度图像中解码二维码（支持多码并行提取）
fn decode_qr_from_gray(gray: &image::GrayImage) -> Option<String> {
    let mut prepared = rqrr::PreparedImage::prepare(gray.clone());
    let grids = prepared.detect_grids();
    let mut results = Vec::new();

    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            let trimmed = content.trim();
            if !trimmed.is_empty() {
                results.push(trimmed.to_string());
            }
        }
    }

    if results.is_empty() {
        None
    } else {
        Some(results.join("\r\n"))
    }
}

/// 离线二维码检测入口：自动补齐四周静区留白（Quiet Zone），并兼容深色反色二维码
pub fn try_decode_qr(raw_img: &RgbaImage) -> Option<String> {
    // 补齐 24px 同色静区，防止用户框选太紧切掉二维码白边导致无法定位
    let padded = add_border_padding(raw_img, 24);
    let gray = DynamicImage::ImageRgba8(padded).to_luma8();

    if let Some(decoded) = decode_qr_from_gray(&gray) {
        return Some(decoded);
    }

    // 针对深色背景上的反色白色二维码，反色后再尝试一次
    let mut inverted = gray;
    image::imageops::colorops::invert(&mut inverted);
    decode_qr_from_gray(&inverted)
}

/// 三引擎统一调度入口（优先极速检测二维码，未命中再走 OCR 文字识别）
pub fn recognize_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
    options: &OcrOptions,
) -> Result<RecognizeOutcome, String> {
    let raw_img = bgra_to_rgba_image(width, height, bgra)?;

    // 1. 优先极速离线检测二维码（耗时约 1~5ms，命中即直接返回）
    if let Some(qr_text) = try_decode_qr(&raw_img) {
        return Ok(RecognizeOutcome {
            kind: RecognizeKind::QrCode,
            text: qr_text,
        });
    }

    // 2. 非二维码区域，按用户配置路由至三引擎 OCR 文字提取
    let text = match options.engine.as_str() {
        "vlm" => recognize_with_vlm(&raw_img, options)?,
        "windows" => {
            #[cfg(windows)]
            {
                recognize_with_windows(width, height, bgra, &raw_img, options)?
            }
            #[cfg(not(windows))]
            {
                return Err("当前平台不支持 Windows 原生 OCR".to_string());
            }
        }
        // 默认优先使用本地离线高精度 PaddleOCR，若模型缺失则平滑回退 Windows 原生 OCR
        _ => match recognize_with_paddle(&raw_img, &options.models_dir) {
            Ok(text) => text,
            Err(paddle_err) => {
                eprintln!("PaddleOCR 调用失败，自动回退至 Windows 原生 OCR: {paddle_err}");
                #[cfg(windows)]
                {
                    recognize_with_windows(width, height, bgra, &raw_img, options)?
                }
                #[cfg(not(windows))]
                {
                    return Err(paddle_err);
                }
            }
        },
    };

    Ok(RecognizeOutcome {
        kind: RecognizeKind::Text,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_ocr_text_chinese_and_mixed() {
        let raw = "你 好 ， 欢 迎 使 用 FlashV 秒 贴 ！\nHello World 测 试 123 文 本";
        let cleaned = clean_ocr_text(raw);
        assert_eq!(cleaned, "你好，欢迎使用 FlashV 秒贴！\r\nHello World 测试 123 文本");
    }

    #[test]
    fn test_upscale_and_pad_dimensions() {
        let small = ImageBuffer::from_pixel(100, 30, Rgba([245, 245, 245, 255]));
        let processed = upscale_and_pad(&small);
        assert_eq!(processed.dimensions(), (356, 146));
    }

    #[test]
    fn test_contrast_and_invert() {
        let mut img = ImageBuffer::from_pixel(4, 2, Rgba([200, 200, 200, 255]));
        img.put_pixel(0, 0, Rgba([120, 120, 120, 255]));
        let stretched = enhance_grayscale_contrast(&img, false);
        assert_eq!(stretched.get_pixel(0, 0)[0], 0);
        assert_eq!(stretched.get_pixel(1, 0)[0], 255);

        let inverted = enhance_grayscale_contrast(&img, true);
        assert_eq!(inverted.get_pixel(0, 0)[0], 255);
        assert_eq!(inverted.get_pixel(1, 0)[0], 0);
    }

    #[test]
    fn test_merge_paragraph_lines() {
        let raw = "微信小程序窗口\n很窄导致一句话\n被强行折行。\nHello\nWorld\n- 列表第一项";
        let merged = merge_paragraph_lines(raw);
        assert_eq!(
            merged,
            "微信小程序窗口很窄导致一句话被强行折行。\r\nHello World\r\n- 列表第一项"
        );
    }
}
