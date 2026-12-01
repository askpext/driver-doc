use super::*;
use windows::{
    Data::Pdf::{PdfDocument, PdfPage},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    },
    Storage::{StorageFile, Streams::IRandomAccessStream},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{HSTRING, Interface},
};
mod software_pdf;
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}
struct Page(PdfPage);
impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}
#[derive(Default)]
pub(super) struct Backend {
    renderer: Option<software_pdf::SoftwarePdf>,
    pdf: Option<PdfDocument>,
    stream: Option<IRandomAccessStream>,
    apartment: Option<Apartment>,
}
impl Backend {
    pub fn clear(&mut self) {
        self.renderer = None;
        self.pdf = None;
        if let Some(stream) = self.stream.take() {
            let _ = stream.Close();
        }
        self.apartment = None;
    }
    fn initialize(&mut self) -> Result<(), String> {
        if self.apartment.is_none() {
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
            self.apartment = Some(Apartment);
        }
        Ok(())
    }
    pub fn open(
        &mut self,
        path: &Path,
        generation: &AtomicU64,
        expected: u64,
    ) -> Result<Content, String> {
        let meta = check_file(path)?;
        let pdf = kind(path) == Kind::Pdf;
        let limit = if pdf { MAX_PDF_BYTES } else { MAX_IMAGE_BYTES };
        if meta.len() > limit {
            return Err(format!(
                "This file exceeds the {} MiB preview limit.",
                limit / 1024 / 1024
            ));
        }
        self.initialize()?;
        check(generation, expected)?;
        // Strip shell extended prefixes without lossy filename conversion.
        use std::os::windows::ffi::OsStrExt;
        let mut wide = path.as_os_str().encode_wide().collect::<Vec<_>>();
        if wide.starts_with(&[92, 92, 63, 92, 85, 78, 67, 92]) {
            wide.splice(0..8, [92, 92]);
        } else if wide.starts_with(&[92, 92, 63, 92]) {
            wide.drain(0..4);
        }
        let name = HSTRING::from_wide(&wide);
        let file = StorageFile::GetFileFromPathAsync(&name)
            .and_then(|op| op.join())
            .map_err(|e| format!("Could not open preview: {e}"))?;
        check(generation, expected)?;
        let stream = file
            .OpenReadAsync()
            .and_then(|op| op.join())
            .and_then(|s| s.cast::<IRandomAccessStream>())
            .map_err(|e| e.to_string())?;
        if stream.Size().map_err(|e| e.to_string())? > limit {
            let _ = stream.Close();
            return Err("The file grew beyond the preview limit. Try a smaller file.".into());
        }
        self.stream = Some(stream.clone());
        if pdf {
            let document = PdfDocument::LoadFromStreamAsync(&stream)
                .and_then(|op| op.join())
                .map_err(|e| {
                    format!(
                        "Windows could not preview this PDF. It may be encrypted or damaged. {e}"
                    )
                })?;
            let pages = document.PageCount().map_err(|e| e.to_string())?;
            if pages == 0 || pages > 20_000 {
                return Err(
                    "This PDF has no pages or exceeds the 20,000-page preview limit.".into(),
                );
            }
            self.pdf = Some(document);
            self.page(0, generation, expected)
        } else {
            let result = decode(&stream, generation, expected, 0, 0);
            if let Some(stream) = self.stream.take() {
                let _ = stream.Close();
            }
            result
        }
    }
    pub fn page(
        &mut self,
        index: u32,
        generation: &AtomicU64,
        expected: u64,
    ) -> Result<Content, String> {
        check(generation, expected)?;
        let document = self
            .pdf
            .as_ref()
            .ok_or("Open the PDF again to preview a page.")?;
        let pages = document.PageCount().map_err(|e| e.to_string())?;
        if index >= pages {
            return Err("That PDF page no longer exists.".into());
        }
        let page = Page(document.GetPage(index).map_err(|e| e.to_string())?);
        let size = page.0.Size().map_err(|e| e.to_string())?;
        if !size.Width.is_finite()
            || !size.Height.is_finite()
            || size.Width <= 0.0
            || size.Height <= 0.0
        {
            return Err("Invalid PDF page dimensions.".into());
        }
        let scale = MAX_SIDE as f64 / (size.Width as f64).max(size.Height as f64);
        let width = (size.Width as f64 * scale)
            .round()
            .clamp(1.0, MAX_SIDE as f64) as u32;
        let height = (size.Height as f64 * scale)
            .round()
            .clamp(1.0, MAX_SIDE as f64) as u32;
        if self.renderer.is_none() {
            self.renderer = Some(
                software_pdf::SoftwarePdf::new()
                    .map_err(|e| format!("Could not start the PDF software renderer: {e}"))?,
            );
        }
        let rgba = self
            .renderer
            .as_ref()
            .unwrap()
            .render(&page.0, width, height, size.Width, size.Height)
            .map_err(|e| format!("Could not render this PDF page: {e}"))?;
        check(generation, expected)?;
        Ok(Content::Bitmap {
            width,
            height,
            source_width: width,
            source_height: height,
            rgba,
            pages,
            page: index,
        })
    }
}
fn check(generation: &AtomicU64, expected: u64) -> Result<(), String> {
    if generation.load(Ordering::Relaxed) != expected {
        Err("Preview cancelled.".into())
    } else {
        Ok(())
    }
}
fn decode(
    stream: &IRandomAccessStream,
    generation: &AtomicU64,
    expected: u64,
    pages: u32,
    page: u32,
) -> Result<Content, String> {
    check(generation, expected)?;
    let decoder = BitmapDecoder::CreateAsync(stream)
        .and_then(|op| op.join())
        .map_err(|e| {
            format!("Windows has no usable decoder for this image, or it is damaged. {e}")
        })?;
    let source_width = decoder.OrientedPixelWidth().map_err(|e| e.to_string())?;
    let source_height = decoder.OrientedPixelHeight().map_err(|e| e.to_string())?;
    if source_width == 0
        || source_height == 0
        || source_width as u64 * source_height as u64 > 32_000_000
    {
        return Err("Image exceeds the 32-megapixel preview limit.".into());
    }
    let scale = (MAX_SIDE as f64 / (source_width.max(source_height) as f64)).min(1.0);
    let width = (source_width as f64 * scale).round().max(1.0) as u32;
    let height = (source_height as f64 * scale).round().max(1.0) as u32;
    let transform = BitmapTransform::new().map_err(|e| e.to_string())?;
    // Scaling is applied before EXIF orientation, so use raw decoder dimensions here.
    let raw_width = decoder.PixelWidth().map_err(|e| e.to_string())?;
    let raw_height = decoder.PixelHeight().map_err(|e| e.to_string())?;
    transform
        .SetScaledWidth((raw_width as f64 * scale).round().max(1.0) as u32)
        .map_err(|e| e.to_string())?;
    transform
        .SetScaledHeight((raw_height as f64 * scale).round().max(1.0) as u32)
        .map_err(|e| e.to_string())?;
    transform
        .SetInterpolationMode(BitmapInterpolationMode::Fant)
        .map_err(|e| e.to_string())?;
    check(generation, expected)?;
    let provider = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )
        .and_then(|op| op.join())
        .map_err(|e| e.to_string())?;
    check(generation, expected)?;
    let rgba = provider
        .DetachPixelData()
        .map_err(|e| e.to_string())?
        .to_vec();
    if rgba.len() != width as usize * height as usize * 4 {
        return Err("Image dimensions changed while decoding.".into());
    }
    Ok(Content::Bitmap {
        width,
        height,
        source_width,
        source_height,
        rgba,
        pages,
        page,
    })
}
