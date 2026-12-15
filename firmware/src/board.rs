// Hardware pin definitions for Waveshare ESP32-S3-Touch-AMOLED-2.06

pub const LCD_WIDTH: u16 = 410;
pub const LCD_HEIGHT: u16 = 502;
pub const LCD_COL_OFFSET: u16 = 22;
pub const LCD_ROW_OFFSET: u16 = 0;

// QSPI Display (CO5300)
// SCLK=11, CS=12, D0=4, D1=5, D2=6, D3=7, RST=8, TE=13

// Shared I2C Bus (400 kHz): SDA=15, SCL=14
// Touch FT3168: 0x38 (INT=38, RST=9)
// PMIC AXP2101: 0x34
// RTC PCF85063A: 0x51
// IMU QMI8658: 0x6B
// Audio Codec ES8311: 0x18 (MCLK=16, BCLK=41, WS=45, DOUT=40, PA_EN=46)

// microSD Card (SPI3): SCK=2, MOSI=1, MISO=3, CS=17
// Buttons: BOOT=0 (active-low), PWR=10 (active-high)
