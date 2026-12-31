#!/bin/bash
# Arma el instalador de Mac: Apple Silicon e Intel, firmado y, si hay credencial, aprobado por Apple.
#   APPLE_SIGNING_IDENTITY="Developer ID Application: …" NOTARY_PROFILE=<perfil> \
#     scripts/version-mac.sh <carpeta de salida>
# El perfil se guarda una vez en el llavero, con `xcrun notarytool store-credentials`.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${APPLE_SIGNING_IDENTITY:?Falta la identidad para firmar}"
out=${1:?Falta la carpeta de salida}
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "Hay cambios sin guardar en git" >&2; exit 1; }
version=$(sed -n 's/^ *"version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json | head -1)
mkdir -p "$out"

pnpm tauri build --target universal-apple-darwin --bundles app
app="${CARGO_TARGET_DIR:-src-tauri/target}/universal-apple-darwin/release/bundle/macos/Boopcap.app"
codesign --verify --deep --strict "$app"

# `hdiutil` y no el `.dmg` de Tauri, que abre ventanas del Finder para acomodar los íconos.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/Boopcap.app"
ln -s /Applications "$stage/Aplicaciones"
dmg="$out/Boopcap-$version.dmg"
rm -f "$dmg"
hdiutil create -quiet -volname "Boopcap $version" -srcfolder "$stage" -format UDZO "$dmg"
codesign --sign "$APPLE_SIGNING_IDENTITY" --timestamp "$dmg"

if [ -n "${NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" --wait
  xcrun stapler staple "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose "$dmg"
else
  echo "Sin NOTARY_PROFILE: el instalador queda firmado pero sin aprobar" >&2
fi
(cd "$out" && shasum -a 256 "$(basename "$dmg")" | tee "$(basename "$dmg").sha256")
echo "Hecho desde $(git rev-parse HEAD)"
