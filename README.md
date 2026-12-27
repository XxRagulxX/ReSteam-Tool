# ReSteam

Farm trading cards, manage achievements, and boost playtime effortlessly.

---

## Requirements

| Tool | Minimum version | Notes |
|------|----------------|-------|
| [Node.js](https://nodejs.org/) | 20+ | LTS recommended |
| [pnpm](https://pnpm.io/) | 9+ | package manager |
| [Rust + Cargo](https://rustup.rs/) | 1.80+ | via rustup |
| [.NET SDK](https://dotnet.microsoft.com/download) | 8.0+ | for the SteamUtility daemon |

### Linux system libraries

Install these before building. The exact package names are for Debian/Ubuntu — adjust for your distro.

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  libgtk-3-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  patchelf \
  libssl-dev \
  libdbus-1-dev \
  pkg-config \
  build-essential \
  curl \
  wget \
  file
```

For RPM-based distros (Fedora/RHEL):

```bash
sudo dnf install -y \
  webkit2gtk4.1-devel \
  gtk3-devel \
  libayatana-appindicator-gtk3-devel \
  librsvg2-devel \
  patchelf \
  openssl-devel \
  dbus-devel \
  pkg-config \
  gcc \
  curl \
  wget \
  file
```

---

## Install tools

### 1 — Install Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

Verify:

```bash
rustc --version
cargo --version
```

### 2 — Install Node.js (via nvm)

```bash
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.1/install.sh | bash
source ~/.bashrc   # or ~/.zshrc
nvm install --lts
node --version
```

### 3 — Install pnpm

```bash
npm install -g pnpm
pnpm --version
```

### 4 — Install .NET 8 SDK

```bash
# Ubuntu/Debian
sudo apt install -y dotnet-sdk-8.0

# Or use Microsoft's install script
curl -sSL https://dot.net/v1/dotnet-install.sh | bash /dev/stdin --channel 8.0
```

Verify:

```bash
dotnet --version
```

---

## Build

### 1 — Clone the repo

```bash
git clone https://github.com/XxRagulxX/ReSteam-Tool.git
cd ReSteam-Tool
```

### 2 — Install Node dependencies

```bash
pnpm install
```

### 3 — Build the .NET SteamUtility daemon

This compiles the C# daemon that ReSteam uses to communicate with Steam.

```bash
pnpm build:libs
```

### 4 — Build the AppImage

```bash
pnpm tb
```

The AppImage is written to:

```
src-tauri/target/release/bundle/appimage/ReSteam_<version>_amd64.AppImage
```

> **Note:** The first build downloads Rust crates and linker tools (~500 MB).
> Subsequent builds are much faster thanks to incremental compilation.

---

## Run in development mode

```bash
pnpm td
```

This starts the Next.js dev server and the Tauri window together with hot reload.

---

## Running the AppImage

```bash
chmod +x src-tauri/target/release/bundle/appimage/ReSteam_*.AppImage
./src-tauri/target/release/bundle/appimage/ReSteam_*.AppImage
```

---

## Troubleshooting

**AppImage bundler fails downloading tools**

The bundler downloads `AppRun` and `linuxdeploy` from GitHub on first run. If that
fails (firewall, rate limit), download them manually and place them in the cache:

```bash
# Check where Tauri looks (usually ~/.cache/tauri)
ls ~/.cache/tauri/

# Download manually
wget -O /tmp/AppRun-x86_64 \
  https://github.com/AppImage/AppImageKit/releases/download/continuous/AppRun-x86_64
wget -O /tmp/linuxdeploy-x86_64.AppImage \
  https://github.com/linuxdeploy/linuxdeploy/releases/download/linuxdeploy/linuxdeploy-x86_64.AppImage

chmod +x /tmp/AppRun-x86_64 /tmp/linuxdeploy-x86_64.AppImage

# Copy them to where Tauri's bundler looks
cp /tmp/AppRun-x86_64 ~/.cache/tauri/
cp /tmp/linuxdeploy-x86_64.AppImage ~/.cache/tauri/
```

Then re-run `pnpm tb`.

**`libwebkit2gtk` not found**

Make sure you installed `libwebkit2gtk-4.1-dev` (not the older `4.0` version), then
re-run `pnpm tb`.

**Rust compile errors about missing crate features**

Run `rustup update stable` to get the latest stable Rust toolchain, then rebuild.
