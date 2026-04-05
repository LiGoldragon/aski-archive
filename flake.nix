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
          default = aski;
          inherit aski aski-rs aski-core tree-sitter-aski tree-sitter-aski-wasm aski-mode aski-ts-mode;
          askic = askic-stage1;
          aski-core-stage0 = aski-core-stage0;
        };

        # ══════════════════════════════════════════════
        # End-to-end bootstrap chain checks
        # ══════════════════════════════════════════════

        checks = {
          # Stage 0: bootstrap/kernel.rs produces a compiling aski-core
          bootstrap-stage0 = aski-core-stage0;

          # Stage 1: askic binary can parse kernel.aski
          bootstrap-askic-parses = pkgs.runCommand "bootstrap-askic-parses" {
            nativeBuildInputs = [ askic-stage1 ];
          } ''
            askic ${filterAski aski-core-src}/source/kernel.aski > /dev/null
            echo "askic parses kernel.aski" > $out
          '';

          # Stage 1: askic --kernel generates valid Rust
          bootstrap-kernel-generates = pkgs.runCommand "bootstrap-kernel-generates" {
            nativeBuildInputs = [ askic-stage1 rustToolchain ];
          } ''
            mkdir -p src
            askic --kernel ${filterAski aski-core-src}/source/kernel.aski > src/kernel.rs

            # Verify World struct exists
            grep -q "pub struct World" src/kernel.rs
            # Verify derive method exists
            grep -q "pub fn derive" src/kernel.rs
            # Verify no duplicate World
            test $(grep -c "pub struct World" src/kernel.rs) -eq 1
            # Verify field names from kernel.aski
            grep -q "pub nodes: Vec<Node>" src/kernel.rs
            grep -q "pub qualified_names: Vec<QualifiedName>" src/kernel.rs
            grep -q "pub can_sees: Vec<CanSee>" src/kernel.rs

            echo "kernel.rs generation verified" > $out
          '';

          # Stage 2: full aski-core compiles and passes tests
          bootstrap-aski-core = craneLib.cargoTest {
            pname = "aski-core-test";
            version = "0.1.0";
            src = filterAski aski-core-src;
            buildInputs = commonBuildInputs;
            nativeBuildInputs = [ askic-stage1 ];
          };

          # Stage 3: full aski-rs passes lib tests
          bootstrap-aski-rs = craneLib.cargoTest (aski-rs-commonArgs // {
            inherit cargoArtifacts;
            cargoTestExtraArgs = "--lib";
          });

          # End-to-end: kernel.aski → askic → kernel.rs → derive() works at runtime
          bootstrap-derive-roundtrip = pkgs.runCommand "bootstrap-derive-roundtrip" {
            nativeBuildInputs = [ askic-stage1 rustToolchain ];
          } ''
            mkdir -p src
            askic --kernel ${filterAski aski-core-src}/source/kernel.aski > src/kernel.rs

            # Write a test program that creates a World, populates it, and runs derive()
            cat > src/main.rs << 'TESTRS'
            #![allow(non_snake_case, dead_code, unused)]
            include!("kernel.rs");

            fn main() {
                let mut world = World::new();

                // Add two domains and a struct
                world.nodes.push(Node {
                    id: 1, kind: NodeKind::Domain, name: "Element".to_string(),
                    parent: 0, span_start: 0, span_end: 10, scope_id: 0,
                });
                world.nodes.push(Node {
                    id: 2, kind: NodeKind::Struct, name: "Color".to_string(),
                    parent: 0, span_start: 11, span_end: 20, scope_id: 0,
                });
                world.nodes.push(Node {
                    id: 3, kind: NodeKind::Method, name: "bright".to_string(),
                    parent: 2, span_start: 15, span_end: 18, scope_id: 0,
                });

                // Add variants
                world.variants.push(Variant {
                    domain_id: 1, ordinal: 0, name: "Fire".to_string(), wraps_type: String::new(),
                });

                // Add struct field
                world.fields.push(Field {
                    struct_id: 2, ordinal: 0, name: "R".to_string(), type_ref: "F64".to_string(),
                });

                // Run all derivation rules
                world.derive();

                // Verify QualifiedName
                assert!(world.qualified_names.iter().any(|q| q.node_id == 1 && q.full_path == "Element"),
                    "Element should have QualifiedName 'Element'");
                assert!(world.qualified_names.iter().any(|q| q.node_id == 3 && q.full_path == "Color::bright"),
                    "bright should have QualifiedName 'Color::bright'");

                // Verify CanSee
                assert!(world.can_sees.iter().any(|c| c.observer_id == 1 && c.visible_id == 2),
                    "Element should see Color (siblings)");
                assert!(world.can_sees.iter().any(|c| c.observer_id == 3 && c.visible_id == 1),
                    "bright should see Element (inherited from parent)");

                // Verify VariantOf
                assert!(world.variant_ofs.iter().any(|v| v.variant_name == "Fire" && v.domain_name == "Element"),
                    "Fire should belong to Element");

                // Verify TypeKind
                assert!(world.type_kinds.iter().any(|t| t.type_name == "Element" && t.category == TypeCategory::Domain),
                    "Element should be Domain category");
                assert!(world.type_kinds.iter().any(|t| t.type_name == "Color" && t.category == TypeCategory::Struct),
                    "Color should be Struct category");

                // Verify ContainedType
                assert!(world.contained_types.iter().any(|c| c.parent_type == "Color" && c.child_type == "F64"),
                    "Color should contain F64");

                println!("bootstrap-derive-roundtrip: all assertions passed");
            }
            TESTRS

            rustc src/main.rs -o test_derive
            ./test_derive
            echo "derive roundtrip verified" > $out
          '';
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
