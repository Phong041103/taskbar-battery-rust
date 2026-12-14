// Bo comment dong duoi day neu ban muon an cua so terminal den khi chay ban release:
// #![windows_subsystem = "windows"]

mod battery;

use battery::{collect_all_batteries, DeviceBattery};
use std::sync::{Arc, Mutex};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
            GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY,
            CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_LEFT,
            DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD, OUT_DEFAULT_PRECIS, TRANSPARENT,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
        },
        UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
            FindWindowExW, FindWindowW, GetCursorPos, GetWindowRect, MoveWindow, PostQuitMessage,
            RegisterClassW, SetForegroundWindow, SetParent, SetTimer, TrackPopupMenu,
            UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, MF_STRING, MSG, SW_SHOWNA, TPM_BOTTOMALIGN,
            TPM_LEFTALIGN, TPM_RETURNCMD, ULW_ALPHA, WM_DESTROY, WM_RBUTTONUP, WM_TIMER,
            WNDCLASSW, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_VISIBLE,
            DispatchMessageW, GetMessageW, TranslateMessage,
        },
    },
};

const TIMER_REFRESH_ID: usize = 1;
const REFRESH_INTERVAL_MS: u32 = 15_000;
const MENU_REFRESH: usize = 1001;
const MENU_EXIT: usize = 1002;
const WIDGET_HEIGHT: i32 = 36;

struct AppState {
    devices: Arc<Mutex<Vec<DeviceBattery>>>,
}

static mut GLOBAL_STATE: Option<AppState> = None;

fn is_light_taskbar() -> bool {
    unsafe {
        let mut val: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let res = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut _),
            Some(&mut size),
        );
        res.is_ok() && val == 1
    }
}

fn find_taskbar_and_tray() -> Option<(HWND, RECT)> {
    unsafe {
        let taskbar = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        let tray = FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None).ok()?;
        let mut tray_rect = RECT::default();
        GetWindowRect(tray, &mut tray_rect).ok()?;
        Some((taskbar, tray_rect))
    }
}

fn update_widget_display(hwnd: HWND) {
    let devices = unsafe {
        if let Some(state) = &GLOBAL_STATE {
            state.devices.lock().map(|g| g.clone()).unwrap_or_default()
        } else {
            Vec::new()
        }
    };

    let Some((taskbar, tray_rect)) = find_taskbar_and_tray() else {
        return;
    };

    let mut taskbar_rect = RECT::default();
    unsafe {
        let _ = GetWindowRect(taskbar, &mut taskbar_rect);
    }

    // Tao chuoi hien thi: vd "🎧 30%  🖱️ 12%  🎮 64%"
    let text = if devices.is_empty() {
        "🔋 --%".to_string()
    } else {
        devices
            .iter()
            .map(|d| {
                let bolt = if d.is_charging { "⚡" } else { "" };
                format!("{} {}%{}", d.kind.icon(), d.percent, bolt)
            })
            .collect::<Vec<_>>()
            .join("   ")
    };

    let width = ((text.chars().count() as i32) * 11 + 20).max(80);
    let height = WIDGET_HEIGHT;

    let tray_left_in_taskbar = tray_rect.left - taskbar_rect.left;
    let x = (tray_left_in_taskbar - width - 8).max(0);
    let taskbar_h = taskbar_rect.bottom - taskbar_rect.top;
    let y = ((taskbar_h - height) / 2).max(0);

    unsafe {
        let _ = MoveWindow(hwnd, x, y, width, height, false);
        render_layered_text(hwnd, &devices, width, height);
    }
}

