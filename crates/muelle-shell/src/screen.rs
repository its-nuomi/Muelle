//! Copying a rectangle of the composed desktop, with automatic HDR / Wide Color
//! tone mapping when the target display uses Advanced Color.

use std::{
    ffi::c_void,
    mem::size_of,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
            DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO,
            DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SDR_WHITE_LEVEL,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
            GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
        },
        Foundation::{E_ACCESSDENIED, POINT, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::{
                D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
                ID3D11Resource, ID3D11Texture2D,
            },
            Dxgi::{
                Common::{
                    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_COLOR_SPACE_TYPE, DXGI_FORMAT,
                    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM,
                    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_MODE_ROTATION,
                    DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_ROTATE90,
                    DXGI_MODE_ROTATION_ROTATE180, DXGI_MODE_ROTATION_ROTATE270,
                    DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_SAMPLE_DESC,
                },
                CreateDXGIFactory1, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_DEVICE_REMOVED,
                DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_NOT_CURRENTLY_AVAILABLE,
                DXGI_ERROR_SESSION_DISCONNECTED, DXGI_ERROR_UNSUPPORTED, DXGI_ERROR_WAIT_TIMEOUT,
                DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTPUT_DESC, IDXGIAdapter, IDXGIAdapter1,
                IDXGIFactory1, IDXGIOutput, IDXGIOutput1, IDXGIOutput5, IDXGIOutput6,
                IDXGIOutputDuplication, IDXGIResource,
            },
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC,
                CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
                HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromPoint, ReleaseDC,
                SRCCOPY, SelectObject,
            },
        },
    },
    core::{HRESULT, Interface},
};

use crate::icons::IconImage;

const CAPTURE_MODE_ENV: &str = "MUELLE_CAPTURE_MODE";
const DUPL_DEADLINE: Duration = Duration::from_millis(80);
const SRGB_LUT_MAX: usize = 16_383;
// Bit flags inside `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO.Anonymous.value` (`wingdi.h`).
const ADVANCED_COLOR_ENABLED_BIT: u32 = 1 << 1;
const WIDE_COLOR_ENFORCED_BIT: u32 = 1 << 2;
static CACHE_EPOCH: AtomicU64 = AtomicU64::new(0);
static DXGI_FALLBACK_LOGGED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureMode {
    Auto,
    Dxgi,
    Gdi,
}

fn parse_capture_mode(raw: Option<&str>) -> CaptureMode {
    match raw.map(str::trim) {
        Some(value) if value.eq_ignore_ascii_case("gdi") => CaptureMode::Gdi,
        Some(value) if value.eq_ignore_ascii_case("dxgi") => CaptureMode::Dxgi,
        _ => CaptureMode::Auto,
    }
}

#[derive(Clone, Copy, Debug)]
struct DisplayColorInfo {
    hdr_enabled: bool,
    wide_color_enforced: bool,
    sdr_scale: f32,
}

impl Default for DisplayColorInfo {
    fn default() -> Self {
        Self {
            hdr_enabled: false,
            wide_color_enforced: false,
            sdr_scale: 1.0,
        }
    }
}

fn record_dxgi_outcome(succeeded: bool) -> bool {
    if succeeded {
        DXGI_FALLBACK_LOGGED.store(false, Ordering::Relaxed);
        false
    } else {
        !DXGI_FALLBACK_LOGGED.swap(true, Ordering::Relaxed)
    }
}

/// Captures `rect` (screen coordinates) as opaque BGRA pixels, top row first.
///
/// On displays with Windows HDR or Automatic Color Management enabled, captures
/// via DXGI Desktop Duplication (supporting scRGB FP16 and 10-bit PQ HDR10) and
/// normalizes against the display's current SDR white level; otherwise (and on
/// any DXGI error) uses GDI `BitBlt`.
#[must_use]
pub fn capture(rect: RECT) -> Option<IconImage> {
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    if width <= 0 || height <= 0 {
        return None;
    }

    let mode = parse_capture_mode(std::env::var(CAPTURE_MODE_ENV).ok().as_deref());
    if mode == CaptureMode::Gdi {
        return capture_gdi(rect);
    }

    let center = POINT {
        x: rect.left + width / 2,
        y: rect.top + height / 2,
    };
    // SAFETY: Read-only monitor lookup for the requested screen rectangle.
    let monitor = unsafe { MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST) };
    let color_info = query_display_color_info(monitor);

    if mode == CaptureMode::Dxgi || color_info.hdr_enabled || color_info.wide_color_enforced {
        if let Some(image) = capture_dxgi(rect, monitor, color_info) {
            let _ = record_dxgi_outcome(true);
            return Some(image);
        }
        if record_dxgi_outcome(false) {
            crate::log::line("screen capture: DXGI failed on HDR/ACM display, falling back to GDI");
        }
    }

    capture_gdi(rect)
}

fn clear_cached_d3d() {
    if let Some(cache) = CACHED_D3D.get() {
        let mut guard = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = None;
    }
}

/// Releases the cached D3D11 capture device and invalidates any in-flight
/// initialization so idle periods and disabled features retain no GPU state.
pub fn release_capture_cache() {
    CACHE_EPOCH.fetch_add(1, Ordering::AcqRel);
    clear_cached_d3d();
}

fn trim_utf16(slice: &[u16]) -> &[u16] {
    let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    &slice[..len]
}

fn utf16_cstr_eq(a: &[u16], b: &[u16]) -> bool {
    trim_utf16(a) == trim_utf16(b)
}

