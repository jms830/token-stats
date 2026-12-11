#!/bin/bash
# Build release packages for macOS + Linux, install locally.
# Windows builds require CI (cargo-dist generates the workflow).
#
# Usage:
#   ./scripts/build-releases.sh              # build + install + git commit
#   ./scripts/build-releases.sh --no-install  # build archives only
#   ./scripts/build-releases.sh --init-dist  # set up cargo-dist for full CI releases

set -e

# Version from Cargo.toml
VERSION=$(grep "^version" Cargo.toml | head -1 | cut -d'"' -f2)
RELEASE_DIR="releases/v$VERSION"
BINARY_NAME="ccstat"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.cargo/bin}"
SKIP_INSTALL=false

# Parse args
for arg in "$@"; do
    case "$arg" in
        --no-install) SKIP_INSTALL=true ;;
        --init-dist)  init_cargo_dist; exit $? ;;
        --help|-h)
            echo "Usage: $0 [--no-install] [--init-dist]"
            echo ""
            echo "  --no-install   Build archives only, skip local install"
            echo "  --init-dist    Set up cargo-dist for full cross-platform CI releases"
            exit 0
            ;;
    esac
done

echo "Building ccstat v$VERSION release packages..."
echo

# ── Prerequisites check ────────────────────────────────────────
command -v cargo >/dev/null 2>&1 || { echo "ERROR: cargo not found"; exit 1; }
command -v rustup >/dev/null 2>&1 || { echo "ERROR: rustup not found"; exit 1; }

# ── Create release directory ───────────────────────────────────
mkdir -p "$RELEASE_DIR"

