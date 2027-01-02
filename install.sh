#!/usr/bin/env bash
set -euo pipefail

SCRIPT_PATH="${BASH_SOURCE[0]:-}"
if [[ -n "${SCRIPT_PATH}" && -f "${SCRIPT_PATH}" ]]; then
    SCRIPT_DIR="$(cd -- "$(dirname -- "${SCRIPT_PATH}")" && pwd)"
else
    SCRIPT_DIR=""
fi

DEFAULT_RELEASE_BASE_URL="https://github.com/MooZeKMZK/knpimi-wallpapers"

PREFIX="${HOME}/.local"
CONFIG_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/swirl-wallpaper"
SYSTEMD_DIR="${HOME}/.config/systemd/user"
SYSTEMD_DIR_CUSTOM=0
NO_BUILD=0
NO_START=0
UNINSTALL=0
REMOTE_FLAG=0
VERSION=""
TMP_SERVICE=""
TMP_REMOTE_DIR=""

cleanup() {
    if [[ -n "${TMP_SERVICE}" ]]; then
        rm -f "${TMP_SERVICE}"
    fi
    if [[ -n "${TMP_REMOTE_DIR}" ]]; then
        rm -rf "${TMP_REMOTE_DIR}"
    fi
}
trap cleanup EXIT

usage() {
    cat <<'EOF'
Usage: ./install.sh [OPTIONS]

Install the single-binary swirl-wallpaper Linux package (binary, systemd user
unit, and default config if not already present). Automatically downloads the
verified GitHub Release tarball when run without local source or tarball files
(for example via `curl -fsSL .../install.sh | bash`).

Options:
  --prefix <DIR>       Install prefix (default: $HOME/.local; installs <DIR>/bin/swirl-wallpaper)
  --config-dir <DIR>   Config directory (default: ${XDG_CONFIG_HOME:-$HOME/.config}/swirl-wallpaper)
  --systemd-dir <DIR>  systemd user unit directory (default: $HOME/.config/systemd/user)
  --no-build           Skip `cargo build --release` and install an existing built binary
  --remote             Download and verify the prebuilt Linux release tarball from GitHub Releases
  --version <TAG>      Install a specific release tag (implies --remote; e.g. v0.2.0)
  --no-start           Skip enabling/starting (or disabling on --uninstall) systemd user service
  --uninstall          Remove installed binary and systemd unit (preserves user config.toml)
  -h, --help           Show this help message

Environment:
  SWIRL_RELEASE_BASE_URL  Override release base URL (default: https://github.com/MooZeKMZK/knpimi-wallpapers)
EOF
}

systemctl_user_available() {
    command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1
}

download_file() {
    local url="$1"
    local dest="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "${dest}" "${url}"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "${dest}" "${url}"
    else
        echo "install.sh: error: neither curl nor wget is available to download release artifacts" >&2
        exit 1
    fi
}

compute_sha256() {
    local file="$1"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "${file}" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "${file}" | awk '{print $1}'
    else
        echo "install.sh: error: neither sha256sum nor shasum is available to verify checksums" >&2
        exit 1
    fi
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
            SYSTEMD_DIR_CUSTOM=1
            shift 2
            ;;
        --systemd-dir=*)
            SYSTEMD_DIR="${1#*=}"
            if [[ -z "${SYSTEMD_DIR}" ]]; then
                echo "install.sh: error: --systemd-dir requires a non-empty directory" >&2
                exit 1
            fi
            SYSTEMD_DIR_CUSTOM=1
            shift
            ;;
        --no-build)
            NO_BUILD=1
            shift
            ;;
        --remote)
            REMOTE_FLAG=1
            shift
            ;;
        --version)
            if [[ $# -lt 2 || -z "${2}" ]]; then
                echo "install.sh: error: option '--version' requires a version tag" >&2
                exit 1
            fi
            VERSION="$2"
            shift 2
            ;;
        --version=*)
            VERSION="${1#*=}"
            if [[ -z "${VERSION}" ]]; then
                echo "install.sh: error: --version requires a non-empty version tag" >&2
                exit 1
            fi
            shift
            ;;
        --no-start)
            NO_START=1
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

if [[ -n "${VERSION}" && ( ! "${VERSION}" =~ ^[A-Za-z0-9._-]+$ || "${VERSION}" == "." || "${VERSION}" == *..* ) ]]; then
    echo "install.sh: error: invalid version tag '${VERSION}' (allowed: letters, digits, '.', '_', '-')" >&2
    exit 1
fi

