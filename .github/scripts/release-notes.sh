#!/usr/bin/env bash
set -euo pipefail

tag=$1
repository=$2
executable=$3
portable=${4:-}
arm_executable=${5:-}
arm_portable=${6:-}
changelog="$(dirname "$0")/../../CHANGELOG.md"

changes=$(awk -v tag="$tag" '
  { sub(/\r$/, "") }
  /^## / {
    if (found) exit
    found = ($2 == tag)
    next
  }
  found && (NF || started) { print; started = 1 }
' "$changelog")
if [[ -z "$changes" ]]; then
  echo "CHANGELOG.md has no release notes for $tag" >&2
  exit 1
fi

download="https://github.com/$repository/releases/download/$tag"
badges="https://img.shields.io/badge"
windows_downloads() {
  local arch=$1 color=$2 exe=$3 zip=$4
  printf '[![Windows %s 单文件 EXE](%s/EXE-%s-%s?style=flat-square)](%s/%s)' "$arch" "$badges" "$arch" "$color" "$download" "$exe"
  if [[ -n "$zip" ]]; then
    printf '<br>[![Windows %s 便携 ZIP](%s/Portable%%20ZIP-%s-%s?style=flat-square)](%s/%s)' "$arch" "$badges" "$arch" "$color" "$download" "$zip"
  fi
}
windows=$(windows_downloads x64 2d7d9a "$executable" "$portable")
checksums="[下载校验文件]($download/SHA256SUMS.txt)"
if [[ -n "$arm_executable" ]]; then
  windows+="<br>$(windows_downloads ARM64 8056a3 "$arm_executable" "$arm_portable")"
elif [[ -n "$portable" ]]; then
  # The v0.5.0 portable ZIP was added after publication and has its own checksum.
  checksums="[单文件 EXE 校验文件]($download/SHA256SUMS.txt) · [便携 ZIP 校验文件]($download/$portable.sha256)"
fi
cat <<EOF
## 更新内容

$changes

## 按操作系统下载

| 操作系统 | 下载 |
|---|---|
| Windows | $windows |

SHA-256 · $checksums
EOF
