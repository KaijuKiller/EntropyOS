#!/usr/bin/env bash
# Build one Entropy_OS package inside a clean Arch Linux container.
#
#   scripts/build-package.sh entropy-pinnacle
#
# Works on any Linux host with Docker or Podman. Built packages land in out/packages/.
# On an Arch host you can just `cd packages/<name> && makepkg -s` instead.
#
# Packages made from this repository's own files (theme, session, greeter) find
# it through $ENTROPY_REPO, which defaults to two levels above the PKGBUILD.
set -euo pipefail

name="${1:?usage: $0 <package-dir-name>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
pkgdir="$root/packages/$name"
outdir="$root/out/packages"
engine="${CONTAINER_ENGINE:-$(command -v podman >/dev/null && echo podman || echo docker)}"

[[ -f "$pkgdir/PKGBUILD" ]] || { echo "no PKGBUILD at $pkgdir" >&2; exit 1; }
mkdir -p "$outdir"

# Optional, for builds behind an HTTPS proxy:
#   EXTRA_CA=/path/to/ca-bundle.crt  -> trusted inside the container (pass the full bundle
#                                       if your proxy uses more than one CA)
#   CONTAINER_NET=host               -> needed when the proxy listens on localhost
#   ARCH_MIRROR=https://host/$repo/os/$arch -> use only this pacman mirror
extra=()
[[ -n "${CONTAINER_NET:-}" ]] && extra+=(--network "$CONTAINER_NET")
[[ -n "${EXTRA_CA:-}" ]] && extra+=(-v "$EXTRA_CA:/extra-ca.crt:ro")

# shellcheck disable=SC2016  # the script below expands inside the container
"$engine" run --rm \
  -v "$pkgdir:/src:ro" \
  -v "$root:/repo:ro" \
  -v "$outdir:/out" \
  -e HTTPS_PROXY -e HTTP_PROXY -e https_proxy -e http_proxy -e NO_PROXY -e ARCH_MIRROR \
  "${extra[@]}" \
  archlinux:latest bash -euo pipefail -c '
    if [[ -n "${ARCH_MIRROR:-}" ]]; then echo "Server = $ARCH_MIRROR" > /etc/pacman.d/mirrorlist; fi
    if [[ -f /extra-ca.crt ]]; then
      cp /extra-ca.crt /etc/ca-certificates/trust-source/anchors/extra-ca.crt && update-ca-trust
    fi
    pacman -Syu --noconfirm --needed base-devel git namcap >/dev/null
    # The upgrade above can regenerate the CA store, so re-apply the extra CA.
    if [[ -f /extra-ca.crt ]]; then update-ca-trust; fi
    # Make earlier Entropy builds available as a local repo, so packages that
    # depend on each other (entropy-session needs entropy-pinnacle) resolve.
    if compgen -G "/out/*.pkg.tar.zst" >/dev/null; then
      mkdir -p /localrepo && cp /out/*.pkg.tar.zst /localrepo/
      repo-add -q /localrepo/entropy-local.db.tar.gz /localrepo/*.pkg.tar.zst
      printf "\n[entropy-local]\nSigLevel = Optional TrustAll\nServer = file:///localrepo\n" >> /etc/pacman.conf
      pacman -Sy --noconfirm >/dev/null
    fi
    useradd -m builder
    echo "builder ALL=(ALL) NOPASSWD: ALL" > /etc/sudoers.d/builder
    echo "Defaults env_keep += \"HTTPS_PROXY HTTP_PROXY https_proxy http_proxy NO_PROXY\"" >> /etc/sudoers.d/builder
    cp -r /src /home/builder/pkg && chown -R builder: /home/builder/pkg
    cd /home/builder/pkg
    sudo -u builder --preserve-env=HTTPS_PROXY,HTTP_PROXY,https_proxy,http_proxy,NO_PROXY ENTROPY_REPO=/repo makepkg --syncdeps --noconfirm --cleanbuild
    echo "--- namcap ---"
    namcap PKGBUILD *.pkg.tar.zst || true
    cp *.pkg.tar.zst /out/
  '

for built in "$outdir/$name"-[0-9]*.pkg.tar.zst; do echo "built: ${built##*/}"; done
