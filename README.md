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

### Returning to Omni OS from a Launched `.bin`

1. **Any unmodified `.bin` (USB)**: Click **Return to Omni** in Omni Studio (or run `espflash write-bin 0xF000` with 8 KB of `0xFF`). Boots straight back to Omni OS in ~1 s and preserves all 6 cached slots.
2. **Omni-aware firmwares (standalone, no USB)**: Drop in [`sdk/omni_return.rs`](sdk/omni_return.rs) (Rust `no_std`) or [`sdk/omni_return.h`](sdk/omni_return.h) (ESP-IDF / Arduino) and call it on a long press of the `BOOT` button (`GPIO0`) to switch back to `factory` in ~200 ms.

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

### Revenir sur Omni OS depuis un `.bin` lancé

1. **N'importe quel `.bin` non modifié (USB)** : cliquez sur **Retour sur Omni** dans Omni Studio (ou effacez les 8 Ko à `0xF000` avec `espflash`). La montre redémarre sur Omni OS en ~1 s sans perdre le cache des 6 slots.
2. **Firmwares compatibles Omni (autonome, sans USB)** : intégrez [`sdk/omni_return.rs`](sdk/omni_return.rs) (Rust `no_std`) ou [`sdk/omni_return.h`](sdk/omni_return.h) (ESP-IDF / Arduino) et appelez la fonction sur un appui long du bouton `BOOT` (`GPIO0`) pour basculer vers `factory` en ~200 ms.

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
