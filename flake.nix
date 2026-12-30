{
  description = "Desktop Environment Project meant for ricing my Linux machine";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs { inherit system; };

        bundleCrate = pkgs.writeShellApplication {
          name = "bundle-crate";
          runtimeInputs = [
            pkgs.cargo
            pkgs.python3
            pkgs.git
          ];
          text = ''
            exec python3 "${./scripts/bundle_crate.py}" "$@"
          '';
        };

        runtimeLibs = with pkgs; [
          wayland
          libxkbcommon
          vulkan-loader
        ];
      in
      {
        packages = {
          default = bundleCrate;
          bundle-crate = bundleCrate;
        };

        apps.default = {
          type = "app";
          program = "${bundleCrate}/bin/bundle-crate";
        };

        devShells.default = pkgs.mkShell {
          packages = with pkgs; [
            bundleCrate
            pkg-config
            cargo
            rustc
            python3
            basedpyright
            rust-analyzer
            rustfmt
            clippy
          ];

          buildInputs = runtimeLibs;

          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;

          shellHook = ''
            echo "Crate doc bundler ready."
            echo "Usage: bundle-crate <crate-name> [version] [--with-examples]"
          '';
        };
      }
    );
}
