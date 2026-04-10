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

    # Previous aski — bootstrap chain link.
    # Each version of aski can build the next. If the current compiler
    # breaks, walk back through previous-aski links to find one that works.
    # The chain terminates at v0-bootstrap (prebuilt static binary on GitHub releases).
    previous-aski = {
      url = "github:Criome/aski/7e336d0d5b1e4178962ff5feb3ac4b06ec08bb15";
    };
  };

  outputs = { self, nixpkgs, flake-utils, crane, rust-overlay, aski-core-src, aski-rs-src, previous-aski }:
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
        # askic — the aski compiler
        #
        # Codegen written in aski (source/codegen.aski),
        # compiled by v0.1-bootstrap. Lexer is Rust (logos).
        # No aski-core dependency — self-contained.
        # ══════════════════════════════════════════════

        aski-rs-commonArgs = {
          pname = "aski-rs";
          version = "0.2.0";
          src = filterAski aski-rs-src;
          buildInputs = commonBuildInputs;
        };

        cargoArtifacts = craneLib.buildDepsOnly aski-rs-commonArgs;

        aski-rs = craneLib.buildPackage (aski-rs-commonArgs // {
          inherit cargoArtifacts;
        });

        askic-stage1 = aski-rs;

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
          askic = aski-rs;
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

          # ── 2. askic parses kernel.aski → valid Rust structure ──
          askic-parses-kernel = pkgs.runCommand "askic-parses-kernel" {
            nativeBuildInputs = [ aski-rs ];
          } ''
            askic ${filterAski aski-core-src}/source/kernel.aski > kernel.rs

            # Verify all expected types exist
            grep -q "pub enum TypeForm" kernel.rs
            grep -q "pub enum PatElemKind" kernel.rs
            grep -q "pub enum ResultElemKind" kernel.rs
            grep -q "pub enum FieldValueKind" kernel.rs
            grep -q "pub struct Type" kernel.rs
            grep -q "pub struct Variant" kernel.rs
            grep -q "pub struct Field" kernel.rs
            grep -q "pub struct Rule" kernel.rs
            grep -q "pub struct Instance" kernel.rs
            grep -q "pub struct FieldValue" kernel.rs
            grep -q "pub struct World" kernel.rs

            # Verify World has expected fields
            grep -q "pub types:" kernel.rs
            grep -q "pub variants:" kernel.rs
            grep -q "pub fields:" kernel.rs
            grep -q "pub instances:" kernel.rs

            # Verify derive exists
            grep -q "pub fn derive" kernel.rs
            grep -q "fn derive_variant_of" kernel.rs
            grep -q "fn derive_type_kind" kernel.rs
            grep -q "fn derive_contained_type" kernel.rs
            grep -q "fn derive_recursive_type" kernel.rs

            # Verify accessor methods exist
            grep -q "fn type_by_name" kernel.rs
            grep -q "fn variant_by_type_id" kernel.rs
            grep -q "fn field_by_type_id" kernel.rs

            # Verify no duplicate World struct
            test $(grep -c "pub struct World" kernel.rs) -eq 1

            echo "askic parses kernel.aski — all structure checks pass" > $out
          '';

          # ── 3. Generated kernel.rs compiles with rustc ──
          kernel-rs-compiles = pkgs.runCommand "kernel-rs-compiles" {
            nativeBuildInputs = [ aski-rs rustToolchain ];
          } ''
            askic ${filterAski aski-core-src}/source/kernel.aski > kernel.rs

            cat > main.rs << 'EOF'
            #![allow(non_snake_case, dead_code, unused, non_camel_case_types)]
            include!("kernel.rs");
            fn main() {
                let w = World::new();
                println!("World created with {} types", w.types.len());
            }
            EOF

            rustc main.rs -o test_compile 2>&1
            ./test_compile
            echo "kernel.rs compiles and runs" > $out
          '';

          # ── 4. Derive roundtrip — populate World, run derive(), verify results ──
          derive-roundtrip = pkgs.runCommand "derive-roundtrip" {
            nativeBuildInputs = [ aski-rs rustToolchain ];
          } ''
            askic ${filterAski aski-core-src}/source/kernel.aski > kernel.rs

            cat > main.rs << 'EOF'
            #![allow(non_snake_case, dead_code, unused, non_camel_case_types)]
            include!("kernel.rs");

            fn main() {
                let mut world = World::new();

                // Add a domain: Element (Fire Water)
                world.types.push(Type {
                    id: 1, name: "Element".to_string(),
                    form: TypeForm::Domain, parent: 0,
                });
                world.variants.push(Variant {
                    type_id: 1, ordinal: 0, name: "Fire".to_string(),
                    contains_type: String::new(),
                });
                world.variants.push(Variant {
                    type_id: 1, ordinal: 1, name: "Water".to_string(),
                    contains_type: String::new(),
                });

                // Add a struct: Point { X F64 Y F64 }
                world.types.push(Type {
                    id: 2, name: "Point".to_string(),
                    form: TypeForm::Struct, parent: 0,
                });
                world.fields.push(Field {
                    type_id: 2, ordinal: 0, name: "X".to_string(),
                    field_type: "F64".to_string(),
                });
                world.fields.push(Field {
                    type_id: 2, ordinal: 1, name: "Y".to_string(),
                    field_type: "F64".to_string(),
                });

                world.derive();

                // Verify VariantOf
                assert!(world.variant_ofs.iter().any(|v|
                    v.variant_name == "Fire" && v.type_name == "Element"),
                    "Fire should belong to Element");
                assert_eq!(world.variant_ofs.len(), 2);

                // Verify TypeKind
                assert!(world.type_kinds.iter().any(|t|
                    t.type_name == "Element" && t.category == TypeForm::Domain));
                assert!(world.type_kinds.iter().any(|t|
                    t.type_name == "Point" && t.category == TypeForm::Struct));

                // Verify ContainedType
                assert!(world.contained_types.iter().any(|c|
                    c.parent_type == "Point" && c.child_type == "F64"));

                println!("derive roundtrip: all assertions passed");
            }
            EOF

            rustc main.rs -o test_derive 2>&1
            ./test_derive
            echo "derive roundtrip verified" > $out
          '';

          # ── 5. Previous askic still builds and works ──
          previous-askic-works = pkgs.runCommand "previous-askic-works" {
            nativeBuildInputs = [ previous-aski.packages.${system}.askic ];
          } ''
            # The previous askic needs grammar dir — test with old kernel
            askic --grammar-dir ${previous-aski.inputs.aski-rs-src}/grammar \
              ${previous-aski.inputs.aski-core-src}/source/kernel.aski > old_kernel.rs
            grep -q "pub struct World" old_kernel.rs
            echo "previous askic works" > $out
          '';

          # ── 6. aski-core builds with current askic ──
          aski-core-builds = aski-core;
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
