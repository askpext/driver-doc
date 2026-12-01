//! CPU-only WARP surface prevents PDF previews from creating an independent hardware device.
use windows::{
    Data::Pdf::PdfPage,
    Win32::{
        Foundation::POINT,
        Graphics::{
            Direct2D::Common::{D2D_COLOR_F, D2D_RECT_F},
            Direct3D::{D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0},
            Direct3D11::*,
            Dxgi::{Common::*, IDXGIDevice, IDXGISurface},
        },
        System::{
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            WinRT::Pdf::{IPdfRendererNative, PDF_RENDER_PARAMS},
        },
    },
    core::{Interface, Result},
};
pub(super) struct SoftwarePdf {
    renderer: IPdfRendererNative,
    context: ID3D11DeviceContext,
    device: ID3D11Device,
    _library: Library,
}
struct Library(windows::Win32::Foundation::HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::FreeLibrary(self.0) };
    }
}
impl SoftwarePdf {
    pub fn new() -> Result<Self> {
        let mut device = None;
        let mut context = None;
        // SAFETY: WARP is explicitly requested; no adapter, window, or hardware driver is selected.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.ok_or_else(windows::core::Error::from_thread)?;
        let context = context.ok_or_else(windows::core::Error::from_thread)?;
        let dxgi: IDXGIDevice = device.cast()?;
        // Load only for an explicit PDF preview, and keep the DLL alive through all COM releases.
        let library = Library(unsafe {
            LoadLibraryExW(
                windows::core::w!("windows.data.pdf.dll"),
                None,
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        }?);
        let address = unsafe { GetProcAddress(library.0, windows::core::s!("PdfCreateRenderer")) }
            .ok_or_else(windows::core::Error::from_thread)?;
        type Create = unsafe extern "system" fn(
            *mut std::ffi::c_void,
            *mut *mut std::ffi::c_void,
        ) -> windows::core::HRESULT;
        // SAFETY: this is the documented PdfCreateRenderer export and its exact COM ABI.
        let create: Create = unsafe { std::mem::transmute(address) };
        let mut pointer = std::ptr::null_mut();
        unsafe { create(dxgi.as_raw(), &mut pointer) }.ok()?;
        if pointer.is_null() {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80004003u32 as i32,
            )));
        }
        let renderer = unsafe { IPdfRendererNative::from_raw(pointer) };
        Ok(Self {
            renderer,
            context,
            device,
            _library: library,
        })
    }
    pub fn render(
        &self,
        page: &PdfPage,
        width: u32,
        height: u32,
        source_width: f32,
        source_height: f32,
    ) -> Result<Vec<u8>> {
        if width == 0 || height == 0 || width > super::MAX_SIDE || height > super::MAX_SIDE {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let mut target = None;
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut target))?;
        }
        let target = target.ok_or_else(windows::core::Error::from_thread)?;
        let surface: IDXGISurface = target.cast()?;
        let params = PDF_RENDER_PARAMS {
            SourceRect: D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: source_width,
                bottom: source_height,
            },
            DestinationWidth: width,
            DestinationHeight: height,
            BackgroundColor: D2D_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            IgnoreHighContrast: false,
        };
        let unknown: windows::core::IUnknown = page.cast()?;
        unsafe {
            self.renderer.RenderPageToSurface(
                &unknown,
                &surface,
                POINT { x: 0, y: 0 },
                Some(&params),
            )?;
        }
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..desc
        };
        let mut staging = None;
        unsafe {
            self.device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
        }
        let staging = staging.ok_or_else(windows::core::Error::from_thread)?;
        unsafe {
            self.context.CopyResource(&staging, &target);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            if mapped.pData.is_null() || mapped.RowPitch < width * 4 {
                self.context.Unmap(&staging, 0);
                return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                    0x80004005u32 as i32,
                )));
            }
            // SAFETY: Map guarantees height rows of RowPitch bytes; copy only width*4 per row.
            let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
            for y in 0..height as usize {
                let row = std::slice::from_raw_parts(
                    mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize),
                    width as usize * 4,
                );
                for pixel in row.chunks_exact(4) {
                    let a = pixel[3] as u32;
                    for c in [2, 1, 0] {
                        rgba.push(if a == 0 {
                            0
                        } else {
                            (pixel[c] as u32 * 255 / a).min(255) as u8
                        });
                    }
                    rgba.push(a as u8);
                }
            }
            self.context.Unmap(&staging, 0);
            Ok(rgba)
        }
    }
}
