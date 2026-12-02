use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// 定格截取后的虚拟桌面原始像素数据（BGRA32 自顶向下排列）
#[derive(Clone)]
pub struct CapturedScreen {
    /// 虚拟桌面左上角 X 坐标（多显示器场景可能为负数）
    pub origin_x: i32,
    /// 虚拟桌面左上角 Y 坐标
    pub origin_y: i32,
    /// 物理像素宽度
    pub width: u32,
    /// 物理像素高度
    pub height: u32,
    /// 原始 BGRA 像素字节缓冲区（长度 = width * height * 4）
    pub bgra: Vec<u8>,
}

impl CapturedScreen {
    /// 以零压缩 32-bit BMP 格式极速输出定格画面（54 字节文件头 + 原始 BGRA 内存直写，耗时仅数毫秒）
    pub fn save_preview_bmp(&self, path: &Path) -> Result<(), String> {
        let pixel_bytes = self.bgra.len() as u32;
        let file_size = 54u32.saturating_add(pixel_bytes);

        let mut header = [0u8; 54];
        // BITMAPFILEHEADER (14 字节)
        header[0] = b'B';
        header[1] = b'M';
        header[2..6].copy_from_slice(&file_size.to_le_bytes());
        header[10..14].copy_from_slice(&54u32.to_le_bytes());

        // BITMAPINFOHEADER (40 字节)
        header[14..18].copy_from_slice(&40u32.to_le_bytes());
        header[18..22].copy_from_slice(&(self.width as i32).to_le_bytes());
        // 负高度表示自顶向下扫描行，与内存 BGRA 排列完全一致，零翻转开销
        header[22..26].copy_from_slice(&(-(self.height as i32)).to_le_bytes());
        header[26..28].copy_from_slice(&1u16.to_le_bytes()); // planes = 1
        header[28..30].copy_from_slice(&32u16.to_le_bytes()); // 32-bit BGRA
        header[30..34].copy_from_slice(&0u32.to_le_bytes()); // BI_RGB 无压缩
        header[34..38].copy_from_slice(&pixel_bytes.to_le_bytes());

        let file = File::create(path).map_err(|e| format!("创建定格预览文件失败: {e}"))?;
        let mut writer = BufWriter::new(file);
        writer
            .write_all(&header)
            .and_then(|_| writer.write_all(&self.bgra))
            .and_then(|_| writer.flush())
            .map_err(|e| format!("写入定格屏幕预览图失败: {e}"))
    }

    /// 按物理像素矩形区域裁剪出子图的 BGRA 缓冲区
    pub fn crop_bgra(&self, x: u32, y: u32, width: u32, height: u32) -> Result<(u32, u32, Vec<u8>), String> {
        if self.width == 0 || self.height == 0 {
            return Err("屏幕截图缓冲区为空".to_string());
        }

        let x0 = x.min(self.width.saturating_sub(1));
        let y0 = y.min(self.height.saturating_sub(1));
        let x1 = x.saturating_add(width).min(self.width);
        let y1 = y.saturating_add(height).min(self.height);

        let crop_w = x1.saturating_sub(x0);
        let crop_h = y1.saturating_sub(y0);
        if crop_w < 4 || crop_h < 4 {
            return Err("框选区域过小，请拉大选区范围".to_string());
        }

        let stride = (self.width as usize) * 4;
        let row_bytes = (crop_w as usize) * 4;
        let mut cropped = Vec::with_capacity(row_bytes * (crop_h as usize));

        for row in y0..y1 {
            let start = (row as usize) * stride + (x0 as usize) * 4;
            let end = start + row_bytes;
            cropped.extend_from_slice(&self.bgra[start..end]);
        }

        // 将裁剪后每个像素的 Alpha 置为 255，确保 Windows OCR 识别稳定
        for px in cropped.chunks_exact_mut(4) {
            px[3] = 255;
        }

        Ok((crop_w, crop_h, cropped))
    }
}

/// 截取当前 Windows 虚拟全屏画面（支持单屏及多显示器高 DPI 桌面）
#[cfg(windows)]
pub fn capture_virtual_screen() -> Result<CapturedScreen, String> {
    use core::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
        DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    unsafe {
        let origin_x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let origin_y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);

        if width <= 0 || height <= 0 {
            return Err("获取屏幕分辨率失败".to_string());
        }

        let hdc_screen = GetDC(HWND::default());
        if hdc_screen.is_invalid() {
            return Err("获取屏幕设备上下文失败".to_string());
        }

        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(HWND::default(), hdc_screen);
            return Err("创建内存兼容 DC 失败".to_string());
        }

        let hbitmap = CreateCompatibleBitmap(hdc_screen, width, height);
        if hbitmap.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(HWND::default(), hdc_screen);
            return Err("创建兼容位图失败".to_string());
        }

        let old_obj = SelectObject(hdc_mem, hbitmap);
        // 叠加 CAPTUREBLT，确保微信小程序浮层、半透明分层窗口等也能完整截入
        let bitblt_res = BitBlt(
            hdc_mem,
            0,
            0,
            width,
            height,
            hdc_screen,
            origin_x,
            origin_y,
            SRCCOPY | CAPTUREBLT,
        );

        let mut bgra = vec![0u8; (width as usize) * (height as usize) * 4];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // 负高度表示自顶向下的标准位图排列，避免上下颠倒
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let scan_lines = if bitblt_res.is_ok() {
            GetDIBits(
                hdc_mem,
                hbitmap,
                0,
                height as u32,
                Some(bgra.as_mut_ptr() as *mut c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        // 释放所有 GDI 句柄防止内存泄漏
        SelectObject(hdc_mem, old_obj);
        let _ = DeleteObject(hbitmap);
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(HWND::default(), hdc_screen);

        if scan_lines == 0 {
            return Err("读取屏幕像素数据失败".to_string());
        }

        // 统一将 Alpha 通道置为 255，保证 32-bit BMP 预览与 OCR 识别均不透明
        for px in bgra.chunks_exact_mut(4) {
            px[3] = 255;
        }

        Ok(CapturedScreen {
            origin_x,
            origin_y,
            width: width as u32,
            height: height as u32,
            bgra,
        })
    }
}

#[cfg(not(windows))]
pub fn capture_virtual_screen() -> Result<CapturedScreen, String> {
    Err("当前平台暂不支持原生屏幕定格截取".to_string())
}
