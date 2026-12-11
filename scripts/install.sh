#!/bin/sh
# Builds the renderer and installs it with the Plasma wallpaper plugin for the current user.
set -e

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

cargo build --release
install -Dm755 target/release/holy-wallpaper "$HOME/.local/bin/holy-wallpaper"

if kpackagetool6 --type Plasma/Wallpaper --list | grep -q holy.wallpaper; then
    kpackagetool6 --type Plasma/Wallpaper --upgrade plasma/holy.wallpaper
else
    kpackagetool6 --type Plasma/Wallpaper --install plasma/holy.wallpaper
fi

# plasmashell hosts the nested compositor, so it needs this at startup
env_dir="$HOME/.config/plasma-workspace/env"
mkdir -p "$env_dir"
echo 'export QT_WAYLAND_HARDWARE_INTEGRATION=linux-dmabuf-v1' > "$env_dir/holy-wallpaper.sh"

conf="$HOME/.config/holy-wallpaper/config.toml"
if [ ! -e "$conf" ]; then
    mkdir -p "$(dirname "$conf")"
    cp config.toml "$conf"
    echo "wrote $conf, set 'model' to the path of your .pmx file"
fi

echo "installed. log out and in once, then pick '3D Model Wallpaper' in the desktop settings"
