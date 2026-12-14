use std::collections::HashSet;
use windows::{
    core::{GUID, PWSTR},
    Devices::{
        Bluetooth::{
            BluetoothConnectionStatus, BluetoothLEDevice,
            GenericAttributeProfile::{
                GattCharacteristicUuids, GattCommunicationStatus, GattServiceUuids,
            },
        },
        Enumeration::DeviceInformation,
    },
    Gaming::Input::Gamepad,
    Storage::Streams::DataReader,
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::{
                SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
                SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT, SP_DEVINFO_DATA,
            },
            Properties::{
                DEVPKEY_Device_FriendlyName, DEVPKEY_NAME, DEVPROPTYPE, DEVPROP_TYPE_BOOLEAN,
                DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING,
            },
        },
        Foundation::{DEVPROPKEY, ERROR_INSUFFICIENT_BUFFER, GetLastError},
    },
};

// DEVPKEY_Device_BatteryPercentage: {104EA319-6EE2-4701-BD47-8DDBF425BBE5}, pid = 2
const DEVPKEY_BATTERY_PERCENTAGE: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};

// DEVPKEY_Device_IsConnected: {83DA6326-97A6-4088-9453-A1923F573B29}, pid = 15
const DEVPKEY_IS_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29),
    pid: 15,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeviceKind {
    Headset,
    Mouse,
    Keyboard,
    Gamepad,
    Other,
}

impl DeviceKind {
    pub fn icon(self) -> &'static str {
        match self {
            DeviceKind::Headset => "🎧",
            DeviceKind::Mouse => "🖱️",
            DeviceKind::Keyboard => "⌨️",
            DeviceKind::Gamepad => "🎮",
            DeviceKind::Other => "🔋",
        }
    }

    pub fn from_name(name: &str) -> Self {
        let lower = name.to_lowercase();
        if lower.contains("airpods")
            || lower.contains("buds")
            || lower.contains("headset")
            || lower.contains("headphone")
            || lower.contains("wh-")
            || lower.contains("wf-")
            || lower.contains("ear")
            || lower.contains("audio")
        {
            DeviceKind::Headset
        } else if lower.contains("mouse") || lower.contains("chuột") {
            DeviceKind::Mouse
        } else if lower.contains("keyboard") || lower.contains("keychron") || lower.contains("mx keys") {
            DeviceKind::Keyboard
        } else if lower.contains("controller")
            || lower.contains("gamepad")
            || lower.contains("xbox")
            || lower.contains("dualsense")
            || lower.contains("dualshock")
        {
            DeviceKind::Gamepad
        } else {
            DeviceKind::Other
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeviceBattery {
    pub name: String,
    pub kind: DeviceKind,
    pub percent: u8,
    pub is_charging: bool,
}

pub fn collect_all_batteries() -> Vec<DeviceBattery> {
    let mut results = Vec::new();
    let mut seen_names = HashSet::new();

    // 1. Tay cam Xbox / XInput
    for item in read_xbox_controllers() {
        let key = item.name.to_lowercase();
        if seen_names.insert(key) {
            results.push(item);
        }
    }

    // 2. Thiet bi Classic Bluetooth (AirPods, tai nghe...) qua SetupAPI
    for item in read_classic_bluetooth_devices() {
        let key = item.name.to_lowercase();
        if seen_names.insert(key) {
            results.push(item);
        }
    }

    // 3. Thiet bi Bluetooth LE qua GATT Battery Service (0x180F)
    for item in read_ble_devices() {
        let key = item.name.to_lowercase();
        if seen_names.insert(key) {
            results.push(item);
        }
    }

    results.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.name.cmp(&b.name)));
    results
}

fn read_xbox_controllers() -> Vec<DeviceBattery> {
    let mut list = Vec::new();
    let Ok(gamepads) = Gamepad::Gamepads() else {
        return list;
    };

    for (idx, gp) in gamepads.into_iter().enumerate() {
        let Ok(report) = gp.TryGetBatteryReport() else {
            continue;
        };

        let rem = report.RemainingCapacityInMilliwattHours().ok().and_then(|r| r.Value().ok());
        let full = report.FullChargeCapacityInMilliwattHours().ok().and_then(|r| r.Value().ok());

        if let (Some(rem_val), Some(full_val)) = (rem, full) {
            if full_val > 0 {
                let pct = ((rem_val as f64 / full_val as f64) * 100.0).round().clamp(0.0, 100.0) as u8;
                let status = report.Status().ok();
                let is_charging = matches!(
                    status,
                    Some(windows::System::Power::BatteryStatus::Charging)
                );
                list.push(DeviceBattery {
                    name: format!("Xbox Controller #{}", idx + 1),
                    kind: DeviceKind::Gamepad,
                    percent: pct,
                    is_charging,
                });
            }
        }
    }

    list
}

