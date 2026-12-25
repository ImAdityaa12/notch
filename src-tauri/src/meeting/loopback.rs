//! What the PC plays: one app alone, or everything. Windows calls it loopback.
//!
//! The sound of a single process needs Windows 10 version 2004 or newer. Its
//! packets keep coming while the app is silent, and also when there is no such
//! process: that is not an error, so whoever records has to look (calls.rs).
//! The PC's volume does not matter, but the app's own level in Windows' volume
//! mixer does.

use std::{mem::ManuallyDrop, sync::mpsc, time::Duration};

use windows::{
    core::{implement, Error, Interface, Ref, Result, HRESULT, HSTRING},
    Win32::{
        Foundation::E_FAIL,
        Media::Audio::{
            eConsole, eRender, ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
            IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl, IAudioClient,
            IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_STREAMFLAGS_LOOPBACK,
            AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        },
        System::{
            Com::{CoCreateInstance, StructuredStorage::PROPVARIANT, BLOB, CLSCTX_ALL},
            Variant::VT_BLOB,
        },
    },
};

use crate::dictation::mic::Stream;

/// Longer than this and Windows will not answer any more.
const PATIENCE: Duration = Duration::from_secs(3);

/// This process and the ones it started.
pub fn app(pid: u32) -> Result<Stream> {
    listen(pid, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE)
}

/// Everything on the PC except Notch, whatever it is played on.
pub fn everything() -> Result<Stream> {
    listen(std::process::id(), PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE)
}

/// Everything played on one loudspeaker, for a Windows without the above.
/// Without an id, or when it is gone, the default one.
pub fn speakers(device: Option<&str>) -> Result<Stream> {
    unsafe { Stream::start(speaker(device)?.Activate(CLSCTX_ALL, None)?, AUDCLNT_STREAMFLAGS_LOOPBACK) }
}

pub fn speaker(device: Option<&str>) -> Result<IMMDevice> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        match device.and_then(|id| devices.GetDevice(&HSTRING::from(id)).ok()) {
            Some(device) => Ok(device),
            None => devices.GetDefaultAudioEndpoint(eRender, eConsole),
        }
    }
}

fn listen(pid: u32, mode: PROCESS_LOOPBACK_MODE) -> Result<Stream> {
    unsafe {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            ..Default::default()
        };
        params.Anonymous.ProcessLoopbackParams =
            AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: mode };
        // Not dropped: that would free `params`, which is not Windows' memory.
        let mut wrapped = ManuallyDrop::new(PROPVARIANT::default());
        let inside = &mut wrapped.Anonymous.Anonymous;
        inside.vt = VT_BLOB;
        inside.Anonymous.blob = BLOB { cbSize: size_of_val(&params) as u32, pBlobData: (&raw mut params).cast() };

        let (done, answer) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Done(done).into();
        let asked = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*wrapped),
            &handler,
        )?;
        answer.recv_timeout(PATIENCE).map_err(|_| Error::from(E_FAIL))?;
        let (mut result, mut client) = (HRESULT(0), None);
        asked.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        let client: IAudioClient = client.ok_or(Error::from(E_FAIL))?.cast()?;
        Stream::start(client, AUDCLNT_STREAMFLAGS_LOOPBACK)
    }
}

/// Windows answers on a thread of its own.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}
