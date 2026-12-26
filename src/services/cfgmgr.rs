#![expect(
    unsafe_code,
    reason = "cfgmgr32 boundary requires Windows Configuration Manager FFI calls"
)]

use std::ffi::c_void;

use thiserror::Error;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_DRP_ADDRESS, CM_DRP_BUSNUMBER, CM_Get_Child, CM_Get_DevNode_Registry_PropertyW,
    CM_Get_Device_ID_Size, CM_Get_Device_IDW, CM_Get_Sibling, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CONFIGRET, CR_NO_SUCH_DEVNODE, CR_SUCCESS,
};

const DWORD_BYTES: u32 = 4;
const PCI_DEVICE_SHIFT: u32 = 16;
const PCI_FUNCTION_MASK: u32 = 0xFFFF;
const MAX_PCI_DEVICE: u8 = 31;
const MAX_PCI_FUNCTION: u8 = 7;
const PCI_PREFIX: [u16; 4] = [0x0050, 0x0043, 0x0049, 0x005C];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PciAddress {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CfgmgrError {
    #[error("failed to locate device tree root (CONFIGRET {status})")]
    LocateRoot { status: CONFIGRET },
    #[error("failed to enumerate child of devnode {parent} (CONFIGRET {status})")]
    ChildDevnode { parent: u32, status: CONFIGRET },
    #[error("failed to enumerate sibling of devnode {devnode} (CONFIGRET {status})")]
    SiblingDevnode { devnode: u32, status: CONFIGRET },
    #[error("failed to read device instance ID size for devnode {devnode} (CONFIGRET {status})")]
    DeviceIdSize { devnode: u32, status: CONFIGRET },
    #[error("device instance ID for devnode {devnode} has invalid size {size}")]
    InvalidDeviceIdSize { devnode: u32, size: u32 },
    #[error("failed to read device instance ID for devnode {devnode} (CONFIGRET {status})")]
    DeviceId { devnode: u32, status: CONFIGRET },
    #[error("failed to read property {property} for devnode {devnode} (CONFIGRET {status})")]
    PropertyRead {
        devnode: u32,
        property: u32,
        status: CONFIGRET,
    },
    #[error(
        "property {property} for devnode {devnode} has length {length}, expected {DWORD_BYTES}"
    )]
    InvalidPropertyLength {
        devnode: u32,
        property: u32,
        length: u32,
    },
    #[error("PCI bus number {0} exceeds maximum 255")]
    BusOutOfRange(u32),
    #[error("PCI device number {0} exceeds maximum 31")]
    DeviceOutOfRange(u32),
    #[error("PCI function number {0} exceeds maximum 7")]
    FunctionOutOfRange(u32),
}

pub fn enumerate_pci_addresses() -> Result<Vec<PciAddress>, CfgmgrError> {
    let mut root = 0;
    // SAFETY: root is a valid out-pointer; a null device ID requests the device tree root.
    let status =
        unsafe { CM_Locate_DevNodeW(&raw mut root, std::ptr::null(), CM_LOCATE_DEVNODE_NORMAL) };
    if status != CR_SUCCESS {
        return Err(CfgmgrError::LocateRoot { status });
    }

    let mut addresses = Vec::new();
    enumerate_subtree(root, &mut addresses)?;
    Ok(addresses)
}

pub fn decode_pci_address(bus: u32, address: u32) -> Result<PciAddress, CfgmgrError> {
    let bus = u8::try_from(bus).map_err(|_| CfgmgrError::BusOutOfRange(bus))?;

    let device_raw = address >> PCI_DEVICE_SHIFT;
    let device = u8::try_from(device_raw).map_err(|_| CfgmgrError::DeviceOutOfRange(device_raw))?;
    if device > MAX_PCI_DEVICE {
        return Err(CfgmgrError::DeviceOutOfRange(device_raw));
    }

    let function_raw = address & PCI_FUNCTION_MASK;
    let function =
        u8::try_from(function_raw).map_err(|_| CfgmgrError::FunctionOutOfRange(function_raw))?;
    if function > MAX_PCI_FUNCTION {
        return Err(CfgmgrError::FunctionOutOfRange(function_raw));
    }

    Ok(PciAddress {
        bus,
        device,
        function,
    })
}

fn enumerate_subtree(parent: u32, addresses: &mut Vec<PciAddress>) -> Result<(), CfgmgrError> {
    let mut node = 0;
    // SAFETY: node is a valid out-pointer and parent is a devnode from cfgmgr32; flags are zero.
    let status = unsafe { CM_Get_Child(&raw mut node, parent, 0) };
    if status == CR_NO_SUCH_DEVNODE {
        return Ok(());
    }
    if status != CR_SUCCESS {
        return Err(CfgmgrError::ChildDevnode { parent, status });
    }

    loop {
        process_node(node, addresses)?;
        enumerate_subtree(node, addresses)?;

        let mut sibling = 0;
        // SAFETY: sibling is a valid out-pointer and node is a devnode from cfgmgr32; flags are zero.
        let status = unsafe { CM_Get_Sibling(&raw mut sibling, node, 0) };
        if status == CR_NO_SUCH_DEVNODE {
            break;
        }
        if status != CR_SUCCESS {
            return Err(CfgmgrError::SiblingDevnode {
                devnode: node,
                status,
            });
        }
        node = sibling;
    }

    Ok(())
}

