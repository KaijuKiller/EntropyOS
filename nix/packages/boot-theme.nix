# NixOS's USB boot menu in Entropy colours (boot-theme.py): same layout, same
# NixOS logo, black and red instead of light blue.
{
  runCommand,
  python3,
  nixos-grub2-theme,
  biosSplash,
  efiSplash,
}:

runCommand "entropy-boot-theme"
  {
    nativeBuildInputs = [ (python3.withPackages (p: [ p.pillow ])) ];
  }
  ''
    python3 -I ${./boot-theme.py} ${nixos-grub2-theme} ${biosSplash} ${efiSplash} $out
  ''
