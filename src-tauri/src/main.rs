// 在 Release 构建下隐藏 Windows 控制台黑框窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    flashv_lib::run();
}
