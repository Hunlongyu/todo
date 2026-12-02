#!/usr/bin/env bash
set -euo pipefail

tag=$1
repository=$2
executable=$3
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
cat <<EOF
## 更新内容

$changes

[SHA-256 校验文件]($download/SHA256SUMS.txt)

## 下载

| 系统 | 下载 |
|---|---|
| Windows | [![EXE x64](https://img.shields.io/badge/EXE-x64-67b7d1?style=flat-square)]($download/$executable) |
EOF
