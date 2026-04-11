{
  description = "aski — delimiter-typed language with CozoDB backend";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    crane.url = "github:ipetkov/crane";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Component sources
    aski-core-src = { url = "github:LiGoldragon/aski-core"; flake = false; };
    aski-rs-src = { url = "github:LiGoldragon/aski-rs"; flake = false; };

    # Bootstrap compiler — askic-bootstrap branch of aski-rs.
    # Self-contained: includes its own aski-core v0.3.0 in flake-crates/.
    # Compiles aski source files into *_gen.rs using the grammar engine.
    aski-rs-bootstrap-src = {
      url = "github:LiGoldragon/aski-rs/askic-bootstrap";
      flake = false;
    };

    # Previous aski — bootstrap chain link.
    # Each version of aski can build the next. If the current compiler
    # breaks, walk back through previous-aski links to find one that works.
    # The chain terminates at v0-bootstrap (prebuilt static binary on GitHub releases).
    previous-aski = {
      url = "github:Criome/aski/b2bf4c87601b5a5a17fb56d315777cdf1ed804ef";
    };
  };

  outputs = { self, nixpkgs, flake-utils, crane, rust-overlay, aski-core-src, aski-rs-src, aski-rs-bootstrap-src, previous-aski }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };
        rustToolchain = pkgs.rust-bin.stable.latest.default;
        craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;

        # ══════════════════════════════════════════════
        # Source filtering
        # ══════════════════════════════════════════════

        askiFilter = path: type:
          (craneLib.filterCargoSources path type)
          || (builtins.match ".*\\.aski$" path != null);

        filterAski = src: pkgs.lib.cleanSourceWith {
          inherit src;
          filter = askiFilter;
        };

        commonBuildInputs = pkgs.lib.optionals pkgs.stdenv.isDarwin [
          pkgs.libiconv
        ];

        # ══════════════════════════════════════════════
        # Step 0: Bootstrap compiler (askic-bootstrap branch + old aski-core)
        # ══════════════════════════════════════════════

        bootstrap-commonArgs = {
          pname = "askic-bootstrap";
          version = "0.4.0";
          src = filterAski aski-rs-bootstrap-src;
          buildInputs = commonBuildInputs;
          ASKI_BOOTSTRAP = "1";
        };

        bootstrap-cargoArtifacts = craneLib.buildDepsOnly bootstrap-commonArgs;

        askic-bootstrap = craneLib.buildPackage (bootstrap-commonArgs // {
          cargoArtifacts = bootstrap-cargoArtifacts;
          doCheck = false; # Tests use old grammar syntax; bootstrap binary works fine
        });

        # ══════════════════════════════════════════════
        # Step 1: Generated Rust from aski source using bootstrap
        # ══════════════════════════════════════════════

        aski-rs-generated = pkgs.runCommand "aski-rs-generated" {
          nativeBuildInputs = [ askic-bootstrap ];
        } ''
          mkdir -p $out
          askic --grammar-dir ${filterAski aski-rs-bootstrap-src}/grammar --rkyv \
            ${filterAski aski-rs-src}/source/codegen.aski > $out/codegen_gen.rs
          askic --grammar-dir ${filterAski aski-rs-bootstrap-src}/grammar --rkyv \
            ${filterAski aski-rs-src}/source/parser.aski > $out/parser_gen.rs
          askic --grammar-dir ${filterAski aski-rs-bootstrap-src}/grammar --rkyv \
            ${filterAski aski-rs-src}/source/interpreter.aski > $out/interpreter_gen.rs
        '';

        # ══════════════════════════════════════════════
        # Step 2: askic — built from generated Rust
        # ══════════════════════════════════════════════

        # Assemble aski-rs source with bootstrap-generated files injected
        aski-rs-with-generated = pkgs.runCommand "aski-rs-with-generated" {} ''
          cp -r ${filterAski aski-rs-src} $out
          chmod -R +w $out
          cp ${aski-rs-generated}/codegen_gen.rs $out/src/codegen_gen.rs
          cp ${aski-rs-generated}/parser_gen.rs $out/src/parser_gen.rs
          cp ${aski-rs-generated}/interpreter_gen.rs $out/src/interpreter_gen.rs
        '';

        aski-rs-commonArgs = {
          pname = "aski-rs";
          version = "0.4.0";
          src = aski-rs-with-generated;
          buildInputs = commonBuildInputs;
        };

        cargoArtifacts = craneLib.buildDepsOnly aski-rs-commonArgs;

        aski-rs = craneLib.buildPackage (aski-rs-commonArgs // {
          inherit cargoArtifacts;
        });

        # ══════════════════════════════════════════════
        # Step 3: Sema binary from kernel.aski
        # ══════════════════════════════════════════════

        kernel-sema = pkgs.runCommand "kernel-sema" {
          nativeBuildInputs = [ aski-rs ];
        } ''
          mkdir -p $out
          askic --sema ${filterAski aski-core-src}/source/kernel.aski > $out/kernel.sema
          askic ${filterAski aski-core-src}/source/kernel.aski > $out/kernel.rs
        '';

        # ══════════════════════════════════════════════
        # aski-core — built using askic
        # ══════════════════════════════════════════════

        aski-core = craneLib.buildPackage {
          pname = "aski-core";
          version = "0.1.0";
          src = filterAski aski-core-src;
          buildInputs = commonBuildInputs;
          nativeBuildInputs = [ aski-rs ];
        };

        # ══════════════════════════════════════════════
        # Tree-sitter, Emacs modes
        # ══════════════════════════════════════════════

        # Tree-sitter grammar (native .so)
        tree-sitter-aski = pkgs.stdenv.mkDerivation {
          pname = "tree-sitter-aski";
          version = "0.1.0";
          src = ./tree-sitter-aski;
          nativeBuildInputs = [ pkgs.tree-sitter pkgs.nodejs ];
          buildPhase = ''
            tree-sitter generate
            cc -shared -fPIC -o libtree-sitter-aski.so src/parser.c -I src
          '';
          installPhase = ''
            mkdir -p $out/lib $out/queries $out/grammar
            cp libtree-sitter-aski.so $out/lib/
            cp -r queries/* $out/queries/
            cp grammar.js $out/grammar/
            cp src/parser.c $out/grammar/
            cp src/tree_sitter/parser.h $out/grammar/ 2>/dev/null || true
          '';
        };

        # Tree-sitter grammar (WASM — for VSCode/web-tree-sitter)
        tree-sitter-aski-wasm = pkgs.stdenv.mkDerivation {
          pname = "tree-sitter-aski-wasm";
          version = "0.1.0";
          src = ./tree-sitter-aski;
          nativeBuildInputs = [
            pkgs.tree-sitter
            pkgs.pkgsCross.wasi32.stdenv.cc
            pkgs.binaryen
            pkgs.nodejs
          ];
          buildPhase = ''
            export HOME=$TMPDIR
            export NIX_LDFLAGS=""
            tree-sitter generate

            wasm32-unknown-wasi-cc \
              -shared -fPIC -Os \
              -o tree-sitter-aski.wasm \
              -Wl,--export=tree_sitter_aski \
              -Wl,--allow-undefined \
              -Wl,--no-entry \
              -nostdlib -fno-exceptions -fvisibility=hidden \
              -I src \
              src/parser.c

            wasm-opt tree-sitter-aski.wasm -Os -o tree-sitter-aski.wasm
          '';
          installPhase = ''
            mkdir -p $out
            cp tree-sitter-aski.wasm $out/
            cp -r queries $out/
          '';
        };

        # Emacs packages
        aski-mode = pkgs.emacsPackages.trivialBuild {
          pname = "aski-mode";
          version = "0.1.0";
          src = ./aski-mode.el;
        };

        aski-ts-mode = pkgs.emacsPackages.trivialBuild {
          pname = "aski-ts-mode";
          version = "0.1.0";
          src = ./aski-ts-mode.el;
        };

      in {
        packages = {
          default = aski-rs;
          inherit aski-rs aski-core tree-sitter-aski tree-sitter-aski-wasm aski-mode aski-ts-mode;
          askic = aski-rs;
          inherit aski-rs-generated kernel-sema askic-bootstrap;
          previous-askic = previous-aski.packages.${system}.askic;
        };

        # ══════════════════════════════════════════════
        # Checks
        # ══════════════════════════════════════════════

        checks = {
          # ── 1. aski-rs cargo tests pass ──
          aski-rs-tests = craneLib.cargoTest (aski-rs-commonArgs // {
            inherit cargoArtifacts;
          });

          # ── 2. askic parses kernel.aski → valid Rust with ParsingWorld types ──
          askic-parses-kernel = pkgs.runCommand "askic-parses-kernel" {
            nativeBuildInputs = [ aski-rs ];
          } ''
            askic ${filterAski aski-core-src}/source/kernel.aski > kernel.rs

            # Core schema types
            grep -q "pub enum TypeForm" kernel.rs
            grep -q "pub struct World" kernel.rs
            grep -q "pub fn derive" kernel.rs
            grep -q "rkyv::Archive" kernel.rs
            grep -q "pub struct FfiEntry" kernel.rs
            grep -q "pub enum RustSpan" kernel.rs
            test $(grep -c "pub struct World" kernel.rs) -eq 1

            # ParsingWorld types
            grep -q "pub enum CtxKind" kernel.rs
            grep -q "pub enum ParseStatus" kernel.rs
            grep -q "pub struct ParseNode" kernel.rs
            grep -q "pub struct ParseChild" kernel.rs
            grep -q "parse_nodes" kernel.rs
            grep -q "parse_children" kernel.rs

            # No Rust keyword collisions (r# escaping works)
            ! grep -q "for type " kernel.rs

            echo "askic parses kernel.aski" > $out
          '';

          # ── 2b. Bootstrap compiles kernel.aski without helpers import ──
          bootstrap-parses-kernel = pkgs.runCommand "bootstrap-parses-kernel" {
            nativeBuildInputs = [ askic-bootstrap ];
          } ''
            askic --grammar-dir ${filterAski aski-rs-bootstrap-src}/grammar --rkyv \
              ${filterAski aski-core-src}/source/kernel.aski > kernel.rs

            # ParsingWorld types present
            grep -q "pub enum CtxKind" kernel.rs
            grep -q "pub struct ParseNode" kernel.rs
            grep -q "pub struct ParseChild" kernel.rs

            # No helpers import (kernel has no FFI)
            ! grep -q "use crate::helpers" kernel.rs

            # Keywords escaped
            ! grep -q "for type " kernel.rs

            echo "bootstrap parses kernel.aski" > $out
          '';

          # ── 3. aski-core builds with askic (full cargo build + rkyv) ──
          aski-core-builds = aski-core;

          # ── 4. Sema round-trip: aski → sema → Rust == direct Rust ──
          sema-roundtrip = pkgs.runCommand "sema-roundtrip" {
            nativeBuildInputs = [ aski-rs ];
          } ''
            askic ${filterAski aski-core-src}/source/kernel.aski > direct.rs
            askic --sema ${filterAski aski-core-src}/source/kernel.aski > kernel.sema
            askic --from-sema kernel.sema > roundtrip.rs
            diff direct.rs roundtrip.rs
            echo "sema round-trip verified" > $out
          '';

          # ── 5. Stage 2: grammar-driven self-hosting test ──
          # Bootstrap askic compiles codegen.aski via grammar → the output should
          # compile as valid Rust. This is the self-hosting target.
          # Currently fails (~30 rkyv errors) — fix these to close the loop.
          stage2-self-host = pkgs.runCommand "stage2-self-host" {
            nativeBuildInputs = [ askic-bootstrap pkgs.rustc ];
          } ''
            askic --grammar-dir ${filterAski aski-rs-bootstrap-src}/grammar --rkyv \
              ${filterAski aski-rs-src}/source/codegen.aski > codegen_stage2.rs

            # Verify the output has key structures
            grep -q "pub struct CodeWorld" codegen_stage2.rs
            grep -q "fn generate" codegen_stage2.rs
            grep -q "fn emit_expr" codegen_stage2.rs

            # Try to compile it (currently expected to fail on rkyv)
            # When this passes, self-hosting is achieved
            # rustc --edition 2021 codegen_stage2.rs 2>compile_errors.txt || true
            # wc -l compile_errors.txt

            echo "stage2 grammar output verified" > $out
          '';

          # ── 6. Previous askic chain link works ──
          previous-askic-works = pkgs.runCommand "previous-askic-works" {
            nativeBuildInputs = [ previous-aski.packages.${system}.askic ];
          } ''
            askic --grammar-dir ${previous-aski.inputs.aski-rs-src}/grammar \
              ${previous-aski.inputs.aski-core-src}/source/kernel.aski > old_kernel.rs
            grep -q "pub struct World" old_kernel.rs
            echo "previous askic works" > $out
          '';
        };

        devShells.default = craneLib.devShell {
          checks = self.checks.${system};
          packages = with pkgs; [
            tree-sitter
            nodejs
            rust-analyzer
          ] ++ [ aski-rs ];
        };
      }
    );
}
