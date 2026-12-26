#![expect(
    unsafe_code,
    reason = "TVicPort boundary requires dynamic DLL loading and FFI calls"
)]

use std::{env, path::Path};

use libloading::Library;
use thiserror::Error;

const DLL_NAME: &str = "TVicPort.dll";
const PCI_CONFIG_ADDRESS_PORT: u16 = 0xCF8;
const PCI_CONFIG_DATA_PORT: u16 = 0xCFC;
const PCI_CONFIG_ADDRESS_ENABLE: u32 = 0x8000_0000;
const PCI_CONFIG_OFFSET_MASK: u8 = 0xFC;
const PCI_BOOL_TRUE: i32 = 1;

type OpenFn = unsafe extern "system" fn() -> i32;
type CloseFn = unsafe extern "system" fn();
type TestHardAccessFn = unsafe extern "system" fn() -> i32;
type SetHardAccessFn = unsafe extern "system" fn(i32);
type ReadPortLFn = unsafe extern "system" fn(u16) -> u32;
type WritePortLFn = unsafe extern "system" fn(u16, u32);
type MapPhysToLinearFn = unsafe extern "system" fn(u32, u32) -> u32;
type UnmapMemoryFn = unsafe extern "system" fn(u32, u32);
type GetMemLFn = unsafe extern "system" fn(u32, u32) -> u32;
type SetMemLFn = unsafe extern "system" fn(u32, u32, u32);

#[derive(Debug, Error)]
pub enum TvicError {
    #[error("failed to load TVicPort.dll")]
    LoadDll {
        #[source]
        source: libloading::Error,
    },
    #[error("missing TVicPort export {name}")]
    MissingExport {
        name: &'static str,
        #[source]
        source: libloading::Error,
    },
    #[error("failed to enable hardware access")]
    HardAccessUnavailable,
    #[error("failed to open TVicPort driver")]
    OpenFailed,
    #[error("PCI device {0} out of range (expected 0..32)")]
    InvalidDevice(u8),
    #[error("PCI function {0} out of range (expected 0..8)")]
    InvalidFunction(u8),
    #[error("invalid physical address 0x{0:08X}")]
    InvalidPhysicalAddress(u32),
    #[error("mapping size must be nonzero")]
    InvalidMapSize,
    #[error("failed to map physical address 0x{phys:08X} with size 0x{size:X}")]
    MapFailed { phys: u32, size: u32 },
}

pub struct TvicPort {
    _library: Library,
    close: CloseFn,
    read_port_l: ReadPortLFn,
    write_port_l: WritePortLFn,
    map_phys: MapPhysToLinearFn,
    unmap: UnmapMemoryFn,
    read_mem_l: GetMemLFn,
    write_mem_l: SetMemLFn,
}

impl TvicPort {
    pub fn open() -> Result<Self, TvicError> {
        let library = load_library()?;

        let open: OpenFn = load_symbol(&library, "OpenTVicPort")?;
        let close: CloseFn = load_symbol(&library, "CloseTVicPort")?;
        let test_hard_access: TestHardAccessFn = load_symbol(&library, "TestHardAccess")?;
        let set_hard_access: SetHardAccessFn = load_symbol(&library, "SetHardAccess")?;
        let read_port_l: ReadPortLFn = load_symbol(&library, "ReadPortL")?;
        let write_port_l: WritePortLFn = load_symbol(&library, "WritePortL")?;
        let map_phys: MapPhysToLinearFn = load_symbol(&library, "MapPhysToLinear")?;
        let unmap: UnmapMemoryFn = load_symbol(&library, "UnmapMemory")?;
        let read_mem_l: GetMemLFn = load_symbol(&library, "GetMemL")?;
        let write_mem_l: SetMemLFn = load_symbol(&library, "SetMemL")?;

        // SAFETY: TestHardAccess is resolved from the retained library and matches TVicPort.h.
        if unsafe { test_hard_access() } == 0 {
            // SAFETY: SetHardAccess is resolved from the retained library and matches TVicPort.h.
            unsafe { set_hard_access(PCI_BOOL_TRUE) };
            // SAFETY: TestHardAccess is resolved from the retained library and matches TVicPort.h.
            if unsafe { test_hard_access() } == 0 {
                return Err(TvicError::HardAccessUnavailable);
            }
        }

        // SAFETY: OpenTVicPort is resolved from the retained library and matches TVicPort.h.
        if unsafe { open() } == 0 {
            return Err(TvicError::OpenFailed);
        }

        Ok(Self {
            _library: library,
            close,
            read_port_l,
            write_port_l,
            map_phys,
            unmap,
            read_mem_l,
            write_mem_l,
        })
    }

