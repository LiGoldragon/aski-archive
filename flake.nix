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
  };

  outputs = { self, nixpkgs, flake-utils, crane, rust-overlay, aski-core-src, aski-rs-src }:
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
        # Bootstrap stage 0: aski-core WITHOUT askic
        #
        # Uses bootstrap/kernel.rs (checked into aski-core).
        # No compiler dependency — breaks the cycle.
        # ══════════════════════════════════════════════

        aski-core-stage0 = craneLib.buildPackage {
          pname = "aski-core";
          version = "0.1.0-stage0";
          src = filterAski aski-core-src;
          buildInputs = commonBuildInputs;

          # Replace build.rs: copy bootstrap/kernel.rs instead of invoking askic
          postUnpack = ''
            cat > $sourceRoot/build.rs << 'BUILDRS'
            fn main() {
                let out = std::env::var("OUT_DIR").unwrap();
                let src = std::env::var("CARGO_MANIFEST_DIR").unwrap();
                let from = std::path::Path::new(&src).join("bootstrap/kernel.rs");
                let to = std::path::Path::new(&out).join("kernel.rs");
                std::fs::copy(&from, &to).expect("bootstrap/kernel.rs missing");
                println!("cargo::rerun-if-changed=bootstrap/kernel.rs");
            }
            BUILDRS
          '';
        };

        # ══════════════════════════════════════════════
        # Bootstrap stage 1: askic (the bootstrap compiler)
        #
        # Built against stage-0 aski-core. This binary
        # can compile kernel.aski → kernel.rs.
        # ══════════════════════════════════════════════

        aski-rs-patched-stage1 = pkgs.stdenv.mkDerivation {
          name = "aski-rs-src-stage1";
          src = filterAski aski-rs-src;
          phases = [ "unpackPhase" "patchPhase" "installPhase" ];
          patchPhase = ''
            # Point Cargo.toml at stage-0 aski-core
            substituteInPlace Cargo.toml \
              --replace 'path = "../aski-core"' 'path = "${aski-core-stage0.src}"'
          '';
          installPhase = "cp -r . $out";
        };

        askic-stage1 = craneLib.buildPackage {
          pname = "askic";
          version = "0.1.0-stage1";
          src = aski-rs-patched-stage1;
          buildInputs = commonBuildInputs ++ [ pkgs.sqlite ];
          nativeBuildInputs = [ pkgs.pkg-config ];
          cargoExtraArgs = "--bin askic";

          # Stage-0 aski-core must be findable by Cargo
          postUnpack = ''
            mkdir -p $(dirname $sourceRoot)/../aski-core
            cp -r ${aski-core-stage0.src}/* $(dirname $sourceRoot)/../aski-core/
          '';
        };

        # ══════════════════════════════════════════════
        # Bootstrap stage 2: aski-core (full)
        #
        # Uses stage-1 askic to generate kernel.rs from
        # kernel.aski. This is the real aski-core.
        # ══════════════════════════════════════════════

        aski-core = craneLib.buildPackage {
          pname = "aski-core";
          version = "0.1.0";
          src = filterAski aski-core-src;
          buildInputs = commonBuildInputs;
          nativeBuildInputs = [ askic-stage1 ];
          # askic is now on PATH — build.rs finds it
        };

        # ══════════════════════════════════════════════
        # Bootstrap stage 3: aski-rs (full)
        #
        # Built against the real aski-core. Includes
        # askic binary with full kernel codegen.
        # ══════════════════════════════════════════════

        aski-rs-patched = pkgs.stdenv.mkDerivation {
          name = "aski-rs-src-patched";
          src = filterAski aski-rs-src;
          phases = [ "unpackPhase" "patchPhase" "installPhase" ];
          patchPhase = ''
            substituteInPlace Cargo.toml \
              --replace 'path = "../aski-core"' 'path = "${aski-core.src}"'
          '';
          installPhase = "cp -r . $out";
        };

        aski-rs-commonArgs = {
          pname = "aski-rs";
          version = "0.1.0";
          src = aski-rs-patched;
          buildInputs = commonBuildInputs ++ [ pkgs.sqlite ];
          nativeBuildInputs = [ pkgs.pkg-config askic-stage1 ];
        };

        cargoArtifacts = craneLib.buildDepsOnly aski-rs-commonArgs;

        aski-rs = craneLib.buildPackage (aski-rs-commonArgs // {
          inherit cargoArtifacts;
        });

        # ══════════════════════════════════════════════
        # Top-level aski package (parser, tree-sitter, emacs)
        # ══════════════════════════════════════════════

        askiSrc = filterAski ./.;

        aski-commonArgs = {
          src = askiSrc;
          strictDeps = true;
          buildInputs = commonBuildInputs;
        };

        aski-cargoArtifacts = craneLib.buildDepsOnly aski-commonArgs;

        aski = craneLib.buildPackage (aski-commonArgs // {
          cargoArtifacts = aski-cargoArtifacts;
        });

        # Tree-sitter grammar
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
          default = aski;
          inherit aski aski-rs aski-core tree-sitter-aski aski-mode aski-ts-mode;
          askic = askic-stage1;
          aski-core-stage0 = aski-core-stage0;
        };

        checks = {
          inherit aski;
          aski-tests = craneLib.cargoTest (aski-commonArgs // {
            cargoArtifacts = aski-cargoArtifacts;
          });
        };

        devShells.default = craneLib.devShell {
          checks = self.checks.${system};
          packages = with pkgs; [
            tree-sitter
            nodejs
            rust-analyzer
          ] ++ [ askic-stage1 ];
        };
      }
    );
}