if [[ "${UNINSTALL}" -eq 1 ]]; then
    BIN_DEST="${PREFIX}/bin/swirl-wallpaper"
    SERVICE_DEST="${SYSTEMD_DIR}/swirl-wallpaper.service"
    CONFIG_DEST="${CONFIG_DIR}/config.toml"
    CAN_SYSTEMCTL=0
    if [[ "${NO_START}" -eq 0 && "${SYSTEMD_DIR_CUSTOM}" -eq 0 ]] && systemctl_user_available; then
        CAN_SYSTEMCTL=1
        systemctl --user disable --now swirl-wallpaper.service >/dev/null 2>&1 || true
    fi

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

    if [[ "${CAN_SYSTEMCTL}" -eq 1 ]]; then
        systemctl --user daemon-reload >/dev/null 2>&1 || true
    else
        echo "If the service was enabled, run: systemctl --user disable --now swirl-wallpaper.service && systemctl --user daemon-reload"
    fi

    if [[ -e "${CONFIG_DEST}" || -L "${CONFIG_DEST}" ]]; then
        echo "Preserved user config: ${CONFIG_DEST}"
    fi
    exit 0
fi

IS_REPO_LAYOUT=0
if [[ -n "${SCRIPT_DIR}" && -f "${SCRIPT_DIR}/Cargo.toml" && -f "${SCRIPT_DIR}/crates/swirl-linux/systemd/swirl-wallpaper.service" ]]; then
    IS_REPO_LAYOUT=1
fi
IS_TARBALL_LAYOUT=0
if [[ -n "${SCRIPT_DIR}" && -f "${SCRIPT_DIR}/swirl-wallpaper.service" && -f "${SCRIPT_DIR}/config.example.toml" ]]; then
    IS_TARBALL_LAYOUT=1
fi

REMOTE_MODE=0
if [[ "${REMOTE_FLAG}" -eq 1 || -n "${VERSION}" || -z "${SCRIPT_DIR}" || ( "${IS_REPO_LAYOUT}" -eq 0 && "${IS_TARBALL_LAYOUT}" -eq 0 ) ]]; then
    REMOTE_MODE=1
fi

if [[ "${REMOTE_MODE}" -eq 1 ]]; then
    OS_NAME="$(uname -s)"
    ARCH_NAME="$(uname -m)"
    if [[ "${OS_NAME}" != "Linux" ]]; then
        echo "install.sh: error: unsupported OS '${OS_NAME}' (expected Linux)" >&2
        exit 1
    fi
    case "${ARCH_NAME}" in
        x86_64|amd64) ;;
        *)
            echo "install.sh: error: unsupported architecture '${ARCH_NAME}' (expected x86_64)" >&2
            exit 1
            ;;
    esac

    BASE_URL="${SWIRL_RELEASE_BASE_URL:-${DEFAULT_RELEASE_BASE_URL}}"
    while [[ "${BASE_URL}" == */ ]]; do
        BASE_URL="${BASE_URL%/}"
    done

    TMP_REMOTE_DIR="$(mktemp -d)"
    SUMS_FILE="${TMP_REMOTE_DIR}/SHA256SUMS.txt"
    if [[ -n "${VERSION}" ]]; then
        SUMS_URL="${BASE_URL}/releases/download/${VERSION}/SHA256SUMS.txt"
    else
        SUMS_URL="${BASE_URL}/releases/latest/download/SHA256SUMS.txt"
    fi

    echo "Fetching checksums from ${SUMS_URL}..."
    download_file "${SUMS_URL}" "${SUMS_FILE}"

    EXPECTED_SHA=""
    ASSET_NAME=""
    RESOLVED_TAG=""
    while IFS= read -r line || [[ -n "${line}" ]]; do
        line="${line%$'\r'}"
        if [[ "${line}" =~ ^([0-9A-Fa-f]{64})[[:space:]]+\*?(swirl-wallpaper-([A-Za-z0-9._-]+)-linux-x86_64\.tar\.gz)$ ]]; then
            cand_sha="${BASH_REMATCH[1]}"
            cand_asset="${BASH_REMATCH[2]}"
            cand_tag="${BASH_REMATCH[3]}"
            if [[ "${cand_tag}" == "." || "${cand_tag}" == *..* ]]; then
                continue
            fi
            if [[ -n "${VERSION}" && "${cand_tag}" != "${VERSION}" ]]; then
                continue
            fi
            EXPECTED_SHA="${cand_sha}"
            ASSET_NAME="${cand_asset}"
            RESOLVED_TAG="${cand_tag}"
            break
        fi
    done < "${SUMS_FILE}"

    if [[ -z "${EXPECTED_SHA}" || -z "${ASSET_NAME}" || -z "${RESOLVED_TAG}" ]]; then
        if [[ -n "${VERSION}" ]]; then
            echo "install.sh: error: could not find SHA-256 entry for swirl-wallpaper-${VERSION}-linux-x86_64.tar.gz in SHA256SUMS.txt" >&2
        else
            echo "install.sh: error: could not find SHA-256 entry for linux-x86_64.tar.gz in SHA256SUMS.txt" >&2
        fi
        exit 1
    fi

    ARCHIVE_PATH="${TMP_REMOTE_DIR}/${ASSET_NAME}"
    ASSET_URL="${BASE_URL}/releases/download/${RESOLVED_TAG}/${ASSET_NAME}"
    echo "Downloading ${ASSET_NAME}..."
    download_file "${ASSET_URL}" "${ARCHIVE_PATH}"

    ACTUAL_SHA="$(compute_sha256 "${ARCHIVE_PATH}")"
    EXPECTED_SHA_LC="${EXPECTED_SHA,,}"
    ACTUAL_SHA_LC="${ACTUAL_SHA,,}"
    if [[ "${ACTUAL_SHA_LC}" != "${EXPECTED_SHA_LC}" ]]; then
        echo "install.sh: error: SHA-256 checksum mismatch for ${ASSET_NAME} (expected ${EXPECTED_SHA_LC}, got ${ACTUAL_SHA_LC})" >&2
        exit 1
    fi

    EXTRACT_DIR="${TMP_REMOTE_DIR}/extract"
    mkdir -p "${EXTRACT_DIR}"
    tar -xzf "${ARCHIVE_PATH}" -C "${EXTRACT_DIR}"

    BIN_SRC="${EXTRACT_DIR}/swirl-wallpaper"
    SERVICE_SRC="${EXTRACT_DIR}/swirl-wallpaper.service"
    EXAMPLE_CFG="${EXTRACT_DIR}/config.example.toml"

    if [[ ! -f "${BIN_SRC}" ]]; then
        echo "install.sh: error: extracted archive missing swirl-wallpaper binary" >&2
        exit 1
    fi
    if [[ ! -f "${SERVICE_SRC}" ]]; then
        echo "install.sh: error: extracted archive missing swirl-wallpaper.service" >&2
        exit 1
    fi
    if [[ ! -f "${EXAMPLE_CFG}" ]]; then
        echo "install.sh: error: extracted archive missing config.example.toml" >&2
        exit 1
    fi
