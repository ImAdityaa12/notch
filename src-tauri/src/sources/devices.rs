//! Bluetooth audio devices connecting and disconnecting (headphones,
//! earbuds, speakers), from a device watcher over paired Bluetooth devices,
//! so nothing polls. Battery level is read when Windows has it: hands-free
//! devices report it on one of the devices in their container.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::{
    core::{Interface, Result, GUID, HSTRING},
    Devices::Enumeration::{
        DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher,
    },
    Foundation::{IPropertyValue, TypedEventHandler},
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};
use windows_collections::{IIterable, IMapView};

use crate::{bus::publish, settings};

/// Bluetooth classic association endpoints that are paired.
const AQS: &str = "System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const MAJOR: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";
/// DEVPKEY_Bluetooth_Battery.
const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
/// Class of device: audio and video.
const AUDIO_VIDEO: u32 = 4;

#[derive(Clone)]
struct Dev {
    name: String,
    connected: bool,
    audio: bool,
    container: Option<GUID>,
    battery: Option<u8>,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct DeviceView {
    id: String,
    name: String,
    battery: Option<u8>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Change {
    id: String,
    name: String,
    connected: bool,
    battery: Option<u8>,
}

struct Shared {
    app: AppHandle,
    devices: Mutex<HashMap<String, Dev>>,
    /// Changes are announced only after the first enumeration, so devices
    /// already connected at launch do not raise an alert.
    ready: Mutex<bool>,
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("devices", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        match watch(app) {
            // Keep the watcher alive for the life of the app.
            Ok(_watcher) => loop {
                thread::sleep(Duration::from_secs(3600));
            },
            Err(e) => eprintln!("devices source stopped: {e}"),
        }
    });
}

fn watch(app: AppHandle) -> Result<DeviceWatcher> {
    let props: IIterable<HSTRING> =
        vec![HSTRING::from(CONNECTED), HSTRING::from(MAJOR), HSTRING::from(CONTAINER)].into();
    let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from(AQS),
        &props,
        DeviceInformationKind::AssociationEndpoint,
    )?;
    let shared = Arc::new(Shared {
        app,
        devices: Mutex::new(HashMap::new()),
        ready: Mutex::new(false),
    });

    let s = shared.clone();
    watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, info| {
        if let Some(info) = info.as_ref() {
            let id = info.Id()?.to_string();
            let props = info.Properties()?;
            let dev = Dev {
                name: info.Name()?.to_string(),
                connected: get_bool(&props, CONNECTED).unwrap_or(false),
                audio: get_u32(&props, MAJOR).is_none_or(|m| m == AUDIO_VIDEO),
                container: get_guid(&props, CONTAINER),
                battery: None,
            };
            let was = s.devices.lock().unwrap().insert(id.clone(), dev.clone());
            if dev.connected && was.is_none_or(|w| !w.connected) {
                changed(&s, &id, &dev);
            }
        }
        Ok(())
    }))?;

    let s = shared.clone();
    watcher.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(
        move |_, update| {
            if let Some(update) = update.as_ref() {
                let id = update.Id()?.to_string();
                let props = update.Properties()?;
                let Some(connected) = get_bool(&props, CONNECTED) else { return Ok(()) };
                let dev = {
                    let mut map = s.devices.lock().unwrap();
                    let Some(dev) = map.get_mut(&id) else { return Ok(()) };
                    if dev.connected == connected {
                        return Ok(());
                    }
                    dev.connected = connected;
                    if !connected {
                        dev.battery = None;
                    }
                    dev.clone()
                };
                changed(&s, &id, &dev);
            }
            Ok(())
        },
    ))?;

    let s = shared.clone();
    watcher.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(
        move |_, update| {
            if let Some(update) = update.as_ref() {
                s.devices.lock().unwrap().remove(&update.Id()?.to_string());
                send(&s);
            }
            Ok(())
        },
    ))?;

    let s = shared.clone();
    watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
        *s.ready.lock().unwrap() = true;
        send(&s);
        Ok(())
    }))?;

    watcher.Start()?;
    Ok(watcher)
}

fn changed(s: &Arc<Shared>, id: &str, dev: &Dev) {
    if !dev.audio {
        return;
    }
    send(s);
    let ready = *s.ready.lock().unwrap();
    if ready && settings::enabled(&s.app, |m| m.devices) {
        let _ = s.app.emit(
            "devices://change",
            Change { id: id.into(), name: dev.name.clone(), connected: dev.connected, battery: None },
        );
    }
    // Battery level shows up a moment after the device connects.
    if dev.connected {
        if let Some(container) = dev.container {
            let (s, id) = (s.clone(), id.to_string());
            thread::spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                for wait in [1, 3, 8] {
                    thread::sleep(Duration::from_secs(wait));
                    if let Some(level) = battery(container) {
                        if let Some(d) = s.devices.lock().unwrap().get_mut(&id) {
                            d.battery = Some(level);
                        }
                        send(&s);
                        break;
                    }
                }
            });
        }
    }
}

/// Connected audio devices, for the System tab and the alert.
fn send(s: &Shared) {
    let list: Vec<DeviceView> = s
        .devices
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, d)| d.connected && d.audio)
        .map(|(id, d)| DeviceView { id: id.clone(), name: d.name.clone(), battery: d.battery })
        .collect();
    publish(&s.app, "devices://list", &list);
}

fn battery(container: GUID) -> Option<u8> {
    let aqs = format!("System.Devices.ContainerId:=\"{{{container:?}}}\"");
    let props: IIterable<HSTRING> = vec![HSTRING::from(BATTERY)].into();
    let found = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from(aqs),
        &props,
        DeviceInformationKind::Device,
    )
    .ok()?
    .join()
    .ok()?;
    for info in found {
        if let Ok(p) = info.Properties() {
            if let Some(v) = get_u32(&p, BATTERY) {
                return Some(v.min(100) as u8);
            }
        }
    }
    None
}

fn value(props: &IMapView<HSTRING, windows::core::IInspectable>, key: &str) -> Option<IPropertyValue> {
    let k = HSTRING::from(key);
    if !props.HasKey(&k).ok()? {
        return None;
    }
    props.Lookup(&k).ok()?.cast::<IPropertyValue>().ok()
}

fn get_bool(props: &IMapView<HSTRING, windows::core::IInspectable>, key: &str) -> Option<bool> {
    value(props, key)?.GetBoolean().ok()
}

fn get_u32(props: &IMapView<HSTRING, windows::core::IInspectable>, key: &str) -> Option<u32> {
    let v = value(props, key)?;
    v.GetUInt32().ok().or_else(|| v.GetUInt8().ok().map(u32::from))
}

fn get_guid(props: &IMapView<HSTRING, windows::core::IInspectable>, key: &str) -> Option<GUID> {
    value(props, key)?.GetGuid().ok()
}
