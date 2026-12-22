//! Общий звук Windows: громкость, «без звука», имя устройства.
use windows::core::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
#[derive(Default)]
pub struct Audio { vol: Option<IAudioEndpointVolume>, id: String, pub name: String }
pub fn device() -> Result<IMMDevice> {
    unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?.GetDefaultAudioEndpoint(eRender, eMultimedia) }
}
impl Audio {
    pub fn ready(&self) -> bool { self.vol.is_some() }
    /// Сменились наушники или динамики?
    pub fn refresh(&mut self) {
        let r = (|| unsafe {
            let d = device()?;
            let p = d.GetId()?;
            let id = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            if self.vol.is_some() && id == self.id { return Ok(()); }
            self.vol = Some(d.Activate(CLSCTX_ALL, None)?);
            self.id = id;
            let n = d.OpenPropertyStore(STGM_READ)?.GetValue(&NAME)?.to_string();
            // «Динамики (fifine Headset)» -> «fifine Headset»
            self.name = match (n.find('('), n.ends_with(')')) { (Some(a), true) => n[a + 1..n.len() - 1].into(), _ => n };
            Result::Ok(())
        })();
        if r.is_err() { *self = Audio::default(); }
    }
    pub fn read(&self) -> Option<(f32, bool)> { let v = self.vol.as_ref()?; unsafe { Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())) } }
    pub fn set(&self, x: f32) {
        let Some(v) = &self.vol else { return };
        unsafe {
            let _ = v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null());
            if x > 0.0 && v.GetMute().is_ok_and(|m| m.as_bool()) { let _ = v.SetMute(false, std::ptr::null()); }
        }
    }
    pub fn toggle(&self) { if let Some(v) = &self.vol { unsafe { if let Ok(m) = v.GetMute() { let _ = v.SetMute(!m.as_bool(), std::ptr::null()); } } } }
}
