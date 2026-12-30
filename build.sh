#!/bin/sh
# Builds dist/FilmDamage.ofx.bundle for this machine (Windows or Linux).
set -e
cd "$(dirname "$0")"
cargo build --release --offline -p damage-ofx
case "$(uname -s)" in
  Linux) arch=Linux-x86-64; lib=target/release/libfilm_damage.so ;;
  *) arch=Win64; lib=target/release/film_damage.dll ;;
esac
d=dist/FilmDamage.ofx.bundle/Contents/$arch
mkdir -p "$d"
cp "$lib" "$d/FilmDamage.ofx"
echo "built $d/FilmDamage.ofx"