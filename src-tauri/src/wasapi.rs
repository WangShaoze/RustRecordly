// ---------------- WASAPI：音频端点名称与麦克风实时峰值 ----------------
//
// 这里只需要少数几个 COM 接口，因此直接声明 ABI，不引入额外的 Windows
// 依赖。枚举使用活动端点（DEVICE_STATE_ACTIVE），麦克风峰值来自
// IAudioMeterInformation::GetPeakValue，后台线程只在电平菜单打开时采样。

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const E_CAPTURE: i32 = 1;
const E_RENDER: i32 = 0;
const DEVICE_STATE_ACTIVE: u32 = 1;
const COINIT_MULTITHREADED: u32 = 0;
const CLSCTX_INPROC_SERVER: u32 = 1;
const STGM_READ: u32 = 0;
const VT_LPWSTR: u16 = 31;
const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
    data1: 0xBCDE0395,
    data2: 0xE52F,
    data3: 0x467C,
    data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
};
const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
    data1: 0xA95664D2,
    data2: 0x9614,
    data3: 0x4F35,
    data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
};
const IID_IAUDIO_METER_INFORMATION: Guid = Guid {
    data1: 0xC02216F6,
    data2: 0x8C67,
    data3: 0x4B5B,
    data4: [0x9D, 0x00, 0xD0, 0x08, 0xE7, 0x3E, 0x00, 0x64],
};
#[repr(C)]
struct PropertyKey {
    fmtid: Guid,
    pid: u32,
}

const PKEY_DEVICE_FRIENDLY_NAME: PropertyKey = PropertyKey {
    fmtid: Guid {
        data1: 0xA45C254E,
        data2: 0xDF1C,
        data3: 0x4EFD,
        data4: [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
    },
    pid: 14,
};

// PROPVARIANT 的联合包含 DECIMAL，因此在 64 位 Windows 上总大小为 24 字节；
// 不能只声明一个指针，否则 GetValue 会写越界。
#[repr(C)]
union PropVariantData {
    pwsz_val: *mut u16,
    size: [u64; 2],
}

#[repr(C)]
struct PropVariant {
    vt: u16,
    reserved1: u16,
    reserved2: u16,
    reserved3: u16,
    data: PropVariantData,
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *const c_void, coinit: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        clsid: *const Guid,
        outer: *mut c_void,
        context: u32,
        iid: *const Guid,
        object: *mut *mut c_void,
    ) -> i32;
    fn PropVariantClear(value: *mut PropVariant) -> i32;
}

struct ComInit {
    uninitialize: bool,
}

impl ComInit {
    fn new() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(ptr::null(), COINIT_MULTITHREADED) };
        if hr >= 0 {
            Ok(Self { uninitialize: true })
        } else if hr == RPC_E_CHANGED_MODE {
            // 调用线程已由其它框架以另一种套间模型初始化，COM 仍可使用。
            Ok(Self {
                uninitialize: false,
            })
        } else {
            Err(format!("COM 初始化失败（0x{:08X}）", hr as u32))
        }
    }
}

impl Drop for ComInit {
    fn drop(&mut self) {
        if self.uninitialize {
            unsafe { CoUninitialize() }
        }
    }
}

struct ComPtr(*mut c_void);

impl Drop for ComPtr {
    fn drop(&mut self) {
        unsafe { release(self.0) }
    }
}

unsafe fn method(object: *mut c_void, index: usize) -> *mut c_void {
    let table = *(object as *mut *mut c_void) as *const *mut c_void;
    *table.add(index)
}

unsafe fn release(object: *mut c_void) {
    if object.is_null() {
        return;
    }
    let release: unsafe extern "system" fn(*mut c_void) -> u32 =
        std::mem::transmute(method(object, 2));
    release(object);
}

fn hresult(context: &str, hr: i32) -> String {
    format!("{context}（0x{:08X}）", hr as u32)
}

unsafe fn friendly_name(device: &ComPtr) -> Option<String> {
    let open_store: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
        std::mem::transmute(method(device.0, 4));
    let mut store = ptr::null_mut();
    if open_store(device.0, STGM_READ, &mut store) < 0 || store.is_null() {
        return None;
    }
    let store = ComPtr(store);
    let get_value: unsafe extern "system" fn(
        *mut c_void,
        *const PropertyKey,
        *mut PropVariant,
    ) -> i32 = std::mem::transmute(method(store.0, 5));
    let mut value: PropVariant = std::mem::zeroed();
    if get_value(store.0, &PKEY_DEVICE_FRIENDLY_NAME, &mut value) < 0 {
        return None;
    }
    let result = if value.vt == VT_LPWSTR && !value.data.pwsz_val.is_null() {
        let mut len = 0usize;
        while len < 1024 && *value.data.pwsz_val.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(value.data.pwsz_val, len));
        if text.trim().is_empty() {
            None
        } else {
            Some(text)
        }
    } else {
        None
    };
    PropVariantClear(&mut value);
    result
}

unsafe fn peak_value(device: &ComPtr) -> Option<f32> {
    let activate: unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        u32,
        *const c_void,
        *mut *mut c_void,
    ) -> i32 = std::mem::transmute(method(device.0, 3));
    let mut meter = ptr::null_mut();
    if activate(
        device.0,
        &IID_IAUDIO_METER_INFORMATION,
        CLSCTX_INPROC_SERVER,
        ptr::null(),
        &mut meter,
    ) < 0
        || meter.is_null()
    {
        return None;
    }
    let meter = ComPtr(meter);
    let get_peak: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32 =
        std::mem::transmute(method(meter.0, 3));
    let mut peak = 0.0f32;
    if get_peak(meter.0, &mut peak) < 0 {
        None
    } else {
        Some(peak.clamp(0.0, 1.0))
    }
}

