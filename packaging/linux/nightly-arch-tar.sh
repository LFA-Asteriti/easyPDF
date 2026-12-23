#!/usr/bin/env bash
# Stage the easyPDF Nightly-only handoff for the Arch packager.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source_tree="$1"
work="$2"
destination="$3"
basename="$4"
stage="$work/$basename"

mkdir -p "$work"
cp -R "$source_tree" "$stage"
mkdir "$stage/bin/.easypdf-nightly"
mv "$stage/bin/easypdf" "$stage/bin/.easypdf-nightly/easypdf"
cp "$here/nightly-arch-launch.sh" "$stage/bin/easypdf"
chmod 755 "$stage/bin/easypdf"
# Keep OCR models under share/easypdf-nightly so the Arch nightly package can install
# side-by-side with stable it.twinba.easypdf without file conflicts on /usr/share/easypdf.
if [[ -d "$stage/share/easypdf" ]]; then
  mv "$stage/share/easypdf" "$stage/share/easypdf-nightly"
fi
tar -C "$work" -czf "$destination/$basename.tar.gz" "$basename"
echo "wrote $destination/$basename.tar.gz"
