mod config;
mod ocr_engine;
mod screen_capture;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use clipboard_rs::{Clipboard, ClipboardContext};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::config::AppConfig;
use crate::ocr_engine::{check_paddle_models_ready, recognize_bgra, OcrOptions};
use crate::screen_capture::{capture_virtual_screen, CapturedScreen};

/// 后端全局共享状态：配置、当前定格屏幕像素、便携数据目录与离线模型目录
pub struct CaptureState {
    pub screen: Mutex<Option<CapturedScreen>>,
    pub config: Mutex<AppConfig>,
    pub data_dir: PathBuf,
    pub models_dir: PathBuf,
}

/// 通知全屏选区窗口渲染定格画面的事件载荷
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureReadyPayload {
    pub image_path: String,
    pub width: u32,
    pub height: u32,
    pub timestamp: u128,
}

/// 通知轻提示窗口展示识别结果的事件载荷
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastPayload {
    pub success: bool,
    pub title: String,
    pub preview: String,
    pub duration_ms: u32,
}

/// 获取本地便携数据存储目录（优先位于程序所在盘符 data 目录，不占 C 盘）
fn resolve_portable_data_dir(app: &AppHandle) -> PathBuf {
    let dir = if cfg!(debug_assertions) {
        env::current_dir()
            .ok()
            .map(|cwd| {
                if cwd.ends_with("src-tauri") {
                    cwd.parent().map(|p| p.to_path_buf()).unwrap_or(cwd)
                } else {
                    cwd
                }
            })
            .unwrap_or_else(|| PathBuf::from("."))
            .join("data")
    } else {
        // 生产安装模式下优先尝试程序同级 data 目录，若安装于只读目录则安全回退至应用数据目录
        let portable = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("data")));
        if let Some(p_dir) = portable {
            if fs::create_dir_all(&p_dir).is_ok() {
                return p_dir;
            }
        }
        app.path()
            .app_local_data_dir()
            .unwrap_or_else(|_| PathBuf::from("./data"))
    };

    let _ = fs::create_dir_all(&dir);
    dir
}

/// 解析本地离线 PaddleOCR 模型存放目录（按打包资源目录 → 开发源码目录 → 便携目录依次查找）
fn resolve_models_dir(app: &AppHandle, data_dir: &PathBuf) -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(res_dir) = app.path().resource_dir() {
        candidates.push(res_dir.join("models"));
    }
    if let Ok(exe_path) = env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            candidates.push(exe_dir.join("models"));
        }
    }
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join("models"));
        candidates.push(cwd.join("src-tauri").join("models"));
    }
    candidates.push(data_dir.join("models"));

    for dir in &candidates {
        if check_paddle_models_ready(dir) {
            return dir.clone();
        }
    }
    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| data_dir.join("models"))
}

/// 根据用户偏好配置定位并弹出轻提示浮窗
fn show_toast(app: &AppHandle, success: bool, title: &str, preview: &str) {
    let (position, duration_ms) = app
        .try_state::<CaptureState>()
        .and_then(|s| {
            s.config
                .lock()
                .ok()
                .map(|c| (c.toast_position.clone(), c.toast_duration_ms))
        })
        .unwrap_or_else(|| ("center".to_string(), 3200));

    // 用户选择静默模式且操作成功时不弹窗打扰
    if position == "none" && success {
        return;
    }

    let Some(toast_win) = app.get_webview_window("toast") else {
        return;
    };

    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        let screen_w = GetSystemMetrics(SM_CXSCREEN).max(800);
        let screen_h = GetSystemMetrics(SM_CYSCREEN).max(600);
        let win_size = toast_win
            .outer_size()
            .map(|s| (s.width as i32, s.height as i32))
            .unwrap_or((420, 128));

        let (x, y) = if position == "bottom-right" {
            (
                (screen_w - win_size.0 - 24).max(16),
                (screen_h - win_size.1 - 64).max(16),
            )
        } else {
            (
                ((screen_w - win_size.0) / 2).max(16),
                ((screen_h - win_size.1) / 2).max(16),
            )
        };
        let _ = toast_win.set_position(PhysicalPosition::new(x, y));
    }

    let _ = toast_win.show();
    let _ = toast_win.emit(
        "toast-show",
        ToastPayload {
            success,
            title: title.to_string(),
            preview: preview.to_string(),
            duration_ms,
        },
    );
}

