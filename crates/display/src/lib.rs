//! Display capability detection: HDR state, luminance, SDR white level.
//! Re-query on `WM_DISPLAYCHANGE` and whenever the game moves to another monitor.
#![cfg(windows)]

use windows::core::{Interface, Result};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LUID};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;

/// Fallback SDR white when the query fails (Windows' own default is 80–240).
pub const FALLBACK_SDR_WHITE_NITS: f32 = 200.0;

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub hmonitor: isize,
    /// GDI device name, e.g. `\\.\DISPLAY1`.
    pub device_name: String,
    pub hdr_active: bool,
    /// The panel looks HDR-capable (≥ 10 bpc and MaxLuminance > 400), advisory.
    pub hdr_capable_hint: bool,
    pub bits_per_color: u32,
    pub max_luminance: f32,
    pub max_full_frame_luminance: f32,
    pub min_luminance: f32,
    /// Windows "SDR content brightness" in nits (meaningful when HDR is on).
    pub sdr_white_nits: f32,
    pub sdr_white_from_os: bool,
    pub adapter_luid: i64,
    pub adapter_name: String,
}

pub fn monitor_for_window(hwnd: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }
}

fn wide_to_string(w: &[u16]) -> String {
    let n = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..n])
}

fn luid_i64(l: LUID) -> i64 {
    ((l.HighPart as i64) << 32) | l.LowPart as i64
}

/// GDI device name of a monitor.
pub fn monitor_device_name(hmon: HMONITOR) -> String {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
            wide_to_string(&info.szDevice)
        } else {
            String::new()
        }
    }
}

/// Find the DXGI adapter + output that drive `hmon`. A fresh factory is created
/// each time so HDR on/off changes are picked up (DXGI caches output state).
pub fn find_output(hmon: HMONITOR) -> Result<Option<(IDXGIAdapter1, IDXGIOutput6)>> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            let mut j = 0;
            while let Ok(output) = adapter.EnumOutputs(j) {
                if let Ok(desc) = output.GetDesc() {
                    if desc.Monitor == hmon {
                        if let Ok(o6) = output.cast::<IDXGIOutput6>() {
                            return Ok(Some((adapter, o6)));
                        }
                    }
                }
                j += 1;
            }
            i += 1;
        }
        Ok(None)
    }
}

/// DisplayConfig target (adapter + target id) of the display with GDI name
/// `device_name`, e.g. `\\.\DISPLAY1`.
fn find_target(device_name: &str) -> Option<(LUID, u32)> {
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut np,
            paths.as_mut_ptr(),
            &mut nm,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        for path in &paths[..np as usize] {
            let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            src.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            src.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            src.header.adapterId = path.sourceInfo.adapterId;
            src.header.id = path.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut src.header) != 0 {
                continue;
            }
            if wide_to_string(&src.viewGdiDeviceName).eq_ignore_ascii_case(device_name) {
                return Some((path.targetInfo.adapterId, path.targetInfo.id));
            }
        }
        None
    }
}

/// `DISPLAYCONFIG_SDR_WHITE_LEVEL` for the display with GDI name `device_name`.
pub fn sdr_white_nits(device_name: &str) -> Option<f32> {
    let (adapter, id) = find_target(device_name)?;
    unsafe {
        let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
        white.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL;
        white.header.size = std::mem::size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32;
        white.header.adapterId = adapter;
        white.header.id = id;
        if DisplayConfigGetDeviceInfo(&mut white.header) != 0 {
            return None;
        }
        Some(white.SDRWhiteLevel as f32 / 1000.0 * 80.0)
    }
}

/// Windows "advanced colour" (HDR) state of a display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HdrState {
    /// The display and driver support HDR (Windows shows the "Use HDR" switch).
    pub supported: bool,
    /// Windows HDR is currently on.
    pub enabled: bool,
    /// HDR is blocked by policy or the driver.
    pub force_disabled: bool,
}

/// Query HDR support/state (`DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO`).
pub fn hdr_state(device_name: &str) -> Option<HdrState> {
    let (adapter, id) = find_target(device_name)?;
    unsafe {
        let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        info.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        info.header.adapterId = adapter;
        info.header.id = id;
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return None;
        }
        // Bit 0 advancedColorSupported, bit 1 advancedColorEnabled,
        // bit 2 wideColorEnforced, bit 3 advancedColorForceDisabled.
        let v = info.Anonymous.value;
        Some(HdrState {
            supported: v & 1 != 0,
            enabled: v & 2 != 0,
            force_disabled: v & 8 != 0,
        })
    }
}

