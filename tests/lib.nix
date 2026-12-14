# Helpers shared by the VM tests.
{ pkgs }:
let
  # Centres of the on-screen keyboard's keys on a 1280x800 output with the
  # keyboard 312 px tall (from the layout in apps/keyboard/src/layout.rs).
  keyCentres = {
    "1" = "136 528";
    "2" = "220 528";
    "3" = "305 528";
    "4" = "389 528";
    "5" = "474 528";
    "6" = "558 528";
    "7" = "643 528";
    "8" = "727 528";
    "9" = "812 528";
    "0" = "896 528";
    "Bksp" = "1189 528";
    "q" = "175 586";
    "w" = "259 586";
    "e" = "344 586";
    "r" = "428 586";
    "t" = "513 586";
    "y" = "597 586";
    "u" = "682 586";
    "i" = "767 586";
    "o" = "851 586";
    "p" = "936 586";
    "a" = "195 644";
    "s" = "280 644";
    "d" = "365 644";
    "f" = "450 644";
    "g" = "535 644";
    "h" = "620 644";
    "j" = "705 644";
    "k" = "790 644";
    "l" = "875 644";
    "Enter" = "1179 644";
    "Shift" = "101 702";
    "z" = "236 702";
    "x" = "321 702";
    "c" = "406 702";
    "v" = "492 702";
    "b" = "577 702";
    "n" = "662 702";
    "m" = "748 702";
    "Space" = "563 760";
    # The button the keyboard starts as (40x28, 6 px in from the corner).
    "Open" = "1254 780";
  };
in
{
  # The keyboard's test driver (apps/keyboard/examples/vpointer.rs): a
  # long-lived virtual pointer, so clicks reach the on-screen keyboard like a
  # real mouse's.
  vpointer = pkgs.entropy.keyboard.overrideAttrs (_: {
    pname = "entropy-keyboard-vpointer";
    cargoBuildFlags = [
      "--example"
      "vpointer"
    ];
    doCheck = false;
    installPhase = ''
      runHook preInstall
      install -Dm755 "$(find . -path '*/release/examples/vpointer' -type f | head -n1)" $out/bin/vpointer
      runHook postInstall
    '';
  });

  # A vpointer script that taps the named keys in order. "wait" pauses for
  # the keyboard to open.
  taps =
    name: keys:
    pkgs.writeText name (pkgs.lib.concatMapStrings (k: if k == "wait" then "sleep 3000\n" else "tap ${keyCentres.${k}}\nsleep 300\n") keys);
}
