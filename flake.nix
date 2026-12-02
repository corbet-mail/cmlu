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
          ./tools
        ];
      };

      package =
        pkgs:
        pkgs.rustPlatform.buildRustPackage {
          # the shipped Python tools need their interpreter fixed by patchShebangs, which looks it up among the runtime inputs (an image has no /usr/bin/env)
          buildInputs = [ pkgs.python3 ];
          pname = "cmlu";
          version = (lib.importTOML ./Cargo.toml).package.version;
          inherit src;
          cargoLock.lockFile = ./Cargo.lock;
          # The unit and end-to-end tests run in the build sandbox.
          doCheck = true;
          # The appliers of Stalwart's directory objects (accounts, identities, Pocket ID directory, authentication): stdlib-only Python, one program each.
          postInstall = ''
            for t in tools/cmlu-*; do
              install -Dm755 "$t" "$out/bin/$(basename "$t")"
            done
            patchShebangs $out/bin
          '';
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

      checks = forAll (
        _: pkgs: {
          cmlu = package pkgs;
          # Offline tests of the appliers against stubs of Stalwart's answers.
          apply-tools =
            pkgs.runCommand "cmlu-test-apply-tools" { nativeBuildInputs = [ pkgs.python3 ]; }
              ''
                cp -r ${./tools} ./tools
                cp -r ${./tests} ./tests
                chmod -R u+w .
                export HOME=$PWD
                set -o pipefail
                for t in tests/members-apply.test.py tests/identities-apply.test.py tests/directory-apply.test.py; do
                  python3 -I "$t"
                done 2>&1 | tee ./log
                cp ./log $out
              '';
        }
      );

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
