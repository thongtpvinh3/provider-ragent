#!/usr/bin/env bash
set -Eeuo pipefail

export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077

ROOT=/opt/cloudcockpit/provider-ragent
UNIT=/etc/systemd/system/provider-ragent.service
DEFAULT_DATA=/var/lib/libvirt/images/cloudcockpit
SERVICE=provider-ragent.service

log() {
    printf '%s [INFO] [Installer] %s\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$*" >&2
}

fail() {
    printf '%s [ERROR] [Installer] %s\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$*" >&2
    exit 1
}

trap 'printf "[ERROR] Installation failed at line %s\n" "$LINENO" >&2' ERR

printf 'CLOUD COCKPIT - Provider Agent Installer\n\n'

log "Checking operating system"
[[ "$(uname -s)" == "Linux" ]] || fail "Linux is required"
[[ "$(uname -m)" == "x86_64" ]] || fail "Linux x86_64 is required"

log "Checking root privileges"
[[ "$EUID" -eq 0 ]] || fail "Run installer with sudo"

log "Checking installation files"
SELF="$(realpath "$0")"
SOURCE="$(dirname "$SELF")"
CONFIG="$SOURCE/agent.json"

[[ -f "$CONFIG" ]] || fail "agent.json not found"

log "Checking system dependencies"

MISSING=()

for TOOL in systemctl virsh qemu-img genisoimage base64 awk mktemp install; do
    if command -v "$TOOL" >/dev/null 2>&1; then
        log "$TOOL: $(command -v "$TOOL")"
    else
        MISSING+=("$TOOL")
        printf '[ERROR] Missing dependency: %s\n' "$TOOL" >&2
    fi
done

[[ "${#MISSING[@]}" -eq 0 ]] || fail "Install missing dependencies: ${MISSING[*]}"

log "Checking systemd"
systemctl show --property=Version --value >/dev/null || fail "systemd is not available"

log "Checking existing installation"
[[ ! -e "$ROOT" && ! -L "$ROOT" ]] || fail "Installation directory already exists"
[[ ! -e "$UNIT" && ! -L "$UNIT" ]] || fail "Service file already exists"

if systemctl cat "$SERVICE" >/dev/null 2>&1; then
    fail "Provider Agent Service is already installed"
fi

log "Checking KVM"
[[ -c /dev/kvm ]] || fail "KVM device is not available"

virsh -c qemu:///system domcapabilities --virttype kvm --arch x86_64 --machine q35 >/dev/null || fail "KVM Hypervisor is not available"
virsh -c qemu:///system net-info default >/dev/null || fail "Default Libvirt network is not available"

log "Extracting embedded Agent"

TEMP="$(mktemp -d)"
trap 'rm -rf -- "$TEMP"' EXIT

awk '/^__AGENT_PAYLOAD__$/{found=1;next} found' "$SELF" | base64 -d > "$TEMP/provider-ragent"
awk '/^__SERVICE_PAYLOAD__$/{found=1;next} /^__AGENT_PAYLOAD__$/{exit} found' "$SELF" | base64 -d > "$TEMP/provider-ragent.service"

[[ -s "$TEMP/provider-ragent" ]] || fail "Agent payload is missing"
[[ -s "$TEMP/provider-ragent.service" ]] || fail "Service payload is missing"

chmod 700 "$TEMP/provider-ragent"

log "Validating Agent configuration"

DATA="$("$TEMP/provider-ragent" prepare-install "$CONFIG" "$TEMP/agent.json" "$DEFAULT_DATA")"

[[ -n "$DATA" ]] || fail "Invalid data directory"
[[ -d "$(dirname "$DATA")" ]] || fail "Data directory parent does not exist"
[[ ! -e "$DATA" && ! -L "$DATA" ]] || fail "Data directory already exists"

log "Preparing installation directory"

install -d -m 700 "$ROOT"
install -d -m 755 "$DATA"

log "Installing Provider Agent"

install -m 755 "$TEMP/provider-ragent" "$ROOT/provider-ragent"
install -m 600 "$TEMP/agent.json" "$ROOT/agent.json"

log "Installing systemd Service"

install -m 644 "$TEMP/provider-ragent.service" "$UNIT"

log "Reloading systemd"

systemctl daemon-reload

log "Starting Provider Agent Service"

systemctl enable --now "$SERVICE"

sleep 2

systemctl is-active --quiet "$SERVICE" || fail "Service failed to start"

log "Installation completed successfully"

printf '\n========== Provider Agent ==========\n'
printf 'Version        : %s\n' "$("$ROOT/provider-ragent" --version)"
printf 'Hostname       : %s\n' "$(hostname)"
printf 'Platform       : Linux x86_64\n'
printf 'Hypervisor     : KVM\n'
printf 'Service        : %s\n' "$SERVICE"
printf 'Service status : %s\n' "$(systemctl is-active "$SERVICE")"
printf 'Startup type   : %s\n' "$(systemctl is-enabled "$SERVICE")"
printf 'Installation   : %s\n' "$ROOT"
printf 'Data directory : %s\n' "$DATA"
printf 'Provider ready : Check runtime log\n'
printf 'Runtime log    : journalctl -u %s -f\n' "$SERVICE"
printf '====================================\n'

exit 0