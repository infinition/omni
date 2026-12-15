// Omni Bootloader Hook (ESP32-S3)
//
// Universal standalone return-to-Omni safety net (Mechanism 2):
// If the user holds the physical PWR button (GPIO10, active-HIGH) continuously
// for 1.5 seconds during boot, erase ONLY the 8 KB otadata partition so the
// bootloader immediately selects the factory partition (Omni OS).
// All 6 cached OTA slots and omni_meta preferences remain completely untouched.

#include <stdbool.h>
#include <stdint.h>
#include "bootloader_common.h"
#include "esp_log.h"
#include "esp_rom_gpio.h"
#include "esp_rom_sys.h"
#include "hal/gpio_ll.h"
#include "soc/gpio_periph.h"
#include "soc/rtc.h"

#define OMNI_PWR_GPIO 10
#define OMNI_HOLD_MS 1500

static const char *TAG = "omni_boot";

// Required symbol so the linker includes this translation unit in the bootloader.
void bootloader_hooks_include(void) {}

void bootloader_after_init(void) {
    if (esp_rom_get_reset_reason(0) == RESET_REASON_CORE_DEEP_SLEEP) {
        return;
    }

    // Configure GPIO10 (PWR button, active-HIGH) with internal pull-down so it
    // never floats high when released.
    esp_rom_gpio_pad_select_gpio(OMNI_PWR_GPIO);
    gpio_ll_output_disable(&GPIO, OMNI_PWR_GPIO);
    gpio_ll_input_enable(&GPIO, OMNI_PWR_GPIO);
    gpio_ll_pullup_dis(&GPIO, OMNI_PWR_GPIO);
    gpio_ll_pulldown_en(&GPIO, OMNI_PWR_GPIO);
    esp_rom_delay_us(150);

    if (gpio_ll_get_level(&GPIO, OMNI_PWR_GPIO) == 0) {
        // Normal boot: zero delay.
        return;
    }

    // PWR is held high at boot: verify continuous 1.5 s hold before clearing otadata.
    uint32_t held_ms = 0;
    while (held_ms < OMNI_HOLD_MS) {
        if (gpio_ll_get_level(&GPIO, OMNI_PWR_GPIO) == 0) {
            return;
        }
        esp_rom_delay_us(10000);
        held_ms += 10;
    }

    ESP_LOGI(TAG, "PWR held 1.5s at boot: clearing otadata to return to Omni OS");
    bootloader_common_erase_part_type_data("", true);
}