/// 显示并聚焦独立偏好设置窗口
fn open_settings_window(app: &AppHandle) {
    if let Some(settings_win) = app.get_webview_window("settings") {
        let _ = settings_win.show();
        let _ = settings_win.unminimize();
        let _ = settings_win.set_focus();
    }
}

/// 触发一次屏幕定格与全屏框选取词会话
fn trigger_screen_capture(app: &AppHandle) {
    let Some(overlay_win) = app.get_webview_window("overlay") else {
        return;
    };

    if overlay_win.is_visible().unwrap_or(false) {
        let _ = overlay_win.hide();
        if let Some(state) = app.try_state::<CaptureState>() {
            if let Ok(mut guard) = state.screen.lock() {
                *guard = None;
            }
        }
        return;
    }

    // 隐藏可能残留的提示窗与设置窗，避免遮挡目标内容
    if let Some(toast_win) = app.get_webview_window("toast") {
        let _ = toast_win.hide();
    }

    let state = app.state::<CaptureState>();
    let captured = match capture_virtual_screen() {
        Ok(c) => c,
        Err(err) => {
            show_toast(app, false, "截屏失败", &err);
            return;
        }
    };

    let preview_path = state.data_dir.join("freeze.bmp");
    if let Err(err) = captured.save_preview_bmp(&preview_path) {
        show_toast(app, false, "生成定格预览失败", &err);
        return;
    }

    let origin_x = captured.origin_x;
    let origin_y = captured.origin_y;
    let width = captured.width;
    let height = captured.height;

    if let Ok(mut guard) = state.screen.lock() {
        *guard = Some(captured);
    }

    let _ = overlay_win.set_position(PhysicalPosition::new(origin_x, origin_y));
    let _ = overlay_win.set_size(PhysicalSize::new(width, height));
    let _ = overlay_win.show();
    let _ = overlay_win.set_focus();

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);

    let _ = overlay_win.emit(
        "capture-ready",
        CaptureReadyPayload {
            image_path: preview_path.to_string_lossy().to_string(),
            width,
            height,
            timestamp: ts,
        },
    );
}

/// 框选结束后调用：裁剪物理区域 → 按用户配置执行离线 OCR → 自动写入系统剪贴板
#[tauri::command]
fn recognize_and_copy(
    app: AppHandle,
    state: State<'_, CaptureState>,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<String, String> {
    if let Some(overlay_win) = app.get_webview_window("overlay") {
        let _ = overlay_win.hide();
    }

    let captured = {
        let mut guard = state
            .screen
            .lock()
            .map_err(|_| "获取截屏状态锁失败".to_string())?;
        guard
            .take()
            .ok_or_else(|| "当前没有待识别的定格屏幕画面".to_string())?
    };

    let ocr_opts = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| "读取配置锁失败".to_string())?;
        OcrOptions {
            engine: cfg.ocr_engine.clone(),
            language: cfg.ocr_language.clone(),
            clean_chinese_spaces: cfg.clean_chinese_spaces,
            enhance_small_text: cfg.enhance_small_text,
            vlm_base_url: cfg.vlm_base_url.clone(),
            vlm_api_key: cfg.vlm_api_key.clone(),
            vlm_model: cfg.vlm_model.clone(),
            models_dir: state.models_dir.clone(),
        }
    };

    let (crop_w, crop_h, crop_bgra) = match captured.crop_bgra(x, y, width, height) {
        Ok(res) => res,
        Err(err) => {
            show_toast(&app, false, "选区无效", &err);
            return Err(err);
        }
    };

    let text = match recognize_bgra(crop_w, crop_h, &crop_bgra, &ocr_opts) {
        Ok(t) => t,
        Err(err) => {
            show_toast(&app, false, "识别失败", &err);
            return Err(err);
        }
    };

    if text.trim().is_empty() {
        show_toast(&app, false, "未识别到文字", "所选区域内没有清晰可识别的文本");
        return Ok(String::new());
    }

    let ctx = ClipboardContext::new().map_err(|e| format!("打开系统剪贴板失败: {e}"))?;
    ctx.set_text(text.clone())
        .map_err(|e| format!("写入系统剪贴板失败: {e}"))?;

    let preview: String = text.replace(['\r', '\n'], " ").chars().take(100).collect();
    show_toast(&app, true, "已复制到剪贴板", &preview);

    Ok(text)
}

