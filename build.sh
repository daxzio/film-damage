#!/bin/sh
# Builds dist/WornReel.ofx.bundle for this machine (Windows or Linux).
set -e
cd "$(dirname "$0")"
cargo build --release --locked -p damage-ofx
case "$(uname -s)" in
  Linux) arch=Linux-x86-64; lib=target/release/libworn_reel.so ;;
  *) arch=Win64; lib=target/release/worn_reel.dll ;;
esac
d=dist/WornReel.ofx.bundle/Contents/$arch
mkdir -p "$d"
cp "$lib" "$d/WornReel.ofx"
# The licences ask for their notices to go with every copy.
r=dist/WornReel.ofx.bundle/Contents/Resources
mkdir -p "$r"
cp LICENSE-MIT LICENSE-APACHE ATTRIBUTION.md "$r"
echo "built $d/WornReel.ofx"