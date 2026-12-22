//! Built-in display brightness, through WMI (`root\WMI`). Laptops expose
//! `WmiMonitorBrightness`; desktops with only external monitors do not, and
//! then this source publishes nothing and the UI hides the brightness row.
//!
//! Changes arrive as `WmiMonitorBrightnessEvent`, read with a semisynchronous
//! notification query, so nothing polls while brightness stays the same.

use std::{
    mem::ManuallyDrop,
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager, State};
use windows::{
    core::{BSTR, PCWSTR, Result},
    Win32::System::{
        Com::{
            CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER,
            COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
        },
        Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
        Variant::{VariantClear, VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4, VT_UI1},
        Wmi::{
            IEnumWbemClassObject, IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator,
            WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE,
            WBEM_S_TIMEDOUT,
        },
    },
};

use crate::bus::publish;

pub struct BrightnessTx(Mutex<mpsc::Sender<u8>>);

#[tauri::command]
pub fn set_brightness(tx: State<BrightnessTx>, level: f32) {
    if let Ok(tx) = tx.0.lock() {
        let _ = tx.send((level.clamp(0.0, 1.0) * 100.0).round() as u8);
    }
}

pub fn start(app: &AppHandle) {
    let (tx, rx) = mpsc::channel();
    app.manage(BrightnessTx(Mutex::new(tx)));
    let app = app.clone();
    crate::spawn("brightness", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Err(e) = run(&app, rx) {
            eprintln!("brightness source stopped: {e}");
        }
    });
}

fn run(app: &AppHandle, rx: mpsc::Receiver<u8>) -> Result<()> {
    let wmi = connect()?;
    // No built-in panel: nothing to show or control.
    let Some(mut level) = current(&wmi)? else {
        return Ok(());
    };
    publish(app, "brightness://level", &(level as f32 / 100.0));

    let events = unsafe {
        wmi.ExecNotificationQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT Brightness FROM WmiMonitorBrightnessEvent"),
            WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY,
            None,
        )?
    };

    let mut pending: Option<u8> = None;
    let mut last_set = Instant::now() - Duration::from_secs(1);
    loop {
        // Coalesce slider drags: apply the latest value at most every 60 ms.
        while let Ok(v) = rx.try_recv() {
            pending = Some(v);
        }
        if let Some(v) = pending {
            if last_set.elapsed() >= Duration::from_millis(60) {
                pending = None;
                last_set = Instant::now();
                if v != level {
                    let _ = set(&wmi, v);
                }
            }
        }

        let timeout = if pending.is_some() { 30 } else { 250 };
        if let Some(v) = next_event(&events, timeout) {
            if v != level {
                level = v;
                publish(app, "brightness://level", &(v as f32 / 100.0));
            }
        }
    }
}

fn connect() -> Result<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let wmi = locator.ConnectServer(
            &BSTR::from("ROOT\\WMI"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )?;
        CoSetProxyBlanket(
            &wmi,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(wmi)
    }
}

fn query(wmi: &IWbemServices, wql: &str) -> Result<IEnumWbemClassObject> {
    unsafe {
        wmi.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(wql),
            WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY,
            None,
        )
    }
}

fn first(e: &IEnumWbemClassObject, timeout: i32) -> Option<IWbemClassObject> {
    let mut objs = [None];
    let mut n = 0u32;
    let hr = unsafe { e.Next(timeout, &mut objs, &mut n) };
    if hr.is_err() || hr.0 == WBEM_S_TIMEDOUT.0 || n == 0 {
        return None;
    }
    objs[0].take()
}

fn current(wmi: &IWbemServices) -> Result<Option<u8>> {
    let e = query(wmi, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
    Ok(first(&e, 2000).and_then(|o| get_u8(&o, "CurrentBrightness")))
}

fn next_event(e: &IEnumWbemClassObject, timeout: i32) -> Option<u8> {
    first(e, timeout).and_then(|o| get_u8(&o, "Brightness"))
}

fn get_u8(obj: &IWbemClassObject, name: &str) -> Option<u8> {
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut v = VARIANT::default();
    unsafe {
        obj.Get(PCWSTR(wide.as_ptr()), 0, &mut v, None, None).ok()?;
        let inner = &v.Anonymous.Anonymous;
        let out = match inner.vt {
            VT_UI1 => Some(inner.Anonymous.bVal),
            VT_I4 => Some(inner.Anonymous.lVal.clamp(0, 100) as u8),
            _ => None,
        };
        let _ = VariantClear(&mut v);
        out
    }
}

fn i4(value: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: value },
            }),
        },
    }
}

/// `WmiMonitorBrightnessMethods.WmiSetBrightness(Timeout, Brightness)`.
fn set(wmi: &IWbemServices, level: u8) -> Result<()> {
    unsafe {
        let e = query(wmi, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
        let Some(instance) = first(&e, 2000) else {
            return Ok(());
        };
        let mut path = VARIANT::default();
        instance.Get(windows::core::w!("__PATH"), 0, &mut path, None, None)?;
        let path_str = BSTR::from_wide(
            std::slice::from_raw_parts(
                path.Anonymous.Anonymous.Anonymous.bstrVal.as_ptr(),
                path.Anonymous.Anonymous.Anonymous.bstrVal.len(),
            ),
        );
        let _ = VariantClear(&mut path);

        let mut class = None;
        wmi.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            Some(&mut class),
            None,
        )?;
        let class: IWbemClassObject = class.ok_or_else(windows::core::Error::empty)?;
        let mut in_sig = None;
        class.GetMethod(windows::core::w!("WmiSetBrightness"), 0, &mut in_sig, std::ptr::null_mut())?;
        let params = in_sig.ok_or_else(windows::core::Error::empty)?.SpawnInstance(0)?;

        // The method takes uint32 and uint8; WMI converts from VT_I4.
        let mut timeout = i4(0);
        let mut brightness = i4(level as i32);
        params.Put(windows::core::w!("Timeout"), 0, &timeout, 0)?;
        params.Put(windows::core::w!("Brightness"), 0, &brightness, 0)?;
        let _ = VariantClear(&mut timeout);
        let _ = VariantClear(&mut brightness);

        wmi.ExecMethod(
            &path_str,
            &BSTR::from("WmiSetBrightness"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            &params,
            None,
            None,
        )
    }
}