    pub fn read_pcie32(
        &self,
        bus: u8,
        device: u8,
        function: u8,
        offset: u8,
    ) -> Result<u32, TvicError> {
        let address = pci_address(bus, device, function, offset)?;
        // SAFETY: WritePortL is resolved from the retained library and writes a 32-bit PCI address port.
        unsafe { (self.write_port_l)(PCI_CONFIG_ADDRESS_PORT, address) };
        // SAFETY: ReadPortL is resolved from the retained library and reads the 32-bit PCI data port.
        Ok(unsafe { (self.read_port_l)(PCI_CONFIG_DATA_PORT) })
    }

    pub fn map_phys(&self, phys: u32, size: u32) -> Result<u32, TvicError> {
        if phys == 0 || phys == u32::MAX {
            return Err(TvicError::InvalidPhysicalAddress(phys));
        }
        if size == 0 {
            return Err(TvicError::InvalidMapSize);
        }

        // SAFETY: MapPhysToLinear is resolved from the retained library with TVicPort.h arguments.
        let mapped = unsafe { (self.map_phys)(phys, size) };
        if mapped == 0 {
            return Err(TvicError::MapFailed { phys, size });
        }
        Ok(mapped)
    }

    pub fn unmap(&self, phys: u32, size: u32) {
        // SAFETY: UnmapMemory is resolved from the retained library and accepts the physical address and size.
        unsafe { (self.unmap)(phys, size) };
    }

    pub fn read_mem32(&self, mapped: u32, offset: u32) -> u32 {
        // SAFETY: GetMemL is resolved from the retained library and reads from the mapped physical memory.
        unsafe { (self.read_mem_l)(mapped, offset) }
    }

    pub fn write_mem32(&self, mapped: u32, offset: u32, value: u32) {
        // SAFETY: SetMemL is resolved from the retained library and writes to the mapped physical memory.
        unsafe { (self.write_mem_l)(mapped, offset, value) };
    }
}

impl Drop for TvicPort {
    fn drop(&mut self) {
        // SAFETY: CloseTVicPort is resolved from the retained library and runs after a successful open.
        unsafe { (self.close)() };
    }
}

fn load_library() -> Result<Library, TvicError> {
    let mut last_error = match load_library_at(Path::new(DLL_NAME)) {
        Ok(library) => return Ok(library),
        Err(source) => source,
    };

    if let Some(root) = env::var_os("SystemRoot").or_else(|| env::var_os("WINDIR")) {
        for dir in ["system", "SysWOW64", "System32"] {
            let path = Path::new(&root).join(dir).join(DLL_NAME);
            match load_library_at(&path) {
                Ok(library) => return Ok(library),
                Err(source) => last_error = source,
            }
        }
    }

    Err(TvicError::LoadDll { source: last_error })
}

fn load_library_at(path: &Path) -> Result<Library, libloading::Error> {
    // SAFETY: loading TVicPort.dll runs its trusted init and term routines.
    unsafe { Library::new(path) }
}

fn load_symbol<T: Copy>(library: &Library, name: &'static str) -> Result<T, TvicError> {
    // SAFETY: call sites request fixed exports with signatures matching TVicPort.h.
    let symbol = unsafe { library.get::<T>(name) }
        .map_err(|source| TvicError::MissingExport { name, source })?;
    Ok(*symbol)
}

const fn pci_address(bus: u8, device: u8, function: u8, offset: u8) -> Result<u32, TvicError> {
    if device >= 32 {
        return Err(TvicError::InvalidDevice(device));
    }
    if function >= 8 {
        return Err(TvicError::InvalidFunction(function));
    }

    Ok(PCI_CONFIG_ADDRESS_ENABLE
        | (bus as u32) << 16
        | (device as u32) << 11
        | (function as u32) << 8
        | (offset & PCI_CONFIG_OFFSET_MASK) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_default_gpu_bar_address() {
        let address = pci_address(0, 2, 0, 0x10).unwrap();

        assert_eq!(address, 0x8000_1010);
    }

    #[test]
    fn composes_maximum_pci_coordinates_and_masks_offset() {
        let address = pci_address(0x12, 31, 7, 0xFF).unwrap();

        assert_eq!(address, 0x8000_0000 | 0x12 << 16 | 31 << 11 | 7 << 8 | 0xFC);
        assert_eq!(address, 0x8012_FFFC);
    }

    #[test]
    fn rejects_device_out_of_range() {
        let result = pci_address(0, 32, 0, 0);

        assert!(matches!(result, Err(TvicError::InvalidDevice(32))));
    }

    #[test]
    fn rejects_function_out_of_range() {
        let result = pci_address(0, 2, 8, 0);

        assert!(matches!(result, Err(TvicError::InvalidFunction(8))));
    }
}
