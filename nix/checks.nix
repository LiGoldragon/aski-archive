# Verification checks for the aski ecosystem.
#
# Each check is a derivation that succeeds only if the invariant holds.
# Run all: nix flake check
# Run one: nix build .#checks.x86_64-linux.<name>

{ pkgs, craneLib, filterAski
, aski-rs, aski-rs-commonArgs, cargoArtifacts
, aski-core, askic-bootstrap
, aski-core-src, aski-rs-src, aski-rs-bootstrap-src
, previous-aski, system
}:

{
  # aski-rs cargo tests pass
  aski-rs-tests = craneLib.cargoTest (aski-rs-commonArgs // {
    inherit cargoArtifacts;
  });

  # askic parses kernel.aski → valid Rust with ParsingWorld types
  askic-parses-kernel = pkgs.runCommand "askic-parses-kernel" {
    nativeBuildInputs = [ aski-rs ];
  } ''
    askic ${filterAski aski-core-src}/source/kernel.aski > kernel.rs

    grep -q "pub enum TypeForm" kernel.rs
    grep -q "pub struct World" kernel.rs
    grep -q "pub fn derive" kernel.rs
    grep -q "rkyv::Archive" kernel.rs
    grep -q "pub struct FfiEntry" kernel.rs
    grep -q "pub enum RustSpan" kernel.rs
    test $(grep -c "pub struct World" kernel.rs) -eq 1

    grep -q "pub enum CtxKind" kernel.rs
    grep -q "pub enum ParseStatus" kernel.rs
    grep -q "pub struct ParseNode" kernel.rs
    grep -q "pub struct ParseChild" kernel.rs
    grep -q "parse_nodes" kernel.rs
    grep -q "parse_children" kernel.rs

    ! grep -q "for type " kernel.rs

    echo "askic parses kernel.aski" > $out
  '';

  # Bootstrap compiles kernel.aski without helpers import
  bootstrap-parses-kernel = pkgs.runCommand "bootstrap-parses-kernel" {
    nativeBuildInputs = [ askic-bootstrap ];
  } ''
    askic --grammar-dir ${filterAski aski-rs-bootstrap-src}/grammar --rkyv \
      ${filterAski aski-core-src}/source/kernel.aski > kernel.rs

    grep -q "pub enum CtxKind" kernel.rs
    grep -q "pub struct ParseNode" kernel.rs
    grep -q "pub struct ParseChild" kernel.rs
    ! grep -q "use crate::helpers" kernel.rs
    ! grep -q "for type " kernel.rs

    echo "bootstrap parses kernel.aski" > $out
  '';

  # aski-core builds with askic (full cargo build + rkyv)
  aski-core-builds = aski-core;

  # Sema round-trip: aski → sema → Rust == direct Rust
  sema-roundtrip = pkgs.runCommand "sema-roundtrip" {
    nativeBuildInputs = [ aski-rs ];
  } ''
    askic ${filterAski aski-core-src}/source/kernel.aski > direct.rs
    askic --sema ${filterAski aski-core-src}/source/kernel.aski > kernel.sema
    askic --from-sema kernel.sema > roundtrip.rs
    diff direct.rs roundtrip.rs
    echo "sema round-trip verified" > $out
  '';

  # Bootstrap compiles codegen.aski → valid Rust structure
  bootstrap-compiles-codegen = pkgs.runCommand "bootstrap-compiles-codegen" {
    nativeBuildInputs = [ askic-bootstrap ];
  } ''
    askic --grammar-dir ${filterAski aski-rs-bootstrap-src}/grammar --rkyv \
      ${filterAski aski-rs-src}/source/codegen.aski > codegen.rs

    grep -q "pub struct CodeWorld" codegen.rs
    grep -q "fn generate" codegen.rs
    grep -q "fn emit_expr" codegen.rs

    echo "bootstrap compiles codegen.aski" > $out
  '';

  # Previous askic chain link works
  previous-askic-works = pkgs.runCommand "previous-askic-works" {
    nativeBuildInputs = [ previous-aski.packages.${system}.askic ];
  } ''
    askic --grammar-dir ${previous-aski.inputs.aski-rs-src}/grammar \
      ${previous-aski.inputs.aski-core-src}/source/kernel.aski > old_kernel.rs
    grep -q "pub struct World" old_kernel.rs
    echo "previous askic works" > $out
  '';
}
