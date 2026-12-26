# The dtkn command, built with the Rust version that flake.nix passes in.
{ lib, rustPlatform }:

let
  manifest = (lib.importTOML ../Cargo.toml).workspace.package;
in
rustPlatform.buildRustPackage {
  pname = "dtkn";
  inherit (manifest) version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  cargoBuildFlags = [
    "--package"
    "dtkn-cli"
  ];

  cargoTestFlags = [
    "--package"
    "dtkn-cli"
  ];

  meta = {
    description = "Check, resolve, and export W3C design tokens (DTCG 2025.10)";
    homepage = "https://github.com/TSxo/dtkn";
    license = with lib.licenses; [
      asl20
      mit
    ];
    mainProgram = "dtkn";
  };
}
