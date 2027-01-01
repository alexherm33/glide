//! Small previews. Decoding untrusted images happens with strict limits.

use crate::{Error, Result};
use image::{
    DynamicImage, ImageDecoder, ImageReader, Limits, codecs::jpeg::JpegEncoder,
    metadata::Orientation,
};
use std::{fs, io::Cursor, path::Path};

const THUMB: u32 = 320;
const MAX_SOURCE: u64 = 120 * 1024 * 1024;
const MAX_SIDE: u32 = 20_000;
const MAX_DECODED: u64 = 400 * 1024 * 1024;

pub fn is_heic(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("heif"))
}

/// Whether a preview is worth trying for this name.
pub fn supported(name: &str) -> bool {
    let path = Path::new(name);
    let known = path.extension().is_some_and(|e| {
        ["jpg", "jpeg", "png", "webp", "gif", "bmp"]
            .iter()
            .any(|k| e.eq_ignore_ascii_case(k))
    });
    known || (is_heic(path) && heic_supported())
}

/// A JPEG of at most 320 pixels. Blocking.
pub fn thumbnail(path: &Path) -> Result<Vec<u8>> {
    if fs::metadata(path)?.len() > MAX_SOURCE {
        return Err(Error::Unsupported);
    }
    let image = if is_heic(path) {
        decode_heic(path, Some(THUMB))?
    } else {
        decode(path)?.thumbnail(THUMB, THUMB)
    };
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, 80)
        .encode_image(&image.to_rgb8())
        .map_err(|_| Error::Unsupported)?;
    Ok(out.into_inner())
}

/// Writes a full-size JPEG copy. Blocking.
pub fn heic_to_jpeg(source: &Path, target: &Path) -> Result<()> {
    let image = decode_heic(source, None)?;
    let mut file = std::io::BufWriter::new(fs::File::create(target)?);
    JpegEncoder::new_with_quality(&mut file, 92)
        .encode_image(&image.to_rgb8())
        .map_err(|_| Error::Unsupported)?;
    std::io::Write::flush(&mut file)?;
    Ok(())
}

/// Stores an image from the clipboard as PNG, without loss. Blocking.
pub fn save_pasted_image(
    dir: &Path,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
) -> Result<std::path::PathBuf> {
    let image = image::RgbaImage::from_raw(width, height, rgba).ok_or(Error::Unsupported)?;
    fs::create_dir_all(dir)?;
    let time = chrono::Local::now().format("%Y-%m-%d %H.%M.%S%.3f");
    let path = dir.join(format!("Glide {time}.png"));
    image.save(&path).map_err(|_| Error::Unsupported)?;
    Ok(path)
}

fn decode(path: &Path) -> Result<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED);
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| Error::Unsupported)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| Error::Unsupported)?;
    image.apply_orientation(orientation);
    Ok(image)
}

#[cfg(not(windows))]
pub fn heic_supported() -> bool {
    false
}

#[cfg(not(windows))]
fn decode_heic(_: &Path, _: Option<u32>) -> Result<DynamicImage> {
    Err(Error::Unsupported)
}

#[cfg(windows)]
pub use wic::heic_supported;

#[cfg(windows)]
fn decode_heic(path: &Path, max: Option<u32>) -> Result<DynamicImage> {
    wic::decode(path, max).map_err(|_| Error::Unsupported)
}

/// HEIC through the codec that Windows itself uses.
#[cfg(windows)]
mod wic {
    use super::{MAX_DECODED, MAX_SIDE};
    use image::{DynamicImage, RgbImage};
    use std::{path::Path, sync::OnceLock};
    use windows::{
        Win32::{
            Foundation::{E_FAIL, GENERIC_READ},
            Graphics::Imaging::*,
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
        },
        core::{HSTRING, Interface, Result},
    };

    struct Com(bool);

