//! The backdrop for the glass: Desktop Duplication (PROBLEMS.md §4, §5).
//!
//! The same D3D11/DXGI recipe the Windows tests prove
//! (`tests/windows.rs::desktop_duplication_gives_a_frame_of_the_screen_size`):
//! `IDXGIOutput5::DuplicateOutput1` for `B8G8R8A8_UNORM`,
//! `AcquireNextFrame`, a staging copy, `Map`, and a BGRA→RGBA swap for
//! `bilva_glass::GlassRenderer::set_backdrop`.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const IID_IDXGIDEVICE: Guid = Guid {
    data1: 0x54ec_77fa,
    data2: 0x1377,
    data3: 0x44e6,
    data4: [0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c],
};
const IID_IDXGI_OUTPUT5: Guid = Guid {
    data1: 0x80a0_7424,
    data2: 0xab52,
    data3: 0x42eb,
    data4: [0x83, 0x3c, 0x0c, 0x42, 0xfd, 0x28, 0x2d, 0x98],
};
const IID_IDXGIFACTORY1: Guid = Guid {
    data1: 0x770a_ae78,
    data2: 0xf26f,
    data3: 0x4dba,
    data4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
};
const IID_ID3D11_TEXTURE2D: Guid = Guid {
    data1: 0x6f15_aaf2,
    data2: 0xd208,
    data3: 0x4e89,
    data4: [0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c],
};

const D3D11_SDK_VERSION: u32 = 7;
/// `D3D_DRIVER_TYPE_UNKNOWN` — required when an adapter is passed explicitly.
const D3D_DRIVER_TYPE_UNKNOWN: u32 = 0;
const D3D11_CREATE_DEVICE_BGRA_SUPPORT: u32 = 0x20;
const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
const DXGI_ERROR_WAIT_TIMEOUT: u32 = 0x887A_0027;
/// The duplication was lost (mode change, a full-screen app, the lock screen).
const DXGI_ERROR_ACCESS_LOST: u32 = 0x887A_0026;
const D3D11_USAGE_STAGING: u32 = 3;
const D3D11_CPU_ACCESS_READ: u32 = 0x20000;
const D3D11_MAP_READ: u32 = 1;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct TextureDesc {
    width: u32,
    height: u32,
    mip_levels: u32,
    array_size: u32,
    format: u32,
    sample_count: u32,
    sample_quality: u32,
    usage: u32,
    bind_flags: u32,
    cpu_access_flags: u32,
    misc_flags: u32,
}

/// `DXGI_OUTDUPL_MOVE_RECT`: where a block came from and where it went.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MoveRect {
    src_x: i32,
    src_y: i32,
    dst_left: i32,
    dst_top: i32,
    dst_right: i32,
    dst_bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct MappedSubresource {
    data: *mut c_void,
    row_pitch: u32,
    depth_pitch: u32,
}

#[link(name = "dxgi")]
extern "system" {
    fn CreateDXGIFactory1(riid: *const Guid, factory: *mut *mut c_void) -> i32;
}

#[link(name = "d3d11")]
extern "system" {
    fn D3D11CreateDevice(
        adapter: *mut c_void,
        driver_type: u32,
        software: *mut c_void,
        flags: u32,
        feature_levels: *const u32,
        feature_level_count: u32,
        sdk_version: u32,
        device: *mut *mut c_void,
        feature_level: *mut u32,
        immediate_context: *mut *mut c_void,
    ) -> i32;
}

unsafe fn slot(this: *mut c_void, index: usize) -> *const c_void {
    let vtable = *(this as *const *const *const c_void);
    *vtable.add(index)
}

unsafe fn qi(this: *mut c_void, iid: &Guid) -> Option<*mut c_void> {
    let f: extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(this, 0));
    let mut out: *mut c_void = null_mut();
    let hr = f(this, iid, &mut out);
    if hr == 0 && !out.is_null() {
        Some(out)
    } else {
        None
    }
}

unsafe fn release(this: *mut c_void) {
    let f: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(slot(this, 2));
    f(this);
}

