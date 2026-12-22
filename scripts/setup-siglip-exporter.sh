#!/usr/bin/env bash
# Create an isolated, hash-locked Python environment for SigLIP export.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VENV="${ASSETVAULT_SIGLIP_VENV:-$ROOT/target/siglip-venv}"

if [[ -n "${PYTHON:-}" ]]; then
    PYTHON_BIN="$PYTHON"
elif command -v python3.13 >/dev/null 2>&1; then
    PYTHON_BIN="$(command -v python3.13)"
elif [[ "$(uname -s)" == "Darwin" && -x /opt/homebrew/bin/python3.13 ]]; then
    PYTHON_BIN=/opt/homebrew/bin/python3.13
else
    PYTHON_BIN="$(command -v python3)"
fi

"$PYTHON_BIN" - <<'PY'
import sys
if sys.version_info < (3, 10):
    raise SystemExit('SigLIP export requires Python 3.10 or newer; use Python 3.13')
PY

if [[ ! -x "$VENV/bin/python" && ! -x "$VENV/Scripts/python.exe" ]]; then
    "$PYTHON_BIN" -m venv "$VENV"
fi
if [[ -x "$VENV/bin/python" ]]; then
    VENV_PYTHON="$VENV/bin/python"
elif [[ -x "$VENV/Scripts/python.exe" ]]; then
    VENV_PYTHON="$VENV/Scripts/python.exe"
else
    echo "No Python executable found in $VENV" >&2
    exit 1
fi
"$VENV_PYTHON" -m pip install --disable-pip-version-check --require-hashes \
    --extra-index-url https://download.pytorch.org/whl/cpu \
    -r "$ROOT/scripts/siglip-export-requirements.txt"
"$VENV_PYTHON" - <<'PY'
import torch, transformers, onnxruntime
print('SigLIP exporter:', torch.__version__, transformers.__version__, onnxruntime.__version__)
PY
