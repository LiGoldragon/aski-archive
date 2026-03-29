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
  };

  outputs = { self, nixpkgs, flake-utils, crane, rust-overlay }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };

        rustToolchain = pkgs.rust-bin.stable.latest.default;

        craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;

        # Rust crate — the aski parser/compiler
        # Include .aski example files alongside Rust source
        askiFilter = path: type:
          (craneLib.filterCargoSources path type)
          || (builtins.match ".*\\.aski$" path != null);

        commonArgs = {
          src = pkgs.lib.cleanSourceWith {
            src = ./.;
            filter = askiFilter;
          };
          strictDeps = true;
          buildInputs = pkgs.lib.optionals pkgs.stdenv.isDarwin [
            pkgs.libiconv
          ];
        };

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;

        aski = craneLib.buildPackage (commonArgs // {
          inherit cargoArtifacts;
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
          inherit aski tree-sitter-aski aski-mode aski-ts-mode;
        };

        checks = {
          inherit aski;
          aski-tests = craneLib.cargoTest (commonArgs // {
            inherit cargoArtifacts;
          });
        };

        devShells.default = craneLib.devShell {
          checks = self.checks.${system};
          packages = with pkgs; [
            tree-sitter
            nodejs
            rust-analyzer
          ];
        };
      }
    );
}
