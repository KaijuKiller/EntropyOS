#!/usr/bin/env bash
# Run a command in a throwaway Arch Linux container with this repo mounted at /repo.
#
#   scripts/in-arch.sh "pacman -S --noconfirm niri && niri validate -c /repo/..."
#
# Same proxy and mirror options as build-package.sh (EXTRA_CA, CONTAINER_NET, ARCH_MIRROR).
# A cargo cache persists in out/cargo-cache between runs.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
engine="${CONTAINER_ENGINE:-$(command -v podman >/dev/null && echo podman || echo docker)}"
mkdir -p "$root/out/cargo-cache"

extra=()
[[ -n "${CONTAINER_NET:-}" ]] && extra+=(--network "$CONTAINER_NET")
[[ -n "${EXTRA_CA:-}" ]] && extra+=(-v "$EXTRA_CA:/extra-ca.crt:ro")

# shellcheck disable=SC2016  # the script below expands inside the container
"$engine" run --rm \
  -v "$root:/repo" \
  -v "$root/out/cargo-cache:/root/.cargo/registry" \
  -e HTTPS_PROXY -e HTTP_PROXY -e https_proxy -e http_proxy -e NO_PROXY -e ARCH_MIRROR \
  "${extra[@]}" \
  archlinux:latest bash -euo pipefail -c '
    if [[ -n "${ARCH_MIRROR:-}" ]]; then echo "Server = $ARCH_MIRROR" > /etc/pacman.d/mirrorlist; fi
    if [[ -f /extra-ca.crt ]]; then
      cp /extra-ca.crt /etc/ca-certificates/trust-source/anchors/extra-ca.crt && update-ca-trust
    fi
    pacman -Sy --noconfirm --needed archlinux-keyring >/dev/null
    if [[ -f /extra-ca.crt ]]; then update-ca-trust; fi
    '"$1"
