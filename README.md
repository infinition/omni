<p align="center">
  <img src=".github/omni.png" width="160" alt="Omni icon" />
</p>

<h1 align="center">Omni</h1>

<p align="center">
  Multi-firmware <code>.bin</code> launcher OS for ESP32-S3 AMOLED watches + native macOS companion app (Omni Studio)
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Hardware-ESP32--S3%20AMOLED%202.06%22-0a84ff" alt="ESP32-S3" />
  <img src="https://img.shields.io/badge/Firmware-Rust%20no__std-orange" alt="Rust no_std" />
  <img src="https://img.shields.io/badge/Companion-macOS%2014%2B%20SwiftUI-30d158" alt="macOS SwiftUI" />
</p>

<p align="center">
  <a href="#english">English</a> | <a href="#francais">Français</a>
</p>

---

<a id="english"></a>

## English

**Omni** turns a 32 MB flash ESP32-S3 watch (Waveshare ESP32-S3-Touch-AMOLED-2.06, 410x502 AMOLED, 32 GB microSD) into a minimalist watch and multi-firmware launcher. Drop standalone `.bin` firmwares, optional `.png` icons, and Obsidian `.md` notes onto the microSD card over USB, then launch any firmware on the fly without recompiling.

### Key Features

- **6-slot 32 MB Flash LRU Cache**: Omni lives in the 1.875 MB `factory` partition (~228 KB binary, ~206 ms cold boot, zero WiFi/BLE radio draw). Six 4 MB OTA slots (`ota_0` to `ota_5`, 24 MB total) cache your most used `.bin` apps. First launch streams from microSD into flash; subsequent launches verify the CRC32 fingerprint and boot in ~0.3 s with zero flash wear.
- **Auto-detection of app-only and merged `.bin` images**: Validates ESP32-S3 image headers (`0xE9`, `chip_id == 9`) and automatically extracts the application payload when flashing merged binaries that include a bootloader and partition table at `0x8000`.
- **Minimalist Watch with 3 Faces + AOD**: Switchable between **Solaris** (bold digital), **Chrono** (60 FPS analog dial), and **Studio** (maker complications: battery mV, cached slots, microSD capacity, CPU MHz), with true-black AMOLED Always-On Display and automatic Light Sleep off USB.
- **Built-in Obsidian Markdown Vault Reader**: Reads `.md` notes directly from `/VAULT/` on microSD with 60 FPS kinetic scrolling and native rendering for `# H1`, `## H2`, checklists (`[x]` / `[ ]`), bullets, blockquotes, and `[[wikilinks]]`.
- **iOS-style Pull-Down Control Center**: Swipe down from the top edge for CPU clock (`80 / 160 / 240 MHz`), Silent Mode, watchface switcher, live `EN / FR` language toggle, smooth 1:1 volume and AMOLED brightness sliders, slot wipe, sleep, and reboot.
- **Soft Synthesized SFX with Auto-Shutdown**: Direct GDMA I2S0 audio ring with gentle UI ticks and automatic ES8311 + I2S power-down after 1.2 s of silence (0 mA idle).
- **Omni Studio (macOS SwiftUI Companion)**:
  - Live hardware telemetry over USB-Serial-JTAG (`OMNI` framed protocol, no mass-storage corruption risk).
  - Drag-and-drop `.bin` firmwares, `.png` / `.jpg` icons (auto-converted to 48x48 big-endian RGB565 `.ICO`), and Obsidian `.md` folders.
  - One-click RTC clock sync, remote app launch, and visual 32 MB flash slot manager.
  - **GitHub Releases Tracker**: Link any `.bin` app to a `github.com/owner/repo` URL to detect new releases and push the latest `.bin` asset to the watch in one click.
  - **One-click Return to Omni**: Erases only the 8 KB `otadata` partition at `0xF000` to boot back into Omni OS from any unmodified third-party `.bin` while keeping all 6 cached OTA slots intact.

### 32 MB Flash Partition Layout

| Partition | Type | Offset | Size | Purpose |
| :--- | :--- | :--- | :--- | :--- |
| `nvs` | data | `0x009000` | 24 KB | Standard NVS |
| `otadata` | data | `0x00F000` | 8 KB | Active boot slot selector (erasing returns to `factory`) |
| `phy_init` | data | `0x011000` | 4 KB | RF calibration data |
| `omni_meta` | data | `0x012000` | 56 KB | Persistent LRU slot index, CRC32 fingerprints, user preferences |
| `factory` | app | `0x020000` | 1.875 MB | Omni OS launcher firmware |
| `ota_0` .. `ota_5` | app | `0x200000` | 6 x 4 MB | 24 MB multi-firmware instant-boot cache |
| `storage` | data | `0x1A00000` | 6 MB | Reserved internal storage |

### Returning to Omni OS from Any Launched `.bin` (Zero USB Needed)

