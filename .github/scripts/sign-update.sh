#!/usr/bin/env bash
set -euo pipefail

# The key is available only to the tag release step. Sign the same byte sequence
# as the client, independently of JSON whitespace and platform line endings.
: "${TODO_UPDATE_ED25519:?Missing release signing key}"
tmp=$(mktemp -d)
trap 'rm -f "$tmp/message" "$tmp/signature" "$tmp/manifest"; rmdir "$tmp"' EXIT
arch=$2
case "$arch" in
  x64) manifest=update.json ;;
  arm64) manifest=update-arm64.json ;;
  *) echo "Unknown update architecture: $arch" >&2; exit 1 ;;
esac
version=$(jq -er '.version' "$manifest")
size=$(jq -er '.size' "$manifest")
digest=$(jq -er '.sha256' "$manifest")
printf 'todo-windows-%s\n%s\n%s\n%s\n' "$arch" "$version" "$size" "$digest" > "$tmp/message"
pub=$(openssl pkey -in <(printf '%s\n' "$TODO_UPDATE_ED25519") -pubout -outform DER | tail -c 32 | xxd -p -c 32)
[[ "$pub" == "$(cat "$1")" ]] || { echo 'Release key does not match the public key in the client' >&2; exit 1; }
openssl pkeyutl -sign -rawin -inkey <(printf '%s\n' "$TODO_UPDATE_ED25519") -in "$tmp/message" -out "$tmp/signature"
signature=$(xxd -p -c 64 "$tmp/signature")
jq --arg signature "$signature" '. + {signature:$signature}' "$manifest" > "$tmp/manifest"
cat "$tmp/manifest" > "$manifest"
