#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_HOME="${HERDR_APP_HOME:-$HOME/.config/herdr-app}"
MOD_DST="$APP_HOME/mods/tokenmaxx"
WITH_LAYOUT=0

for arg in "$@"; do
  case "$arg" in
    --with-layout) WITH_LAYOUT=1 ;;
    -h|--help)
      echo "Usage: install.sh [--with-layout]"
      echo "Links/copies the Herdr Desktop tokenmaxx mod into \$HERDR_APP_HOME/mods/tokenmaxx,"
      echo "validates it via \`herdr-app check\`, and optionally creates layouts/main-tokenmaxx.json."
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

mkdir -p "$APP_HOME/mods"
if [[ -L "$MOD_DST" || -e "$MOD_DST" ]]; then
  rm -rf "$MOD_DST"
fi
ln -s "$SCRIPT_DIR" "$MOD_DST"
echo "Linked $MOD_DST -> $SCRIPT_DIR"

if command -v herdr-app >/dev/null 2>&1; then
  herdr-app check "$MOD_DST"
  echo "herdr-app check passed."
else
  echo "Warning: herdr-app not found on PATH; skipping mod check." >&2
fi

if [[ "$WITH_LAYOUT" -eq 1 ]]; then
  SRC_LAYOUT="$APP_HOME/layouts/main.json"
  DST_LAYOUT="$APP_HOME/layouts/main-tokenmaxx.json"
  if [[ ! -f "$SRC_LAYOUT" ]]; then
    echo "Cannot find $SRC_LAYOUT to clone." >&2
    exit 1
  fi
  node - "$SRC_LAYOUT" "$DST_LAYOUT" "$SCRIPT_DIR/layout-snippet.json" <<'NODE'
const fs = require("node:fs");
const [srcPath, dstPath, snippetPath] = process.argv.slice(2);
const layout = JSON.parse(fs.readFileSync(srcPath, "utf8"));
const snippet = JSON.parse(fs.readFileSync(snippetPath, "utf8")).block;

function insertBeforeFooter(node) {
  if (!node || !Array.isArray(node.children)) return false;
  const idx = node.children.findIndex((c) => c && c.id === "sidebar-footer");
  if (idx !== -1) {
    if (!node.children.some((c) => c && c.id === snippet.id)) {
      node.children.splice(idx, 0, snippet);
    }
    return true;
  }
  return node.children.some((c) => insertBeforeFooter(c));
}

if (!insertBeforeFooter(layout)) {
  throw new Error("Could not locate `sidebar-footer` inside main.json");
}
layout.name = "Tokenmaxx";
fs.writeFileSync(dstPath, JSON.stringify(layout, null, 2) + "\n", "utf8");
NODE
  echo "Created personal layout $DST_LAYOUT (select via `herdr-app do layout.switch '{\"name\":\"main-tokenmaxx\"}'`)"
fi
