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

if kpackagetool6 --type Plasma/Applet --list | grep -q holy.activeapp; then
    kpackagetool6 --type Plasma/Applet --upgrade plasma/holy.activeapp
else
    kpackagetool6 --type Plasma/Applet --install plasma/holy.activeapp
fi

if kpackagetool6 --type Plasma/Applet --list | grep -q holy.volume; then
    kpackagetool6 --type Plasma/Applet --upgrade plasma/holy.volume
else
    kpackagetool6 --type Plasma/Applet --install plasma/holy.volume
fi

if kpackagetool6 --type Plasma/Applet --list | grep -q holy.spotify; then
    kpackagetool6 --type Plasma/Applet --upgrade plasma/holy.spotify
else
    kpackagetool6 --type Plasma/Applet --install plasma/holy.spotify
fi

if kpackagetool6 --type KWin/Effect --list | grep -q holydrop; then
    kpackagetool6 --type KWin/Effect --upgrade kwin/holydrop
else
    kpackagetool6 --type KWin/Effect --install kwin/holydrop
fi
kwriteconfig6 --file kwinrc --group Plugins --key holydropEnabled true
qdbus6 org.kde.KWin /KWin reconfigure

# plasmashell hosts the nested compositor, so it needs this at startup
env_dir="$HOME/.config/plasma-workspace/env"
mkdir -p "$env_dir"
echo 'export QT_WAYLAND_HARDWARE_INTEGRATION=linux-dmabuf-v1' > "$env_dir/holy-wallpaper.sh"

data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm644 settings/main.qml "$data/holy-wallpaper/settings/main.qml"
install -Dm644 /dev/stdin "$data/applications/holy-wallpaper-settings.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=3D Model Wallpaper Settings
Comment=Position, size and gaze of the wallpaper model
Exec=$HOME/.local/bin/holy-wallpaper settings
Icon=preferences-desktop-wallpaper
Categories=Settings;
DESKTOP

conf="$HOME/.config/holy-wallpaper/config.toml"
if [ ! -e "$conf" ]; then
    mkdir -p "$(dirname "$conf")"
    cp config.toml "$conf"
    echo "wrote $conf, set 'model' to the path of your .pmx file"
fi

echo "installed. log out and in once, then pick '3D Model Wallpaper' in the desktop settings"
