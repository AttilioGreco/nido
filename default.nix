{ lib
, rustPlatform
, makeWrapper
, libGL
, wayland
, libxkbcommon
, libx11
, libnotify, glib
, mango
, alacritty
}:

rustPlatform.buildRustPackage {
  pname = "nido";
  version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
  src = lib.cleanSourceWith {
    src = ./.;
    filter = path: type:
      let base = baseNameOf path;
      in base != "target" && base != ".git";
  };
  cargoLock.lockFile = ./Cargo.lock;
  nativeBuildInputs = [ makeWrapper ];
  buildInputs = [ libGL wayland libxkbcommon libx11 ];
  postFixup = ''
    wrapProgram $out/bin/nido \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ libGL wayland libxkbcommon libx11 ]} \
      --prefix PATH : ${lib.makeBinPath [ libnotify glib mango alacritty ]}
  '';
  meta = {
    description = "Application and project launcher for MangoWM";
    mainProgram = "nido";
    platforms = lib.platforms.linux;
  };
}