/// 取消本次框选并释放临时内存
#[tauri::command]
fn cancel_capture(app: AppHandle, state: State<'_, CaptureState>) {
    if let Some(overlay_win) = app.get_webview_window("overlay") {
        let _ = overlay_win.hide();
    }
    if let Ok(mut guard) = state.screen.lock() {
        *guard = None;
    }
}

/// 隐藏提示浮窗
#[tauri::command]
fn hide_toast(app: AppHandle) {
    if let Some(toast_win) = app.get_webview_window("toast") {
        let _ = toast_win.hide();
    }
}

/// 读取当前持久化偏好设置
#[tauri::command]
fn get_settings(state: State<'_, CaptureState>) -> Result<AppConfig, String> {
    state
        .config
        .lock()
        .map(|c| c.clone())
        .map_err(|_| "读取配置失败".to_string())
}

/// 保存偏好设置并热更新全局快捷键（新热键注册失败时自动回滚旧热键）
#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, CaptureState>,
    mut new_config: AppConfig,
) -> Result<AppConfig, String> {
    new_config.sanitize();

    // 校验新快捷键格式是否合法
    let new_shortcut: Shortcut = new_config
        .shortcut
        .parse()
        .map_err(|e| format!("快捷键格式无效 ({}): {e}", new_config.shortcut))?;

    let old_shortcut_str = {
        let guard = state
            .config
            .lock()
            .map_err(|_| "获取配置锁失败".to_string())?;
        guard.shortcut.clone()
    };

    // 若快捷键发生变化，动态解绑旧热键并绑定新热键
    if old_shortcut_str != new_config.shortcut {
        let gs = app.global_shortcut();
        let _ = gs.unregister_all();
        if let Err(err) = gs.register(new_shortcut) {
            // 注册失败（通常因与其他软件冲突），自动回滚恢复原快捷键
            if let Ok(old_sc) = old_shortcut_str.parse::<Shortcut>() {
                let _ = gs.register(old_sc);
            }
            return Err(format!(
                "注册快捷键 {} 失败（可能已被其他程序占用）: {err}",
                new_config.shortcut
            ));
        }
    }

    new_config.save(&state.data_dir)?;
    if let Ok(mut guard) = state.config.lock() {
        *guard = new_config.clone();
    }

    Ok(new_config)
}

/// 查询当前是否开启开机自启动
#[tauri::command]
fn get_autostart_enabled(app: AppHandle) -> Result<bool, String> {
    app.autolaunch()
        .is_enabled()
        .map_err(|e| format!("查询开机自启状态失败: {e}"))
}

/// 设置或取消 Windows 开机自启动
#[tauri::command]
fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let autolaunch = app.autolaunch();
    if enabled {
        autolaunch
            .enable()
            .map_err(|e| format!("开启开机自启失败: {e}"))?;
    } else {
        autolaunch
            .disable()
            .map_err(|e| format!("关闭开机自启失败: {e}"))?;
    }
    autolaunch
        .is_enabled()
        .map_err(|e| format!("校验开机自启状态失败: {e}"))
}

