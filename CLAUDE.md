# Working on Entropy_OS

Notes for Claude Code sessions in this repo (and the KaijuKiller app repos it
builds). See docs/manual.md for how the system works and docs/style-guide.md
for how it looks.

## Git

- Work on and push to the `nixos-port` branch.
- Commit as `KaijuKiller <KaijuKiller@users.noreply.github.com>`.
- Commit and push before ending a turn.

## Design

- Red and black, square corners everywhere (docs/style-guide.md).
- Show a mockup with pros and cons before building anything new to look at.

## The killer apps

- Entropy_OS pins each app in flake.nix and packages it in
  nix/packages/killer.nix. Change an app in its own repo, then move the pin
  here; carry a patch in nix/patches/ only until the app's repo has the change.
- Releasing or tagging an app is the owner's call. Cloud sessions can't push
  tags: the owner creates the tag with the GitHub release.

## Release kits

A release kit is **one zip** (sent in parts to join with `cat` if it's large):

```
<app>-<version>-release-kit.zip
└── <app>-<version>/
    ├── RELEASE-NOTES.md      the release description
    ├── UPLOAD.md             the steps (tag, target branch, anything after)
    └── release/              exactly the files to drop into the release draft
```

Build every asset the app's RELEASING.md lists (its last GitHub release shows
the full set), including the offline version where the app has one.

## Building and testing

- Run `git add -A` before Nix builds; flakes only see tracked files.
- Build the ISO from a clean, committed tree (it records the commit).
- VM tests: `checks.x86_64-linux.desktop`, `.installer` (needs about 25 GB
  free while it runs), `.boot-splash`.
