#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

PREFIX="${HOME}/.local"
CONFIG_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/swirl-wallpaper"
SYSTEMD_DIR="${HOME}/.config/systemd/user"
NO_BUILD=0
UNINSTALL=0

usage() {
    cat <<'EOF'
Usage: ./install.sh [OPTIONS]

Build and install the single-binary swirl-wallpaper Linux package (binary,
systemd user unit, and default config if not already present).

Options:
  --prefix <DIR>       Install prefix (default: $HOME/.local; installs <DIR>/bin/swirl-wallpaper)
  --config-dir <DIR>   Config directory (default: ${XDG_CONFIG_HOME:-$HOME/.config}/swirl-wallpaper)
  --systemd-dir <DIR>  systemd user unit directory (default: $HOME/.config/systemd/user)
  --no-build           Skip `cargo build --release` and install an existing built binary
  --uninstall          Remove installed binary and systemd unit (preserves user config.toml)
  -h, --help           Show this help message
EOF
}

require_value() {
    if [[ $# -lt 2 || -z "${2}" ]]; then
        echo "install.sh: error: option '${1}' requires a directory argument" >&2
        exit 1
    fi
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix)
            require_value "$@"
            PREFIX="$2"
            shift 2
            ;;
        --prefix=*)
            PREFIX="${1#*=}"
            if [[ -z "${PREFIX}" ]]; then
                echo "install.sh: error: --prefix requires a non-empty directory" >&2
                exit 1
            fi
            shift
            ;;
        --config-dir)
            require_value "$@"
            CONFIG_DIR="$2"
            shift 2
            ;;
        --config-dir=*)
            CONFIG_DIR="${1#*=}"
            if [[ -z "${CONFIG_DIR}" ]]; then
                echo "install.sh: error: --config-dir requires a non-empty directory" >&2
                exit 1
            fi
            shift
            ;;
        --systemd-dir)
            require_value "$@"
            SYSTEMD_DIR="$2"
            shift 2
            ;;
        --systemd-dir=*)
            SYSTEMD_DIR="${1#*=}"
            if [[ -z "${SYSTEMD_DIR}" ]]; then
                echo "install.sh: error: --systemd-dir requires a non-empty directory" >&2
                exit 1
            fi
            shift
            ;;
        --no-build)
            NO_BUILD=1
            shift
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "install.sh: error: unknown option '$1' (run with --help for usage)" >&2
            exit 1
            ;;
    esac
done

if [[ "${UNINSTALL}" -eq 1 ]]; then
    BIN_DEST="${PREFIX}/bin/swirl-wallpaper"
    SERVICE_DEST="${SYSTEMD_DIR}/swirl-wallpaper.service"
    CONFIG_DEST="${CONFIG_DIR}/config.toml"

    if [[ -e "${BIN_DEST}" || -L "${BIN_DEST}" ]]; then
        rm -f "${BIN_DEST}"
        echo "Removed binary: ${BIN_DEST}"
    else
        echo "Binary not present: ${BIN_DEST}"
    fi

    if [[ -e "${SERVICE_DEST}" || -L "${SERVICE_DEST}" ]]; then
        rm -f "${SERVICE_DEST}"
        echo "Removed systemd unit: ${SERVICE_DEST}"
    else
        echo "Systemd unit not present: ${SERVICE_DEST}"
    fi

    if [[ -e "${CONFIG_DEST}" || -L "${CONFIG_DEST}" ]]; then
        echo "Preserved user config: ${CONFIG_DEST}"
    fi

    echo "If the service was enabled, run: systemctl --user disable --now swirl-wallpaper && systemctl --user daemon-reload"
    exit 0
fi

MANIFEST="${SCRIPT_DIR}/Cargo.toml"
if [[ -f "${SCRIPT_DIR}/crates/swirl-linux/systemd/swirl-wallpaper.service" ]]; then
    SERVICE_SRC="${SCRIPT_DIR}/crates/swirl-linux/systemd/swirl-wallpaper.service"
else
    SERVICE_SRC="${SCRIPT_DIR}/swirl-wallpaper.service"
fi
if [[ -f "${SCRIPT_DIR}/crates/swirl-linux/config.example.toml" ]]; then
    EXAMPLE_CFG="${SCRIPT_DIR}/crates/swirl-linux/config.example.toml"
