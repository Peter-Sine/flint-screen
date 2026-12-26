//! The video file, written with the encoders that are part of Windows.
//!
//! While recording it is an MP4 in fragments, which can be played up to the last second even if
//! the computer loses power. Afterwards `repack` turns it into an ordinary one, because not every
//! program can jump about in a file of fragments. That copies the pictures as they are.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use windows::Win32::Foundation::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::core::*;

/// Windows counts time here in steps of 100 ns.
pub const SECOND: i64 = 10_000_000;
pub const RATE: i64 = 48000;
/// Constant quality of the pictures, 1 to 100. Sharp text, and small while little changes.
const QUALITY: u32 = 50;
/// Above this, Windows' own encoder for computers without one in hardware writes broken files.
const SPEED: u32 = 50;
/// Bits a second, plenty for speech.
const SOUND: u32 = 96_000;

pub struct Sink {
    writer: IMFSinkWriter,
    video: u32,
    audio: u32,
}
// SAFETY: a sink writer may be called from any thread
unsafe impl Send for Sink {}
unsafe impl Sync for Sink {}

fn pair(a: u32, b: u32) -> u64 {
    u64::from(a) << 32 | u64::from(b)
}
fn attributes(n: u32) -> Result<IMFAttributes> {
    let mut a = None;
    unsafe { MFCreateAttributes(&mut a, n)? };
    Ok(a.ok_or(E_FAIL)?)
}
fn url(file: &Path) -> HSTRING {
    HSTRING::from(file.as_os_str())
}

impl Sink {
    /// `hardware` asks for the encoder in the graphics chip.
    pub fn new(
        file: &Path,
        (w, h): (u32, u32),
        fps: u32,
        graphics: &IMFDXGIDeviceManager,
        hardware: bool,
    ) -> Result<Sink> {
        unsafe {
            let at = attributes(4)?;
            at.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hardware.into())?;
            at.SetGUID(
                &MF_TRANSCODE_CONTAINERTYPE,
                &MFTranscodeContainerType_FMPEG4,
            )?;
            if hardware {
                at.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, graphics)?;
            }
            let writer = MFCreateSinkWriterFromURL(&url(file), None, &at)?;

            let picture = |format| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, format)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                for (what, value) in [
                    (&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0),
                    (&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0),
                    (&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0),
                    (&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0),
                    (&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0),
                ] {
                    t.SetUINT32(what, value as u32)?;
                }
                Ok(t)
            };
            let out = picture(&MFVideoFormat_H264)?;
            // Asked for by Windows, but with constant quality it means nothing
            out.SetUINT32(&MF_MT_AVG_BITRATE, 8_000_000)?;
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            let video = writer.AddStream(&out)?;
            let how = attributes(6)?;
            for (what, value) in [
                (
                    &CODECAPI_AVEncCommonRateControlMode,
                    eAVEncCommonRateControlMode_Quality.0 as u32,
                ),
                (&CODECAPI_AVEncCommonQuality, QUALITY),
                (&CODECAPI_AVEncCommonQualityVsSpeed, SPEED),
                // A whole picture every ten seconds, to jump to
                (&CODECAPI_AVEncMPVGOPSize, fps * 10),
                (&CODECAPI_AVEncMPVDefaultBPictureCount, 0),
                (&CODECAPI_AVEncH264CABACEnable, 1),
            ] {
                how.SetUINT32(what, value)?;
            }
            writer.SetInputMediaType(video, &picture(&MFVideoFormat_NV12)?, &how)?;

            let sound = |format| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, format)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE as u32)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                Ok(t)
            };
            let out = sound(&MFAudioFormat_AAC)?;
            out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SOUND / 8)?;
            let audio = writer.AddStream(&out)?;
            let samples = sound(&MFAudioFormat_PCM)?;
            samples.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            samples.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE as u32 * 4)?;
            writer.SetInputMediaType(audio, &samples, None)?;
            writer.BeginWriting()?;
            Ok(Sink {
                writer,
                video,
                audio,
            })
        }
    }

    fn put(&self, stream: u32, data: &IMFMediaBuffer, at: i64, length: i64) -> Result<()> {
        unsafe {
            let s = MFCreateSample()?;
            s.AddBuffer(data)?;
            s.SetSampleTime(at)?;
            s.SetSampleDuration(length)?;
            self.writer.WriteSample(stream, &s)
        }
    }
    pub fn picture(&self, data: &IMFMediaBuffer, at: i64, length: i64) -> Result<()> {
        self.put(self.video, data, at, length)
    }
    /// 16-bit samples, left and right in turn.
    pub fn sound(&self, data: &[u8], at: i64, length: i64) -> Result<()> {
        unsafe {
            let b = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut to = std::ptr::null_mut();
            b.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
            b.Unlock()?;
            b.SetCurrentLength(data.len() as u32)?;
            self.put(self.audio, &b, at, length)
        }
    }
    pub fn finish(&self) -> Result<()> {
        unsafe { self.writer.Finalize() }
    }
}

