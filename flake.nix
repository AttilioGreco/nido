{
  description = "Nido · launcher per MangoWM";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      nido = pkgs.callPackage ./default.nix { };
    in {
      packages.${system} = { inherit nido; default = nido; nido-bin = pkgs.callPackage ./package-bin.nix { }; };
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [ cargo cargo-release rustc rustfmt clippy just git gh jq glib libnotify alacritty mango ];
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath nido.buildInputs;
      };
    };
}