/// 枚举活动音频端点；capture=true 时同时读取每个端点的实时峰值。
fn enumerate(flow: i32, with_levels: bool) -> Result<Vec<(String, f32)>, String> {
    let _com = ComInit::new()?;
    unsafe {
        let mut enumerator = ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_MM_DEVICE_ENUMERATOR,
            ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IMM_DEVICE_ENUMERATOR,
            &mut enumerator,
        );
        if hr < 0 || enumerator.is_null() {
            return Err(hresult("创建音频端点枚举器失败", hr));
        }
        let enumerator = ComPtr(enumerator);
        let enum_endpoints: unsafe extern "system" fn(
            *mut c_void,
            i32,
            u32,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(method(enumerator.0, 3));
        let mut collection = ptr::null_mut();
        let hr = enum_endpoints(enumerator.0, flow, DEVICE_STATE_ACTIVE, &mut collection);
        if hr < 0 || collection.is_null() {
            return Err(hresult("枚举音频端点失败", hr));
        }
        let collection = ComPtr(collection);
        let get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
            std::mem::transmute(method(collection.0, 3));
        let item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(method(collection.0, 4));
        let mut count = 0u32;
        if get_count(collection.0, &mut count) < 0 {
            return Err("读取音频端点数量失败".to_owned());
        }
        let mut result = Vec::new();
        for index in 0..count {
            let mut device = ptr::null_mut();
            if item(collection.0, index, &mut device) < 0 || device.is_null() {
                continue;
            }
            let device = ComPtr(device);
            let Some(name) = friendly_name(&device) else {
                continue;
            };
            let level = if with_levels {
                peak_value(&device).unwrap_or(0.0)
            } else {
                0.0
            };
            result.push((name, level));
        }
        Ok(result)
    }
}

static LEVELS: OnceLock<Mutex<HashMap<String, f32>>> = OnceLock::new();
static METER_ACTIVE: AtomicBool = AtomicBool::new(false);
static METER_STARTED: OnceLock<()> = OnceLock::new();

fn levels_map() -> &'static Mutex<HashMap<String, f32>> {
    LEVELS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn meter_loop() {
    let mut last_error = String::new();
    loop {
        if METER_ACTIVE.load(Ordering::Relaxed) {
            match enumerate(E_CAPTURE, true) {
                Ok(devices) => {
                    let mut levels = levels_map().lock().unwrap();
                    levels.clear();
                    levels.extend(devices);
                    last_error.clear();
                }
                Err(e) => {
                    if e != last_error {
                        crate::boot_log(&format!("WASAPI level metering failed: {e}"));
                        last_error = e;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(80));
        } else {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

/// 麦克风菜单打开时启动采样，关闭后休眠，避免常驻枚举设备。
pub(crate) fn set_meter_active(active: bool) {
    METER_ACTIVE.store(active, Ordering::Relaxed);
    if active {
        METER_STARTED.get_or_init(|| {
            std::thread::spawn(meter_loop);
        });
    }
}

fn normalized(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn parenthetical_signature(name: &str) -> Option<String> {
    let (start, open) = name
        .char_indices()
        .rev()
        .find(|(_, c)| *c == '(' || *c == '（')?;
    let (end, _) = name
        .char_indices()
        .rev()
        .find(|(_, c)| *c == ')' || *c == '）')?;
    let content_start = start + open.len_utf8();
    if end < content_start {
        return None;
    }
    let value = normalized(&name[content_start..end]);
    if value.len() >= 3 {
        Some(value)
    } else {
        None
    }
}

/// dshow 与 WASAPI 的设备名通常一致；少数驱动会在括号中保留共同的声卡标识。
pub(crate) fn device_names_match(a: &str, b: &str) -> bool {
    let na = normalized(a);
    let nb = normalized(b);
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    na == nb
        || na.contains(&nb)
        || nb.contains(&na)
        || match (parenthetical_signature(a), parenthetical_signature(b)) {
            (Some(a), Some(b)) => a == b || a.contains(&b) || b.contains(&a),
            _ => false,
        }
}

pub(crate) fn level_for(device: &str) -> f32 {
    let levels = levels_map().lock().unwrap();
    levels
        .get(device)
        .copied()
        .or_else(|| {
            levels
                .iter()
                .find(|(name, _)| device_names_match(name, device))
                .map(|(_, level)| *level)
        })
        .unwrap_or(0.0)
}

/// 系统声音菜单中的输出设备（WASAPI eRender 活动端点友好名）。
pub(crate) fn output_devices() -> Vec<String> {
    match enumerate(E_RENDER, false) {
        Ok(devices) => {
            let mut names = Vec::new();
            for (name, _) in devices {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            names
        }
        Err(e) => {
            crate::boot_log(&format!("WASAPI output enumeration failed: {e}"));
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{device_names_match, enumerate, E_CAPTURE, E_RENDER};

    #[test]
    fn enumerates_active_audio_endpoints() {
        let render = enumerate(E_RENDER, false);
        assert!(render.is_ok(), "输出端点枚举失败：{render:?}");
        let capture = enumerate(E_CAPTURE, true);
        assert!(capture.is_ok(), "输入端点枚举失败：{capture:?}");
    }

    #[test]
    fn matches_dshow_and_wasapi_names() {
        assert!(device_names_match(
            "麦克风 (Realtek(R) Audio)",
            "麦克风 (Realtek(R) Audio)"
        ));
        assert!(device_names_match(
            "立体声混音 (Realtek Audio)",
            "扬声器 (Realtek Audio)"
        ));
        assert!(!device_names_match("USB Microphone", "Realtek Audio"));
    }
}
