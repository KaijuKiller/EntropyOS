# Releasing Entropy_OS

Who does what:
- **The owner** makes every release on GitHub: the tag, the release, and
  uploading its files. Cloud sessions can't push tags.
- **Claude** (or any contributor) prepares a **release kit**, and checks the
  release once it's published.

## What a release is

A release is a tag `v<version>` on the `nixos-port` branch, with the live
USB images attached. Installed systems don't need releases to update: they
follow the newest commit on `nixos-port` (manual, T9). A release is a
tested commit with ready-made images for new installs.

Versions are in `VERSION`. Installed systems record it in
`/etc/entropy/version`, and it's in the image names.

## 1. Prepare

1. Every killer app pinned in `flake.nix` points at a published release (a
   tag, or the exact commit a tag will be made on), not a work-in-progress
   branch.
2. Set `VERSION`, and write the version's section at the top of
   `CHANGELOG.md`, for users: one bullet per change, starting with a **bold
   label**.
   Update the version in the README's install steps too.
3. Commit and push to `nixos-port`.
4. Run the VM tests on that commit (`checks.x86_64-linux.desktop`,
   `.installer`, `.boot-splash`); all must pass.

## 2. Build the kit

From a clean checkout of that commit (the image records the commit, and
updates compare against it):

```sh
nix build .#iso         --out-link result-iso      # the PC image
nix build .#packages.aarch64-linux.rpi5-image --out-link result-rpi5   # Raspberry Pi 5
```

One image per platform: the PC ISO (game support built in) and the Pi's
`entropy-os-<version>-rpi5.img.zst`. GitHub takes files of up to 2 GiB on a
release, and both are bigger (about 3.9 GB and 3.3 GB), so each goes up in parts:

```sh
split -b 1900M -d -a 2 entropy-os-<version>-x86_64-linux.iso entropy-os-<version>-x86_64-linux.iso.part
split -b 1900M -d -a 2 entropy-os-<version>-rpi5.img.zst entropy-os-<version>-rpi5.img.zst.part
sha256sum *.iso *.img.zst > SHA256SUMS        # checksums of the whole images, before splitting
```

The kit is one zip, `entropyos-<version>-release-kit.zip` (sent in parts to
join with `cat` when it's large):

```
entropyos-<version>/
├── RELEASE-NOTES.md   the release description
├── UPLOAD.md          the steps: tag, target branch, files, checks
└── release/           exactly the files to attach: the image parts and SHA256SUMS
```

## 3. Release (owner)

1. On the Releases page, **Draft a new release**.
2. Tag `v<version>`, created on publish, targeting `nixos-port`. Title
   `Entropy_OS <version>`.
3. Paste `RELEASE-NOTES.md` as the description.
4. Attach every file in `release/`.
5. Untick **pre-release** unless it really is a preview, and **Publish**.

## 4. Check the live release

Claude can do this when asked to "check the release":
- the release isn't a draft, and the tag points at the commit the kit was
  built from;
- every part downloads without signing in, the joined images match
  `SHA256SUMS`, and the joined size matches the kit's;
- the notes' links open.

## If something goes wrong

- **A part didn't upload, or a checksum doesn't match:** delete that asset
  on the release and upload it again; the tag can stay.
- **The wrong commit was tagged:** delete the release and its tag, then
  release again from the right commit.
- **Something landed on `nixos-port` after the kit was built:** it doesn't
  matter for the release (the tag fixes the commit), but installed systems
  will see it as an update.
