#!/bin/sh
# Builds and installs for the current user. Only the udev rule needs sudo.
set -e
cd "$(dirname "$0")"
if [ "$(id -u)" = 0 ]; then
    echo "Rode sem sudo; o script pede a senha só para a regra udev." >&2
    exit 1
fi

cargo build --release
install -Dm755 target/release/gxt165 "$HOME/.local/bin/gxt165"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm644 packaging/gxt165.desktop "$data/applications/gxt165.desktop"
install -Dm644 packaging/gxt165.png "$data/icons/hicolor/48x48/apps/gxt165.png"

if ! cmp -s packaging/70-gxt165.rules /etc/udev/rules.d/70-gxt165.rules; then
    echo "Instalando a regra udev (acesso ao mouse sem root)..."
    sudo install -Dm644 packaging/70-gxt165.rules /etc/udev/rules.d/70-gxt165.rules
    sudo udevadm control --reload
    sudo udevadm trigger --subsystem-match=hidraw
fi

echo "Ligando o serviço (aviso de DPI e botões que abrem programas)..."
install -Dm644 packaging/gxt165.service "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/gxt165.service"
systemctl --user daemon-reload
systemctl --user enable gxt165.service
systemctl --user restart gxt165.service

echo "Pronto. Abra \"Trust GXT 165\" no menu ou rode: gxt165"
