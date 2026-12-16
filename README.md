<div align="center">

<img src=".github/omni.png" alt="Omni" width="160">

# Omni

**Multi-firmware `.bin` launcher OS for the Waveshare ESP32-S3-Touch-AMOLED-2.06 (Rust `no_std`, customizable 32 MB multi-slot flash cache, Obsidian `.md` vault reader, zero-USB rollback bootloader) with Omni Studio for macOS and Omni Web Studio for Windows & Linux.**

[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
![ESP32-S3 AMOLED 2.06"](https://img.shields.io/badge/Hardware-ESP32--S3%20AMOLED%202.06%22-0a84ff)
![Rust no_std](https://img.shields.io/badge/Firmware-Rust%20no__std-F05138?logo=rust&logoColor=white)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-000000?logo=apple)
![Windows & Linux](https://img.shields.io/badge/Windows%20%26%20Linux-Web%20Serial-30d158)
[![CI](https://github.com/infinition/omni/actions/workflows/ci.yml/badge.svg)](https://github.com/infinition/omni/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/infinition/omni?label=Release)](https://github.com/infinition/omni/releases)

<br>

<img src="docs/screenshots/esp_watch_solaris.png" alt="Omni Solaris watchface" width="165">
<img src="docs/screenshots/esp_app_deck.png" alt="Omni App Deck" width="165">
<img src="docs/screenshots/esp_obsidian_vault.png" alt="Omni Obsidian Vault reader" width="165">
<img src="docs/screenshots/esp_control_center.png" alt="Omni Control Center" width="165">

<p><i>Real captures straight from the ESP32-S3 410x502 AMOLED framebuffer: Solaris watchface, App Deck with alpha-transparent OIA1 icons & FLASH/SD badges, Obsidian Markdown reader, and iOS-style Control Center.</i></p>

[English](#english) | [Français](#francais)

</div>

---

<a id="english"></a>

## English

Switching between firmwares on an ESP32-S3 watch normally requires plugging into a computer, erasing flash, and running `espflash` or PlatformIO every single time.

**Omni** turns the **Waveshare ESP32-S3-Touch-AMOLED-2.06** (32 MB flash, 8 MB octal PSRAM, 410x502 QSPI AMOLED, microSD) into a minimalist everyday watch and an autonomous multi-firmware `.bin` launcher. Store dozens of standalone ESP32-S3 `.bin` firmwares, custom `.png` icons, and an Obsidian `.md` vault on the microSD card, launch any firmware directly on the wrist without recompiling, and return to Omni with a simple reboot and zero USB cable.

### Companion Ecosystem: `waveshare-watch-rs` and `Orbis`

Omni is designed to run alongside my other Rust projects targeting the same **Waveshare ESP32-S3-Touch-AMOLED-2.06** hardware:

- [**`infinition/waveshare-watch-rs`**](https://github.com/infinition/waveshare-watch-rs): full-featured 100% Rust `no_std` smartwatch firmware (WiFi/BLE, NTP, SD MP3 player, 4-mode T9 keyboard, Smart Home HTTP, 5 mini-games). Pre-configured out of the box in Omni Studio's **GitHub Releases** tracker for one-click install and updates onto the watch microSD card, then ~0.3 s cached launch from Omni's App Deck.

<div align="center">
<a href="https://github.com/infinition/waveshare-watch-rs"><img src="https://raw.githubusercontent.com/infinition/waveshare-watch-rs/main/docs/screenshots/watchface.png" alt="waveshare-watch-rs watchface" width="145"></a>
<a href="https://github.com/infinition/waveshare-watch-rs"><img src="https://raw.githubusercontent.com/infinition/waveshare-watch-rs/main/docs/screenshots/control_center.png" alt="waveshare-watch-rs Control Center" width="145"></a>
<a href="https://github.com/infinition/waveshare-watch-rs"><img src="https://raw.githubusercontent.com/infinition/waveshare-watch-rs/main/docs/screenshots/mp3_player.png" alt="waveshare-watch-rs MP3 Player" width="145"></a>
<a href="https://github.com/infinition/waveshare-watch-rs"><img src="https://raw.githubusercontent.com/infinition/waveshare-watch-rs/main/docs/screenshots/game_2048.png" alt="waveshare-watch-rs 2048" width="145"></a>
</div>

- [**`infinition/orbis`**](https://github.com/infinition/orbis): local macOS voice assistant (wake word, SpeechAnalyzer, MLX Gemma, TTS) with an optional Rust ESP32-S3 desk companion firmware (`companion/`) for the exact same Waveshare 2.06" board. Export its compiled binary (`espflash save-image --chip esp32s3 ... ORBIS.bin`), drop it into Omni Studio, and switch between your voice desk companion, smartwatch, and Obsidian reader on a single device.

<div align="center">
<a href="https://github.com/infinition/orbis"><img src="https://raw.githubusercontent.com/infinition/orbis/main/docs/screenshots/companion-fb-active.png" alt="Orbis ESP32 active listening" width="150"></a>
<a href="https://github.com/infinition/orbis"><img src="https://raw.githubusercontent.com/infinition/orbis/main/docs/screenshots/companion-fb-speaking.png" alt="Orbis ESP32 speaking" width="150"></a>
<a href="https://github.com/infinition/orbis"><img src="https://raw.githubusercontent.com/infinition/orbis/main/docs/screenshots/companion-fb-sleep.png" alt="Orbis ESP32 sleeping" width="150"></a>
</div>

- **Compatible third-party `.bin` firmwares**: Omni automatically detects both app-only and merged ESP32-S3 binaries up to **14 MB**, including [`robin3951/waveshare_amoled_smartwatch`](https://github.com/robin3951/waveshare_amoled_smartwatch), `OLEDS3Watch`, `Essentia`, and Waveshare's official `ESP-Brookesia` / `LVGL v9` demos from [`waveshareteam/ESP32-S3-Touch-AMOLED-2.06`](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-2.06/releases).

<div align="center">
<img src="docs/screenshots/omni_studio_apps.png" alt="Omni Studio Apps on macOS" width="760">
<br><br>
<img src="docs/screenshots/omni_studio_flash_allocator.png" alt="Omni Studio Dynamic Flash Slot Allocator" width="375">
&nbsp;&nbsp;
<img src="docs/screenshots/omni_studio_sd_files.png" alt="Omni Studio SD Card Files Browser" width="375">
</div>

<p align="center"><i>Omni Studio for macOS: drag-and-drop .bin firmwares & auto-trimmed alpha .png/.ico icons (top), interactive 32 MB dynamic slot allocator with auto-fill (bottom left), and full microSD file browser across /MP3, /IMAGES, /VIDEOS, /SCRIPTS, /APPS, /VAULT, and / (bottom right).</i></p>

### Features

- **32 MB Customizable Instant-Boot Cache (default 14 / 6 / 5 / 5 MB, up to 6 slots)**: Omni OS lives in the 1.875 MB `factory` partition (~249 KB compiled, ~206 ms cold boot, zero WiFi/BLE radio compiled in). By default, four tiered OTA slots (**14 MB Mega Slot** + **6 MB Large Slot** + **2 x 5 MB Standard Slots**, 30 MB total) use a best-fit allocator, and Omni Studio's **Dynamic Slot Allocator** lets you freely customize 1 to 6 slots of any size (8 / 16 / 32 MB flash) with automatic remaining-space fill suggestions. First launch streams from microSD at 240 MHz in 4 KB chunks; subsequent launches verify the CRC32 fingerprint and boot from `FLASH` in **~0.3 s** with zero writes to the app slot.
- **Safe On-Watch Confirmation, Slot Replacement, and Per-Slot Clearing**: Tapping an app in `Apps` opens a confirmation overlay (`FLASH` / `LAUNCH`, `CHOOSE ICON`, `CANCEL`) showing its `FLASH` vs `SD` badge. If all compatible slots are full, Omni OS prompts you to pick which occupied slot to overwrite instead of silently evicting one. On the `FLASH 32M` page, tapping any occupied slot lets you boot it or clear that single slot individually.
- **Alpha-Transparent `.png` / `.ico` Icons with Auto-Trim & On-Watch Picker**: App icons are stored on the **microSD card** (`/APPS` or `/`, never in NOR Flash, which is reserved for `.bin` firmwares). Dragging any `.png` or `.ico` into Omni Studio (regardless of filename) automatically removes empty transparent margins, preserves aspect ratio in 48x48, and encodes full 8-bit alpha transparency (`OIA1` RGB565+A8, backward-compatible with legacy 4608-byte RGB565 `.ICO`). Drop directly onto an app row to assign immediately, or drop in `/APPS` or `/` and pick it on the watch (**Apps -> tap app -> Choose Icon**), where Omni OS dynamically renames it to `<APP>.ICO`. (Use `/IMAGES` instead for full-resolution photo frame images uploaded untouched.)
- **Auto-Detection of App-Only and Merged `.bin` Images**: Validates ESP32-S3 headers (`0xE9`, `chip_id == 9`) and parses embedded partition tables at `0x8000` to extract the app payload from merged firmware binaries automatically, up to the largest configured OTA slot.
- **Unbrickable Zero-USB Return to Omni (`ONCE -> DONE -> factory`)**: Custom 22 KB ESP-IDF v5.4.1 second-stage bootloader ([`bootloader/omni_bootloader_esp32s3.bin`](bootloader/omni_bootloader_esp32s3.bin)) with a universal `ONCE -> DONE` one-shot token in `otadata` plus a `PWR` (`GPIO10`) 1.2 s hardware safety hook. Returns automatically to Omni OS on reboot for **any unmodified third-party `.bin`**, even ESP-IDF apps that explicitly call `esp_ota_mark_app_valid_cancel_rollback()`.
- **Minimalist Watch with 3 Switchable Faces + AOD**: **Solaris** (digital), **Chrono** (60 FPS analog dial), and **Studio** (maker complications), with true-black AMOLED Always-On Display and hardware ESP32-S3 Light Sleep on battery with 2 s USB hot-plug wake.
- **Built-In Obsidian Markdown Vault Reader**: Reads `.md` notes directly from `/VAULT/` on the microSD card with 60 FPS kinetic scrolling and native rendering for `# H1`, `## H2`, checklists (`[x]` / `[ ]`), bullet lists, blockquotes, and `[[wikilinks]]`.
- **iOS-Style Pull-Down Control Center**: Swipe down from the top edge for CPU clock (`80 / 160 / 240 MHz`), Silent Mode, watchface switcher, live `EN / FR` language toggle, 1:1 volume and AMOLED brightness sliders, cache wipe, sleep, and reboot.
- **Cross-Platform Companion Apps & Structured microSD Browser**:
  - **Omni Studio (macOS 14+ native SwiftUI, `companion-mac/`)**: live telemetry, ~180 KB/s USB-Serial-JTAG transfers, live zero-reboot app/note refresh on the watch, drag-and-drop `.bin` / `.png` / `.ico` (auto-trimmed with alpha) / `.md` folders, full **SD Card Files** browser across `/MP3`, `/IMAGES` (full-resolution photo frames/wallpapers untouched), `/VIDEOS` (`.mjpeg`, `.avi`, `.gif`), `/SCRIPTS` (interpreted `.py` for MicroPython/CircuitPython, `.lua`, `.js`, DuckyScript; compiled `.ino`/`.c`/`.rs` must be built into `.bin` for `/APPS`), `/APPS`, `/VAULT`, and `/`, RTC clock sync, GitHub Releases tracker (inspired by [`infinition/folio`](https://github.com/infinition/folio)), one-click **Return to Omni** recovery, and an interactive **Flash Omni OS & Slot Allocator** (bundles `omni_os_merged_esp32s3.bin` and dynamically injects your custom MD5-verified partition table at `0x8000` with zero Rust setup).
  - **Omni Web Studio (Windows, Linux & macOS, `companion-web/`)**: zero-install Web Serial client (Chrome, Edge, Brave) speaking the exact same `OMNI` binary protocol for telemetry, `.bin` / `.png` / `.ico` / `.md` uploads (with auto-trim + `OIA1` alpha), full **SD Card Files** browser (`/MP3`, `/IMAGES`, `/VIDEOS`, `/SCRIPTS`, `/APPS`, `/VAULT`, `/`), RTC sync, GitHub Releases installs, and live ESP32-S3 PNG screenshot capture.

<div align="center">
<img src="docs/screenshots/esp_watch_chrono.png" alt="Omni Chrono analog watchface" width="165">
<img src="docs/screenshots/esp_app_confirm.png" alt="Omni launch and flash confirmation modal" width="165">
<img src="docs/screenshots/esp_icon_picker.png" alt="Omni on-watch SD icon picker" width="165">
<img src="docs/screenshots/esp_slot_action.png" alt="Omni individual flash slot boot or clear modal" width="165">
</div>

<p align="center"><i>On-watch UX: Chrono 60 FPS analog dial, launch/flash confirmation modal, live SD icon picker with dynamic renaming, and per-slot boot or clear action.</i></p>

<div align="center">
<img src="docs/screenshots/esp_flash_slots.png" alt="Omni 32 MB tiered OTA flash map" width="190">
&nbsp;&nbsp;
<img src="docs/screenshots/esp_slot_replace.png" alt="Omni slots full replacement picker" width="190">
</div>

<p align="center"><i>Live 32 MB tiered OTA slot map (left) and interactive slot replacement picker when all compatible slots are full (right).</i></p>

### Returning to Omni OS from Any Launched `.bin` (Zero USB Needed)

1. **Automatic One-Shot Return (Primary, Zero Cable)**: Omni writes `otadata` with state `ESP_OTA_IMG_NEW`. Your launched `.bin` runs normally (including Light Sleep) until you reboot or power-cycle the watch (for example, tapping Reboot in `waveshare-watch-rs`, or holding `PWR` to turn off and tapping `PWR` to turn back on). On reboot, the custom bootloader transitions `PENDING_VERIFY` to `ABORTED` and automatically boots back into Omni OS (`factory`) in ~200 ms, preserving all 6 cached slots. If a faulty `.bin` crashes or bootloops, the watch recovers automatically to Omni OS.
2. **Hardware `PWR` Hold Safety Net (Zero Cable)**: For rare third-party ESP-IDF apps that explicitly confirm their slot as `VALID`, holding the physical `PWR` button (`GPIO10`, active-HIGH, internal pull-down) continuously for 1.5 s at boot triggers [`omni_boot_hook.c`](bootloader/bootloader_components/omni_boot_hook/omni_boot_hook.c), erasing only the 8 KB `otadata` partition and returning to Omni OS.
3. **USB Recovery and Optional App SDK**: Omni Studio includes a one-click **Return to Omni** button, and [`sdk/omni_return.rs`](sdk/omni_return.rs) / [`sdk/omni_return.h`](sdk/omni_return.h) allow Omni-aware firmwares to jump back to `factory` directly in software.

### Hardware Target & 32 MB Flash Layout

Target board: **Waveshare ESP32-S3-Touch-AMOLED-2.06** (ESP32-S3R8, 32 MB flash, 8 MB octal PSRAM, CO5300 410x502 QSPI AMOLED, FT3168 touch, AXP2101 PMIC, PCF85063A RTC, ES8311 audio, microSD).

| Partition | Type | Offset | Size | Purpose |
| :--- | :--- | :--- | :--- | :--- |
| `nvs` | data | `0x009000` | 24 KB | Standard NVS |
| `otadata` | data | `0x00F000` | 8 KB | Active boot slot selector (erasing returns to `factory`) |
| `phy_init` | data | `0x011000` | 4 KB | RF calibration data |
| `omni_meta` | data | `0x012000` | 56 KB | Persistent LRU slot index, CRC32 fingerprints, user preferences |
| `factory` | app | `0x020000` | 1.875 MB | Omni OS launcher firmware (~232 KB used) |
| `ota_0` | app | `0x200000` | 14 MB | Mega Slot for large firmwares (ESP-Brookesia, OLEDS3Watch, Essentia) |
| `ota_1` | app | `0x1000000` | 6 MB | Large Slot |
| `ota_2` | app | `0x1600000` | 5 MB | Standard Slot |
| `ota_3` | app | `0x1B00000` | 5 MB | Standard Slot |

### Power & Flash Endurance

| Mechanism | Behavior |
| :--- | :--- |
| **Zero radio in Omni OS** | No WiFi or BLE stack linked in `factory` (0 mA radio draw, 206 ms cold boot). |
| **Hardware Light Sleep + USB hot-plug** | Enters ESP32-S3 Light Sleep on battery with 2 s VBUS check (~0.8 mA idle, detects USB insertion within 2 s even with screen off). |
| **Automatic DVFS** | Runs at 80 MHz idle; boosts to 240 MHz only during 60 FPS animations, USB uploads, and slot flashing. |
| **NOR flash wear protection** | Cached launches perform **0 writes** to the 4 MB app slots and only 3 cycles on the 4 KB `otadata` sector (~33,000 launches for 100,000-cycle NOR flash, roughly 10 launches/day for 9 years). |

### Installation & Build

#### 1. Flash Omni OS to ESP32-S3

Requires the Rust Xtensa toolchain ([`espup`](https://github.com/esp-rs/espup) + `~/export-esp.sh`) and `espflash`:

```bash
git clone https://github.com/infinition/omni.git
cd omni
./scripts/flash_omni.sh /dev/cu.usbmodem1101
```

#### 2. Companion App (macOS / Windows / Linux)

- **macOS 14+ (Omni Studio)**: download `OmniStudio-x.y.z-macos-arm64.dmg` (or `.zip`) from [Releases](https://github.com/infinition/omni/releases), drag `OmniStudio.app` into `/Applications`, and clear quarantine once for the ad-hoc open-source signature:
  ```bash
  xattr -cr /Applications/OmniStudio.app
  ```
  Or build from source:
  ```bash
  cd companion-mac
  swift test
  ./scripts/build_app.sh --install
  ```
- **Windows & Linux (Omni Web Studio)**: serve `companion-web/` locally (or open in Chrome / Edge / Brave) and click **Connect USB** via Web Serial:
  ```bash
  python3 -m http.server 8080 --directory companion-web
  # Open http://localhost:8080 in Chrome, Edge, or Brave
  ```

### Architecture

- `firmware/`: Rust `no_std` Embassy OS (`drivers/`, `peripherals/`, `ui/`, build-time zero-alloc EN/FR i18n via `build.rs`, RLE framebuffer screenshot capture over USB).
- `bootloader/`: Reproducible ESP-IDF v5.4.1 second-stage bootloader config + `omni_boot_hook` (`GPIO10` PWR safety return) + prebuilt `omni_bootloader_esp32s3.bin`.
- `partitions/omni_32mb.csv`: 32 MB 6-slot partition table.
- `companion-mac/`: Swift 6 macOS SwiftUI app (`OmniStudioCore`, `OmniStudioApp`, `OmniStudioTests`).
- `companion-web/`: Responsive, strict-CSP, bilingual EN/FR Web Serial studio for Windows, Linux, and macOS.
- `locales/`: Shared `en.json` and `fr.json` dictionaries verified for key parity by both `firmware/build.rs` and `swift test`.
- `sdk/`: Drop-in `omni_return.rs` and `omni_return.h` helpers for standalone software return.

### Legal Notice

Omni is an independent open-source project licensed under the [MIT License](LICENSE) (`Copyright (c) 2026 infinition`). It is not affiliated with, endorsed by, or sponsored by Waveshare, Espressif Systems, Apple Inc., GitHub, Inc., Obsidian, or Kode. All trademarks remain the property of their respective owners.

---

<a id="francais"></a>

## Français

Changer de firmware sur une montre ESP32-S3 oblige habituellement à brancher un ordinateur, effacer la flash et relancer `espflash` ou PlatformIO à chaque fois.

**Omni** transforme la **Waveshare ESP32-S3-Touch-AMOLED-2.06** (32 Mo de flash, 8 Mo de PSRAM octale, écran QSPI AMOLED 410x502, microSD) en montre minimaliste du quotidien et en lanceur autonome multi-firmwares `.bin`. Stockez des dizaines de firmwares `.bin`, des icônes `.png` et votre coffre Obsidian `.md` sur la carte microSD, lancez n'importe quel firmware directement au poignet sans recompiler et revenez sur Omni d'un simple redémarrage, sans câble USB.

### Écosystème : `waveshare-watch-rs` et `Orbis`

Omni fonctionne en synergie directe avec mes autres projets Rust développés pour la même carte **Waveshare ESP32-S3-Touch-AMOLED-2.06** :

- [**`infinition/waveshare-watch-rs`**](https://github.com/infinition/waveshare-watch-rs) : firmware montre 100 % Rust `no_std` complet (WiFi/BLE, NTP, lecteur MP3 microSD, clavier T9 4 modes, Smart Home HTTP, 5 mini-jeux). Préconfiguré dans l'onglet **GitHub Releases** d'Omni Studio pour l'installer et le mettre à jour en un clic sur la microSD, puis le lancer en ~0,3 s depuis l'App Deck.
- [**`infinition/orbis`**](https://github.com/infinition/orbis) : assistant vocal local macOS (mot de réveil, SpeechAnalyzer, MLX Gemma, synthèse vocale) équipé d'un compagnon de bureau ESP32-S3 en Rust (`companion/`) pour la même carte Waveshare 2.06". Exportez son binaire (`espflash save-image --chip esp32s3 ... ORBIS.bin`), déposez-le dans Omni Studio et alternez entre assistant vocal, montre complète et lecteur Obsidian sur un seul appareil.
- **Firmwares `.bin` tiers compatibles** : Omni détecte automatiquement les binaires app-only et fusionnés (`merged`), dont [`robin3951/waveshare_amoled_smartwatch`](https://github.com/robin3951/waveshare_amoled_smartwatch) (montre Chronos BLE) et les démos officielles `ESP-Brookesia` / `LVGL v9` de [`waveshareteam/ESP32-S3-Touch-AMOLED-2.06`](https://github.com/waveshareteam/ESP32-S3-Touch-AMOLED-2.06/releases).

### Fonctionnalités

- **Cache Flash 32 Mo personnalisable (par défaut 14 / 6 / 5 / 5 Mo, jusqu'à 6 slots)** : Omni OS réside dans la partition `factory` de 1,875 Mo (~249 Ko compilé, boot à froid en ~206 ms, zéro radio WiFi/BLE). Quatre slots OTA par défaut (**14 Mo** + **6 Mo** + **2 x 5 Mo**, soit 30 Mo exploités à 100 %) sont configurables librement depuis l'**allocateur dynamique de slots** d'Omni Studio (1 à 6 slots, flash 8 / 16 / 32 Mo, suggestions automatiques pour combler l'espace restant). Le premier flash depuis la SD bascule le CPU à 240 MHz ; les lancements suivants démarrent depuis la `FLASH` en **~0,3 s** sans réécrire le slot.
- **Confirmation au lancement, choix du slot à remplacer et vidage unitaire** : toucher une application dans `Apps` ouvre un écran de confirmation (`FLASHER` / `LANCER`, `CHOISIR ICONE`, `ANNULER`) avec son badge `FLASH` ou `SD`. Si tous les slots compatibles sont pleins, Omni OS affiche `SLOTS PLEINS` pour choisir quel slot remplacer. Sur la page `FLASH 32M`, toucher un slot occupé permet de le lancer ou de vider ce slot individuellement.
- **Icônes `.png` / `.ico` transparentes avec recadrage auto et sélecteur intégré** : les icônes d'applications sont stockées sur la **carte microSD** (`/APPS` ou `/`, jamais en Flash NOR, réservée aux firmwares `.bin`). Glisser un `.png` ou `.ico` (peu importe son nom) dans Omni Studio retire automatiquement les marges transparentes vides, conserve le ratio en 48x48 et préserve le canal alpha 8 bits (`OIA1` RGB565+A8, rétrocompatible avec les `.ICO` 4608 octets). Glissez sur une ligne d'app pour l'assigner directement, ou déposez dans `/APPS` ou `/` puis ouvrez **Apps -> toucher l'app -> Choisir icône** sur la montre pour la sélectionner et la renommer dynamiquement en `<APP>.ICO`. (Le dossier `/IMAGES` est dédié aux images pleine résolution pour cadre photo numérique, envoyées sans recadrage.)
- **Détection automatique des `.bin` app-only et fusionnés** : valide les en-têtes ESP32-S3 (`0xE9`, `chip_id == 9`) et lit les tables de partitions à `0x8000` pour extraire l'application des images fusionnées, jusqu'à la taille du plus grand slot configuré.
- **Retour sur Omni autonome garanti (`ONCE -> DONE -> factory`)** : bootloader ESP-IDF v5.4.1 personnalisé de 22 Ko ([`bootloader/omni_bootloader_esp32s3.bin`](bootloader/omni_bootloader_esp32s3.bin)) combinant un jeton one-shot `ONCE -> DONE` dans `otadata` et un filet matériel sur `PWR` (`GPIO10`, 1,2 s). Revient automatiquement sur Omni OS au redémarrage pour **n'importe quel `.bin` tiers**, même ceux qui appellent `esp_ota_mark_app_valid_cancel_rollback()`.
- **Montre minimaliste avec 3 cadrans + AOD** : **Solaris** (numérique), **Chrono** (analogique 60 FPS) et **Studio** (complications maker), avec Always-On Display noir pur AMOLED et Light Sleep matériel sur batterie avec détection USB à chaud en 2 s.
- **Lecteur Obsidian Markdown intégré** : lit les notes `.md` directement depuis `/VAULT/` sur la microSD avec défilement cinétique 60 FPS et rendu natif des titres (`#`, `##`), cases à cocher (`[x]` / `[ ]`), puces, citations et `[[wikilinks]]`.
- **Centre de contrôle déroulant style iOS** : fréquence CPU (`80 / 160 / 240 MHz`), mode Silence, cadran, bascule `FR / EN` à chaud, volume, luminosité AMOLED, vidage du cache, veille et redémarrage.
- **Compagnons multiplateformes et gestionnaire microSD complet** :
  - **Omni Studio (macOS 14+ SwiftUI natif, `companion-mac/`)** : télémétrie en direct, transferts USB-Serial-JTAG à ~180 Ko/s, rafraîchissement instantané des apps et notes sans redémarrer la montre, glisser-déposer `.bin` / `.png` / `.ico` (recadrage + transparence `OIA1`) / dossiers `.md`, gestionnaire **Fichiers carte SD** sur `/MP3`, `/IMAGES` (images pleine résolution pour cadre photo numérique, sans recadrage), `/VIDEOS` (`.mjpeg`, `.avi`, `.gif`), `/SCRIPTS` (scripts interprétés `.py` MicroPython/CircuitPython, `.lua`, `.js`, DuckyScript ; les sources `.ino`/`.c`/`.rs` doivent être compilés en `.bin` dans `/APPS`), `/APPS`, `/VAULT` et `/`, synchro RTC, suivi GitHub Releases (inspiré de [`infinition/folio`](https://github.com/infinition/folio)), récupération **Retour vers Omni** et configurateur **Flasher Omni OS et allouer les slots** (génère et injecte la table de partitions binaire MD5 à `0x8000` dans `omni_os_merged_esp32s3.bin` sans compiler Rust).
  - **Omni Web Studio (Windows, Linux et macOS, `companion-web/`)** : client Web Serial sans installation (Chrome, Edge, Brave) utilisant le même protocole binaire `OMNI` pour la télémétrie, l'envoi de `.bin` / `.png` / `.ico` / `.md` (avec recadrage + transparence `OIA1`), le gestionnaire **Fichiers carte SD** (`/MP3`, `/IMAGES`, `/VIDEOS`, `/SCRIPTS`, `/APPS`, `/VAULT`, `/`), la synchro RTC, les releases GitHub et les captures d'écran PNG directes de l'ESP32-S3.

### Revenir sur Omni OS depuis n'importe quel `.bin` (sans câble USB)

1. **Retour automatique One-Shot (principal, sans câble)** : Omni lance chaque `.bin` avec l'état `ESP_OTA_IMG_NEW`. L'application fonctionne normalement (veille incluse) jusqu'au prochain redémarrage (bouton Reboot dans `waveshare-watch-rs` ou appui long `PWR` pour éteindre puis rallumer). Au redémarrage, le bootloader bascule automatiquement sur Omni OS (`factory`) en ~200 ms tout en gardant les 6 slots en cache. En cas de crash ou bootloop, la montre revient toute seule sur Omni OS.
2. **Filet de sécurité matériel sur `PWR` (sans câble)** : si un firmware ESP-IDF tiers confirme explicitement sa partition `VALID`, maintenir le bouton physique `PWR` (`GPIO10`) pendant 1,5 s au démarrage exécute [`omni_boot_hook.c`](bootloader/bootloader_components/omni_boot_hook/omni_boot_hook.c), efface uniquement les 8 Ko de `otadata` et relance Omni OS.
3. **Récupération USB et SDK optionnel** : Omni Studio propose aussi un bouton **Retour sur Omni** en un clic, et [`sdk/omni_return.rs`](sdk/omni_return.rs) / [`sdk/omni_return.h`](sdk/omni_return.h) permettent un retour logiciel direct depuis vos propres firmwares.

### Installation et compilation

#### 1. Flasher Omni OS sur ESP32-S3

```bash
git clone https://github.com/infinition/omni.git
cd omni
./scripts/flash_omni.sh /dev/cu.usbmodem1101
```

#### 2. Application compagnon (macOS / Windows / Linux)

- **macOS 14+ (Omni Studio)** : téléchargez `OmniStudio-x.y.z-macos-arm64.dmg` (ou `.zip`) depuis [Releases](https://github.com/infinition/omni/releases), glissez `OmniStudio.app` dans `/Applications`, puis retirez la quarantaine une seule fois :
  ```bash
  xattr -cr /Applications/OmniStudio.app
  ```
- **Windows et Linux (Omni Web Studio)** : servez `companion-web/` localement et ouvrez-le dans Chrome, Edge ou Brave :
  ```bash
  python3 -m http.server 8080 --directory companion-web
  ```

### Mention légale

Omni est un projet open source indépendant distribué sous [licence MIT](LICENSE) (`Copyright (c) 2026 infinition`). Il n'est ni affilié, ni approuvé, ni sponsorisé par Waveshare, Espressif Systems, Apple Inc., GitHub, Inc., Obsidian ou Kode. Toutes les marques citées appartiennent à leurs propriétaires respectifs.