    impl Com {
        fn new() -> Self {
            Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    pub fn heic_supported() -> bool {
        static SUPPORTED: OnceLock<bool> = OnceLock::new();
        *SUPPORTED.get_or_init(|| {
            // A separate thread, because the caller may have its own COM setup.
            std::thread::spawn(|| {
                let _com = Com::new();
                factory().is_ok_and(|f| unsafe {
                    f.CreateDecoder(&GUID_ContainerFormatHeif, std::ptr::null())
                        .is_ok()
                })
            })
            .join()
            .unwrap_or(false)
        })
    }

    fn factory() -> Result<IWICImagingFactory> {
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
    }

    /// Makes a real HEIC file, so the test does not need somebody's photo.
    #[cfg(test)]
    pub fn encode(path: &Path, width: u32, height: u32, rgb: [u8; 3]) -> Result<()> {
        use windows::Win32::Foundation::GENERIC_WRITE;
        let _com = Com::new();
        unsafe {
            let factory = factory()?;
            let pixels = [rgb[2], rgb[1], rgb[0]].repeat((width * height) as usize);
            let bitmap = factory.CreateBitmapFromMemory(
                width,
                height,
                &GUID_WICPixelFormat24bppBGR,
                width * 3,
                &pixels,
            )?;
            let stream = factory.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)?;
            let encoder = factory.CreateEncoder(&GUID_ContainerFormatHeif, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.ok_or(E_FAIL)?;
            frame.Initialize(None)?;
            frame.WriteSource(&bitmap, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()
        }
    }

    pub fn decode(path: &Path, max: Option<u32>) -> Result<DynamicImage> {
        let _com = Com::new();
        unsafe {
            let factory = factory()?;
            let decoder = factory.CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            let frame = decoder.GetFrame(0)?;
            let (mut width, mut height) = (0, 0);
            frame.GetSize(&mut width, &mut height)?;
            if width == 0
                || height == 0
                || width.max(height) > MAX_SIDE
                || u64::from(width) * u64::from(height) * 3 > MAX_DECODED
            {
                return Err(E_FAIL.into());
            }
            let mut source: IWICBitmapSource = frame.cast()?;
            if let Some(max) = max.filter(|m| width.max(height) > *m) {
                let scale = f64::from(max) / f64::from(width.max(height));
                width = ((f64::from(width) * scale) as u32).max(1);
                height = ((f64::from(height) * scale) as u32).max(1);
                let scaler = factory.CreateBitmapScaler()?;
                scaler.Initialize(&source, width, height, WICBitmapInterpolationModeFant)?;
                source = scaler.cast()?;
            }
            let converter = factory.CreateFormatConverter()?;
            converter.Initialize(
                &source,
                &GUID_WICPixelFormat24bppRGB,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            let stride = width * 3;
            let mut pixels = vec![0u8; stride as usize * height as usize];
            converter.CopyPixels(std::ptr::null(), stride, &mut pixels)?;
            RgbImage::from_raw(width, height, pixels)
                .map(DynamicImage::ImageRgb8)
                .ok_or_else(|| E_FAIL.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn heic_photos_get_a_thumbnail_and_a_full_size_copy() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG_0001.HEIC");
        if !heic_supported() || wic::encode(&photo, 1200, 800, [200, 60, 30]).is_err() {
            eprintln!("SKIPPED: this computer has no HEVC codec");
            return;
        }
        let close = |image: &image::DynamicImage| {
            let rgb = image.to_rgb8();
            let p = rgb.get_pixel(rgb.width() / 2, rgb.height() / 2).0;
            (p[0].abs_diff(200) < 12) && (p[1].abs_diff(60) < 12) && (p[2].abs_diff(30) < 12)
        };
        let small = image::load_from_memory(&thumbnail(&photo).unwrap()).unwrap();
        assert_eq!((small.width(), small.height()), (THUMB, THUMB * 800 / 1200));
        assert!(close(&small));
        let copy = dir.path().join("IMG_0001.jpg");
        heic_to_jpeg(&photo, &copy).unwrap();
        let full = image::open(&copy).unwrap();
        assert_eq!((full.width(), full.height()), (1200, 800));
        assert!(close(&full));
        assert!(photo.exists(), "the original stays");
    }

    #[test]
    fn thumbnails_are_small_and_bad_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("a.png");
        image::RgbImage::from_pixel(900, 300, image::Rgb([9, 90, 200]))
            .save(&good)
            .unwrap();
        let thumb = image::load_from_memory(&thumbnail(&good).unwrap()).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (320, 107));

        for name in ["b.jpg", "c.heic"] {
            let bad = dir.path().join(name);
            fs::write(&bad, b"not an image").unwrap();
            assert!(thumbnail(&bad).is_err());
        }
    }
}