/// 从设置窗口触发一次立即框选测试（先隐藏设置窗避免遮挡）
#[tauri::command]
fn trigger_capture_now(app: AppHandle) {
    if let Some(settings_win) = app.get_webview_window("settings") {
        let _ = settings_win.hide();
    }
    std::thread::sleep(std::time::Duration::from_millis(120));
    trigger_screen_capture(&app);
}

/// 查询本地离线 PP-OCRv4 模型是否已就绪
#[tauri::command]
fn get_paddle_models_status(state: State<'_, CaptureState>) -> bool {
    check_paddle_models_ready(&state.models_dir)
}

/// 在系统文件资源管理器中打开本地数据与配置目录
#[tauri::command]
fn open_data_dir(state: State<'_, CaptureState>) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("explorer")
            .arg(&state.data_dir)
            .spawn()
            .map_err(|e| format!("打开本地目录失败: {e}"))?;
    }
    Ok(())
}

/// 构建系统托盘菜单（左键点击立即取词，右键打开偏好设置或退出）
fn setup_system_tray(app: &AppHandle, shortcut_label: &str) -> Result<(), Box<dyn std::error::Error>> {
    let capture_title = format!("框选复制文字 ({shortcut_label})");
    let capture_item = MenuItem::with_id(app, "capture", capture_title, true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "偏好设置...", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 FlashV", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&capture_item, &settings_item, &quit_item])?;

    let mut tray_builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip(format!("FlashV 秒取 - 按 {shortcut_label} 框选复制屏幕任意文字"))
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "capture" => trigger_screen_capture(app),
            "settings" => open_settings_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                trigger_screen_capture(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray_builder = tray_builder.icon(icon.clone());
    }

    tray_builder.build(app)?;
    Ok(())
}

/// 启动 FlashV 屏幕随时取词复制工具
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        // 单实例锁：重复启动时打开偏好设置窗口方便查看运行状态
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_settings_window(app);
        }))
        // 全局快捷键插件：动态触发取词会话
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        trigger_screen_capture(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let app_handle = app.handle().clone();
            let data_dir = resolve_portable_data_dir(&app_handle);
            let models_dir = resolve_models_dir(&app_handle, &data_dir);
            let cfg = AppConfig::load(&data_dir);
            let shortcut_str = cfg.shortcut.clone();

            app.manage(CaptureState {
                screen: Mutex::new(None),
                config: Mutex::new(cfg),
                data_dir,
                models_dir,
            });

            // 所有窗口点击关闭按钮均隐藏至托盘，避免意外退出后台服务
            for label in ["overlay", "toast", "settings"] {
                if let Some(win) = app.get_webview_window(label) {
                    let win_clone = win.clone();
                    win.on_window_event(move |event| {
                        if let WindowEvent::CloseRequested { api, .. } = event {
                            api.prevent_close();
                            let _ = win_clone.hide();
                        }
                    });
                }
            }

            // 注册持久化配置中的全局取词快捷键
            if let Ok(shortcut) = shortcut_str.parse::<Shortcut>() {
                if let Err(err) = app.global_shortcut().register(shortcut) {
                    eprintln!("注册全局热键 {shortcut_str} 失败: {err}");
                }
            }

            setup_system_tray(&app_handle, &shortcut_str)?;

            show_toast(
                &app_handle,
                true,
                "FlashV 已在后台就绪",
                &format!("随时按 {shortcut_str} 框选复制文字 · 右键托盘图标可打开偏好设置"),
            );

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            recognize_and_copy,
            cancel_capture,
            hide_toast,
            get_settings,
            save_settings,
            get_autostart_enabled,
            set_autostart_enabled,
            trigger_capture_now,
            get_paddle_models_status,
            open_data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("运行 FlashV 程序失败");
}
