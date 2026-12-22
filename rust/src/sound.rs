//! Короткие звуки игр: у каждого своё устройство вывода — звучат вместе, Windows их смешивает.
use windows::Win32::Media::Audio::*;
struct Voice { h: HWAVEOUT, buf: Vec<i16>, head: Box<WAVEHDR> }
impl Drop for Voice { fn drop(&mut self) { unsafe { waveOutReset(self.h); waveOutUnprepareHeader(self.h, &mut *self.head, std::mem::size_of::<WAVEHDR>() as u32); waveOutClose(self.h); } } }
#[derive(Default)]
pub struct Sounds { v: std::collections::HashMap<(&'static str, i32), Voice> }
/// Содержимое wav: частота и звук (моно, 16 бит).
fn wav(b: &[u8]) -> Option<(u32, &[u8])> {
    let n = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let (mut at, mut rate) = (12, 22050);
    loop { let (id, len) = (b.get(at..at + 4)?, n(at + 4)? as usize); match id { b"fmt " => rate = n(at + 12)?, b"data" => return Some((rate, &b[at + 8..(at + 8 + len).min(b.len())])), _ => {} } at += 8 + len + len % 2; }
}
impl Sounds {
    pub fn play(&mut self, name: &'static str, file: &[u8], percent: i32) {
        let key = (name, percent);
        unsafe {
            if !self.v.contains_key(&key) {
                self.v.retain(|k, _| k.0 != name); // громкость поменяли — старый не нужен
                let Some((rate, b)) = wav(file) else { return };
                let mut buf: Vec<i16> = b.chunks_exact(2).map(|c| (i16::from_le_bytes([c[0], c[1]]) as i32 * percent / 100) as i16).collect();
                let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
                let mut h = HWAVEOUT::default();
                if waveOutOpen(Some(&mut h), WAVE_MAPPER, &f, 0, 0, CALLBACK_NULL) != 0 { return; }
                let mut head = Box::new(WAVEHDR { lpData: windows::core::PSTR(buf.as_mut_ptr() as _), dwBufferLength: buf.len() as u32 * 2, ..Default::default() });
                waveOutPrepareHeader(h, &mut *head, std::mem::size_of::<WAVEHDR>() as u32);
                self.v.insert(key, Voice { h, buf, head });
            }
            let v = self.v.get_mut(&key).unwrap();
            if v.buf.is_empty() { return; }
            waveOutReset(v.h);
            waveOutWrite(v.h, &mut *v.head, std::mem::size_of::<WAVEHDR>() as u32);
        }
    }
}