Omni ships with a custom 22 KB ESP-IDF v5.4.1 second-stage bootloader ([`bootloader/omni_bootloader_esp32s3.bin`](bootloader/omni_bootloader_esp32s3.bin)) that guarantees unbrickable, standalone return to Omni OS for **any unmodified third-party `.bin` firmware**:

1. **Automatic One-Shot Return (Primary, Zero Cable)**: Omni writes `otadata` with `ESP_OTA_IMG_NEW` and `CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE=y`. Your launched `.bin` runs normally until you reboot or power-cycle the watch (for example, Reboot in the app, or hold `PWR` to power off and tap `PWR` to turn back on). On reboot, the bootloader automatically marks the slot `ABORTED` and boots straight back into Omni OS (`factory`) in ~200 ms, keeping all 6 cached slots intact. If a broken `.bin` crashes or bootloops, it also recovers automatically to Omni OS.
2. **Hardware `PWR` Hold Safety Net (Zero Cable)**: For rare third-party ESP-IDF apps that explicitly confirm themselves `VALID`, holding the physical `PWR` button (`GPIO10`, active-HIGH) continuously for 1.5 s during boot triggers `bootloader_after_init()` ([`bootloader/bootloader_components/omni_boot_hook/omni_boot_hook.c`](bootloader/bootloader_components/omni_boot_hook/omni_boot_hook.c)), erasing only the 8 KB `otadata` partition and returning to Omni OS.
3. **USB Recovery & Optional App SDK**: Omni Studio also includes a one-click **Return to Omni** button, and [`sdk/omni_return.rs`](sdk/omni_return.rs) / [`sdk/omni_return.h`](sdk/omni_return.h) let Omni-aware apps jump back directly in software.

### Build & Flash

#### 1. Flash Omni OS to ESP32-S3

Requires the Rust Xtensa toolchain (`espup` + `~/export-esp.sh`) and `espflash`:

```bash
cd firmware
./scripts/flash_omni.sh /dev/cu.usbmodem1101
```

#### 2. Build & Install Omni Studio (macOS 14+)

```bash
cd companion-mac
swift test
./scripts/build_app.sh --install
```

If running a downloaded or ad-hoc signed build of `OmniStudio.app`, clear the macOS quarantine attribute once:

```bash
xattr -cr /Applications/OmniStudio.app
```

### Architecture

- `firmware/`: Rust `no_std` Embassy firmware (`drivers/`, `peripherals/`, `ui/`, build-time i18n via `build.rs`).
- `partitions/omni_32mb.csv`: 32 MB 6-slot partition table.
- `companion-mac/`: Swift 6 macOS SwiftUI app (`OmniStudioCore`, `OmniStudio`, `OmniStudioTests`).
- `locales/`: Shared `en.json` and `fr.json` translation dictionaries, verified for key parity by both `firmware/build.rs` and `swift test`.
- `sdk/`: Drop-in `omni_return.rs` and `omni_return.h` helpers for standalone return to Omni OS.

### Legal Notice

Omni is an independent open-source project licensed under the MIT License (`Copyright (c) 2026 infinition`). It is not affiliated with, endorsed by, or sponsored by Waveshare, Espressif Systems, Apple, Obsidian, or Kode. All trademarks remain the property of their respective owners.

---

<a id="francais"></a>

## Français

**Omni** transforme une montre ESP32-S3 équipée de 32 Mo de flash (Waveshare ESP32-S3-Touch-AMOLED-2.06, écran AMOLED 410x502, microSD 32 Go) en montre minimaliste et lanceur multi-firmwares. Déposez des firmwares `.bin` autonomes, des icônes `.png` et des notes Obsidian `.md` sur la carte microSD via USB, puis lancez n'importe quel firmware à la volée sans recompiler.

### Fonctionnalités principales

