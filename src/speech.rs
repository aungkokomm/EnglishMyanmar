//! Reading an English word aloud with Windows' own voice: SAPI's SpVoice, through its
//! COM interface.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};

const CLSID_SP_VOICE: GUID = GUID::from_u128(0x96749377_3391_11d2_9ee3_00c04f797396);
const IID_ISP_VOICE: GUID = GUID::from_u128(0x6c44df74_72b9_4992_a1ec_ef996e0422d4);
/// Places in ISpVoice's table of methods: IUnknown's three, then ISpNotifySource's
/// seven, ISpEventSource's three, and ISpVoice's SetOutput, GetOutputObjectToken,
/// Pause, Resume, SetVoice and GetVoice before Speak.
const RELEASE: usize = 2;
const SPEAK: usize = 19;
const SPF_ASYNC: u32 = 1;
const SPF_PURGEBEFORESPEAK: u32 = 2;
const SPF_IS_NOT_XML: u32 = 0x10;

pub struct Voice(*mut c_void);

impl Voice {
    /// Windows' voice, or None when there is none.
    pub unsafe fn new() -> Option<Voice> {
        // Already initialized on this thread is fine (S_FALSE).
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        let mut voice = null_mut();
        let hr = CoCreateInstance(&CLSID_SP_VOICE, null_mut(), CLSCTX_ALL, &IID_ISP_VOICE, &mut voice);
        (hr >= 0 && !voice.is_null()).then_some(Voice(voice))
    }

    unsafe fn method(&self, at: usize) -> usize {
        *(*(self.0 as *const *const usize)).add(at)
    }

    /// Reads `text` aloud, stopping whatever it was reading; returns at once.
    pub unsafe fn speak(&self, text: &str) -> bool {
        let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let speak: unsafe extern "system" fn(*mut c_void, *const u16, u32, *mut u32) -> i32 = std::mem::transmute(self.method(SPEAK));
        speak(self.0, text.as_ptr(), SPF_ASYNC | SPF_PURGEBEFORESPEAK | SPF_IS_NOT_XML, null_mut()) >= 0
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(self.method(RELEASE));
            release(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows has a voice; the test makes it but reads nothing aloud.
    #[test]
    fn windows_has_a_voice() {
        unsafe {
            assert!(Voice::new().is_some());
        }
    }
}
