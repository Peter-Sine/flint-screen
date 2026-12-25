//! Plain pixels, and reading and writing them as PNG.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::*;

/// Opaque BGRA pixels, top row first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

/// Every thread needs its own.
pub fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn bytes(px: &[u32]) -> &[u8] {
    // SAFETY: any u32 is four valid bytes
    unsafe { std::slice::from_raw_parts(px.as_ptr().cast(), px.len() * 4) }
}

pub fn write_png(wic: &IWICImagingFactory, src: &IWICBitmapSource, path: &str) -> Result<()> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(E_FAIL)?;
        frame.Initialize(None)?;
        frame.SetSize(w, h)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        let src = WICConvertBitmapSource(&format, src)?;
        frame.WriteSource(&src, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()
    }
}

impl Image {
    pub fn save(&self, wic: &IWICImagingFactory, path: &str) -> Result<()> {
        let (w, h) = (self.w as u32, self.h as u32);
        let format = &GUID_WICPixelFormat32bppBGR;
        let bmp = unsafe { wic.CreateBitmapFromMemory(w, h, format, w * 4, bytes(&self.px))? };
        write_png(wic, &bmp.cast()?, path)
    }

    pub fn load(wic: &IWICImagingFactory, path: &str) -> Result<Image> {
        unsafe {
            let dec = wic.CreateDecoderFromFilename(
                &HSTRING::from(path),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            let src = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGR, &dec.GetFrame(0)?)?;
            let (mut w, mut h) = (0, 0);
            src.GetSize(&mut w, &mut h)?;
            if w == 0 || h == 0 || w.max(h) > 32_768 {
                return Err(E_INVALIDARG.into());
            }
            let mut px = vec![0u32; w as usize * h as usize];
            // SAFETY: the same memory seen as bytes
            let to = std::slice::from_raw_parts_mut(px.as_mut_ptr().cast::<u8>(), px.len() * 4);
            src.CopyPixels(std::ptr::null(), w * 4, to)?;
            px.iter_mut().for_each(|q| *q |= 0xff000000);
            Ok(Image {
                w: w as usize,
                h: h as usize,
                px,
            })
        }
    }

    /// A smaller copy that fits in `w` x `h`. Never larger than the original.
    pub fn shrink(&self, w: f32, h: f32) -> Image {
        let fit = (w / self.w as f32).min(h / self.h as f32).min(1.0);
        let to = |v: usize| ((v as f32 * fit).round() as usize).clamp(1, v.max(1));
        let (w, h) = (to(self.w), to(self.h));
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        let mut sum = vec![[0u32; 4]; w * h];
        for (y, row) in self.px.chunks_exact(self.w).enumerate() {
            let line = &mut sum[y * h / self.h * w..][..w];
            for (x, q) in row.iter().enumerate() {
                let s = &mut line[x * w / self.w];
                for (i, s) in s.iter_mut().take(3).enumerate() {
                    *s += (q >> (i * 8)) & 255;
                }
                s[3] += 1;
            }
        }
        let px = (sum.iter())
            .map(|s| {
                let n = s[3].max(1);
                0xff000000 | ((s[2] / n) << 16) | ((s[1] / n) << 8) | (s[0] / n)
            })
            .collect();
        Image { w, h, px }
    }
}