# ── Build function ─────────────────────────────────────────────
build_target() {
    local target=$1
    local archive_name=$2

    echo "Building for $target..."

    rustup target add "$target" 2>/dev/null || true
    cargo build --release --target "$target"

    local archive_dir="$RELEASE_DIR/ccstat-$VERSION-$archive_name"
    mkdir -p "$archive_dir"

    cp "target/$target/release/$BINARY_NAME" "$archive_dir/"
    cp README.md LICENSE CHANGELOG.md "$archive_dir/" 2>/dev/null || true

    mkdir -p "$archive_dir/examples"
    cp examples/*.rs "$archive_dir/examples/" 2>/dev/null || true

    if [[ "$archive_name" == *"windows"* ]]; then
        (cd "$RELEASE_DIR" && zip -r "ccstat-$VERSION-$archive_name.zip" "ccstat-$VERSION-$archive_name")
    else
        (cd "$RELEASE_DIR" && tar czf "ccstat-$VERSION-$archive_name.tar.gz" "ccstat-$VERSION-$archive_name")
    fi

    rm -rf "$archive_dir"
    echo "  ✓ $archive_name"
}

# ── Platform builds ────────────────────────────────────────────
NATIVE_TARGET=""
if [[ "$OSTYPE" == "darwin"* ]]; then
    if [[ "$(uname -m)" == "arm64" ]]; then
        NATIVE_TARGET="aarch64-apple-darwin"
    else
        NATIVE_TARGET="x86_64-apple-darwin"
    fi

    echo "macOS detected — building native targets"
    build_target "x86_64-apple-darwin" "macos-x86_64"
    build_target "aarch64-apple-darwin" "macos-aarch64"

    # Universal binary
    echo "Creating universal binary..."
    mkdir -p "$RELEASE_DIR/ccstat-$VERSION-macos-universal"
    lipo -create \
        "target/x86_64-apple-darwin/release/$BINARY_NAME" \
        "target/aarch64-apple-darwin/release/$BINARY_NAME" \
        -output "$RELEASE_DIR/ccstat-$VERSION-macos-universal/$BINARY_NAME"
    cp README.md LICENSE CHANGELOG.md "$RELEASE_DIR/ccstat-$VERSION-macos-universal/" 2>/dev/null || true
    (cd "$RELEASE_DIR" && tar czf "ccstat-$VERSION-macos-universal.tar.gz" "ccstat-$VERSION-macos-universal")
    rm -rf "$RELEASE_DIR/ccstat-$VERSION-macos-universal"
    echo "  ✓ macos-universal"

elif [[ "$OSTYPE" == "linux-gnu"* ]]; then
    NATIVE_TARGET="x86_64-unknown-linux-gnu"

    echo "Linux detected — building native targets"
    build_target "x86_64-unknown-linux-gnu" "linux-x86_64"

    if rustup target add x86_64-unknown-linux-musl 2>/dev/null; then
        build_target "x86_64-unknown-linux-musl" "linux-x86_64-musl"
    fi

    if command -v aarch64-linux-gnu-gcc &>/dev/null; then
        build_target "aarch64-unknown-linux-gnu" "linux-aarch64"
    fi

elif [[ "$OSTYPE" == "msys" || "$OSTYPE" == "cygwin" || "$OSTYPE" == "win32" ]]; then
    NATIVE_TARGET="x86_64-pc-windows-msvc"

    echo "Windows detected — building native target"
    build_target "x86_64-pc-windows-msvc" "windows-x86_64"

else
    echo "Unsupported build platform: $OSTYPE"
    echo "Use CI for cross-platform builds"
fi

# ── Local install ──────────────────────────────────────────────
if [[ "$SKIP_INSTALL" == false ]]; then
    if [[ -n "$NATIVE_TARGET" ]]; then
        NATIVE_BIN="target/$NATIVE_TARGET/release/$BINARY_NAME"
    else
        cargo build --release
        NATIVE_BIN="target/release/$BINARY_NAME"
    fi

    if [[ -f "$NATIVE_BIN" ]]; then
        echo
        echo "Installing → $INSTALL_DIR/$BINARY_NAME"
        cp "$NATIVE_BIN" "$INSTALL_DIR/$BINARY_NAME"
        chmod +x "$INSTALL_DIR/$BINARY_NAME"

        INSTALLED_VERSION=$("$INSTALL_DIR/$BINARY_NAME" --version 2>&1 || echo "unknown")
        echo "  ✓ $INSTALLED_VERSION"
    else
        echo
        echo "WARNING: Native binary not found at $NATIVE_BIN"
        echo "Run 'cargo install --path .' to install manually."
    fi
fi

# ── Checksums ──────────────────────────────────────────────────
echo
echo "Generating checksums..."
(cd "$RELEASE_DIR" && shasum -a 256 *.tar.gz *.zip 2>/dev/null > checksums.txt)

# ── Docker ─────────────────────────────────────────────────────
if command -v docker &>/dev/null; then
    echo "Building Docker image..."
    docker build -t ccstat:$VERSION -t ccstat:latest .
    docker save ccstat:$VERSION | gzip > "$RELEASE_DIR/ccstat-$VERSION-docker.tar.gz"
fi

# ── Release notes ──────────────────────────────────────────────
cat > "$RELEASE_DIR/RELEASE_NOTES.md" <<EOF
# ccstat v$VERSION

## Installation

### macOS
\`\`\`bash
# Apple Silicon (recommended)
curl -L https://github.com/YOURUSER/ccstat/releases/download/v$VERSION/ccstat-$VERSION-macos-aarch64.tar.gz | tar xz
sudo mv ccstat-$VERSION-macos-aarch64/ccstat /usr/local/bin/

# Intel
curl -L https://github.com/YOURUSER/ccstat/releases/download/v$VERSION/ccstat-$VERSION-macos-x86_64.tar.gz | tar xz
sudo mv ccstat-$VERSION-macos-x86_64/ccstat /usr/local/bin/

# Universal (works on both)
curl -L https://github.com/YOURUSER/ccstat/releases/download/v$VERSION/ccstat-$VERSION-macos-universal.tar.gz | tar xz
sudo mv ccstat-$VERSION-macos-universal/ccstat /usr/local/bin/
\`\`\`

### Linux
\`\`\`bash
# x86_64
curl -L https://github.com/YOURUSER/ccstat/releases/download/v$VERSION/ccstat-$VERSION-linux-x86_64.tar.gz | tar xz
sudo mv ccstat-$VERSION-linux-x86_64/ccstat /usr/local/bin/

# x86_64 (static, no glibc dependency)
curl -L https://github.com/YOURUSER/ccstat/releases/download/v$VERSION/ccstat-$VERSION-linux-x86_64-musl.tar.gz | tar xz
sudo mv ccstat-$VERSION-linux-x86_64-musl/ccstat /usr/local/bin/
\`\`\`

### Windows
\`\`\`powershell
# Download from GitHub Releases page (requires CI build)
# Or install via cargo: cargo install ccstat
\`\`\`

### Docker
\`\`\`bash
docker load < ccstat-$VERSION-docker.tar.gz
docker run -v ~/.claude:/data ccstat:$VERSION daily
\`\`\`

## Changelog

See CHANGELOG.md for details.
EOF

# ── Summary ────────────────────────────────────────────────────
echo
echo "═══════════════════════════════════════════════"
echo "  ccstat v$VERSION release complete"
echo "═══════════════════════════════════════════════"
echo
ls -la "$RELEASE_DIR"
echo

if [[ "$OSTYPE" != "msys" && "$OSTYPE" != "cygwin" && "$OSTYPE" != "win32" ]]; then
    echo "⚠  Windows binaries NOT included (requires Windows runner in CI)."
    echo "   Run './scripts/build-releases.sh --init-dist' to set up cargo-dist"
    echo "   for automated cross-platform releases via GitHub Actions."
    echo
fi

# ── Git commit ─────────────────────────────────────────────────
echo "Staging and committing..."
git add -A
git commit -m "release v$VERSION" || echo "Nothing new to commit"
echo

echo "Next steps:"
echo "  1. Test the binary: ccstat --version && ccstat yearly"
echo "  2. Push and tag: git push && git tag v$VERSION && git push --tags"
echo "  3. (Optional) Set up cargo-dist for Windows CI builds"

# ── cargo-dist init helper ─────────────────────────────────────
init_cargo_dist() {
    echo "Setting up cargo-dist for cross-platform CI releases..."
    echo
    echo "cargo-dist generates a GitHub Actions workflow that builds"
    echo "natively on macOS, Linux, AND Windows runners."
    echo

    if ! command -v dist &>/dev/null; then
        echo "Installing cargo-dist..."
        cargo install cargo-dist || { echo "ERROR: cargo install cargo-dist failed"; return 1; }
    fi

    echo
    echo "Running 'dist init' — this will:"
    echo "  • Add [workspace.metadata.dist] config to Cargo.toml"
    echo "  • Generate .github/workflows/release.yml"
    echo "  • Configure targets: macOS (x86_64 + aarch64), Linux, Windows"
    echo
    echo "Recommended targets to select:"
    echo "  x86_64-apple-darwin"
    echo "  aarch64-apple-darwin"
    echo "  x86_64-unknown-linux-gnu"
    echo "  x86_64-unknown-linux-musl"
    echo "  x86_64-pc-windows-msvc"
    echo

    dist init

    echo
    echo "Done! The generated .github/workflows/release.yml will:"
    echo "  • Build on native runners for each platform"
    echo "  • Produce .tar.gz (macOS/Linux) and .zip (Windows)"
    echo "  • Create a GitHub Release with all artifacts on tag push"
    echo
    echo "Commit the changes and push a version tag to trigger a release."
}