fn process_node(devnode: u32, addresses: &mut Vec<PciAddress>) -> Result<(), CfgmgrError> {
    let device_id = read_device_id(devnode)?;
    if !has_pci_prefix(&device_id) {
        return Ok(());
    }

    let Some(bus) = read_location_property(devnode, CM_DRP_BUSNUMBER) else {
        return Ok(());
    };
    let Some(address) = read_location_property(devnode, CM_DRP_ADDRESS) else {
        return Ok(());
    };

    match decode_pci_address(bus, address) {
        Ok(pci_address) => addresses.push(pci_address),
        Err(error) => {
            tracing::debug!(
                devnode,
                bus,
                address,
                error = %error,
                "skipping PCI device with invalid location"
            );
        }
    }

    Ok(())
}

fn read_location_property(devnode: u32, property: u32) -> Option<u32> {
    match read_dword_property(devnode, property) {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::debug!(
                devnode,
                property,
                error = %error,
                "skipping PCI device with unreadable location property"
            );
            None
        }
    }
}

fn read_device_id(devnode: u32) -> Result<Vec<u16>, CfgmgrError> {
    let mut size = 0;
    // SAFETY: size is a valid out-pointer and devnode is a devnode from cfgmgr32; flags are zero.
    let status = unsafe { CM_Get_Device_ID_Size(&raw mut size, devnode, 0) };
    if status != CR_SUCCESS {
        return Err(CfgmgrError::DeviceIdSize { devnode, status });
    }

    let buffer_len = size
        .checked_add(1)
        .ok_or(CfgmgrError::InvalidDeviceIdSize { devnode, size })?;
    let buffer_capacity = usize::try_from(buffer_len)
        .map_err(|_| CfgmgrError::InvalidDeviceIdSize { devnode, size })?;
    let mut buffer = vec![0u16; buffer_capacity];

    // SAFETY: buffer holds buffer_len u16 elements, enough for the ID and its null terminator.
    let status = unsafe { CM_Get_Device_IDW(devnode, buffer.as_mut_ptr(), buffer_len, 0) };
    if status != CR_SUCCESS {
        return Err(CfgmgrError::DeviceId { devnode, status });
    }

    Ok(buffer)
}

fn read_dword_property(devnode: u32, property: u32) -> Result<u32, CfgmgrError> {
    let mut value = 0u32;
    let mut length = DWORD_BYTES;
    // SAFETY: value holds a DWORD, length matches its byte size, and pulRegDataType is optional.
    let status = unsafe {
        CM_Get_DevNode_Registry_PropertyW(
            devnode,
            property,
            std::ptr::null_mut(),
            (&raw mut value).cast::<c_void>(),
            &raw mut length,
            0,
        )
    };
    if status != CR_SUCCESS {
        return Err(CfgmgrError::PropertyRead {
            devnode,
            property,
            status,
        });
    }
    if length != DWORD_BYTES {
        return Err(CfgmgrError::InvalidPropertyLength {
            devnode,
            property,
            length,
        });
    }

    Ok(value)
}

fn has_pci_prefix(device_id: &[u16]) -> bool {
    device_id.get(..PCI_PREFIX.len()) == Some(PCI_PREFIX.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_zero_coordinates_as_valid() {
        let address = decode_pci_address(0, 0).unwrap();

        assert_eq!(
            address,
            PciAddress {
                bus: 0,
                device: 0,
                function: 0,
            }
        );
    }

    #[test]
    fn decodes_device_from_high_word_and_function_from_low_word() {
        let address = decode_pci_address(0, 2 << 16 | 3).unwrap();

        assert_eq!(
            address,
            PciAddress {
                bus: 0,
                device: 2,
                function: 3,
            }
        );
    }

    #[test]
    fn decodes_maximum_pci_coordinates() {
        let address = decode_pci_address(u32::from(u8::MAX), 31 << 16 | 7).unwrap();

        assert_eq!(
            address,
            PciAddress {
                bus: u8::MAX,
                device: 31,
                function: 7,
            }
        );
    }

    #[test]
    fn rejects_bus_above_u8_max() {
        assert_eq!(
            decode_pci_address(256, 0),
            Err(CfgmgrError::BusOutOfRange(256))
        );
    }

    #[test]
    fn rejects_device_above_31() {
        assert_eq!(
            decode_pci_address(0, 32 << 16),
            Err(CfgmgrError::DeviceOutOfRange(32))
        );
        assert_eq!(
            decode_pci_address(0, u32::MAX),
            Err(CfgmgrError::DeviceOutOfRange(65535))
        );
    }

    #[test]
    fn rejects_function_above_7() {
        assert_eq!(
            decode_pci_address(0, 8),
            Err(CfgmgrError::FunctionOutOfRange(8))
        );
        assert_eq!(
            decode_pci_address(0, 0xFFFF),
            Err(CfgmgrError::FunctionOutOfRange(65535))
        );
    }

    #[test]
    fn matches_only_uppercase_pci_prefix() {
        let pci_id = [0x0050, 0x0043, 0x0049, 0x005C, 0x0056];
        let acpi_id = [0x0041, 0x0043, 0x0050, 0x0049, 0x0000];
        let lowercase_id = [0x0070, 0x0063, 0x0069, 0x005C, 0x0056];
        let short_id = [0x0050, 0x0043, 0x0049];

        assert!(has_pci_prefix(&pci_id));
        assert!(!has_pci_prefix(&acpi_id));
        assert!(!has_pci_prefix(&lowercase_id));
        assert!(!has_pci_prefix(&short_id));
    }
}