- **Cache Flash LRU 6 slots (32 Mo)** : Omni réside dans la partition `factory` de 1,875 Mo (~228 Ko compilé, démarrage à froid en ~206 ms, aucune consommation radio WiFi/BLE). Six slots OTA de 4 Mo (`ota_0` à `ota_5`, 24 Mo au total) mettent en cache vos `.bin` les plus utilisés. Le premier lancement écrit en streaming depuis la microSD ; les suivants vérifient l'empreinte CRC32 et démarrent en ~0,3 s sans user la flash.
- **Détection automatique des `.bin` app-only et fusionnés** : valide l'en-tête ESP32-S3 (`0xE9`, `chip_id == 9`) et extrait automatiquement le binaire applicatif lorsque le `.bin` contient un bootloader et une table de partitions à `0x8000`.
- **Montre minimaliste avec 3 cadrans + AOD** : bascule entre **Solaris** (numérique épuré), **Chrono** (analogique 60 FPS) et **Studio** (complications maker : tension batterie mV, slots en cache, capacité microSD, fréquence CPU), avec mode Always-On Display noir pur AMOLED et Light Sleep automatique hors USB.
- **Lecteur Obsidian Markdown intégré** : lit les notes `.md` directement depuis `/VAULT/` sur la carte microSD avec défilement cinétique 60 FPS et rendu natif des titres (`#`, `##`), listes de tâches (`[x]` / `[ ]`), puces, citations et `[[wikilinks]]`.
- **Centre de contrôle déroulant style iOS** : glissez depuis le bord supérieur pour régler la fréquence CPU (`80 / 160 / 240 MHz`), le mode Silence, le cadran, la langue `FR / EN` à chaud, le volume, la luminosité AMOLED, vider le cache, mettre en veille ou redémarrer.
- **Effets sonores doux avec extinction automatique** : synthèse sinusoïdale via GDMA I2S0 avec coupure automatique de l'ES8311 et de l'I2S après 1,2 s de silence (0 mA au repos).
- **Omni Studio (application compagnon macOS SwiftUI)** :
  - Télémétrie matérielle en direct sur USB-Serial-JTAG (protocole binaire tramé `OMNI`, sans risque de corruption FAT32).
  - Glisser-déposer de firmwares `.bin`, d'icônes `.png` / `.jpg` (converties automatiquement en `.ICO` RGB565 48x48) et de dossiers Obsidian `.md`.
  - Synchronisation de l'horloge RTC en un clic, lancement distant d'applications et carte visuelle des 6 slots flash.
  - **Suivi des releases GitHub** : associez n'importe quelle application `.bin` à une URL `github.com/owner/repo` pour détecter les nouvelles releases et mettre à jour le binaire sur la montre en un clic.
  - **Retour vers Omni en un clic** : efface uniquement les 8 Ko de `otadata` à `0xF000` pour revenir sur Omni OS depuis n'importe quel `.bin` tiers non modifié, tout en conservant les 6 slots OTA en cache.

### Revenir sur Omni OS depuis n'importe quel `.bin` (sans câble USB)

Omni embarque un bootloader ESP-IDF v5.4.1 personnalisé de 22 Ko ([`bootloader/omni_bootloader_esp32s3.bin`](bootloader/omni_bootloader_esp32s3.bin)) qui garantit un retour autonome sur Omni OS pour **n'importe quel `.bin` tiers non modifié** :

1. **Retour automatique One-Shot (principal, sans câble)** : Omni lance chaque `.bin` avec l'état `ESP_OTA_IMG_NEW` et `CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE=y`. L'application fonctionne normalement tant que la montre tourne ; dès que vous redémarrez ou éteignez puis rallumez la montre (ex. bouton Reboot de l'app ou appui long `PWR` pour éteindre puis rallumer), le bootloader bascule automatiquement sur Omni OS (`factory`) en ~200 ms tout en gardant les 6 slots en cache. En cas de crash ou bootloop d'un `.bin`, la montre revient aussi toute seule sur Omni OS.
2. **Filet de sécurité matériel sur `PWR` (sans câble)** : si un firmware ESP-IDF tiers confirme explicitement sa partition comme `VALID`, maintenir le bouton physique `PWR` (`GPIO10`) pendant 1,5 s au démarrage exécute `bootloader_after_init()` ([`bootloader/bootloader_components/omni_boot_hook/omni_boot_hook.c`](bootloader/bootloader_components/omni_boot_hook/omni_boot_hook.c)), efface uniquement les 8 Ko de `otadata` et relance Omni OS sans toucher aux 6 slots.
3. **Récupération USB et SDK optionnel** : Omni Studio propose aussi un bouton **Retour sur Omni** en un clic, et [`sdk/omni_return.rs`](sdk/omni_return.rs) / [`sdk/omni_return.h`](sdk/omni_return.h) permettent un retour logiciel direct depuis vos propres firmwares.

### Compilation et installation

#### 1. Flasher Omni OS sur ESP32-S3

Nécessite la toolchain Rust Xtensa (`espup` + `~/export-esp.sh`) et `espflash` :

```bash
cd firmware
./scripts/flash_omni.sh /dev/cu.usbmodem1101
```

#### 2. Compiler et installer Omni Studio (macOS 14+)

```bash
cd companion-mac
swift test
./scripts/build_app.sh --install
```

Pour un build téléchargé ou signé en ad-hoc de `OmniStudio.app`, retirez l'attribut de quarantaine macOS une seule fois :

```bash
xattr -cr /Applications/OmniStudio.app
```

### Mention légale

Omni est un projet open source indépendant distribué sous licence MIT (`Copyright (c) 2026 infinition`). Il n'est ni affilié, ni approuvé, ni sponsorisé par Waveshare, Espressif Systems, Apple, Obsidian ou Kode. Toutes les marques citées appartiennent à leurs propriétaires respectifs.