else
    EXAMPLE_CFG="${SCRIPT_DIR}/config.example.toml"
fi

if [[ ! -f "${SERVICE_SRC}" ]]; then
    echo "install.sh: error: systemd unit template not found (${SERVICE_SRC})" >&2
    exit 1
fi
if [[ ! -f "${EXAMPLE_CFG}" ]]; then
    echo "install.sh: error: example config not found (${EXAMPLE_CFG})" >&2
    exit 1
fi

if [[ "${NO_BUILD}" -eq 0 ]]; then
    cargo build --release --manifest-path "${MANIFEST}" -p swirl-linux
    if [[ -n "${CARGO_TARGET_DIR:-}" && -x "${CARGO_TARGET_DIR}/release/swirl-wallpaper" ]]; then
        BIN_SRC="${CARGO_TARGET_DIR}/release/swirl-wallpaper"
    else
        BIN_SRC="${SCRIPT_DIR}/target/release/swirl-wallpaper"
    fi
else
    BIN_SRC=""
    for candidate in \
        "${SCRIPT_DIR}/target/release/swirl-wallpaper" \
        "${SCRIPT_DIR}/target/debug/swirl-wallpaper" \
        "${SCRIPT_DIR}/swirl-wallpaper" \
        "${CARGO_TARGET_DIR:+${CARGO_TARGET_DIR}/release/swirl-wallpaper}" \
        "${CARGO_TARGET_DIR:+${CARGO_TARGET_DIR}/debug/swirl-wallpaper}"; do
        if [[ -n "${candidate}" && -x "${candidate}" ]]; then
            BIN_SRC="${candidate}"
            break
        fi
    done
    if [[ -z "${BIN_SRC}" ]]; then
        echo "install.sh: error: no built swirl-wallpaper binary found; re-run without --no-build" >&2
        exit 1
    fi
fi

mkdir -p "${PREFIX}/bin" "${SYSTEMD_DIR}" "${CONFIG_DIR}"
BIN_DIR="$(cd -- "${PREFIX}/bin" && pwd)"
BIN_DEST="${BIN_DIR}/swirl-wallpaper"
SERVICE_DEST="${SYSTEMD_DIR}/swirl-wallpaper.service"
CONFIG_DEST="${CONFIG_DIR}/config.toml"

install -Dm755 "${BIN_SRC}" "${BIN_DEST}"
echo "Installed binary: ${BIN_DEST}"

EXEC_START="${BIN_DEST}"
if [[ "${EXEC_START}" == *[[:space:]]* ]]; then
    EXEC_START="\"${EXEC_START}\""
fi

TMP_SERVICE="$(mktemp "${SYSTEMD_DIR}/.swirl-wallpaper.service.XXXXXX")"
trap 'rm -f "${TMP_SERVICE}"' EXIT
while IFS= read -r line || [[ -n "${line}" ]]; do
    if [[ "${line}" == ExecStart=* ]]; then
        printf 'ExecStart=%s\n' "${EXEC_START}"
    else
        printf '%s\n' "${line}"
    fi
done < "${SERVICE_SRC}" > "${TMP_SERVICE}"
chmod 644 "${TMP_SERVICE}"
mv -f "${TMP_SERVICE}" "${SERVICE_DEST}"
trap - EXIT
echo "Installed systemd unit: ${SERVICE_DEST}"

if [[ -e "${CONFIG_DEST}" || -L "${CONFIG_DEST}" ]]; then
    echo "Preserving existing config: ${CONFIG_DEST}"
else
    install -Dm644 "${EXAMPLE_CFG}" "${CONFIG_DEST}"
    echo "Installed default config: ${CONFIG_DEST}"
fi

echo ""
echo "Next steps:"
if [[ ":${PATH}:" != *":${BIN_DIR}:"* ]]; then
    echo "  Ensure ${BIN_DIR} is in your PATH (e.g. export PATH=\"${BIN_DIR}:\$PATH\")"
fi
echo "  1. Enable & start the wallpaper daemon:"
echo "       systemctl --user daemon-reload && systemctl --user enable --now swirl-wallpaper"
echo "  2. Customize settings live (saves config.toml and reloads automatically):"
echo "       swirl-wallpaper set --preset cybersec --lang en"
echo "  3. Inspect your effective configuration:"
echo "       swirl-wallpaper show"