/// Write the pictures, and the sound if wanted, of `from` into an ordinary MP4. Nothing is encoded
/// again. Says how many pictures there were.
pub fn repack(from: &Path, to: &Path, sound: bool) -> Result<usize> {
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&url(from), None)?;
        let at = attributes(3)?;
        at.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        at.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        // What a player needs to know comes first, so that it can start while still downloading
        at.SetUINT32(&MF_MPEG4SINK_MOOV_BEFORE_MDAT, 1)?;
        let writer = MFCreateSinkWriterFromURL(&url(to), None, &at)?;
        // Where each stream goes, and whether it is the pictures
        let mut streams: Vec<Option<(u32, bool)>> = vec![];
        for i in 0.. {
            let Ok(t) = reader.GetNativeMediaType(i, 0) else {
                break;
            };
            let video = t.GetGUID(&MF_MT_MAJOR_TYPE)? == MFMediaType_Video;
            reader.SetStreamSelection(i, video || sound)?;
            streams.push(None);
            if video || sound {
                reader.SetCurrentMediaType(i, None, &t)?;
                let out = writer.AddStream(&t)?;
                writer.SetInputMediaType(out, &t, None)?;
                streams[i as usize] = Some((out, video));
            }
        }
        writer.BeginWriting()?;
        let mut left = streams.iter().flatten().count();
        let mut pictures = 0;
        while left > 0 {
            let (mut i, mut flags, mut time, mut sample) = (0, 0, 0, None);
            let any = MF_SOURCE_READER_ANY_STREAM.0 as u32;
            let (i_, flags_, time_) = (Some(&raw mut i), Some(&raw mut flags), Some(&raw mut time));
            reader.ReadSample(any, 0, i_, flags_, time_, Some(&mut sample))?;
            let Some(Some((out, video))) = streams.get(i as usize).copied() else {
                return Err(E_FAIL.into());
            };
            if let Some(s) = sample {
                if video {
                    mark(&s)?;
                    pictures += 1;
                }
                writer.WriteSample(out, &s)?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                let _ = writer.NotifyEndOfSegment(out);
                left -= 1;
            }
        }
        writer.Finalize()?;
        Ok(pictures)
    }
}

/// Say of each picture whether it is a whole one. Windows also says so of the first in a fragment,
/// although that needs the ones before, and jumping to it would show something else.
fn mark(s: &IMFSample) -> Result<()> {
    unsafe {
        let b = s.ConvertToContiguousBuffer()?;
        let (mut at, mut n) = (std::ptr::null_mut(), 0);
        b.Lock(&mut at, None, Some(&mut n))?;
        // SAFETY: a locked buffer has n bytes
        let whole = is_whole(std::slice::from_raw_parts(at, n as usize));
        b.Unlock()?;
        s.SetUINT32(&MFSampleExtension_CleanPoint, whole.into())
    }
}
/// H.264 puts 0, 0, 1 before each part, and 5 is the kind that needs nothing else.
fn is_whole(picture: &[u8]) -> bool {
    (picture.windows(4)).any(|w| w[..3] == [0, 0, 1] && w[3] & 31 == 5)
}

