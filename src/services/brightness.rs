use std::io;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};

use thiserror::Error;

use crate::lib::lvx::{LvxError, LvxRegister};
use crate::services::cfgmgr::{PciAddress, enumerate_pci_addresses};
use crate::services::tvic::{TvicError, TvicPort};

const INTEL_VENDOR_ID: u16 = 0x8086;
const PCI_CONFIG_VENDOR_DEVICE_OFFSET: u8 = 0x00;
const PCI_CONFIG_CLASS_REVISION_OFFSET: u8 = 0x08;
const DISPLAY_BASE_CLASS: u8 = 0x03;
const MMIO_BAR_OFFSET: u8 = 0x10;
const MMIO_BAR_UPPER_OFFSET: u8 = 0x14;
const PCI_BAR_IO_BIT: u32 = 0x01;
const PCI_BAR_TYPE_MASK: u32 = 0x06;
const PCI_BAR_TYPE_64BIT: u32 = 0x04;
const PCI_BAR_BASE_MASK: u32 = 0xFFFF_FFF0;
const LVX_OFFSET: u32 = 0xC8254;
const MAP_SIZE: u32 = 0xC9000;
const DEFAULT_PCI_ADDRESS: PciAddress = PciAddress {
    bus: 0,
    device: 2,
    function: 0,
};

const _: () = assert!(LVX_OFFSET < MAP_SIZE);

