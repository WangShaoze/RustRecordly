use super::super::ffi::*;
use super::messages::{hint_wndproc, mask_wndproc, sel_wndproc};
use super::{virtual_rect, HINT_HWND, MASK_ALPHA, MASK_HWND, SEL_HWND};
use std::sync::atomic::Ordering;

type WindowProc = unsafe extern "system" fn(HWND, u32, usize, isize) -> isize;

struct RegionWindows {
    mask: HWND,
    selection: HWND,
    hint: HWND,
}

pub(super) fn create() {
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        register_classes(instance);
        let windows = create_windows(instance);
        if windows.mask.is_null() || windows.selection.is_null() || windows.hint.is_null() {
            crate::boot_log("region overlay window create failed");
            return;
        }
        SetLayeredWindowAttributes(windows.mask, 0, MASK_ALPHA, LWA_ALPHA);
        MASK_HWND.store(windows.mask as isize, Ordering::SeqCst);
        SEL_HWND.store(windows.selection as isize, Ordering::SeqCst);
        HINT_HWND.store(windows.hint as isize, Ordering::SeqCst);
    }
}

unsafe fn register_classes(instance: HINSTANCE) {
    let mask_name = wide("RecordlyRegionMask");
    let mask = window_class(instance, mask_name.as_ptr(), mask_wndproc, 0x0000_0000);
    RegisterClassExW(&mask);

    let selection_name = wide("RecordlyRegionSel");
    let selection = WNDCLASSEXW {
        lpsz_class_name: selection_name.as_ptr(),
        lpfn_wndproc: Some(sel_wndproc),
        // 选区边框：亮蓝色（COLORREF = 0x00BBGGRR）
        hbr_background: CreateSolidBrush(0x00F6_823B),
        ..mask
    };
    RegisterClassExW(&selection);

    let hint_name = wide("RecordlyRegionHint");
    let hint = WNDCLASSEXW {
        lpsz_class_name: hint_name.as_ptr(),
        lpfn_wndproc: Some(hint_wndproc),
        // 尺寸标签：深灰蓝底色
        hbr_background: CreateSolidBrush(0x0028_1C16),
        ..mask
    };
    RegisterClassExW(&hint);
}

fn window_class(
    instance: HINSTANCE,
    class_name: *const u16,
    procedure: WindowProc,
    background_color: u32,
) -> WNDCLASSEXW {
    WNDCLASSEXW {
        cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0x0003,
        lpfn_wndproc: Some(procedure),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: instance,
        h_icon: std::ptr::null_mut(),
        h_cursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_CROSS) },
        hbr_background: unsafe { CreateSolidBrush(background_color) },
        lpsz_menu_name: std::ptr::null(),
        lpsz_class_name: class_name,
        h_icon_sm: std::ptr::null_mut(),
    }
}

unsafe fn create_windows(instance: HINSTANCE) -> RegionWindows {
    RegionWindows {
        mask: create_mask(instance),
        selection: create_auxiliary(instance, "RecordlyRegionSel", "Recordly Region Border"),
        hint: create_auxiliary(instance, "RecordlyRegionHint", "Recordly Region Size"),
    }
}

unsafe fn create_mask(instance: HINSTANCE) -> HWND {
    let desktop = virtual_rect();
    CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        wide("RecordlyRegionMask").as_ptr(),
        wide("Recordly Region Mask").as_ptr(),
        WS_POPUP,
        desktop.left,
        desktop.top,
        desktop.width(),
        desktop.height(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        instance,
        std::ptr::null_mut(),
    )
}

unsafe fn create_auxiliary(instance: HINSTANCE, class_name: &str, window_name: &str) -> HWND {
    CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        wide(class_name).as_ptr(),
        wide(window_name).as_ptr(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        instance,
        std::ptr::null_mut(),
    )
}