/// Seconds, from the header of an MP4. None if it isn't a finished one.
pub fn length(file: &Path) -> Option<f64> {
    let mut f = std::fs::File::open(file).ok()?;
    let mut end = f.metadata().ok()?.len();
    let mut at = 0u64;
    while at.saturating_add(8) <= end {
        let (name, body, next) = part(&mut f, at)?;
        match &name {
            // In here comes the one with the length
            b"moov" => {
                (at, end) = (body, next.min(end));
                continue;
            }
            b"mvhd" => {
                let mut b = [0; 32];
                f.seek(SeekFrom::Start(body)).ok()?;
                f.read_exact(&mut b).ok()?;
                let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
                // Version 1 has times of 64 bits
                let (scale, length) = match b[0] {
                    1 => (n(20), u64::from(n(24)) << 32 | u64::from(n(28))),
                    _ => (n(12), u64::from(n(16))),
                };
                return (scale > 0).then(|| length as f64 / f64::from(scale));
            }
            _ => {}
        }
        if next <= at {
            return None;
        }
        at = next;
    }
    None
}
/// The name of the part at `at`, where its content starts and where the next one is.
fn part(f: &mut std::fs::File, at: u64) -> Option<([u8; 4], u64, u64)> {
    let mut b = [0; 16];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.read_exact(&mut b[..8]).ok()?;
    let name = [b[4], b[5], b[6], b[7]];
    let size = u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    Some(match size {
        // To the end of the file
        0 => (name, at + 8, u64::MAX),
        1 => {
            f.read_exact(&mut b[8..]).ok()?;
            let size = u64::from_be_bytes(*b.last_chunk()?);
            (name, at + 16, at.checked_add(size)?)
        }
        n => (name, at + 8, at.checked_add(n)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_of_a_file() {
        let file = std::env::temp_dir().join(format!("flintscreen-{}.mp4", std::process::id()));
        let part = |name: &[u8; 4], inside: &[u8]| {
            let mut b = (inside.len() as u32 + 8).to_be_bytes().to_vec();
            b.extend(name);
            b.extend(inside);
            b
        };
        let numbers = |n: &[u32]| n.iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
        let old = part(b"mvhd", &numbers(&[0, 0, 0, 1000, 34500, 0, 0, 0]));
        let new = part(b"mvhd", &numbers(&[1 << 24, 0, 0, 0, 0, 600, 0, 1200]));
        let read = |b: &[u8]| {
            std::fs::write(&file, b).unwrap();
            length(&file)
        };
        for (header, seconds) in [(old, 34.5), (new, 2.0)] {
            let all = [part(b"ftyp", b"isom"), part(b"moov", &header)].concat();
            assert_eq!(read(&all), Some(seconds));
            // Pictures first, in a part with a size of 64 bits
            let mut long = numbers(&[1]);
            long.extend(b"mdat");
            long.extend(numbers(&[0, 20, 7]));
            assert_eq!(read(&[long, all.clone()].concat()), Some(seconds));
            // Cut off anywhere or damaged: an answer, but never a panic or an endless search
            for i in 0..all.len() {
                read(&all[..i]);
                for c in [0, 1, 8, 255] {
                    let mut b = all.clone();
                    b[i] = c;
                    read(&b);
                }
            }
        }
        assert_eq!(read(b""), None);
        let _ = std::fs::remove_file(&file);
        assert_eq!(length(&file), None);
    }

    #[test]
    fn whole_pictures() {
        assert!(is_whole(&[0, 0, 0, 1, 0x67, 9, 0, 0, 1, 0x65, 1]));
        assert!(!is_whole(&[0, 0, 0, 1, 0x41, 5, 5]));
        assert!(!is_whole(&[]));
    }
}
