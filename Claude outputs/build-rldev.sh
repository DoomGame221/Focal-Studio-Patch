#!/usr/bin/env bash
set -uo pipefail

# RLdev2026-Go command line tools build script.
# Native Linux builds produce bin/kprl16, bin/rlc2026, bin/rlxml, bin/vaconv and bin/rlsave.
# Windows builds produce the same names with .exe and embed version resources.
#
# kprl and rlc share a Go workspace (go.work) so they can be built together.
# rlxml and vaconv are separate Go modules that are deliberately NOT added to
# go.work: each has its own dependency graph (rlxml vendors a patched
# golang.org/x/text via a `replace` directive; vaconv depends on two
# GitHub-hosted audio codec modules), and merging them into one workspace
# forces Go to resolve every workspace member's dependencies together for
# ANY build in that workspace -- including ones that don't need them -- which
# can pull in network fetches that would otherwise be unnecessary. Building
# them with GOWORK=off from inside their own module directory keeps each
# tool's dependency resolution independent, matching how they're meant to be
# built.
#
# A single tool failing to build (e.g. vaconv's audio-codec dependencies are
# unreachable on a network-restricted machine) does not stop the rest --
# the script builds everything it can and reports a summary at the end.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
OUTDIR="${OUTDIR:-"$SCRIPT_DIR/bin"}"
TARGET_OS="${GOOS:-$(go env GOOS)}"
TARGET_ARCH="${GOARCH:-$(go env GOARCH)}"
EXT=""

if [[ "$TARGET_OS" == "windows" ]]; then
  EXT=".exe"
fi

if ! command -v go >/dev/null 2>&1; then
  echo "Go is required. Install Go 1.22 or newer, then run this script again." >&2
  exit 1
fi

mkdir -p "$OUTDIR"
export GOCACHE="${GOCACHE:-"$SCRIPT_DIR/.gocache"}"
export GOTMPDIR="${GOTMPDIR:-"$SCRIPT_DIR/.gotmp"}"
mkdir -p "$GOCACHE" "$GOTMPDIR"

# Some checkouts of this repo carry a go.work that also lists the GUI
# frontend modules ("GUI Sources" / "GUI Sources-Linux", used only by
# Build.sh/build.bat via `wails build`). This script only ever builds the
# CLI tools, and a go.work entry pointing at a directory that isn't present
# on disk makes EVERY `go` command in this workspace fail immediately
# ("cannot load module ... open .../go.mod: ... cannot find the path
# specified"), before any tool gets built. Drop those entries here if their
# directory is missing so the CLI build always works regardless of whether
# this checkout includes the GUI source.
if [[ -f "$SCRIPT_DIR/go.work" ]]; then
  for member in "GUI Sources" "GUI Sources-Linux"; do
    if [[ ! -f "$SCRIPT_DIR/$member/go.mod" ]]; then
      (cd "$SCRIPT_DIR" && go work edit -dropuse="$member") >/dev/null 2>&1 || true
    fi
  done
fi

export GOOS="$TARGET_OS"
export GOARCH="$TARGET_ARCH"

if [[ "$TARGET_OS" != "windows" ]]; then
  export CGO_ENABLED="${CGO_ENABLED:-0}"
fi

echo
echo "  RLdev2026-Go Build Script"
echo "  Target : ${GOOS}/${GOARCH}"
echo "  Output : $OUTDIR"
echo "  Go     : $(go env GOVERSION)"
echo

if [[ "$GOOS" == "windows" && "$GOARCH" == "amd64" ]]; then
  echo "[prep] Embedding Windows version resources..."
  (cd "$SCRIPT_DIR" && GOOS="$(go env GOHOSTOS)" GOARCH="$(go env GOHOSTARCH)" go run ./kprl/internal/winresgen -root "$SCRIPT_DIR")
elif [[ "$GOOS" == "windows" ]]; then
  echo "[prep] Windows resources are currently generated for amd64 only; continuing without them for ${GOARCH}."
fi

FAILED_TOOLS=()

# Builds a tool that is a member of the shared go.work workspace (kprl, rlc).
build_tool() {
  local step="$1"
  local name="$2"
  local pkg="$3"

  echo "[$step/5] Building ${name}${EXT}..."
  if ! (cd "$SCRIPT_DIR" && go build -trimpath -o "$OUTDIR/${name}${EXT}" "$pkg"); then
    echo "  ! ${name}${EXT} failed to build (see error above)." >&2
    FAILED_TOOLS+=("$name")
  fi
}

# Builds a tool that lives in its own standalone Go module (rlxml, vaconv).
# GOWORK=off and running from inside the module's own directory keeps its
# dependency resolution isolated from the kprl/rlc workspace.
build_standalone_tool() {
  local step="$1"
  local name="$2"
  local moduledir="$3"
  local pkg="$4"

  echo "[$step/5] Building ${name}${EXT} (standalone module)..."
  if ! (cd "$SCRIPT_DIR/$moduledir" && GOWORK=off go build -trimpath -o "$OUTDIR/${name}${EXT}" "$pkg"); then
    echo "  ! ${name}${EXT} failed to build (see error above)." >&2
    FAILED_TOOLS+=("$name")
  fi
}

build_tool 1 kprl16 ./kprl/cmd/kprl
build_tool 2 rlc2026 ./rlc/cmd/rlc
build_standalone_tool 3 rlxml rlxml ./cmd/rlxml
build_standalone_tool 4 vaconv vaconv ./cmd/vaconv
build_tool 5 rlsave ./kprl/cmd/rlsave

echo
if [[ ${#FAILED_TOOLS[@]} -eq 0 ]]; then
  echo "  All tools built successfully:"
else
  echo "  Built successfully (${#FAILED_TOOLS[@]} failed: ${FAILED_TOOLS[*]}):"
fi
for tool in kprl16 rlc2026 rlxml vaconv rlsave; do
  if [[ -f "$OUTDIR/${tool}${EXT}" ]]; then
    ls -lh "$OUTDIR/${tool}${EXT}"
  fi
done
echo

if [[ ${#FAILED_TOOLS[@]} -gt 0 ]]; then
  exit 1
fi
