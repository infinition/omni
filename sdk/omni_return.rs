// Drop-in Rust no_std helper to return directly to Omni OS (factory partition)
// from any launched .bin firmware on ESP32-S3 (e.g. on long-press BOOT GPIO0).
//
// Requires: `esp-storage`, `esp-bootloader-esp-idf`, `esp-hal`.
// Calling `return_to_omni(flash)` sets the active boot partition back to `factory`
// without erasing your cached OTA slot, then reboots into Omni OS in ~200 ms.

use esp_bootloader_esp_idf::ota::Ota;
use esp_bootloader_esp_idf::partitions::{self, AppPartitionSubType, PartitionType};
use esp_storage::FlashStorage;

pub fn return_to_omni(flash: &mut FlashStorage<'_>) -> ! {
    let mut pt_buf = [0u8; partitions::PARTITION_TABLE_MAX_LEN];
    if let Ok(pt) = partitions::read_partition_table(flash, &mut pt_buf) {
        for idx in 0..pt.len() {
            if let Ok(part) = pt.get_partition(idx) {
                if part.partition_type() == PartitionType::Data(partitions::DataPartitionSubType::Ota)
                {
                    let mut ota_storage = part.as_embedded_storage(flash);
                    if let Ok(mut ota) = Ota::new(&mut ota_storage) {
                        let _ = ota.set_current_app_partition(AppPartitionSubType::Factory);
                    }
                    break;
                }
            }
        }
    }
    esp_hal::system::software_reset();
}
