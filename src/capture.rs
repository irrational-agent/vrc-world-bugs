//! Takes a picture of the game window, even if something covers it.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use image::RgbaImage;
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HMODULE, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{Interface, factory};

use crate::language::tr;

const PATIENCE: Duration = Duration::from_millis(1500);

/// The picture and the Unix time in milliseconds when it was taken.
pub fn window(hwnd: HWND) -> Result<(RgbaImage, i64)> {
    unsafe {
        // Fails harmlessly if the thread is ready already.
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let (device, context) = device()?;
    let item: GraphicsCaptureItem = unsafe {
        factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?
            .CreateForWindow(hwnd)
            .context(tr("Windows не дозволяє зняти це вікно", "Windows does not let this window be captured"))?
    };
    let winrt: IDirect3DDevice =
        unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? }.cast()?;
    let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, format, 1, item.Size()?)?;
    let session = pool.CreateCaptureSession(&item)?;
    // Older versions of Windows cannot hide the pointer and the yellow frame.
    let _ = session.SetIsCursorCaptureEnabled(false);
    let _ = session.SetIsBorderRequired(false);
    session.StartCapture()?;

    let deadline = Instant::now() + PATIENCE;
    let frame = loop {
        if let Ok(frame) = pool.TryGetNextFrame() {
            break frame;
        }
        ensure!(Instant::now() < deadline, tr("гра не показала жодного кадру", "the game did not show a single frame"));
        std::thread::sleep(Duration::from_millis(2));
    };
    let at = crate::gamelog::now();
    let picture = read(&device, &context, &frame, client_area(hwnd));
    let _ = frame.Close();
    let _ = session.Close();
    let _ = pool.Close();
    Ok((picture?, at))
}

fn device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    Ok((
        device.context(tr("немає D3D11", "there is no D3D11"))?,
        context.context(tr("немає D3D11", "there is no D3D11"))?,
    ))
}

/// The part of the captured window inside its frame and title bar.
fn client_area(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut frame = RECT::default();
        let size = size_of::<RECT>() as u32;
        DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut frame).cast(), size).ok()?;
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client).ok()?;
        let mut corner = POINT::default();
        ClientToScreen(hwnd, &mut corner).ok().ok()?;
        let (left, top) = (corner.x - frame.left, corner.y - frame.top);
        Some(RECT { left, top, right: left + client.right, bottom: top + client.bottom })
    }
}

fn read(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    frame: &Direct3D11CaptureFrame,
    area: Option<RECT>,
) -> Result<RgbaImage> {
    unsafe {
        let source: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        source.GetDesc(&mut desc);
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            ..desc
        };
        let mut staging = None;
        device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
        let staging: ID3D11Texture2D =
            staging.context(tr("немає пам'яті на знімок", "there is no memory for the screenshot"))?;
        context.CopyResource(&staging, &source);

        let size = frame.ContentSize()?;
        let (width, height) = ((size.Width as u32).min(desc.Width), (size.Height as u32).min(desc.Height));
        let [left, top, right, bottom] = match area {
            Some(r) => [
                r.left.clamp(0, width as i32) as u32,
                r.top.clamp(0, height as i32) as u32,
                r.right.clamp(0, width as i32) as u32,
                r.bottom.clamp(0, height as i32) as u32,
            ],
            None => [0, 0, width, height],
        };
        if left >= right || top >= bottom {
            bail!(tr("вікно гри згорнуто", "the game's window is minimised"));
        }

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let mut pixels = Vec::with_capacity(((right - left) * (bottom - top)) as usize * 4);
        for y in top..bottom {
            let start = (mapped.pData as *const u8).add(y as usize * mapped.RowPitch as usize + left as usize * 4);
            let row = std::slice::from_raw_parts(start, (right - left) as usize * 4);
            pixels.extend(row.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]));
        }
        context.Unmap(&staging, 0);
        RgbaImage::from_raw(right - left, bottom - top, pixels)
            .context(tr("дивний розмір знімка", "the screenshot has an odd size"))
    }
}