/// `IDXGIOutputDuplication::ReleaseFrame` — slot 14. It must be called after
/// every successful `AcquireNextFrame` (on every path), or the next acquire
/// fails with `DXGI_ERROR_INVALID_CALL`.
unsafe fn release_frame(duplication: *mut c_void) {
    let f: extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(slot(duplication, 14));
    let _ = f(duplication);
}

struct Gpu {
    device: *mut c_void,
    context: *mut c_void,
}

/// A D3D11 device on the adapter that actually drives a display — on a
/// hybrid laptop the default adapter may have no outputs and then
/// `EnumOutputs` (and Desktop Duplication) fails.
unsafe fn create_device() -> Result<Gpu, String> {
    let mut factory: *mut c_void = null_mut();
    let hr = CreateDXGIFactory1(&IID_IDXGIFACTORY1, &mut factory);
    if hr != 0 || factory.is_null() {
        return Err(format!("CreateDXGIFactory1 failed: {hr:#x}"));
    }

    // IDXGIFactory1::EnumAdapters1 — slot 12
    let enum_adapters: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(factory, 12));

    let mut found: Option<Gpu> = None;
    for index in 0..8u32 {
        let mut adapter: *mut c_void = null_mut();
        if enum_adapters(factory, index, &mut adapter) != 0 || adapter.is_null() {
            break;
        }
        // IDXGIAdapter::EnumOutputs — slot 7
        let enum_outputs: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(slot(adapter, 7));
        let mut output: *mut c_void = null_mut();
        if enum_outputs(adapter, 0, &mut output) == 0 && !output.is_null() {
            release(output);
            let mut device: *mut c_void = null_mut();
            let hr = D3D11CreateDevice(
                adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                null_mut(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                null(),
                0,
                D3D11_SDK_VERSION,
                &mut device,
                null_mut(),
                null_mut(),
            );
            release(adapter);
            if hr != 0 || device.is_null() {
                release(factory);
                return Err(format!("D3D11CreateDevice on adapter {index}: {hr:#x}"));
            }
            let get_context: extern "system" fn(*mut c_void, *mut *mut c_void) =
                std::mem::transmute(slot(device, 40));
            let mut context: *mut c_void = null_mut();
            get_context(device, &mut context);
            if context.is_null() {
                release(factory);
                return Err("no immediate context".to_string());
            }
            found = Some(Gpu { device, context });
            break;
        }
        release(adapter);
    }
    release(factory);
    found.ok_or_else(|| "no adapter with a display output".to_string())
}

unsafe fn open_duplication(gpu: &Gpu) -> Result<*mut c_void, String> {
    let dxgi_device = qi(gpu.device, &IID_IDXGIDEVICE).ok_or("no IDXGIDevice")?;
    let get_adapter: extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(dxgi_device, 7));
    let mut adapter: *mut c_void = null_mut();
    if get_adapter(dxgi_device, &mut adapter) != 0 || adapter.is_null() {
        release(dxgi_device);
        return Err("GetAdapter failed".to_string());
    }
    let enum_outputs: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
        std::mem::transmute(slot(adapter, 7));
    let mut output: *mut c_void = null_mut();
    if enum_outputs(adapter, 0, &mut output) != 0 || output.is_null() {
        release(adapter);
        release(dxgi_device);
        return Err("EnumOutputs(0) failed".to_string());
    }
    let output5 = match qi(output, &IID_IDXGI_OUTPUT5) {
        Some(o) => o,
        None => {
            release(output);
            release(adapter);
            release(dxgi_device);
            return Err("no IDXGIOutput5".to_string());
        }
    };
    let duplicate_output1: extern "system" fn(
        *mut c_void,
        *mut c_void,
        u32,
        u32,
        *const u32,
        *mut *mut c_void,
    ) -> i32 = std::mem::transmute(slot(output5, 26));

    let formats = [DXGI_FORMAT_B8G8R8A8_UNORM];
    let mut duplication: *mut c_void = null_mut();
    let hr = duplicate_output1(
        output5,
        gpu.device,
        0,
        formats.len() as u32,
        formats.as_ptr(),
        &mut duplication,
    );
    release(output5);
    release(output);
    release(adapter);
    release(dxgi_device);
    if hr != 0 || duplication.is_null() {
        Err(format!("DuplicateOutput1 failed: {hr:#x}"))
    } else {
        Ok(duplication)
    }
}

