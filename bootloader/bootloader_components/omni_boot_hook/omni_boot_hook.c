// Omni Bootloader Hook (ESP32-S3)
//
// Guarantees 100% unbrickable, zero-USB return to Omni OS (factory partition)
// for EVERY third-party .bin firmware (even ESP-IDF apps that explicitly call
// esp_ota_mark_app_valid_cancel_rollback()):
//
// 1. Universal One-Shot Token (seq_label in otadata[0]):
//    - Omni OS launches any app with seq_label[0..4] = "ONCE".
//    - Boot 1: this hook flips "ONCE" -> "DONE" and boots the target OTA slot.
//    - Boot 2 (any reboot or power cycle): this hook sees "DONE" (regardless of
//      whether the app marked ota_state = VALID) and erases ONLY otadata (0xF000),
//      returning straight to factory (Omni OS) while keeping all OTA slots cached.
//
// 2. Hardware PWR Button Safety Net (GPIO10 active-HIGH, internal pull-down):
//    - If PWR is held continuously for 1.2 s at boot, erases ONLY otadata and
//      forces factory (Omni OS), even if a third-party app overwrote otadata.

#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include "bootloader_common.h"
#include "bootloader_flash_priv.h"
#include "esp_flash_partitions.h"
#include "esp_log.h"
#include "esp_rom_gpio.h"
#include "esp_rom_sys.h"
#include "hal/gpio_ll.h"
#include "soc/gpio_periph.h"
#include "soc/rtc.h"

#define OMNI_PWR_GPIO 10
#define OMNI_HOLD_MS 1200
#define OMNI_OTADATA_OFFSET 0xF000

static const char *TAG = "omni_boot";

// Required symbol so the linker includes this translation unit in the bootloader.
void bootloader_hooks_include(void) {}

static void check_oneshot_token(void) {
    esp_ota_select_entry_t entry;
    if (bootloader_flash_read(OMNI_OTADATA_OFFSET, &entry, sizeof(entry), false) != ESP_OK) {
        return;
    }

    if (memcmp(entry.seq_label, "ONCE", 4) == 0) {
        // First boot of the launched app: arm automatic return for the next reboot.
        memcpy(entry.seq_label, "DONE", 4);
        if (bootloader_flash_erase_sector(OMNI_OTADATA_OFFSET / FLASH_SECTOR_SIZE) == ESP_OK) {
            bootloader_flash_write(OMNI_OTADATA_OFFSET, &entry, sizeof(entry), false);
        }
        ESP_LOGI(TAG, "One-shot app boot armed (ONCE -> DONE)");
    } else if (memcmp(entry.seq_label, "DONE", 4) == 0) {
        // Second boot (user rebooted or power-cycled): return to Omni OS (factory).
        ESP_LOGI(TAG, "One-shot return triggered (DONE -> factory Omni OS)");
        bootloader_common_erase_part_type_data("", true);
    }
}

void bootloader_after_init(void) {
    if (esp_rom_get_reset_reason(0) == RESET_REASON_CORE_DEEP_SLEEP) {
        return;
    }

    // 1. Hardware PWR hold safety net (1.2 s continuous hold at boot)
    esp_rom_gpio_pad_select_gpio(OMNI_PWR_GPIO);
    gpio_ll_output_disable(&GPIO, OMNI_PWR_GPIO);
    gpio_ll_input_enable(&GPIO, OMNI_PWR_GPIO);
    gpio_ll_pullup_dis(&GPIO, OMNI_PWR_GPIO);
    gpio_ll_pulldown_en(&GPIO, OMNI_PWR_GPIO);
    esp_rom_delay_us(150);

    if (gpio_ll_get_level(&GPIO, OMNI_PWR_GPIO) != 0) {
        uint32_t held_ms = 0;
        bool held_full = true;
        while (held_ms < OMNI_HOLD_MS) {
            if (gpio_ll_get_level(&GPIO, OMNI_PWR_GPIO) == 0) {
                held_full = false;
                break;
            }
            esp_rom_delay_us(10000);
            held_ms += 10;
        }
        if (held_full) {
            ESP_LOGI(TAG, "PWR held 1.2s at boot: clearing otadata to return to Omni OS");
            bootloader_common_erase_part_type_data("", true);
            return;
        }
    }

    // 2. Universal ONCE -> DONE -> factory one-shot token
    check_oneshot_token();
}