/// Turn Windows HDR on or off for one display, the same switch as
/// Settings > Display > Use HDR (`DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE`).
/// No admin rights needed. Returns an error text for the UI on failure.
pub fn set_hdr(device_name: &str, enable: bool) -> std::result::Result<(), String> {
    let (adapter, id) =
        find_target(device_name).ok_or_else(|| format!("display {device_name} not found"))?;
    let st = hdr_state(device_name).unwrap_or_default();
    if enable && !st.supported {
        return Err("this display doesn't support HDR".into());
    }
    if enable && st.force_disabled {
        return Err("HDR is blocked for this display by Windows or the graphics driver".into());
    }
    unsafe {
        let mut set = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE::default();
        set.header.r#type = DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE;
        set.header.size = std::mem::size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32;
        set.header.adapterId = adapter;
        set.header.id = id;
        set.Anonymous.value = enable as u32; // bit 0: enableAdvancedColor
        let r = DisplayConfigSetDeviceInfo(&set.header);
        if r != 0 {
            return Err(format!("Windows refused the change (error {r})"));
        }
    }
    Ok(())
}

/// Query everything about the monitor showing `hwnd`.
pub fn query_for_window(hwnd: HWND) -> DisplayInfo {
    query_monitor(monitor_for_window(hwnd))
}

pub fn query_monitor(hmon: HMONITOR) -> DisplayInfo {
    let device_name = monitor_device_name(hmon);
    let mut info = DisplayInfo {
        hmonitor: hmon.0 as isize,
        device_name: device_name.clone(),
        hdr_active: false,
        hdr_capable_hint: false,
        bits_per_color: 8,
        max_luminance: 0.0,
        max_full_frame_luminance: 0.0,
        min_luminance: 0.0,
        sdr_white_nits: FALLBACK_SDR_WHITE_NITS,
        sdr_white_from_os: false,
        adapter_luid: 0,
        adapter_name: String::new(),
    };
    match find_output(hmon) {
        Ok(Some((adapter, output))) => unsafe {
            if let Ok(d) = output.GetDesc1() {
                info.hdr_active = d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
                info.bits_per_color = d.BitsPerColor;
                info.max_luminance = d.MaxLuminance;
                info.max_full_frame_luminance = d.MaxFullFrameLuminance;
                info.min_luminance = d.MinLuminance;
                info.hdr_capable_hint =
                    info.hdr_active || (d.BitsPerColor >= 10 && d.MaxLuminance > 400.0);
            }
            if let Ok(ad) = adapter.GetDesc1() {
                info.adapter_luid = luid_i64(ad.AdapterLuid);
                info.adapter_name = wide_to_string(&ad.Description);
            }
        },
        Ok(None) => tracing::warn!("no DXGI output found for monitor {device_name}"),
        Err(e) => tracing::warn!("DXGI enumeration failed: {e}"),
    }
    if let Some(st) = hdr_state(&device_name) {
        info.hdr_capable_hint = st.supported && !st.force_disabled;
        info.hdr_active = info.hdr_active || st.enabled;
    }
    if let Some(n) = sdr_white_nits(&device_name) {
        info.sdr_white_nits = n;
        info.sdr_white_from_os = true;
    } else {
        tracing::warn!("SDR white level query failed for {device_name}; using fallback");
    }
    info
}

/// Windows build number (e.g. 19041, 22631) via `RtlGetVersion` (not shimmed).
pub fn windows_build() -> u32 {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut v = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = RtlGetVersion(&mut v);
    }
    v.dwBuildNumber
}

/// Feature gates by build (brief §3: degrade gracefully).
pub mod builds {
    /// Windows 10 2004: WDA_EXCLUDEFROMCAPTURE, IsCursorCaptureEnabled.
    pub const WIN10_2004: u32 = 19041;
    /// IsBorderRequired (Server 2022 / Windows 11).
    pub const BORDER_OPTIONAL: u32 = 20348;
}