/// An open Desktop Duplication on the primary output.
pub struct Capture {
    gpu: Gpu,
    duplication: *mut c_void,
    staging: *mut c_void,
    desc: TextureDesc,
}

impl Capture {
    pub fn new() -> Result<Capture, String> {
        unsafe {
            let gpu = create_device()?;
            let duplication = open_duplication(&gpu)?;
            Ok(Capture {
                gpu,
                duplication,
                staging: null_mut(),
                desc: TextureDesc::default(),
            })
        }
    }

    /// Subtract the `avoid` rectangles from `r`, returning the pieces that are
    /// left (at most four per cut, applied one avoid rect at a time).
    fn subtract_rect(r: Rect, avoid: &[(i32, i32, i32, i32)]) -> Vec<Rect> {
        let mut pieces = vec![r];
        for &(l, t, rr, b) in avoid {
            let mut next = Vec::new();
            for p in pieces {
                if p.left >= rr || p.right <= l || p.top >= b || p.bottom <= t {
                    next.push(p); // no overlap
                    continue;
                }
                // left strip
                if l > p.left {
                    next.push(Rect {
                        left: p.left,
                        top: p.top,
                        right: l.min(p.right),
                        bottom: p.bottom,
                    });
                }
                // right strip
                if rr < p.right {
                    next.push(Rect {
                        left: rr.max(p.left),
                        top: p.top,
                        right: p.right,
                        bottom: p.bottom,
                    });
                }
                // top and bottom strips inside the overlap columns
                let (xl, xr) = (p.left.max(l), p.right.min(rr));
                if xl < xr {
                    if t > p.top {
                        next.push(Rect {
                            left: xl,
                            top: p.top,
                            right: xr,
                            bottom: t.min(p.bottom),
                        });
                    }
                    if b < p.bottom {
                        next.push(Rect {
                            left: xl,
                            top: b.max(p.top),
                            right: xr,
                            bottom: p.bottom,
                        });
                    }
                }
            }
            pieces = next;
        }
        pieces
    }

    /// Re-open the duplication after `DXGI_ERROR_ACCESS_LOST` (a display mode
    /// change, a full-screen app, the lock screen).
    fn reopen(&mut self) {
        unsafe {
            if !self.duplication.is_null() {
                release(self.duplication);
            }
            self.duplication = open_duplication(&self.gpu).unwrap_or(null_mut());
            if self.duplication.is_null() {
                eprintln!("[capture] could not re-open Desktop Duplication");
            }
        }
    }

