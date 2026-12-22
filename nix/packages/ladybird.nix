# Ladybird with its UI in the Entropy style: the palette, square corners and
# the compositor's frame instead of its own titlebar. Pages are untouched.
# The patch is made by ladybird-entropy.py (see there to update it).
{ ladybird }:

ladybird.overrideAttrs (old: {
  pname = "ladybird-entropy";
  patches = (old.patches or [ ]) ++ [ ../patches/ladybird-entropy.patch ];
  # Square corners leave a few radius variables unused; upstream builds with
  # -Werror, so keep warnings as warnings.
  postPatch = (old.postPatch or "") + ''
    substituteInPlace Meta/CMake/compile_options.cmake \
      --replace-fail 'add_cxx_compile_options(-Werror)' ""
  '';
})
