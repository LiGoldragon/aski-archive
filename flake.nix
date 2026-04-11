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

    aski-core-src = { url = "github:LiGoldragon/aski-core"; flake = false; };
    aski-rs-src = { url = "github:LiGoldragon/aski-rs"; flake = false; };

    # Bootstrap compiler — askic-bootstrap branch of aski-rs.
    aski-rs-bootstrap-src = {
      url = "github:LiGoldragon/aski-rs/askic-bootstrap";
      flake = false;
    };

    # Previous aski — bootstrap chain link.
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

        # ── Bootstrap compiler ──────────────────────────

        bootstrap-commonArgs = {
          pname = "askic-bootstrap";
          version = "0.4.0";
          src = filterAski aski-rs-bootstrap-src;
          buildInputs = commonBuildInputs;
          ASKI_BOOTSTRAP = "1";
        };

        askic-bootstrap = craneLib.buildPackage (bootstrap-commonArgs // {
          cargoArtifacts = craneLib.buildDepsOnly bootstrap-commonArgs;
          doCheck = false;
        });

        # ── Generate Rust from aski source ──────────────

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

        # ── askic — built from generated Rust ───────────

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

        # ── Sema binary from kernel.aski ────────────────

        kernel-sema = pkgs.runCommand "kernel-sema" {
          nativeBuildInputs = [ aski-rs ];
        } ''
          mkdir -p $out
          askic --sema ${filterAski aski-core-src}/source/kernel.aski > $out/kernel.sema
          askic ${filterAski aski-core-src}/source/kernel.aski > $out/kernel.rs
        '';

        # ── aski-core — built using askic ───────────────

        aski-core = craneLib.buildPackage {
          pname = "aski-core";
          version = "0.1.0";
          src = filterAski aski-core-src;
          buildInputs = commonBuildInputs;
          nativeBuildInputs = [ aski-rs ];
        };

        # ── Editor support ──────────────────────────────

        editor = import ./nix/editor.nix { inherit pkgs; };

      in {
        packages = {
          default = aski-rs;
          inherit aski-rs aski-core;
          inherit (editor) tree-sitter-aski tree-sitter-aski-wasm aski-mode aski-ts-mode;
          askic = aski-rs;
          inherit aski-rs-generated kernel-sema askic-bootstrap;
          previous-askic = previous-aski.packages.${system}.askic;
        };

        checks = import ./nix/checks.nix {
          inherit pkgs craneLib filterAski;
          inherit aski-rs aski-rs-commonArgs cargoArtifacts;
          inherit aski-core askic-bootstrap;
          inherit aski-core-src aski-rs-src aski-rs-bootstrap-src;
          inherit previous-aski system;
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
