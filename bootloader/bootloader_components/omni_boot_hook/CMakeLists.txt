idf_component_register(
    SRCS "omni_boot_hook.c"
    REQUIRES bootloader_support spi_flash hal soc esp_rom log
)
