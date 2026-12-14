# taskbar-battery-rust

Tiện ích nhỏ gọn viết bằng Rust giúp hiển thị phần trăm pin của **thiết bị Bluetooth** (tai nghe, chuột, bàn phím) và **tay cầm Xbox** trực tiếp trên thanh Taskbar Windows 11 (bên trái khay hệ thống).

## Yêu cầu môi trường (trên Windows 11)

1. **Rust (stable):** Tải và cài từ [rustup.rs](https://rustup.rs/).
2. **Visual Studio C++ Build Tools (MSVC):** Khi cài đặt, tích chọn **Desktop development with C++** (bao gồm MSVC và Windows SDK).

## Cách chạy thử & biên dịch

Mở PowerShell hoặc Terminal tại thư mục giải nén `taskbar-battery-rust` và chạy:

```powershell
# Chạy thử ở chế độ debug (có log kiểm tra)
cargo run

# Biên dịch ra file .exe tối ưu dung lượng (nằm ở target\release\taskbar-battery-rust.exe)
cargo build --release
```

## Tính năng có sẵn trong bộ mã nguồn

- **Tay cầm Xbox:** Đọc dung lượng pin chính xác (mWh) và trạng thái đang sạc qua `Windows.Gaming.Input`.
- **Thiết bị Bluetooth LE (chuột, bàn phím, tay cầm BLE):** Đọc qua GATT Battery Service (`0x180F` / `0x2A19`).
- **Tai nghe Classic Bluetooth (AirPods, Sony, Galaxy Buds...):** Đọc thuộc tính pin mà Windows lưu qua SetupAPI (`DEVPKEY_Device_BatteryPercentage`).
- **Giao diện Taskbar Windows 11:** Tự động bám sát bên trái khay hệ thống (`TrayNotifyWnd`), tự đổi màu chữ theo Dark/Light mode của Windows và tô đỏ khi pin ≤ 15%.
- **Menu chuột phải:** Nhấp chuột phải vào cụm % pin trên taskbar để chọn **Làm mới ngay (Refresh)** hoặc **Thoát (Exit)**.
"# taskbar-battery-rust" 
