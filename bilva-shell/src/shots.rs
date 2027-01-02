//! Screenshots, icons and the small image helpers (crop, downscale, JPEG, mean).

use super::*;

/// Capture a window into a 512x288 RGBA thumbnail with `PrintWindow(hwnd,
/// hdc, PW_RENDERFULLCONTENT)` into a 32-bpp top-down DIB (BubuOS's
/// `FUN_14012a0c0` recipe), scaled to the tile.
pub(crate) fn capture_window_thumbnail(hwnd: Hwnd) -> Option<Vec<u8>> {
    unsafe {
        let mut r = Rect::default();
        if GetWindowRect(hwnd, &mut r) == 0 {
            return None;
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w < 64 || h < 64 || w > 4096 || h > 4096 {
            return None;
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        if mem.is_null() {
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: -h, // top-down
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0, // BI_RGB
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem, &bmi, 0, &mut bits, null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let old = SelectObject(mem, dib);
        let ok = PrintWindow(hwnd, mem, 2);
        GdiFlush();
        SelectObject(mem, old);
        let mut out = None;
        if ok != 0 {
            // BGRA -> RGBA and scale to 512x288 (nearest)
            let src = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            let (tw, th) = (512usize, 288usize);
            let mut rgba = vec![0u8; tw * th * 4];
            for ty in 0..th {
                let sy = (ty * h as usize / th).min(h as usize - 1);
                for tx in 0..tw {
                    let sx = (tx * w as usize / tw).min(w as usize - 1);
                    let si = (sy * w as usize + sx) * 4;
                    let di = (ty * tw + tx) * 4;
                    rgba[di] = src[si + 2];
                    rgba[di + 1] = src[si + 1];
                    rgba[di + 2] = src[si];
                    rgba[di + 3] = 255;
                }
            }
            out = Some(rgba);
        }
        DeleteObject(dib);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        out
    }
}

/// Draw an HICON into a 32x32 DIB and scale it to the 512x288 thumbnail a
/// tray chip samples (`DrawIconEx` with `DI_NORMAL`).
pub(crate) fn icon_rgba(hicon: isize) -> Option<Vec<u8>> {
    #[link(name = "user32")]
    extern "system" {
        fn DrawIconEx(
            hdc: *mut c_void,
            x: i32,
            y: i32,
            hicon: isize,
            cx: i32,
            cy: i32,
            istep: u32,
            hbr: *mut c_void,
            flags: u32,
        ) -> i32;
    }
    if hicon == 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        if mem.is_null() {
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let (w, h) = (32i32, 32i32);
        let bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: -h,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem, &bmi, 0, &mut bits, null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let old = SelectObject(mem, dib);
        // DI_NORMAL = 3: the mask and the colour together
        let ok = DrawIconEx(mem, 0, 0, hicon, w, h, 0, null_mut(), 3);
        GdiFlush();
        SelectObject(mem, old);
        let mut out = None;
        if ok != 0 {
            let src = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            let (tw, th) = (512usize, 288usize);
            let mut rgba = vec![0u8; tw * th * 4];
            for ty in 0..th {
                let sy = (ty * h as usize / th).min(h as usize - 1);
                for tx in 0..tw {
                    let sx = (tx * w as usize / tw).min(w as usize - 1);
                    let si = (sy * w as usize + sx) * 4;
                    let di = (ty * tw + tx) * 4;
                    rgba[di] = src[si + 2];
                    rgba[di + 1] = src[si + 1];
                    rgba[di + 2] = src[si];
                    rgba[di + 3] = 255;
                }
            }
            out = Some(rgba);
        }
        DeleteObject(dib);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        out
    }
}

/// The icon of a dock app: the exe's full path (SearchPathW) and its icon
/// (SHGetFileInfoW, SHGFI_ICON), drawn into the 512x288 thumbnail shape.
pub(crate) fn exe_icon_rgba(exe: &str) -> Option<Vec<u8>> {
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFileInfoW(
            path: *const u16,
            attributes: u32,
            info: *mut ShFileInfo,
            size: u32,
            flags: u32,
        ) -> usize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn SearchPathW(
            path: *const u16,
            name: *const u16,
            extension: *const u16,
            len: u32,
            buf: *mut u16,
            file_part: *mut *mut u16,
        ) -> u32;
    }
    if exe.is_empty() || exe.contains(':') && !exe.contains('\\') {
        // "ms-settings:" is a URI, not a file: no icon
        return None;
    }
    unsafe {
        let name = wide(exe);
        let mut full = [0u16; 520];
        let n = SearchPathW(
            null(),
            name.as_ptr(),
            null(),
            full.len() as u32,
            full.as_mut_ptr(),
            null_mut(),
        );
        if n == 0 || n as usize >= full.len() {
            return None;
        }
        let mut info: ShFileInfo = std::mem::zeroed();
        let ok = SHGetFileInfoW(
            full.as_ptr(),
            0,
            &mut info,
            std::mem::size_of::<ShFileInfo>() as u32,
            0x100, // SHGFI_ICON
        );
        if ok == 0 || info.hicon == 0 {
            return None;
        }
        let rgba = icon_rgba(info.hicon);
        DestroyIcon(info.hicon);
        rgba
    }
}

/// Upload the dock apps' icons into thumbnail layers 9..=14.
pub(crate) fn upload_dock_icons(glass: &mut GlassRenderer, dock_exe: &[&str]) {
    for (slot, exe) in dock_exe.iter().take(6).enumerate() {
        if let Some(rgba) = exe_icon_rgba(exe) {
            glass.set_thumbnail(9 + slot as u32, 512, 288, &rgba);
        }
    }
}

/// Grab a backdrop that is not black.
///
/// The first frames after `DuplicateOutput1` can come back empty, and a
/// still desktop produces no frame at all — so retry, and if it stays black
/// nudge the cursor by a pixel to make the compositor produce a fresh frame.
pub(crate) fn capture_backdrop(capture: &mut Capture, out: &mut Vec<u8>) -> Option<(u32, u32, f32)> {
    for attempt in 0..40 {
        if attempt == 20 {
            unsafe {
                let mut p = Point { x: 0, y: 0 };
                if GetCursorPos(&mut p) != 0 {
                    SetCursorPos(p.x + 1, p.y);
                    SetCursorPos(p.x, p.y);
                }
            }
        }
        if let Some((w, h)) = capture.grab(out, &[]) {
            let mean = mean_of(out);
            if mean > 0.0 {
                return Some((w, h, mean));
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Put an RGBA image on the clipboard as a DIB (CF_DIB) — a 40-byte
/// BITMAPINFOHEADER followed by bottom-up BGRA rows.
pub(crate) fn copy_to_clipboard(hwnd: Hwnd, rgba: &[u8], width: u32, height: u32) -> bool {
    if rgba.len() < (width * height * 4) as usize {
        return false;
    }
    unsafe {
        // a real window handle: OpenClipboard(NULL) + EmptyClipboard makes
        // SetClipboardData fail (Microsoft docs)
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        EmptyClipboard();
        let size = 40 + (width * height * 4) as usize;
        let mem = GlobalAlloc(0x0002, size); // GMEM_MOVEABLE
        if mem.is_null() {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(mem) as *mut u8;
        if dst.is_null() {
            CloseClipboard();
            return false;
        }
        let mut header = [0u8; 40];
        header[0..4].copy_from_slice(&40u32.to_le_bytes());
        header[4..8].copy_from_slice(&(width as i32).to_le_bytes());
        header[8..12].copy_from_slice(&(height as i32).to_le_bytes()); // bottom-up
        header[12..14].copy_from_slice(&1u16.to_le_bytes()); // planes
        header[14..16].copy_from_slice(&32u16.to_le_bytes()); // bits
        std::ptr::copy_nonoverlapping(header.as_ptr(), dst, 40);
        for y in 0..height {
            let src_row = ((height - 1 - y) * width * 4) as usize;
            let dst_row = 40 + (y * width * 4) as usize;
            for x in 0..width {
                let i = src_row + (x * 4) as usize;
                let o = dst_row + (x * 4) as usize;
                *dst.add(o) = rgba[i + 2]; // B
                *dst.add(o + 1) = rgba[i + 1]; // G
                *dst.add(o + 2) = rgba[i]; // R
                *dst.add(o + 3) = 255;
            }
        }
        GlobalUnlock(mem);
        let ok = !SetClipboardData(8, mem).is_null(); // CF_DIB
        CloseClipboard();
        ok
    }
}

/// Crop a rectangle out of an RGBA frame.
pub(crate) fn crop_rgba(rgba: &[u8], width: u32, height: u32, rect: [i32; 4]) -> Option<Vec<u8>> {
    let (x0, y0) = (rect[0].max(0) as u32, rect[1].max(0) as u32);
    let x1 = (rect[0] + rect[2]).clamp(0, width as i32) as u32;
    let y1 = (rect[1] + rect[3]).clamp(0, height as i32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * width + x) * 4) as usize;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    Some(out)
}

/// Write an RGBA frame as a binary PPM (P6), the simplest image file there is.
/// Write RGBA pixels as a JPEG (the encoder lives in `bilva::jpeg`, no crates).
pub(crate) fn write_jpeg(path: &str, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    let jpg = bilva::jpeg::encode_rgba(rgba, width as usize, height as usize, 88);
    if jpg.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "nothing to encode",
        ));
    }
    std::fs::write(path, jpg)
}

/// Scale an RGBA image (nearest) to `tw` x `th` — the screenshot thumbnail.
pub(crate) fn downscale_rgba(rgba: &[u8], w: u32, h: u32, tw: usize, th: usize) -> Vec<u8> {
    let (wu, hu) = (w.max(1) as usize, h.max(1) as usize);
    if rgba.len() < wu * hu * 4 {
        return Vec::new();
    }
    let mut out = vec![0u8; tw * th * 4];
    for ty in 0..th {
        let sy = (ty * hu / th).min(hu - 1);
        for tx in 0..tw {
            let sx = (tx * wu / tw).min(wu - 1);
            let si = (sy * wu + sx) * 4;
            let di = (ty * tw + tx) * 4;
            out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
        }
    }
    out
}

/// The mean brightness of an RGBA frame, to tell a real capture from black.
pub(crate) fn mean_of(rgba: &[u8]) -> f32 {
    if rgba.is_empty() {
        return 0.0;
    }
    let mut sum = 0u64;
    let mut n = 0u64;
    for p in rgba.as_chunks::<4>().0.iter().step_by(997) {
        sum += p[0] as u64 + p[1] as u64 + p[2] as u64;
        n += 3;
    }
    sum as f32 / n as f32
}

/// Grab a fresh frame for a screenshot. The overlay is excluded from Desktop
/// Duplication while the shell runs, so the exclusion is lifted for the shot
/// (the glass then appears in the picture) and put back afterwards.
pub(crate) fn grab_for_screenshot(
    capture: &mut Option<Capture>,
    backdrop: &mut Vec<u8>,
    hwnd: Hwnd,
    avoid_if_visible: &[(i32, i32, i32, i32)],
) {
    let was_excluded = SHELL.overlay_excluded.load(Ordering::SeqCst);
    if was_excluded {
        unsafe { SetWindowDisplayAffinity(hwnd, 0) }; // WDA_NONE: visible to the capture
        std::thread::sleep(Duration::from_millis(60));
    } else {
        // let a window that just hid itself (the area selector) leave the screen
        std::thread::sleep(Duration::from_millis(40));
    }
    if let Some(c) = capture.as_mut() {
        let avoid: &[(i32, i32, i32, i32)] = if was_excluded {
            &[]
        } else {
            avoid_if_visible
        };
        let _ = c.grab(backdrop, avoid);
        if was_excluded {
            // the first frame may predate the change: take the next one too
            let _ = c.grab(backdrop, avoid);
        }
    }
    if was_excluded {
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
    }
}