    /// Grab the next frame into `out` as RGBA8 (`width` x `height`).
    /// Returns the frame size when a new frame arrived; `None` on a timeout
    /// (a still desktop produces no frame) or on an unexpected format.
    pub fn grab(
        &mut self,
        out: &mut Vec<u8>,
        avoid: &[(i32, i32, i32, i32)],
    ) -> Option<(u32, u32)> {
        bilva::trace!("capture: grab");
        // after a failed reopen the duplication is null: try again, never deref it
        if self.duplication.is_null() {
            self.reopen();
            if self.duplication.is_null() {
                return None;
            }
        }
        unsafe {
            let acquire: extern "system" fn(*mut c_void, u32, *mut u8, *mut *mut c_void) -> i32 =
                std::mem::transmute(slot(self.duplication, 8));
            let mut info = [0u64; 16];
            let mut resource: *mut c_void = null_mut();
            let hr = acquire(
                self.duplication,
                16,
                info.as_mut_ptr() as *mut u8,
                &mut resource,
            );
            if hr as u32 == DXGI_ERROR_ACCESS_LOST {
                // the duplication died: open a new one and try again next time
                self.reopen();
                return None;
            }
            if hr as u32 == DXGI_ERROR_WAIT_TIMEOUT || hr != 0 || resource.is_null() {
                return None;
            }

            let texture = match qi(resource, &IID_ID3D11_TEXTURE2D) {
                Some(t) => t,
                None => {
                    release_frame(self.duplication);
                    release(resource);
                    return None;
                }
            };
            let get_desc: extern "system" fn(*mut c_void, *mut TextureDesc) =
                std::mem::transmute(slot(texture, 10));
            let mut desc = TextureDesc::default();
            get_desc(texture, &mut desc);

            if desc.format != DXGI_FORMAT_B8G8R8A8_UNORM {
                release_frame(self.duplication);
                release(texture);
                release(resource);
                return None;
            }

            if self.staging.is_null()
                || self.desc.width != desc.width
                || self.desc.height != desc.height
            {
                if !self.staging.is_null() {
                    release(self.staging);
                }
                let staging_desc = TextureDesc {
                    width: desc.width,
                    height: desc.height,
                    mip_levels: 1,
                    array_size: 1,
                    format: desc.format,
                    sample_count: 1,
                    sample_quality: 0,
                    usage: D3D11_USAGE_STAGING,
                    bind_flags: 0,
                    cpu_access_flags: D3D11_CPU_ACCESS_READ,
                    misc_flags: 0,
                };
                let create_texture: extern "system" fn(
                    *mut c_void,
                    *const TextureDesc,
                    *const c_void,
                    *mut *mut c_void,
                ) -> i32 = std::mem::transmute(slot(self.gpu.device, 5));
                let mut staging: *mut c_void = null_mut();
                if create_texture(self.gpu.device, &staging_desc, null(), &mut staging) != 0
                    || staging.is_null()
                {
                    release_frame(self.duplication);
                    release(texture);
                    release(resource);
                    return None;
                }
                self.staging = staging;
                self.desc = staging_desc;
            }

            let copy: extern "system" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(slot(self.gpu.context, 47));
            copy(self.gpu.context, self.staging, texture);

            let map: extern "system" fn(
                *mut c_void,
                *mut c_void,
                u32,
                u32,
                u32,
                *mut MappedSubresource,
            ) -> i32 = std::mem::transmute(slot(self.gpu.context, 14));
            let mut mapped: MappedSubresource = std::mem::zeroed();
            let hr = map(
                self.gpu.context,
                self.staging,
                0,
                D3D11_MAP_READ,
                0,
                &mut mapped,
            );
            if hr != 0 || mapped.data.is_null() {
                release_frame(self.duplication);
                release(texture);
                release(resource);
                return None;
            }

            let (w, h) = (desc.width, desc.height);
            let full = (w * h * 4) as usize;

            // move rects first (slot 10, DXGI_OUTDUPL_MOVE_RECT): a window that
            // moved leaves a hole the dirty rects do not cover — copy the
            // block inside the CPU frame before the dirty rects are applied
            let get_move: extern "system" fn(*mut c_void, u32, *mut MoveRect, *mut u32) -> i32 =
                std::mem::transmute(slot(self.duplication, 10));
            let mut need_move: u32 = 0;
            let _ = get_move(self.duplication, 0, null_mut(), &mut need_move);
            let nm = (need_move as usize / std::mem::size_of::<MoveRect>()).max(1);
            let mut moves: Vec<MoveRect> = vec![MoveRect::default(); nm];
            let mut need_move2: u32 = 0;
            let hm = get_move(
                self.duplication,
                (std::mem::size_of::<MoveRect>() * moves.len()) as u32,
                moves.as_mut_ptr(),
                &mut need_move2,
            );
            if hm == 0 && out.len() == full {
                let mcount =
                    (need_move2 as usize / std::mem::size_of::<MoveRect>()).min(moves.len());
                for m in moves.iter().take(mcount) {
                    let size = [m.dst_right - m.dst_left, m.dst_bottom - m.dst_top];
                    if size[0] > 0 && size[1] > 0 {
                        bilva::capture::apply_move(
                            out,
                            w,
                            h,
                            [m.src_x, m.src_y],
                            [m.dst_left, m.dst_top],
                            size,
                        );
                    }
                }
            }

            // changed rects only (PROBLEMS.md §4): DXGI reports what moved or
            // was redrawn since the last frame; the rest of the buffer is kept
            let get_dirty: extern "system" fn(*mut c_void, u32, *mut Rect, *mut u32) -> i32 =
                std::mem::transmute(slot(self.duplication, 9));
            // ask for the size first, then for that many rects — no cap
            let mut needed: u32 = 0;
            let _ = get_dirty(self.duplication, 0, null_mut(), &mut needed);
            let n = (needed as usize / std::mem::size_of::<Rect>()).max(1);
            let mut rects: Vec<Rect> = vec![Rect::default(); n];
            let mut needed2: u32 = 0;
            let hr = get_dirty(
                self.duplication,
                (std::mem::size_of::<Rect>() * rects.len()) as u32,
                rects.as_mut_ptr(),
                &mut needed2,
            );
            let count = if hr == 0 {
                (needed2 as usize / std::mem::size_of::<Rect>()).min(rects.len())
            } else {
                0
            };

            let copy_rect = |out: &mut Vec<u8>, x0: u32, y0: u32, x1: u32, y1: u32| {
                for y in y0..y1.min(h) {
                    let row = (mapped.data as *const u8).add((y * mapped.row_pitch) as usize);
                    for x in x0..x1.min(w) {
                        let p = row.add((x * 4) as usize);
                        let i = ((y * w + x) * 4) as usize;
                        out[i] = *p.add(2); // R
                        out[i + 1] = *p.add(1); // G
                        out[i + 2] = *p; // B
                        out[i + 3] = 255;
                    }
                }
            };

            if out.len() == full {
                // subtract the glass rectangles from every changed rect instead
                // of dropping the whole rect: a full-screen change still
                // refreshes everything the glass does not cover
                for r in rects.iter().take(count) {
                    for piece in Self::subtract_rect(*r, avoid) {
                        let x0 = piece.left.max(0) as u32;
                        let y0 = piece.top.max(0) as u32;
                        let x1 = (piece.right.max(0) as u32).min(w);
                        let y1 = (piece.bottom.max(0) as u32).min(h);
                        if x1 > x0 && y1 > y0 {
                            copy_rect(out, x0, y0, x1, y1);
                        }
                    }
                }
            } else {
                out.clear();
                out.resize(full, 0);
                copy_rect(out, 0, 0, w, h);
            }

            let unmap: extern "system" fn(*mut c_void, *mut c_void, u32) =
                std::mem::transmute(slot(self.gpu.context, 15));
            unmap(self.gpu.context, self.staging, 0);

            release_frame(self.duplication);
            release(texture);
            release(resource);

            Some((w, h))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(r: Rect) -> i64 {
        (r.right - r.left).max(0) as i64 * (r.bottom - r.top).max(0) as i64
    }

    #[test]
    fn a_dirty_rect_away_from_glass_is_kept_whole() {
        let r = Rect {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        };
        let out = Capture::subtract_rect(r, &[(500, 500, 600, 600)]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0], r);
    }

    #[test]
    fn a_glass_rect_in_the_middle_leaves_four_pieces() {
        let r = Rect {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        };
        let out = Capture::subtract_rect(r, &[(40, 40, 60, 60)]);
        assert_eq!(out.len(), 4);
        let total: i64 = out.iter().map(|p| area(*p)).sum();
        assert_eq!(total, 100 * 100 - 20 * 20);
    }

    #[test]
    fn a_full_screen_rect_minus_a_glass_item_keeps_the_rest() {
        let r = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let out = Capture::subtract_rect(r, &[(300, 300, 700, 500)]);
        let total: i64 = out.iter().map(|p| area(*p)).sum();
        assert_eq!(total, 1920 * 1080 - 400 * 200);
        for p in &out {
            assert!(p.left >= 0 && p.top >= 0 && p.right <= 1920 && p.bottom <= 1080);
        }
    }

    #[test]
    fn overlapping_glass_rects_do_not_double_count() {
        let r = Rect {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        };
        let out = Capture::subtract_rect(r, &[(10, 10, 50, 50), (30, 30, 70, 70)]);
        let total: i64 = out.iter().map(|p| area(*p)).sum();
        // the union of the two glass rects: 40*40 + 40*40 - 20*20 = 2800
        assert_eq!(total, 100 * 100 - (40 * 40 + 40 * 40 - 20 * 20));
    }
}
