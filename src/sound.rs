//! What the computer plays and what the microphone hears, mixed for the video.

use crate::film::{Film, now};
use crate::sink::{RATE, SECOND};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::*;

/// What the controls and the sound tell each other.
#[derive(Default)]
pub struct Levels {
    /// Wanted: what the computer plays, the microphone.
    pub on: [AtomicBool; 2],
    /// The loudest since last asked, in thousandths.
    peak: [AtomicU32; 2],
    /// News about the microphone, to be shown once.
    pub news: Mutex<Option<Mic>>,
    /// Ever switched on during the recording.
    pub used: AtomicBool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Mic {
    /// Its name.
    Using(String),
    Missing,
    /// Windows doesn't let programs use it.
    Blocked,
}

impl Levels {
    /// How loud it is, 0 to 1 as it sounds to people. Only counts what came since the last call.
    pub fn level(&self, i: usize) -> f32 {
        let peak = self.peak[i].swap(0, Relaxed) as f32 / 1000.0;
        // From -50 dB
        (peak.max(1e-6).log10() * 20.0 / 50.0 + 1.0).clamp(0.0, 1.0)
    }
}

/// Room for two seconds, in samples.
const ROOM: usize = RATE as usize * 2;
/// Written at a time: 20 ms.
const PART: i64 = RATE / 50;
/// Every device has delivered its sound by then.
const LATE: i64 = SECOND / 5;

/// Sound by the time it was heard, until everything of that time has come.
struct Mix {
    samples: Vec<[f32; 2]>,
    /// The first one not written yet.
    base: i64,
}
impl Mix {
    fn new() -> Mix {
        Mix {
            samples: vec![[0.0; 2]; ROOM],
            base: 0,
        }
    }
    fn add(&mut self, at: i64, sound: &[[f32; 2]]) {
        for (i, s) in (at..).zip(sound) {
            if (self.base..self.base + ROOM as i64).contains(&i) {
                let m = &mut self.samples[i as usize % ROOM];
                m[0] += s[0];
                m[1] += s[1];
            }
        }
    }
    /// The next part, as 16-bit samples, and when it starts.
    fn take(&mut self) -> (i64, Vec<u8>) {
        let first = self.base;
        let mut out = Vec::with_capacity(PART as usize * 4);
        for i in first..first + PART {
            for v in std::mem::take(&mut self.samples[i as usize % ROOM]) {
                out.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
            }
        }
        self.base += PART;
        (first, out)
    }
}

struct Device {
    client: IAudioClient,
    reader: IAudioCaptureClient,
    name: String,
}
// SAFETY: made on a thread of the same apartment as the one that uses it
unsafe impl Send for Device {}

/// What the computer plays, or the microphone.
#[derive(Default)]
struct Source {
    i: usize,
    on: bool,
    /// The device in use or being opened.
    id: String,
    device: Option<Device>,
    /// Headsets can take a second to answer, so they are asked on another thread.
    opening: Option<Receiver<Result<Device>>>,
    /// How often in a row there was none, and what was said last.
    failed: usize,
    said: Option<Mic>,
    /// Where the next sound belongs if nothing was lost.
    next: Option<i64>,
}

impl Source {
    fn new(i: usize) -> Source {
        Source {
            i,
            ..Default::default()
        }
    }
    /// Looked for again in a moment.
    fn lose(&mut self) {
        self.id.clear();
        (self.device, self.opening, self.next) = (None, None, None);
    }
    fn say(&mut self, m: Mic, levels: &Levels) {
        if self.i == 1
            && self.said.as_ref() != Some(&m)
            && let Ok(mut news) = levels.news.lock()
        {
            *news = Some(m.clone());
            self.said = Some(m);
        }
    }
    fn fail(&mut self, blocked: bool, levels: &Levels) {
        self.lose();
        self.failed += 1;
        if blocked {
            self.say(Mic::Blocked, levels);
        } else if self.failed > 3 {
            // While one is unplugged there may be none for a moment
            self.say(Mic::Missing, levels);
        }
    }

    /// Use the device that Windows uses now, also when that changes or it is unplugged.
    fn follow(&mut self, all: Option<&IMMDeviceEnumerator>, levels: &Levels) {
        if let Some(o) = &self.opening {
            match o.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(d)) => {
                    self.say(Mic::Using(d.name.clone()), levels);
                    (self.device, self.opening, self.failed) = (Some(d), None, 0);
                }
                Ok(Err(why)) => self.fail(why.code() == E_ACCESSDENIED, levels),
                Err(TryRecvError::Disconnected) => self.fail(false, levels),
            }
            return;
        }
        let flow = [eRender, eCapture][self.i];
        let Some((device, id)) = all.and_then(|a| current(a, flow).ok()) else {
            return self.fail(false, levels);
        };
        if id == self.id {
            return;
        }
        self.lose();
        self.id = id;
        let (tx, rx) = channel();
        self.opening = Some(rx);
        let device = Opened(device);
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let _ = tx.send(device.open(flow == eRender));
        });
    }

    /// Put what has arrived into the mix, or away if there is no film or it pauses.
    fn read(&mut self, film: Option<&Film>, mix: &mut Mix, levels: &Levels) {
        let Some(d) = &self.device else { return };
        let mut go = || -> Result<()> {
            unsafe {
                while d.reader.GetNextPacketSize()? > 0 {
                    let (mut at, mut n, mut flags, mut time) = (std::ptr::null_mut(), 0, 0, 0u64);
                    (d.reader).GetBuffer(&mut at, &mut n, &mut flags, None, Some(&mut time))?;
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let sound: &[[f32; 2]] = if silent || at.is_null() {
                        &[]
                    } else {
                        // SAFETY: n samples of two floats each, as asked for in `open`
                        std::slice::from_raw_parts(at.cast(), n as usize)
                    };
                    let peak = sound.iter().flatten().fold(0f32, |a, s| a.max(s.abs()));
                    levels.peak[self.i].fetch_max((peak * 1000.0) as u32, Relaxed);
                    let real = film
                        .and_then(|f| f.clock().film_time(time as i64))
                        .map(|t| t * RATE / SECOND);
                    // Small differences are the clocks' trembling, larger ones a gap or drift
                    let next = self.next.zip(real);
                    let near = next.is_some_and(|(n, r)| (n - r).abs() < RATE / 50);
                    let start = if near { self.next } else { real };
                    if let Some(s) = start {
                        mix.add(s, sound);
                    }
                    self.next = start.map(|s| s + i64::from(n));
                    d.reader.ReleaseBuffer(n)?;
                }
            }
            Ok(())
        };
        if go().is_err() {
            // Unplugged: whatever Windows uses instead is looked for next
            self.lose();
        }
    }
}

