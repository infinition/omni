// Drop-in ESP-IDF / Arduino-ESP32 C header to return directly to Omni OS
// from any launched .bin firmware (e.g. on long-press BOOT GPIO0).
// Preserves all 6 cached OTA slots and boots Omni OS in ~200 ms.

#pragma once

#include "esp_ota_ops.h"
#include "esp_partition.h"
#include "esp_system.h"

static inline void omni_return_to_launcher(void) {
    const esp_partition_t *factory = esp_partition_find_first(
        ESP_PARTITION_TYPE_APP,
        ESP_PARTITION_SUBTYPE_APP_FACTORY,
        NULL
    );
    if (factory != NULL) {
        esp_ota_set_boot_partition(factory);
    }
    esp_restart();
}