else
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
while IFS= read -r line || [[ -n "${line}" ]]; do
    if [[ "${line}" == ExecStart=* ]]; then
        printf 'ExecStart=%s\n' "${EXEC_START}"
    else
        printf '%s\n' "${line}"
    fi
done < "${SERVICE_SRC}" > "${TMP_SERVICE}"
chmod 644 "${TMP_SERVICE}"
mv -f "${TMP_SERVICE}" "${SERVICE_DEST}"
TMP_SERVICE=""
echo "Installed systemd unit: ${SERVICE_DEST}"

if [[ -e "${CONFIG_DEST}" || -L "${CONFIG_DEST}" ]]; then
    echo "Preserving existing config: ${CONFIG_DEST}"
else
    install -Dm644 "${EXAMPLE_CFG}" "${CONFIG_DEST}"
    echo "Installed default config: ${CONFIG_DEST}"
fi

SERVICE_ACTIVATED=0
if [[ "${NO_START}" -eq 0 && "${SYSTEMD_DIR_CUSTOM}" -eq 0 ]]; then
    if systemctl_user_available; then
        systemctl --user daemon-reload
        systemctl --user enable swirl-wallpaper.service
        systemctl --user restart swirl-wallpaper.service
        SERVICE_ACTIVATED=1
        echo "Enabled and started swirl-wallpaper.service"
    else
        echo "install.sh: warning: systemctl --user is unavailable; skipping automatic service activation" >&2
    fi
fi

echo ""
if [[ ":${PATH}:" != *":${BIN_DIR}:"* ]]; then
    echo "Note: ensure ${BIN_DIR} is in your PATH (e.g. export PATH=\"${BIN_DIR}:\$PATH\")"
fi
if [[ "${SERVICE_ACTIVATED}" -eq 1 ]]; then
    echo "swirl-wallpaper is enabled and running."
else
    echo "To enable & start the wallpaper daemon:"
    echo "  systemctl --user daemon-reload && systemctl --user enable --now swirl-wallpaper.service"
fi
echo "Commands:"
echo "  swirl-wallpaper set --preset cybersec --lang en"
echo "  swirl-wallpaper show"
echo "  swirl-wallpaper settings"