struct Opened(IMMDevice);
// SAFETY: both threads are in the same apartment
unsafe impl Send for Opened {}
impl Opened {
    fn open(self, plays: bool) -> Result<Device> {
        open(&self.0, plays)
    }
}

fn current(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<(IMMDevice, String)> {
    unsafe {
        let d = all.GetDefaultAudioEndpoint(flow, eConsole)?;
        let id = d.GetId()?;
        let s = id.to_string();
        CoTaskMemFree(Some(id.0.cast()));
        Ok((d, s?))
    }
}

fn open(d: &IMMDevice, plays: bool) -> Result<Device> {
    unsafe {
        let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: 3, // Floats
            nChannels: 2,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let convert = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        let how = if plays {
            convert | AUDCLNT_STREAMFLAGS_LOOPBACK
        } else {
            convert
        };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, SECOND, 0, &format, None)?;
        let reader = client.GetService()?;
        client.Start()?;
        let name = d
            .OpenPropertyStore(STGM_READ)
            .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
            .map(|v| v.to_string())
            .unwrap_or_default();
        Ok(Device {
            client,
            reader,
            name,
        })
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// Listens from when the controls appear, and writes into the film once there is one. Ends when
/// the film does, or when nobody can send one any more.
pub fn run(levels: &Levels, films: &Receiver<Arc<Film>>) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // Without any sound the video gets silence
    let all: Option<IMMDeviceEnumerator> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() };
    let mut sources = [Source::new(0), Source::new(1)];
    let mut mix = Mix::new();
    let mut film: Option<Arc<Film>> = None;
    // Until there is an encoder
    let mut waiting = VecDeque::new();
    for turn in 0.. {
        if film.is_none() {
            match films.try_recv() {
                Ok(f) => film = Some(f),
                Err(TryRecvError::Empty) => {}
                Err(_) => return,
            }
        }
        for s in &mut sources {
            let on = levels.on[s.i].load(Relaxed);
            if !on {
                if s.on {
                    *s = Source::new(s.i);
                }
                continue;
            }
            if film.is_some() {
                levels.used.store(true, Relaxed);
            }
            if turn % 25 == 0 || s.opening.is_some() || !s.on {
                s.follow(all.as_ref(), levels);
            }
            s.on = true;
            s.read(film.as_deref(), &mut mix, levels);
        }
        if let Some(f) = &film {
            let mut ready = f.clock().elapsed(now()) - LATE;
            // The end, and when that was
            let end = f.end();
            if let Some((e, at)) = end {
                ready = if now() > at + LATE { e } else { ready.min(e) };
            }
            while mix.base + PART <= ready * RATE / SECOND {
                waiting.push_back(mix.take());
            }
            while let Some(sink) = f.sink()
                && let Some((at, sound)) = waiting.pop_front()
            {
                let time = |n| n * SECOND / RATE;
                if sink.sound(&sound, time(at), time(PART)).is_err() {
                    // The pictures have the same trouble and say so
                    return;
                }
            }
            let all = end.is_some_and(|e| (mix.base + PART) * SECOND / RATE > e.0);
            if f.failed() || all && waiting.is_empty() {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_meet_at_their_time() {
        let mut m = Mix::new();
        m.add(-2, &[[0.5, 0.5]; 4]);
        m.add(1, &[[0.75, -0.25]; 2]);
        // Too far ahead has no room and must not end up earlier
        m.add(ROOM as i64 - 1, &[[1.0, 1.0]; 9]);
        let (at, out) = m.take();
        let v = |i: usize| i16::from_le_bytes([out[i * 2], out[i * 2 + 1]]);
        assert_eq!((at, out.len()), (0, PART as usize * 4));
        assert_eq!([v(0), v(1)], [16383, 16383]);
        assert_eq!([v(2), v(3)], [32767, 8191], "never beyond the loudest");
        assert_eq!([v(4), v(5), v(6)], [24575, -8191, 0]);
        // The same place, a round later, is empty again
        while m.base < ROOM as i64 - PART {
            assert!(m.take().1.iter().all(|b| *b == 0));
        }
        assert_eq!(m.take().1[PART as usize * 4 - 4..], [255, 127, 255, 127]);
        assert!(m.take().1.iter().all(|b| *b == 0));
    }

    #[test]
    fn levels_are_told_once() {
        let l = Levels::default();
        l.peak[1].store(1000, Relaxed);
        assert_eq!((l.level(1), l.level(1), l.level(0)), (1.0, 0.0, 0.0));
        l.peak[0].store(56, Relaxed);
        assert!((l.level(0) - 0.5).abs() < 0.01);
    }
}
