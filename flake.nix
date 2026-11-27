{
  description = "cmlu: the mail user tool. Turns declared people and groups into the account part of a Stalwart plan. Consumed by the deployer (nixmail).";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      lib = nixpkgs.lib;
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAll = f: lib.genAttrs systems (s: f s nixpkgs.legacyPackages.${s});

      # Only the program sources: docs and CI edits do not rebuild the package.
      src = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [
          ./Cargo.toml
          ./Cargo.lock
          ./src
          ./tests
          ./examples
        ];
      };

      package =
        pkgs:
        pkgs.rustPlatform.buildRustPackage {
          pname = "cmlu";
          version = (lib.importTOML ./Cargo.toml).package.version;
          inherit src;
          cargoLock.lockFile = ./Cargo.lock;
          # The unit and end-to-end tests run in the build sandbox.
          doCheck = true;
          meta = {
            description = "Mail user tool: declared people and groups to the account part of a Stalwart plan";
            license = lib.licenses.lgpl3Plus;
            mainProgram = "cmlu";
          };
        };
    in
    {
      packages = forAll (
        _: pkgs: {
          default = package pkgs;
          cmlu = package pkgs;
        }
      );

      checks = forAll (_: pkgs: { cmlu = package pkgs; });

      devShells = forAll (
        _: pkgs: {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo
              clippy
              rustc
              rustfmt
            ];
          };
        }
      );
    };
}