unsafe fn render_layered_text(hwnd: HWND, devices: &[DeviceBattery], width: i32, height: i32) {
    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(Some(screen_dc));

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let Ok(hbmp) = CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    else {
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        return;
    };

    let old_bmp = SelectObject(mem_dc, hbmp.into());

    let font = CreateFontW(
        -15,
        0,
        0,
        0,
        FW_SEMIBOLD.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        DEFAULT_PITCH.0 as u32,
        w!("Segoe UI Emoji"),
    );
    let old_font = SelectObject(mem_dc, font.into());
    SetBkMode(mem_dc, TRANSPARENT);

    let light_mode = is_light_taskbar();
    let default_color = if light_mode {
        COLORREF(0x001A1A1A)
    } else {
        COLORREF(0x00F5F5F5)
    };
    let low_color = COLORREF(0x005252FF); // Do (BGR)

    let mut cursor_x = 8;
    if devices.is_empty() {
        SetTextColor(mem_dc, default_color);
        let mut wide: Vec<u16> = "🔋 --%".encode_utf16().collect();
        let mut rc = RECT {
            left: cursor_x,
            top: 0,
            right: width,
            bottom: height,
        };
        DrawTextW(mem_dc, &mut wide, &mut rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
    } else {
        for d in devices {
            let bolt = if d.is_charging { "⚡" } else { "" };
            let segment = format!("{} {}%{}", d.kind.icon(), d.percent, bolt);
            let color = if d.percent <= 15 { low_color } else { default_color };
            SetTextColor(mem_dc, color);

            let mut wide: Vec<u16> = segment.encode_utf16().collect();
            let mut rc = RECT {
                left: cursor_x,
                top: 0,
                right: width,
                bottom: height,
            };
            DrawTextW(mem_dc, &mut wide, &mut rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            cursor_x += (segment.chars().count() as i32) * 10 + 14;
        }
    }

    // Dam bao pixel co text duoc dat alpha = 255 de hien ro tren nen taskbar
    if !bits_ptr.is_null() {
        let len = (width * height) as usize;
        let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u32, len);
        for px in pixels.iter_mut() {
            if (*px & 0x00FF_FFFF) != 0 {
                *px |= 0xFF00_0000;
            }
        }
    }

    let pt_src = POINT { x: 0, y: 0 };
    let size = SIZE { cx: width, cy: height };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };

    let _ = UpdateLayeredWindow(
        hwnd,
        Some(screen_dc),
        None,
        Some(&size),
        Some(mem_dc),
        Some(&pt_src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );

    SelectObject(mem_dc, old_font);
    let _ = DeleteObject(font.into());
    SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(hbmp.into());
    let _ = DeleteDC(mem_dc);
    ReleaseDC(None, screen_dc);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            update_widget_display(hwnd);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            if let Ok(menu) = CreatePopupMenu() {
                let _ = AppendMenuW(menu, MF_STRING, MENU_REFRESH, w!("Làm mới ngay"));
                let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, w!("Thoát"));
                let _ = SetForegroundWindow(hwnd);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                    pt.x,
                    pt.y,
                    None,
                    hwnd,
                    None,
                );
                let _ = DestroyMenu(menu);

                if cmd.0 as usize == MENU_REFRESH {
                    if let Some(state) = &GLOBAL_STATE {
                        let fresh = collect_all_batteries();
                        if let Ok(mut guard) = state.devices.lock() {
                            *guard = fresh;
                        }
                    }
                    update_widget_display(hwnd);
                } else if cmd.0 as usize == MENU_EXIT {
                    PostQuitMessage(0);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() -> windows::core::Result<()> {
    let devices = Arc::new(Mutex::new(collect_all_batteries()));
    unsafe {
        GLOBAL_STATE = Some(AppState {
            devices: Arc::clone(&devices),
        });
    }

    // Luong nen quet pin dinh ky moi 15 giay
    let bg_devices = Arc::clone(&devices);
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(REFRESH_INTERVAL_MS as u64));
        let fresh = collect_all_batteries();
        if let Ok(mut guard) = bg_devices.lock() {
            *guard = fresh;
        }
    });

    unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class_name = w!("TaskbarBatteryRustWidget");

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("TaskbarBatteryWidget"),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            150,
            WIDGET_HEIGHT,
            None,
            None,
            Some(hinstance),
            None,
        )?;

        if let Some((taskbar, _)) = find_taskbar_and_tray() {
            let _ = SetParent(hwnd, Some(taskbar));
        }

        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, SW_SHOWNA);
        update_widget_display(hwnd);
        SetTimer(Some(hwnd), TIMER_REFRESH_ID, REFRESH_INTERVAL_MS, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    Ok(())
}