fn read_classic_bluetooth_devices() -> Vec<DeviceBattery> {
    let mut list = Vec::new();

    unsafe {
        let Ok(hdevinfo) = SetupDiGetClassDevsW(
            None,
            Some(windows::core::w!("BTHENUM")),
            None,
            DIGCF_ALLCLASSES | DIGCF_PRESENT,
        ) else {
            return list;
        };

        let mut index = 0;
        let mut dev_info = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };

        while SetupDiEnumDeviceInfo(hdevinfo, index, &mut dev_info).is_ok() {
            index += 1;

            // Kiem tra thiet bi co dang ket noi khong
            if !get_devprop_bool(hdevinfo, &dev_info, &DEVPKEY_IS_CONNECTED).unwrap_or(false) {
                continue;
            }

            if let Some(pct) = get_devprop_byte(hdevinfo, &dev_info, &DEVPKEY_BATTERY_PERCENTAGE) {
                let name = get_devprop_string(hdevinfo, &dev_info, &DEVPKEY_Device_FriendlyName)
                    .or_else(|| get_devprop_string(hdevinfo, &dev_info, &DEVPKEY_NAME))
                    .unwrap_or_else(|| "Bluetooth Device".to_string());

                list.push(DeviceBattery {
                    kind: DeviceKind::from_name(&name),
                    name,
                    percent: pct.min(100),
                    is_charging: false,
                });
            }
        }

        let _ = SetupDiDestroyDeviceInfoList(hdevinfo);
    }

    list
}

fn read_ble_devices() -> Vec<DeviceBattery> {
    let mut list = Vec::new();

    let Ok(selector) =
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)
    else {
        return list;
    };

    let Ok(async_op) = DeviceInformation::FindAllAsyncAqsFilter(&selector) else {
        return list;
    };
    let Ok(devices) = async_op.get() else {
        return list;
    };

    let Ok(batt_svc_uuid) = GattServiceUuids::Battery() else {
        return list;
    };
    let Ok(batt_char_uuid) = GattCharacteristicUuids::BatteryLevel() else {
        return list;
    };

    for info in devices {
        let Ok(id) = info.Id() else { continue };
        let Ok(name_h) = info.Name() else { continue };
        let name = name_h.to_string_lossy();

        let Ok(ble_op) = BluetoothLEDevice::FromIdAsync(&id) else {
            continue;
        };
        let Ok(ble_dev) = ble_op.get() else {
            continue;
        };

        let Ok(svc_op) = ble_dev.GetGattServicesForUuidAsync(batt_svc_uuid) else {
            continue;
        };
        let Ok(svc_res) = svc_op.get() else {
            continue;
        };
        if svc_res.Status().ok() != Some(GattCommunicationStatus::Success) {
            continue;
        }
        let Ok(services) = svc_res.Services() else {
            continue;
        };

        for svc in services {
            let Ok(char_op) = svc.GetCharacteristicsForUuidAsync(batt_char_uuid) else {
                continue;
            };
            let Ok(char_res) = char_op.get() else {
                continue;
            };
            if char_res.Status().ok() != Some(GattCommunicationStatus::Success) {
                continue;
            }
            let Ok(chars) = char_res.Characteristics() else {
                continue;
            };

            for ch in chars {
                let Ok(read_op) = ch.ReadValueAsync() else {
                    continue;
                };
                let Ok(read_res) = read_op.get() else {
                    continue;
                };
                if read_res.Status().ok() != Some(GattCommunicationStatus::Success) {
                    continue;
                }
                if let Ok(buf) = read_res.Value() {
                    if let Ok(reader) = DataReader::FromBuffer(&buf) {
                        if let Ok(pct) = reader.ReadByte() {
                            list.push(DeviceBattery {
                                kind: DeviceKind::from_name(&name),
                                name: name.clone(),
                                percent: pct.min(100),
                                is_charging: false,
                            });
                            break;
                        }
                    }
                }
            }
        }
    }

    list
}

unsafe fn get_devprop_byte(
    hdevinfo: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
    dev_info: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<u8> {
    let mut prop_type = DEVPROPTYPE::default();
    let mut buf = [0u8; 4];
    let mut required = 0u32;

    if SetupDiGetDevicePropertyW(
        hdevinfo,
        dev_info,
        key,
        &mut prop_type,
        Some(&mut buf),
        Some(&mut required),
        0,
    )
    .is_ok()
        && prop_type == DEVPROP_TYPE_BYTE
        && required >= 1
    {
        return Some(buf[0]);
    }
    None
}

unsafe fn get_devprop_bool(
    hdevinfo: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
    dev_info: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<bool> {
    let mut prop_type = DEVPROPTYPE::default();
    let mut buf = [0u8; 4];
    let mut required = 0u32;

    if SetupDiGetDevicePropertyW(
        hdevinfo,
        dev_info,
        key,
        &mut prop_type,
        Some(&mut buf),
        Some(&mut required),
        0,
    )
    .is_ok()
        && prop_type == DEVPROP_TYPE_BOOLEAN
        && required >= 1
    {
        return Some(buf[0] != 0);
    }
    None
}

unsafe fn get_devprop_string(
    hdevinfo: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
    dev_info: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<String> {
    let mut prop_type = DEVPROPTYPE::default();
    let mut required = 0u32;

    let _ = SetupDiGetDevicePropertyW(
        hdevinfo,
        dev_info,
        key,
        &mut prop_type,
        None,
        Some(&mut required),
        0,
    );

    if GetLastError() != ERROR_INSUFFICIENT_BUFFER || required == 0 {
        return None;
    }

    let mut buf = vec![0u8; required as usize];
    if SetupDiGetDevicePropertyW(
        hdevinfo,
        dev_info,
        key,
        &mut prop_type,
        Some(&mut buf),
        Some(&mut required),
        0,
    )
    .is_ok()
        && prop_type == DEVPROP_TYPE_STRING
    {
        let u16_slice = std::slice::from_raw_parts(buf.as_ptr() as *const u16, buf.len() / 2);
        let pwstr = PWSTR(u16_slice.as_ptr() as *mut u16);
        return pwstr.to_string().ok().filter(|s| !s.is_empty());
    }
    None
}
