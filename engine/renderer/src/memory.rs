//! DXGI reports memory in use by this process on the adapter's local segment.
//! Do not call a shared-memory adapter's RAM "VRAM", or guess between identical cards.
#[cfg(windows)]
use windows::{Win32::Graphics::Dxgi::*, core::Interface};
#[derive(Default)]
pub struct Memory {
    #[cfg(windows)]
    adapter: Option<IDXGIAdapter3>,
}
impl Memory {
    #[cfg(windows)]
    pub fn new(info: &wgpu::AdapterInfo) -> Self {
        fn find(info: &wgpu::AdapterInfo) -> Option<IDXGIAdapter3> {
            if info.device_type != wgpu::DeviceType::DiscreteGpu {
                return None;
            }
            // SAFETY: factory and adapter COM references are owned by the wrappers.
            // Calls return typed objects and copied descriptor values, no retained pointers.
            let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
            let mut found = None;
            for i in 0..64 {
                let Ok(raw) = (unsafe { factory.EnumAdapters1(i) }) else {
                    break;
                };
                let desc = unsafe { raw.GetDesc1() }.ok()?;
                if desc.VendorId == info.vendor && desc.DeviceId == info.device {
                    if found.is_some() || desc.DedicatedVideoMemory == 0 {
                        return None;
                    }
                    found = Some(raw.cast().ok()?);
                }
            }
            found
        }
        Self {
            adapter: find(info),
        }
    }
    #[cfg(not(windows))]
    pub fn new(_: &wgpu::AdapterInfo) -> Self {
        Self::default()
    }
    #[cfg(windows)]
    pub fn used(&self) -> Option<u64> {
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: the output struct is live, correctly aligned and valid for the call.
        unsafe {
            self.adapter.as_ref()?.QueryVideoMemoryInfo(
                0,
                DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
                &mut info,
            )
        }
        .ok()?;
        Some(info.CurrentUsage)
    }
    #[cfg(not(windows))]
    pub fn used(&self) -> Option<u64> {
        None
    }
}
