# Cartucheira

An external SSD game library manager for Linux built with **Tauri v2 + Rust + React/TypeScript**.

I built this to scratch a personal itch: a small internal SSD on Fedora + KDE Plasma, several external SATA/NVMe SSDs (plus a dedicated emulator drive), and playing on the living room TV through Steam Big Picture / Console Mode. Cartucheira keeps track of every game even when drives are unplugged, fixes stale UDisks2 mount paths, prompts you which SSD to plug in on launch, and optionally pairs with a tiny Docker homelab server for Save Cloud and streaming Cold Storage.

> **Note:** The UI is currently in Brazilian Portuguese (`pt-BR`). Contributions and translations are welcome.

![Cartucheira library view with online and offline SSD bays](docs/screenshots/01-library.png)

## What it does

- **Unified offline/online catalog:** Scans Steam libraries, Heroic Launcher (Epic/GOG/Amazon), Hydra Launcher (read-only LevelDB reader), non-Steam shortcuts, and emulators (Switch/Ryujinx, PS2, PS3, Wii U, 3DS). Every drive gets a bay code and shows up even while sitting in a drawer.
- **`cartucheira-gate` launch shim:** Wraps external Steam shortcuts (Heroic, Switch, Proton `.exe`) so launching a game whose SSD is unplugged shows a TV-friendly `kdialog` prompt and critical KDE notification, waits for hotplug, auto-mounts it, and closes the prompt automatically before launching.
- **Stable mount helper:** `packaging/setup-stable-mounts.sh` pins external drives to `/mnt/ssds/<name>` via `/etc/fstab` (`nofail,noauto`) + `udev` so changing USB hubs stops breaking Steam/emulator paths.
- **Native Steam Console Mode sync & health checks:** Repairs stale UDisks2 collision suffixes (`...c11`), migrates old GE-Proton versions in `config.vdf` to free disk space, creates `💾 <drive>` collections, and always writes timestamped `.bak` backups first.
- **Hybrid GPU profile (NVIDIA Prime + GameMode + Unreal Engine PT-BR):** Installs a `~/.local/bin/steam-nvidia` wrapper + desktop override so future Steam games inherit dedicated GPU offload, VKD3D/DXVK filters, NVAPI, and a 10 GB shader cache, applies `gamemoderun %command%` per game, and detects Unreal Engine games to pass `-culture="pt-BR"` only where supported.
- **A4 printable SSD labels:** Generates exact millimeter-scaled labels (2.5" SATA, M.2 NVMe, microSD, or custom) with crop marks ready for A4 100% printing.
- **Optional Homelab server (`homelab/`):** Lightweight FastAPI + SQLite Docker container offering SHA-256 deduplicated save snapshots (`.tar.zst`), zero-temp streaming Cold Storage (`tar | zstd` straight over HTTP without filling `/tmp`), a remote action queue, and a matching web dashboard.

## Screenshots

| Printable A4 SSD labels | Steam & Health diagnostics |
| :---: | :---: |
| ![Printable A4 SSD labels](docs/screenshots/02-labels.png) | ![Steam and Health diagnostics](docs/screenshots/03-steam-health.png) |

| Homelab NAS web panel |
| :---: |
| ![Homelab NAS web panel](docs/screenshots/04-homelab.png) |

## Repository layout

```text
src/                  React 19 + TypeScript + Tailwind v4 frontend
src-tauri/            Tauri v2 Rust backend, SQLite DB, scanners, and features
  src/bin/gate.rs     cartucheira-gate hotplug launch shim
  src/hardware/       lsblk/sysfs/UDisks2 discovery, eject, benchmark
  src/scanners/       Steam, Heroic, Hydra, and Emulator scanners
  src/features/       Mover, launcher, diagnostics, saves, homelab client
homelab/              Optional Docker server (FastAPI + SQLite + web UI)
packaging/            Desktop entries and parameterized setup-stable-mounts.sh
```

## Build & run

### Requirements

- Linux (tested on Fedora + KDE Plasma)
- Node.js 20+ and Rust (stable)
- Tauri v2 system dependencies (`webkit2gtk4.1`, `gtk3`, `librsvg2`, etc.)
- Optional runtime helpers: `udisksctl`, `kdialog`, `notify-send`, `rsync`, `zstd`, `gamemoderun`

### Desktop app + `cartucheira-gate`

```bash
npm install
npm run build
cd src-tauri
cargo test --lib
cargo build --release --bin cartucheira --bin cartucheira-gate --features tauri/custom-protocol
ln -sf "$(pwd)/target/release/cartucheira-gate" ~/.local/bin/cartucheira-gate
```

### Optional: pin an external SSD to a fixed `/mnt/ssds/<slug>` path

```bash
lsblk -f # find your partition UUID and filesystem
sudo bash packaging/setup-stable-mounts.sh \
  --uuid <PARTITION_UUID> \
  --name games \
  --label "NVMe Games" \
  --fs ext4
```

### Optional: Homelab server (Docker)

```bash
cd homelab
cp .env.example .env # edit NAS_DATA_DIR and optional CARTUCHEIRA_TOKEN
docker compose up -d --build
```

Or deploy over SSH:

```bash
cd homelab
./deploy-homelab.sh user@homelab
```

## Safety notes

- Cartucheira never edits `shortcuts.vdf`, `localconfig.vdf`, or `config.vdf` while Steam is running, and creates timestamped `.bak` backups before every write.
- Hydra LevelDB reading is strictly read-only and never touches Hydra's `LOCK` file.
- Cold Storage archiving streams `tar | zstd` straight to the server and leaves local game files untouched unless you explicitly opt in to deleting them after confirmation.

## License

[MIT](LICENSE)