fn query_display_color_info(monitor: HMONITOR) -> DisplayColorInfo {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info.monitorInfo.cbSize` is initialized for `MONITORINFOEXW`.
    if !unsafe { GetMonitorInfoW(monitor, &raw mut info.monitorInfo) }.as_bool() {
        return DisplayColorInfo::default();
    }

    let mut path_count = 0u32;
    let mut mode_count = 0u32;
    // SAFETY: Queries active DisplayConfig buffer sizes synchronously.
    if unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
    }
    .0 != 0
        || path_count == 0
    {
        return DisplayColorInfo::default();
    }

    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    // SAFETY: `paths` and `modes` match the queried element counts.
    if unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
    }
    .0 != 0
    {
        return DisplayColorInfo::default();
    }

    for path in paths.iter().take(path_count as usize) {
        let mut source_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: path.sourceInfo.adapterId,
                id: path.sourceInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: `source_name.header` has the exact type and struct size.
        if unsafe { DisplayConfigGetDeviceInfo(&raw mut source_name.header) } != 0 {
            continue;
        }
        if !utf16_cstr_eq(&source_name.viewGdiDeviceName, &info.szDevice) {
            continue;
        }

        let mut adv = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                size: size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        // `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO` (v1) exposes HDR and ACM flags cleanly.
        // SAFETY: `adv.header` has the exact type and struct size.
        let (hdr_enabled, wide_color_enforced) =
            if unsafe { DisplayConfigGetDeviceInfo(&raw mut adv.header) } == 0 {
                let value = unsafe { adv.Anonymous.value };
                (
                    (value & ADVANCED_COLOR_ENABLED_BIT) != 0,
                    (value & WIDE_COLOR_ENFORCED_BIT) != 0,
                )
            } else {
                (false, false)
            };

        let mut sdr = DISPLAYCONFIG_SDR_WHITE_LEVEL {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        // SAFETY: `sdr.header` has the exact type and struct size.
        let sdr_scale = if unsafe { DisplayConfigGetDeviceInfo(&raw mut sdr.header) } == 0
            && sdr.SDRWhiteLevel > 0
        {
            (sdr.SDRWhiteLevel as f32 / 1000.0).clamp(0.5, 20.0)
        } else {
            1.0
        };

        return DisplayColorInfo {
            hdr_enabled,
            wide_color_enforced,
            sdr_scale,
        };
    }

    DisplayColorInfo::default()
}

struct FoundOutput {
    adapter: IDXGIAdapter1,
    output: IDXGIOutput,
    desc: DXGI_OUTPUT_DESC,
    color_space: DXGI_COLOR_SPACE_TYPE,
}

fn find_dxgi_output(monitor: HMONITOR, rect: RECT) -> Option<FoundOutput> {
    // SAFETY: Standard DXGI factory and adapter/output enumeration.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let center_x = rect.left + (rect.right - rect.left) / 2;
        let center_y = rect.top + (rect.bottom - rect.top) / 2;
        let mut fallback = None;

        for adapter_idx in 0..32 {
            let Ok(adapter) = factory.EnumAdapters1(adapter_idx) else {
                break;
            };
            for output_idx in 0..32 {
                let Ok(output) = adapter.EnumOutputs(output_idx) else {
                    break;
                };
                let Ok(desc) = output.GetDesc() else {
                    continue;
                };
                if !desc.AttachedToDesktop.as_bool() {
                    continue;
                }
                let color_space = output
                    .cast::<IDXGIOutput6>()
                    .and_then(|out6| out6.GetDesc1())
                    .map_or(DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, |d| d.ColorSpace);

                if desc.Monitor == monitor {
                    return Some(FoundOutput {
                        adapter,
                        output,
                        desc,
                        color_space,
                    });
                }

                let d = desc.DesktopCoordinates;
                if fallback.is_none()
                    && center_x >= d.left
                    && center_x < d.right
                    && center_y >= d.top
                    && center_y < d.bottom
                {
                    fallback = Some(FoundOutput {
                        adapter: adapter.clone(),
                        output,
                        desc,
                        color_space,
                    });
                }
            }
        }
        fallback
    }
}

struct AcquiredFrame<'a> {
    dupl: &'a IDXGIOutputDuplication,
    resource: IDXGIResource,
}

impl Drop for AcquiredFrame<'_> {
    fn drop(&mut self) {
        // SAFETY: Balances a successful `AcquireNextFrame` call once.
        unsafe {
            let _ = self.dupl.ReleaseFrame();
        }
    }
}

struct MappedTexture<'a> {
    context: &'a ID3D11DeviceContext,
    resource: &'a ID3D11Resource,
    mapped: D3D11_MAPPED_SUBRESOURCE,
}

impl Drop for MappedTexture<'_> {
    fn drop(&mut self) {
        // SAFETY: Balances a successful `Map` call once.
        unsafe {
            self.context.Unmap(Some(self.resource), 0);
        }
    }
}

struct CachedD3D {
    luid: (u32, i32),
    device: ID3D11Device,
    context: ID3D11DeviceContext,
}

static CACHED_D3D: OnceLock<Mutex<Option<CachedD3D>>> = OnceLock::new();

fn d3d11_for_adapter(adapter: &IDXGIAdapter1) -> Option<(ID3D11Device, ID3D11DeviceContext)> {
    let epoch = CACHE_EPOCH.load(Ordering::Acquire);
    // SAFETY: `adapter.GetDesc1()` is a read-only DXGI query.
    let desc = unsafe { adapter.GetDesc1() }.ok()?;
    let luid = (desc.AdapterLuid.LowPart, desc.AdapterLuid.HighPart);
    let cache = CACHED_D3D.get_or_init(|| Mutex::new(None));
    {
        let guard = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(cached) = guard.as_ref()
            && cached.luid == luid
            // SAFETY: `GetDeviceRemovedReason` is a read-only device health check.
            && unsafe { cached.device.GetDeviceRemovedReason() }.is_ok()
        {
            return Some((cached.device.clone(), cached.context.clone()));
        }
    }

    // SAFETY: Creates a D3D11 device bound to `adapter`.
    let (device, context) = unsafe {
        let adapter_base: IDXGIAdapter = adapter.cast().ok()?;
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            Some(&adapter_base),
            D3D_DRIVER_TYPE_UNKNOWN,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .ok()?;
        (device?, context?)
    };

    if CACHE_EPOCH.load(Ordering::Acquire) == epoch {
        let mut guard = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if CACHE_EPOCH.load(Ordering::Acquire) == epoch {
            *guard = Some(CachedD3D {
                luid,
                device: device.clone(),
                context: context.clone(),
            });
        }
    }
    Some((device, context))
}

fn is_stale_dxgi_error(code: HRESULT) -> bool {
    matches!(
        code,
        DXGI_ERROR_ACCESS_LOST | DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET
    )
}

fn is_unavailable_dxgi_error(code: HRESULT) -> bool {
    matches!(
        code,
        E_ACCESSDENIED
            | DXGI_ERROR_UNSUPPORTED
            | DXGI_ERROR_NOT_CURRENTLY_AVAILABLE
            | DXGI_ERROR_SESSION_DISCONNECTED
    )
}

fn create_duplication(
    output: &IDXGIOutput,
    device: &ID3D11Device,
    hdr_enabled: bool,
) -> windows::core::Result<IDXGIOutputDuplication> {
    // SAFETY: Standard DXGI Desktop Duplication creation on a live device/output.
    unsafe {
        if let Ok(out5) = output.cast::<IDXGIOutput5>() {
            if hdr_enabled {
                match out5.DuplicateOutput1(device, 0, &[DXGI_FORMAT_R16G16B16A16_FLOAT]) {
                    Ok(dupl) => return Ok(dupl),
                    Err(err) if is_unavailable_dxgi_error(err.code()) => return Err(err),
                    Err(_) => {}
                }
                match out5.DuplicateOutput1(
                    device,
                    0,
                    &[DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM],
                ) {
                    Ok(dupl) => return Ok(dupl),
                    Err(err) if is_unavailable_dxgi_error(err.code()) => return Err(err),
                    Err(_) => {}
                }
            } else {
                match out5.DuplicateOutput1(
                    device,
                    0,
                    &[DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM],
                ) {
                    Ok(dupl) => return Ok(dupl),
                    Err(err) if is_unavailable_dxgi_error(err.code()) => return Err(err),
                    Err(_) => {}
                }
            }
        }
        output.cast::<IDXGIOutput1>()?.DuplicateOutput(device)
    }
}

enum DuplAttempt {
    Image(IconImage),
    StaleDevice,
    Unavailable,
}

fn capture_dxgi(rect: RECT, monitor: HMONITOR, color_info: DisplayColorInfo) -> Option<IconImage> {
    match capture_dxgi_once(rect, monitor, color_info) {
        DuplAttempt::Image(image) => Some(image),
        DuplAttempt::Unavailable => None,
        DuplAttempt::StaleDevice => {
            clear_cached_d3d();
            match capture_dxgi_once(rect, monitor, color_info) {
                DuplAttempt::Image(image) => Some(image),
                DuplAttempt::StaleDevice | DuplAttempt::Unavailable => None,
            }
        }
    }
}

fn capture_dxgi_once(rect: RECT, monitor: HMONITOR, color_info: DisplayColorInfo) -> DuplAttempt {
    let Some(found) = find_dxgi_output(monitor, rect) else {
        return DuplAttempt::Unavailable;
    };
    let desk = found.desc.DesktopCoordinates;
    let crop = RECT {
        left: rect.left.max(desk.left),
        top: rect.top.max(desk.top),
        right: rect.right.min(desk.right),
        bottom: rect.bottom.min(desk.bottom),
    };
    let crop_w = crop.right - crop.left;
    let crop_h = crop.bottom - crop.top;
    if crop_w <= 0 || crop_h <= 0 {
        return DuplAttempt::Unavailable;
    }

    let Some((device, context)) = d3d11_for_adapter(&found.adapter) else {
        return DuplAttempt::Unavailable;
    };
    let dupl = match create_duplication(&found.output, &device, color_info.hdr_enabled) {
        Ok(dupl) => dupl,
        Err(err) if is_stale_dxgi_error(err.code()) => return DuplAttempt::StaleDevice,
        Err(_) => return DuplAttempt::Unavailable,
    };

    // SAFETY: Desktop Duplication frame acquisition, staging texture copy, and mapping
    // are all strictly scoped to this function and released via RAII wrappers.
    unsafe {
        let deadline = Instant::now() + DUPL_DEADLINE;
        let mut acquired: Option<AcquiredFrame<'_>> = None;

        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let wait_ms = (remaining.as_millis() as u32).clamp(1, 20);
            let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource: Option<IDXGIResource> = None;
            match dupl.AcquireNextFrame(wait_ms, &mut frame_info, &mut resource) {
                Ok(()) => {
                    if frame_info.LastPresentTime != 0
                        && let Some(res) = resource
                    {
                        acquired = Some(AcquiredFrame {
                            dupl: &dupl,
                            resource: res,
                        });
                        break;
                    }
                    let _ = dupl.ReleaseFrame();
                }
                Err(err) if err.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                Err(err) if is_stale_dxgi_error(err.code()) => return DuplAttempt::StaleDevice,
                Err(_) => return DuplAttempt::Unavailable,
            }
        }

        let Some(frame) = acquired else {
            return DuplAttempt::Unavailable;
        };
        let Ok(src_tex) = frame.resource.cast::<ID3D11Texture2D>() else {
            return DuplAttempt::Unavailable;
        };
        let mut src_desc = D3D11_TEXTURE2D_DESC::default();
        src_tex.GetDesc(&mut src_desc);

        let lx = (crop.left - desk.left) as u32;
        let ly = (crop.top - desk.top) as u32;
        let w = crop_w as u32;
        let h = crop_h as u32;
        let desk_w = (desk.right - desk.left) as u32;
        let desk_h = (desk.bottom - desk.top) as u32;

        let Some((src_box, unrotate)) = compute_source_box(
            src_desc.Width,
            src_desc.Height,
            desk_w,
            desk_h,
            lx,
            ly,
            w,
            h,
            found.desc.Rotation,
        ) else {
            return DuplAttempt::Unavailable;
        };
        let copy_w = src_box.right - src_box.left;
        let copy_h = src_box.bottom - src_box.top;

        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: copy_w,
            Height: copy_h,
            MipLevels: 1,
            ArraySize: 1,
            Format: src_desc.Format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        if device
            .CreateTexture2D(&staging_desc, None, Some(&mut staging))
            .is_err()
        {
            return if device.GetDeviceRemovedReason().is_err() {
                DuplAttempt::StaleDevice
            } else {
                DuplAttempt::Unavailable
            };
        }
        let Some(staging) = staging else {
            return DuplAttempt::Unavailable;
        };
        let (Ok(staging_res), Ok(src_res)) = (
            staging.cast::<ID3D11Resource>(),
            src_tex.cast::<ID3D11Resource>(),
        ) else {
            return DuplAttempt::Unavailable;
        };
        context.CopySubresourceRegion(&staging_res, 0, 0, 0, 0, &src_res, 0, Some(&src_box));
        drop(frame);

        let mut mapped_info = D3D11_MAPPED_SUBRESOURCE::default();
        if context
            .Map(&staging_res, 0, D3D11_MAP_READ, 0, Some(&mut mapped_info))
            .is_err()
        {
            return if device.GetDeviceRemovedReason().is_err() {
                DuplAttempt::StaleDevice
            } else {
                DuplAttempt::Unavailable
            };
        }
        let mapped = MappedTexture {
            context: &context,
            resource: &staging_res,
            mapped: mapped_info,
        };

        convert_staging_to_bgra(
            mapped.mapped.pData.cast::<u8>(),
            mapped.mapped.RowPitch as usize,
            copy_w as usize,
            copy_h as usize,
            w as usize,
            h as usize,
            unrotate,
            src_desc.Format,
            found.color_space,
            color_info,
        )
        .map_or(DuplAttempt::Unavailable, DuplAttempt::Image)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unrotate {
    None,
    Rotate90,
    Rotate180,
    Rotate270,
}

#[allow(clippy::too_many_arguments)]
fn compute_source_box(
    src_w: u32,
    src_h: u32,
    desk_w: u32,
    desk_h: u32,
    lx: u32,
    ly: u32,
    w: u32,
    h: u32,
    rotation: DXGI_MODE_ROTATION,
) -> Option<(D3D11_BOX, Unrotate)> {
    match rotation {
        DXGI_MODE_ROTATION_IDENTITY | DXGI_MODE_ROTATION_UNSPECIFIED
            if src_w == desk_w && src_h == desk_h && lx + w <= src_w && ly + h <= src_h =>
        {
            Some((
                D3D11_BOX {
                    left: lx,
                    top: ly,
                    front: 0,
                    right: lx + w,
                    bottom: ly + h,
                    back: 1,
                },
                Unrotate::None,
            ))
        }
        DXGI_MODE_ROTATION_ROTATE180
            if src_w == desk_w && src_h == desk_h && lx + w <= desk_w && ly + h <= desk_h =>
        {
            Some((
                D3D11_BOX {
                    left: desk_w - (lx + w),
                    top: desk_h - (ly + h),
                    front: 0,
                    right: desk_w - lx,
                    bottom: desk_h - ly,
                    back: 1,
                },
                Unrotate::Rotate180,
            ))
        }
        DXGI_MODE_ROTATION_ROTATE90
            if src_w == desk_h && src_h == desk_w && ly + h <= src_w && lx + w <= src_h =>
        {
            Some((
                D3D11_BOX {
                    left: ly,
                    top: desk_w - (lx + w),
                    front: 0,
                    right: ly + h,
                    bottom: desk_w - lx,
                    back: 1,
                },
                Unrotate::Rotate90,
            ))
        }
        DXGI_MODE_ROTATION_ROTATE270
            if src_w == desk_h && src_h == desk_w && ly + h <= src_w && lx + w <= src_h =>
        {
            Some((
                D3D11_BOX {
                    left: desk_h - (ly + h),
                    top: lx,
                    front: 0,
                    right: desk_h - ly,
                    bottom: lx + w,
                    back: 1,
                },
                Unrotate::Rotate270,
            ))
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn convert_staging_to_bgra(
    src_ptr: *const u8,
    row_pitch: usize,
    _copy_w: usize,
    _copy_h: usize,
    out_w: usize,
    out_h: usize,
    unrotate: Unrotate,
    format: DXGI_FORMAT,
    color_space: DXGI_COLOR_SPACE_TYPE,
    color_info: DisplayColorInfo,
) -> Option<IconImage> {
    if src_ptr.is_null() || out_w == 0 || out_h == 0 {
        return None;
    }
    let bytes_per_pixel = match format {
        DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
        DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM => 4,
        _ => return None,
    };

    let inv_sdr = 1.0 / color_info.sdr_scale.max(0.1);
    let sdr_white_nits = color_info.sdr_scale * 80.0;
    let is_pq = color_space == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
    let lut = srgb_lut();

    let mut bgra = vec![0u8; out_w * out_h * 4];
    if unrotate == Unrotate::None
        && format == DXGI_FORMAT_R16G16B16A16_FLOAT
        && (src_ptr as usize).is_multiple_of(std::mem::align_of::<u16>())
        && row_pitch.is_multiple_of(std::mem::align_of::<u16>())
    {
        for (dy, dst_row) in bgra.chunks_exact_mut(out_w * 4).enumerate() {
            // SAFETY: Each source row has `out_w * 4` packed half-floats inside
            // the mapped staging box, and `src_ptr` + `row_pitch` are `u16`-aligned.
            let src_row = unsafe {
                std::slice::from_raw_parts(src_ptr.add(dy * row_pitch).cast::<u16>(), out_w * 4)
            };
            for (halves, dst_px) in src_row
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
            {
                *dst_px =
                    scrgb_pixel_to_bgra_with_lut(halves[0], halves[1], halves[2], inv_sdr, lut);
            }
        }
        return Some(IconImage {
            width: out_w as u32,
            height: out_h as u32,
            bgra,
        });
    }

    for dy in 0..out_h {
        for dx in 0..out_w {
            let (tx, ty) = match unrotate {
                Unrotate::None => (dx, dy),
                Unrotate::Rotate90 => (dy, out_w - 1 - dx),
                Unrotate::Rotate180 => (out_w - 1 - dx, out_h - 1 - dy),
                Unrotate::Rotate270 => (out_h - 1 - dy, dx),
            };
            // SAFETY: `(tx, ty)` lies inside the copied staging box and `row_pitch`
            // is the mapped surface pitch in bytes.
            let pixel_ptr = unsafe { src_ptr.add(ty * row_pitch + tx * bytes_per_pixel) };
            let out_pixel = match format {
                DXGI_FORMAT_R16G16B16A16_FLOAT => {
                    // SAFETY: `pixel_ptr` points to 4 packed `u16` half-floats (RGBA16F).
                    let halves = unsafe { std::slice::from_raw_parts(pixel_ptr.cast::<u16>(), 4) };
                    scrgb_pixel_to_bgra_with_lut(halves[0], halves[1], halves[2], inv_sdr, lut)
                }
                DXGI_FORMAT_R10G10B10A2_UNORM => {
                    // SAFETY: `pixel_ptr` points to one `u32` (R10G10B10A2).
                    let word = unsafe { std::ptr::read_unaligned(pixel_ptr.cast::<u32>()) };
                    if is_pq {
                        pq_bt2020_pixel_to_bgra_with_lut(word, sdr_white_nits, lut)
                    } else {
                        sdr_10bit_pixel_to_bgra(word)
                    }
                }
                DXGI_FORMAT_B8G8R8A8_UNORM => {
                    // SAFETY: `pixel_ptr` points to 4 BGRA bytes.
                    let src = unsafe { std::slice::from_raw_parts(pixel_ptr, 4) };
                    [src[0], src[1], src[2], 255]
                }
                _ => return None,
            };
            let dst_idx = (dy * out_w + dx) * 4;
            bgra[dst_idx..dst_idx + 4].copy_from_slice(&out_pixel);
        }
    }

    Some(IconImage {
        width: out_w as u32,
        height: out_h as u32,
        bgra,
    })
}

fn srgb_lut() -> &'static [u8; SRGB_LUT_MAX + 1] {
    static LUT: OnceLock<[u8; SRGB_LUT_MAX + 1]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0u8; SRGB_LUT_MAX + 1];
        for (i, slot) in table.iter_mut().enumerate() {
            let linear = i as f32 / SRGB_LUT_MAX as f32;
            let srgb = if linear <= 0.003_130_8 {
                12.92 * linear
            } else {
                1.055 * linear.powf(1.0 / 2.4) - 0.055
            };
            *slot = (srgb * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        table
    })
}

#[inline]
fn linear_to_srgb_u8_with_lut(linear: f32, lut: &[u8; SRGB_LUT_MAX + 1]) -> u8 {
    let idx = (linear.clamp(0.0, 1.0) * SRGB_LUT_MAX as f32).round() as usize;
    lut[idx]
}

#[inline]
fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from((bits >> 15) & 1);
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x03FF);
    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign << 31);
        }
        let mut m = mant;
        let mut e = 127 - 14;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        m &= 0x03FF;
        return f32::from_bits((sign << 31) | (e << 23) | (m << 13));
    }
    if exp == 31 {
        return 0.0;
    }
    let e = exp + (127 - 15);
    f32::from_bits((sign << 31) | (e << 23) | (mant << 13))
}

#[inline]
fn map_linear_rgb_to_bgra_with_lut(
    mut r: f32,
    mut g: f32,
    mut b: f32,
    lut: &[u8; SRGB_LUT_MAX + 1],
) -> [u8; 4] {
    r = r.max(0.0);
    g = g.max(0.0);
    b = b.max(0.0);
    let peak = r.max(g).max(b);
    if peak > 1.0 {
        let scale = 1.0 / peak;
        r *= scale;
        g *= scale;
        b *= scale;
    }
    [
        linear_to_srgb_u8_with_lut(b, lut),
        linear_to_srgb_u8_with_lut(g, lut),
        linear_to_srgb_u8_with_lut(r, lut),
        255,
    ]
}

#[inline]
fn scrgb_pixel_to_bgra_with_lut(
    r_bits: u16,
    g_bits: u16,
    b_bits: u16,
    inv_sdr: f32,
    lut: &[u8; SRGB_LUT_MAX + 1],
) -> [u8; 4] {
    let r = f16_to_f32(r_bits) * inv_sdr;
    let g = f16_to_f32(g_bits) * inv_sdr;
    let b = f16_to_f32(b_bits) * inv_sdr;
    map_linear_rgb_to_bgra_with_lut(r, g, b, lut)
}

#[cfg(test)]
#[inline]
fn scrgb_pixel_to_bgra(r_bits: u16, g_bits: u16, b_bits: u16, inv_sdr: f32) -> [u8; 4] {
    scrgb_pixel_to_bgra_with_lut(r_bits, g_bits, b_bits, inv_sdr, srgb_lut())
}

#[inline]
fn pq_to_nits(encoded: f32) -> f32 {
    const M1: f32 = 2610.0 / 16384.0;
    const M2: f32 = 2523.0 / 32.0;
    const C1: f32 = 3424.0 / 4096.0;
    const C2: f32 = 2413.0 / 128.0;
    const C3: f32 = 2392.0 / 128.0;

    let ep = encoded.clamp(0.0, 1.0).powf(1.0 / M2);
    let num = (ep - C1).max(0.0);
    let den = (C2 - C3 * ep).max(1e-7);
    (num / den).powf(1.0 / M1) * 10_000.0
}

#[inline]
fn pq_bt2020_pixel_to_bgra_with_lut(
    word: u32,
    sdr_white_nits: f32,
    lut: &[u8; SRGB_LUT_MAX + 1],
) -> [u8; 4] {
    let inv_sdr_nits = 1.0 / sdr_white_nits.max(1.0);
    let r2020 = pq_to_nits((word & 0x3FF) as f32 / 1023.0) * inv_sdr_nits;
    let g2020 = pq_to_nits(((word >> 10) & 0x3FF) as f32 / 1023.0) * inv_sdr_nits;
    let b2020 = pq_to_nits(((word >> 20) & 0x3FF) as f32 / 1023.0) * inv_sdr_nits;

    let r = 1.6605 * r2020 - 0.5876 * g2020 - 0.0728 * b2020;
    let g = -0.1246 * r2020 + 1.1329 * g2020 - 0.0083 * b2020;
    let b = -0.0182 * r2020 - 0.1006 * g2020 + 1.1187 * b2020;
    map_linear_rgb_to_bgra_with_lut(r, g, b, lut)
}

#[cfg(test)]
#[inline]
fn pq_bt2020_pixel_to_bgra(word: u32, sdr_white_nits: f32) -> [u8; 4] {
    pq_bt2020_pixel_to_bgra_with_lut(word, sdr_white_nits, srgb_lut())
}

#[inline]
fn sdr_10bit_pixel_to_bgra(word: u32) -> [u8; 4] {
    let r = (((word & 0x3FF) * 255 + 511) / 1023) as u8;
    let g = ((((word >> 10) & 0x3FF) * 255 + 511) / 1023) as u8;
    let b = ((((word >> 20) & 0x3FF) * 255 + 511) / 1023) as u8;
    [b, g, r, 255]
}

fn capture_gdi(rect: RECT) -> Option<IconImage> {
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    if width <= 0 || height <= 0 {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative height: top-down rows.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: Every GDI object created here is released before returning, and
    // `bits` points to `width * height * 4` bytes owned by the DIB section
    // while it is alive.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let image = match bitmap {
            Ok(bitmap) if !bits.is_null() => {
                let previous = SelectObject(memory, bitmap.into());
                let copied = BitBlt(
                    memory,
                    0,
                    0,
                    width,
                    height,
                    Some(screen),
                    rect.left,
                    rect.top,
                    SRCCOPY | CAPTUREBLT,
                );
                let image = copied.is_ok().then(|| {
                    let len = (width * height * 4) as usize;
                    let mut bgra = std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
                    // GDI leaves the alpha byte undefined.
                    bgra.as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .for_each(|pixel| pixel[3] = 255);
                    IconImage {
                        width: width as u32,
                        height: height as u32,
                        bgra,
                    }
                });
                SelectObject(memory, previous);
                let _ = DeleteObject(bitmap.into());
                image
            }
            _ => None,
        };
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f32_to_f16_bits(value: f32) -> u16 {
        let bits = value.to_bits();
        let sign = ((bits >> 16) & 0x8000) as u16;
        let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
        let mant = (bits >> 13) & 0x03FF;
        if exp <= 0 {
            sign
        } else if exp >= 31 {
            sign | 0x7C00
        } else {
            sign | ((exp as u16) << 10) | (mant as u16)
        }
    }

    #[test]
    fn f16_decoder_handles_zero_subnormals_normals_and_non_finite() {
        assert_eq!(f16_to_f32(0x0000), 0.0);
        assert_eq!(f16_to_f32(0x3C00), 1.0);
        assert_eq!(f16_to_f32(0x4200), 3.0);
        assert_eq!(f16_to_f32(0xB800), -0.5);
        assert!((f16_to_f32(0x0001) - 2.0f32.powi(-24)).abs() < 1e-10);
        assert_eq!(f16_to_f32(0x7C00), 0.0);
        assert_eq!(f16_to_f32(0x7E00), 0.0);
    }

    #[test]
    fn scrgb_normalizes_by_sdr_white_level_without_washing_out_sdr() {
        // 240 nits SDR white level => sdr_scale = 3.0.
        let inv_sdr = 1.0 / 3.0;
        assert_eq!(scrgb_pixel_to_bgra(0, 0, 0, inv_sdr), [0, 0, 0, 255]);

        let three = f32_to_f16_bits(3.0);
        assert_eq!(
            scrgb_pixel_to_bgra(three, three, three, inv_sdr),
            [255, 255, 255, 255]
        );

        // sRGB #202020 -> linear ~0.0144438 -> scRGB at 240 nits = 0.0433315
        let dark_gray = f32_to_f16_bits(0.014_443_8 * 3.0);
        let dark_px = scrgb_pixel_to_bgra(dark_gray, dark_gray, dark_gray, inv_sdr);
        assert!((i16::from(dark_px[0]) - 32).abs() <= 1, "{dark_px:?}");
        assert_eq!(dark_px[3], 255);

        // sRGB #808080 -> linear ~0.2158605 -> scRGB at 240 nits = 0.6475815
        let mid_gray = f32_to_f16_bits(0.215_860_5 * 3.0);
        let mid_px = scrgb_pixel_to_bgra(mid_gray, mid_gray, mid_gray, inv_sdr);
        assert!((i16::from(mid_px[0]) - 128).abs() <= 1, "{mid_px:?}");

        // HDR highlight (6.0, 3.0, 1.5) -> normalized (2.0, 1.0, 0.5) -> hue-preserved (1.0, 0.5, 0.25).
        let six = f32_to_f16_bits(6.0);
        let one_half = f32_to_f16_bits(1.5);
        let hdr_px = scrgb_pixel_to_bgra(six, three, one_half, inv_sdr);
        assert_eq!(hdr_px[2], 255);
        assert!(hdr_px[1] > 180 && hdr_px[1] < 195, "{hdr_px:?}");
        assert!(hdr_px[0] > 130 && hdr_px[0] < 145, "{hdr_px:?}");

        // Negative wide-gamut channel clamps safely.
        let neg = f32_to_f16_bits(-0.5);
        assert_eq!(
            scrgb_pixel_to_bgra(neg, three, neg, inv_sdr),
            [0, 255, 0, 255]
        );
    }

    #[test]
    fn pq_bt2020_maps_black_and_sdr_white_at_240_nits() {
        assert_eq!(pq_bt2020_pixel_to_bgra(0, 240.0), [0, 0, 0, 255]);

        // Inverse PQ for 240 nits: L = 240 / 10000 = 0.024.
        let l = 0.024f32.powf(2610.0 / 16384.0);
        let pq = ((3424.0 / 4096.0 + (2413.0 / 128.0) * l) / (1.0 + (2392.0 / 128.0) * l))
            .powf(2523.0 / 32.0);
        let q = (pq * 1023.0).round() as u32;
        let word = q | (q << 10) | (q << 20);
        let px = pq_bt2020_pixel_to_bgra(word, 240.0);
        assert!(px[0] >= 253 && px[1] >= 253 && px[2] >= 253, "{px:?}");
        assert_eq!(px[3], 255);
    }

    #[test]
    fn capture_mode_env_parser_defaults_to_auto() {
        assert_eq!(parse_capture_mode(None), CaptureMode::Auto);
        assert_eq!(parse_capture_mode(Some("")), CaptureMode::Auto);
        assert_eq!(parse_capture_mode(Some("auto")), CaptureMode::Auto);
        assert_eq!(parse_capture_mode(Some("GDI")), CaptureMode::Gdi);
        assert_eq!(parse_capture_mode(Some("dxgi")), CaptureMode::Dxgi);
    }

    #[test]
    fn scrgb_fast_path_matches_pixel_helper_with_row_padding() {
        let pixels = [
            [0.0, 0.0, 0.0],
            [3.0, 3.0, 3.0],
            [0.014_443_8 * 3.0, 0.215_860_5 * 3.0, 3.0],
            [6.0, 1.5, 0.0],
        ];
        // 2x2 RGBA16F = 16 bytes of pixel data per row, padded to 24 bytes (12 u16s) per row.
        let mut staging_u16 = [0u16; 24];
        for (i, [r, g, b]) in pixels.iter().enumerate() {
            let row = i / 2;
            let col = i % 2;
            let base = row * 12 + col * 4;
            staging_u16[base] = f32_to_f16_bits(*r);
            staging_u16[base + 1] = f32_to_f16_bits(*g);
            staging_u16[base + 2] = f32_to_f16_bits(*b);
            staging_u16[base + 3] = f32_to_f16_bits(1.0);
        }
        let color_info = DisplayColorInfo {
            hdr_enabled: true,
            wide_color_enforced: true,
            sdr_scale: 3.0,
        };
        // SAFETY: `staging_u16` owns 2 rows of pitch 24 bytes with 2 valid pixels per row.
        let image = unsafe {
            convert_staging_to_bgra(
                staging_u16.as_ptr().cast::<u8>(),
                24,
                2,
                2,
                2,
                2,
                Unrotate::None,
                DXGI_FORMAT_R16G16B16A16_FLOAT,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                color_info,
            )
        };
        let Some(image) = image else {
            panic!("fast path should succeed");
        };
        let inv_sdr = 1.0 / 3.0;
        for (i, [r, g, b]) in pixels.iter().enumerate() {
            let expected = scrgb_pixel_to_bgra(
                f32_to_f16_bits(*r),
                f32_to_f16_bits(*g),
                f32_to_f16_bits(*b),
                inv_sdr,
            );
            assert_eq!(&image.bgra[i * 4..i * 4 + 4], &expected);
        }
    }

    #[test]
    fn release_capture_cache_advances_epoch_without_initializing_d3d() {
        let before = CACHE_EPOCH.load(Ordering::Acquire);
        release_capture_cache();
        let after = CACHE_EPOCH.load(Ordering::Acquire);
        assert!(after > before);
        if let Some(cache) = CACHED_D3D.get() {
            let guard = cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            assert!(guard.is_none());
        }
    }

    #[test]
    fn fallback_logging_logs_once_per_outage_and_resets_after_success() {
        let _ = record_dxgi_outcome(true);
        assert!(record_dxgi_outcome(false));
        assert!(!record_dxgi_outcome(false));
        assert!(!record_dxgi_outcome(false));
        assert!(!record_dxgi_outcome(true));
        assert!(record_dxgi_outcome(false));
    }

    #[test]
    fn rotated_outputs_map_and_unrotate_corners_correctly() {
        // Logical desktop corners (top-left=R, top-right=G, bottom-left=B, bottom-right=W):
        let expected_logical = [
            [0u8, 0, 255, 255],   // (0,0) red
            [0, 255, 0, 255],     // (1,0) green
            [255, 0, 0, 255],     // (0,1) blue
            [255, 255, 255, 255], // (1,1) white
        ];
        let color_info = DisplayColorInfo::default();

        // ROTATE180 keeps src dimensions 10x6 == desk dimensions 10x6.
        let Some((box180, unrot180)) =
            compute_source_box(10, 6, 10, 6, 1, 2, 2, 2, DXGI_MODE_ROTATION_ROTATE180)
        else {
            panic!("180 box");
        };
        assert_eq!(unrot180, Unrotate::Rotate180);
        assert_eq!(
            (box180.left, box180.top, box180.right, box180.bottom),
            (7, 2, 9, 4)
        );
        // Stored 180-rotated inside 2x2 crop: row0=[W, B], row1=[G, R].
        let staged180: [u8; 16] = [
            255, 255, 255, 255, 255, 0, 0, 255, // row 0
            0, 255, 0, 255, 0, 0, 255, 255, // row 1
        ];
        // ROTATE90 (desk 10x6 -> src 6x10), unrotate(dx,dy) = (dy, out_w-1-dx):
        // tx=0,ty=1 -> R; tx=0,ty=0 -> G; tx=1,ty=1 -> B; tx=1,ty=0 -> W => row0=[G, W], row1=[R, B]
        let Some((box90, unrot90)) =
            compute_source_box(6, 10, 10, 6, 1, 2, 2, 2, DXGI_MODE_ROTATION_ROTATE90)
        else {
            panic!("90 box");
        };
        assert_eq!(unrot90, Unrotate::Rotate90);
        assert_eq!(
            (box90.left, box90.top, box90.right, box90.bottom),
            (2, 7, 4, 9)
        );
        let staged90: [u8; 16] = [
            0, 255, 0, 255, 255, 255, 255, 255, // row 0: (0,0)=G, (1,0)=W
            0, 0, 255, 255, 255, 0, 0, 255, // row 1: (0,1)=R, (1,1)=B
        ];
        // ROTATE270 (desk 10x6 -> src 6x10), unrotate(dx,dy) = (out_h-1-dy, dx):
        // (0,0)->(1,0)R, (1,0)->(1,1)G, (0,1)->(0,0)B, (1,1)->(0,1)W => row0=[B, R], row1=[W, G]
        let Some((box270, unrot270)) =
            compute_source_box(6, 10, 10, 6, 1, 2, 2, 2, DXGI_MODE_ROTATION_ROTATE270)
        else {
            panic!("270 box");
        };
        assert_eq!(unrot270, Unrotate::Rotate270);
        assert_eq!(
            (box270.left, box270.top, box270.right, box270.bottom),
            (2, 1, 4, 3)
        );
        let staged270: [u8; 16] = [
            255, 0, 0, 255, 0, 0, 255, 255, // row 0: (0,0)=B, (1,0)=R
            255, 255, 255, 255, 0, 255, 0, 255, // row 1: (0,1)=W, (1,1)=G
        ];

        for (unrotate, bytes) in [
            (unrot180, &staged180),
            (unrot90, &staged90),
            (unrot270, &staged270),
        ] {
            // SAFETY: 2x2 BGRA8 array with tight stride 8 bytes.
            let Some(out) = (unsafe {
                convert_staging_to_bgra(
                    bytes.as_ptr(),
                    8,
                    2,
                    2,
                    2,
                    2,
                    unrotate,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                    color_info,
                )
            }) else {
                panic!("unrotated image");
            };
            assert_eq!(
                out.bgra.as_slice(),
                &[
                    expected_logical[0],
                    expected_logical[1],
                    expected_logical[2],
                    expected_logical[3],
                ]
                .concat(),
                "rotation mismatch for {unrotate:?}"
            );
        }
    }
}
