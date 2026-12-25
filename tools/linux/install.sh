#!/bin/sh
# Installs SnapLite for you alone, into ~/.local, without root. `./install.sh --remove` takes it away again; settings and pictures stay.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
id=io.github.nhutruong_struct.SnapLite
data=${XDG_DATA_HOME:-$HOME/.local/share}
program=$HOME/.local/bin/snaplite

# A program that runs cannot be written over.
if [ -x "$program" ]; then "$program" --exit > /dev/null 2>&1 || true; fi

if [ "${1:-}" = --remove ]; then
    rm -f "$program" "$data/applications/$id.desktop" "$data"/icons/hicolor/*/apps/"$id.png"
    rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/$id.desktop"
    echo 'SnapLite is removed.'
    exit
fi

mkdir -p "${program%/*}" "$data/applications"
cp "$here/snaplite" "$program.new"
mv -f "$program.new" "$program"
cp -R "$here/icons" "$data/"
# Desktops recognise a program by this file, so it has to name the place where the program really is.
sed "s|/usr/bin/snaplite|\"$program\"|" "$here/$id.desktop" > "$data/applications/$id.desktop"
echo "SnapLite is installed as $program. It is among your programs now."