#[derive(Debug, Error)]
pub enum BrightnessError {
    #[error(transparent)]
    Tvic(#[from] TvicError),
    #[error(transparent)]
    Lvx(#[from] LvxError),
    #[error("no compatible Intel display GPU found")]
    NoCompatibleGpu,
    #[error("failed to spawn brightness worker thread")]
    WorkerSpawn {
        #[source]
        source: io::Error,
    },
    #[error("brightness worker is not running")]
    WorkerSend,
}

#[derive(Debug)]
struct MappedBar {
    linear: u32,
    physical: u32,
    size: u32,
}

pub struct BrightnessController {
    port: TvicPort,
    mapping: MappedBar,
}

impl BrightnessController {
    pub fn new() -> Result<Self, BrightnessError> {
        let port = TvicPort::open()?;
        let mapping = find_compatible_mapping(&port)?;
        Ok(Self { port, mapping })
    }

    pub fn read_percent(&self) -> Result<u8, BrightnessError> {
        Ok(self.read_register()?.percent())
    }

    pub fn set_percent(&self, percent: u8) -> Result<(), BrightnessError> {
        let current = self.read_register()?;
        let target = LvxRegister::from_percent(current.period(), percent)?;
        self.port
            .write_mem32(self.mapping.linear, LVX_OFFSET, target.raw());
        Ok(())
    }

    fn read_register(&self) -> Result<LvxRegister, BrightnessError> {
        let raw = self.port.read_mem32(self.mapping.linear, LVX_OFFSET);
        Ok(LvxRegister::from_raw(raw)?)
    }
}

impl Drop for BrightnessController {
    fn drop(&mut self) {
        self.port.unmap(self.mapping.physical, self.mapping.size);
    }
}

fn find_compatible_mapping(port: &TvicPort) -> Result<MappedBar, BrightnessError> {
    let mut tried = Vec::new();
    match enumerate_pci_addresses() {
        Ok(addresses) => {
            for address in addresses {
                if tried.contains(&address) {
                    continue;
                }
                tried.push(address);
                if let Some(mapping) = probe_candidate(port, address)? {
                    return Ok(mapping);
                }
            }
        }
        Err(error) => {
            tracing::debug!(
                error = %error,
                "PCI GPU enumeration failed; trying default location"
            );
        }
    }

    if !tried.contains(&DEFAULT_PCI_ADDRESS)
        && let Some(mapping) = probe_candidate(port, DEFAULT_PCI_ADDRESS)?
    {
        return Ok(mapping);
    }

    Err(BrightnessError::NoCompatibleGpu)
}

fn probe_candidate(port: &TvicPort, address: PciAddress) -> Result<Option<MappedBar>, TvicError> {
    let vendor_device = port.read_pcie32(
        address.bus,
        address.device,
        address.function,
        PCI_CONFIG_VENDOR_DEVICE_OFFSET,
    )?;
    let vendor_id = decode_vendor_id(vendor_device);
    if vendor_id != INTEL_VENDOR_ID {
        tracing::debug!(
            bus = address.bus,
            device = address.device,
            function = address.function,
            vendor = vendor_id,
            "rejecting non-Intel PCI device"
        );
        return Ok(None);
    }

    let class_revision = port.read_pcie32(
        address.bus,
        address.device,
        address.function,
        PCI_CONFIG_CLASS_REVISION_OFFSET,
    )?;
    let base_class = decode_base_class(class_revision);
    if base_class != DISPLAY_BASE_CLASS {
        tracing::debug!(
            bus = address.bus,
            device = address.device,
            function = address.function,
            base_class,
            "rejecting Intel PCI device outside display class"
        );
        return Ok(None);
    }

    let bar_low = port.read_pcie32(
        address.bus,
        address.device,
        address.function,
        MMIO_BAR_OFFSET,
    )?;
    let bar_upper = port.read_pcie32(
        address.bus,
        address.device,
        address.function,
        MMIO_BAR_UPPER_OFFSET,
    )?;
    let Some(physical) = memory_bar_base(bar_low, bar_upper) else {
        tracing::debug!(
            bus = address.bus,
            device = address.device,
            function = address.function,
            bar_low,
            bar_upper,
            "rejecting Intel display GPU with invalid MMIO BAR"
        );
        return Ok(None);
    };

    let linear = port.map_phys(physical, MAP_SIZE)?;
    let raw_lvx = port.read_mem32(linear, LVX_OFFSET);
    if let Err(error) = LvxRegister::from_raw(raw_lvx) {
        port.unmap(physical, MAP_SIZE);
        tracing::debug!(
            bus = address.bus,
            device = address.device,
            function = address.function,
            error = %error,
            "rejecting Intel display GPU with invalid LVX register"
        );
        return Ok(None);
    }

    Ok(Some(MappedBar {
        linear,
        physical,
        size: MAP_SIZE,
    }))
}

fn decode_vendor_id(vendor_device: u32) -> u16 {
    let bytes = vendor_device.to_le_bytes();
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn decode_base_class(class_revision: u32) -> u8 {
    class_revision.to_be_bytes()[0]
}

fn memory_bar_base(bar_low: u32, bar_upper: u32) -> Option<u32> {
    if bar_low & PCI_BAR_IO_BIT != 0 {
        return None;
    }
    if (bar_low & PCI_BAR_TYPE_MASK) == PCI_BAR_TYPE_64BIT && bar_upper != 0 {
        return None;
    }

    let base = bar_low & PCI_BAR_BASE_MASK;
    if base == 0 || base == PCI_BAR_BASE_MASK {
        return None;
    }
    Some(base)
}

#[derive(Debug)]
enum WorkerCommand {
    Set(u8),
    Shutdown,
}

pub struct BrightnessWorker {
    sender: Sender<WorkerCommand>,
    thread: Option<JoinHandle<()>>,
}

impl BrightnessWorker {
    pub fn spawn(controller: BrightnessController) -> Result<Self, BrightnessError> {
        Self::spawn_with(move |percent| {
            if let Err(error) = controller.set_percent(percent) {
                tracing::error!(
                    percent,
                    error = %error,
                    "failed to apply brightness"
                );
            }
        })
    }

    pub fn set_percent(&self, percent: u8) -> Result<(), BrightnessError> {
        self.sender
            .send(WorkerCommand::Set(percent))
            .map_err(|_| BrightnessError::WorkerSend)
    }

    fn spawn_with<F>(apply: F) -> Result<Self, BrightnessError>
    where
        F: FnMut(u8) + Send + 'static,
    {
        let (sender, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("brightness-worker".to_owned())
            .spawn(move || run_worker(&receiver, apply))
            .map_err(|source| BrightnessError::WorkerSpawn { source })?;
        Ok(Self {
            sender,
            thread: Some(thread),
        })
    }
}

impl Drop for BrightnessWorker {
    fn drop(&mut self) {
        if self.sender.send(WorkerCommand::Shutdown).is_err() {
            tracing::debug!("brightness worker channel already closed");
        }
        if let Some(thread) = self.thread.take()
            && let Err(error) = thread.join()
        {
            tracing::error!(error = ?error, "brightness worker thread panicked");
        }
    }
}

fn run_worker<F>(receiver: &Receiver<WorkerCommand>, mut apply: F)
where
    F: FnMut(u8),
{
    while let Ok(WorkerCommand::Set(mut latest)) = receiver.recv() {
        let mut shutting_down = false;
        loop {
            match receiver.try_recv() {
                Ok(WorkerCommand::Set(percent)) => latest = percent,
                Ok(WorkerCommand::Shutdown) | Err(TryRecvError::Disconnected) => {
                    shutting_down = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        apply(latest);
        if shutting_down {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn decodes_intel_vendor_id() {
        assert_eq!(decode_vendor_id(0x1234_8086), INTEL_VENDOR_ID);
    }

    #[test]
    fn rejects_non_intel_vendor_id() {
        assert_ne!(decode_vendor_id(0x1234_1002), INTEL_VENDOR_ID);
    }

    #[test]
    fn decodes_display_base_class() {
        assert_eq!(decode_base_class(0x0300_0009), DISPLAY_BASE_CLASS);
        assert_ne!(decode_base_class(0x0400_0000), DISPLAY_BASE_CLASS);
    }

    #[test]
    fn rejects_io_bar() {
        assert_eq!(memory_bar_base(0xE000_0001, 0), None);
    }

    #[test]
    fn rejects_64_bit_bar_with_nonzero_upper_dword() {
        assert_eq!(memory_bar_base(0xE000_000C, 1), None);
    }

    #[test]
    fn accepts_64_bit_bar_with_zero_upper_dword() {
        assert_eq!(memory_bar_base(0xE000_000C, 0), Some(0xE000_0000));
    }

    #[test]
    fn ignores_upper_dword_for_32_bit_bar() {
        assert_eq!(memory_bar_base(0xC000_0000, 0xFFFF_FFFF), Some(0xC000_0000));
    }

    #[test]
    fn rejects_invalid_bar_bases() {
        assert_eq!(memory_bar_base(0x0000_0000, 0), None);
        assert_eq!(memory_bar_base(0x0000_0008, 0), None);
        assert_eq!(memory_bar_base(0xFFFF_FFF0, 0), None);
        assert_eq!(memory_bar_base(0xFFFF_FFF8, 0), None);
    }

    #[test]
    fn accepts_valid_memory_bar_base() {
        assert_eq!(memory_bar_base(0xC123_4560, 0), Some(0xC123_4560));
    }

    #[test]
    fn worker_applies_only_latest_queued_value() {
        let (applied_tx, applied_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();

        let worker = BrightnessWorker::spawn_with(move |percent| {
            applied_tx.send(percent).unwrap();
            release_rx.recv().unwrap();
        })
        .unwrap();

        worker.set_percent(10).unwrap();
        assert_eq!(applied_rx.recv_timeout(Duration::from_secs(1)).unwrap(), 10);

        worker.set_percent(20).unwrap();
        worker.set_percent(30).unwrap();
        worker.set_percent(40).unwrap();

        release_tx.send(()).unwrap();
        assert_eq!(applied_rx.recv_timeout(Duration::from_secs(1)).unwrap(), 40);

        release_tx.send(()).unwrap();
        drop(worker);

        assert_eq!(applied_rx.try_iter().collect::<Vec<_>>(), Vec::<u8>::new());
    }
}
