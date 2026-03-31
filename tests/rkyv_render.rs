use std::io::Write;
use std::process::Command;

use aski::codegen::{CodegenConfig, generate_rust_from_db_with_config};
use aski::db::{create_db, insert_ast};
use aski::parser::parse_source;
use aski::render::render_from_bytes;

/// End-to-end: parse .aski → generate Rust with rkyv → compile → serialize →
/// capture bytes → render from bytes via CozoDB.
/// No simulated bytes — actual rkyv serialization from generated types.
#[test]
fn rkyv_serialize_then_render_via_db() {
    // 1. Parse render_test.aski
    let manifest = env!("CARGO_MANIFEST_DIR");
    let path = format!("{manifest}/encoder/design/v0.8/examples/render_test.aski");
    let source = std::fs::read_to_string(&path).expect("failed to read render_test.aski");

    // 2. Parse and insert into CozoDB
    let items = parse_source(&source).expect("failed to parse");
    let db = create_db().expect("failed to create db");
    insert_ast(&db, &items).expect("failed to insert AST");

    // 3. Generate Rust with rkyv=true
    let config = CodegenConfig { rkyv: true };
    let mut rust_code = generate_rust_from_db_with_config(&db, &config).expect("failed to generate");

    // 4. Append a main() that serializes values with rkyv and prints bytes to stdout
    // Remove the generated main if any (render_test.aski has no Main block, so none expected)
    rust_code.push_str(r#"
fn main() {
    // Serialize a single domain variant
    let element = Element::Fire;
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&element).unwrap();
    print!("ELEMENT:");
    for b in bytes.as_ref() { print!("{:02x}", b); }
    println!();

    // Serialize a Placement struct
    let placement = Placement {
        body: Planet::Jupiter,
        position: Sign::Sagittarius,
        house_num: House::Ninth,
    };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&placement).unwrap();
    print!("PLACEMENT:");
    for b in bytes.as_ref() { print!("{:02x}", b); }
    println!();

    // Serialize a nested ChartSummary
    let chart = ChartSummary {
        sun_placement: Placement {
            body: Planet::Sun,
            position: Sign::Aries,
            house_num: House::First,
        },
        moon_placement: Placement {
            body: Planet::Moon,
            position: Sign::Cancer,
            house_num: House::Fourth,
        },
        dominant_element: Element::Fire,
    };
    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&chart).unwrap();
    print!("CHART:");
    for b in bytes.as_ref() { print!("{:02x}", b); }
    println!();
}
"#);

    eprintln!("=== Generated Rust ===\n{rust_code}\n=== End ===");

    // 5. Write to temp file
    let dir = std::env::temp_dir();
    let rs_path = dir.join("aski_rkyv_render_test.rs");
    let bin_path = dir.join("aski_rkyv_render_test_bin");
    {
        let mut f = std::fs::File::create(&rs_path).expect("failed to create temp file");
        f.write_all(rust_code.as_bytes()).expect("failed to write");
    }

    // 6. Compile with rustc + rkyv — need to find the rkyv crate
    // Use cargo to compile a small program instead of raw rustc
    // Write a mini Cargo project
    let proj_dir = dir.join("aski_rkyv_test_proj");
    let src_dir = proj_dir.join("src");
    std::fs::create_dir_all(&src_dir).expect("failed to create proj dir");
    std::fs::copy(&rs_path, src_dir.join("main.rs")).expect("failed to copy rs");

    let cargo_toml = r#"
[package]
name = "aski-rkyv-test"
version = "0.1.0"
edition = "2021"

[dependencies]
rkyv = { version = "0.8", features = ["bytecheck"] }
"#;
    std::fs::write(proj_dir.join("Cargo.toml"), cargo_toml).expect("failed to write Cargo.toml");

    // 7. Build
    let build_output = Command::new("cargo")
        .arg("build")
        .arg("--release")
        .current_dir(&proj_dir)
        .output();

    let build_output = match build_output {
        Ok(o) => o,
        Err(_) => {
            eprintln!("cargo not available — skipping rkyv render test");
            let _ = std::fs::remove_dir_all(&proj_dir);
            let _ = std::fs::remove_file(&rs_path);
            return;
        }
    };

    if !build_output.status.success() {
        let stderr = String::from_utf8_lossy(&build_output.stderr);
        panic!("cargo build failed:\n{stderr}\n\nGenerated code:\n{rust_code}");
    }

    // 8. Run and capture rkyv bytes
    let run_output = Command::new(proj_dir.join("target/release/aski-rkyv-test"))
        .output()
        .expect("failed to run compiled binary");

    assert!(run_output.status.success(), "binary failed to run");
    let stdout = String::from_utf8_lossy(&run_output.stdout);
    eprintln!("=== rkyv output ===\n{stdout}=== end ===");

    // 9. Parse the hex bytes
    let mut rkyv_bytes: std::collections::HashMap<String, Vec<u8>> = std::collections::HashMap::new();
    for line in stdout.lines() {
        if let Some((label, hex)) = line.split_once(':') {
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .filter_map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
                .collect();
            rkyv_bytes.insert(label.to_string(), bytes);
        }
    }

    // 10. Render from actual rkyv bytes via CozoDB
    let element_bytes = rkyv_bytes.get("ELEMENT").expect("no ELEMENT bytes");
    eprintln!("Element bytes: {:?}", element_bytes);
    let rendered = render_from_bytes(&db, "Element", element_bytes).expect("failed to render Element");
    assert_eq!(rendered, "Fire", "Element::Fire should render as 'Fire'");

    let placement_bytes = rkyv_bytes.get("PLACEMENT").expect("no PLACEMENT bytes");
    eprintln!("Placement bytes: {:?}", placement_bytes);
    let rendered = render_from_bytes(&db, "Placement", placement_bytes).expect("failed to render Placement");
    assert_eq!(
        rendered,
        "Body: Jupiter, Position: Sagittarius, HouseNum: Ninth",
        "Placement should render from actual rkyv bytes"
    );

    let chart_bytes = rkyv_bytes.get("CHART").expect("no CHART bytes");
    eprintln!("Chart bytes: {:?}", chart_bytes);
    let rendered = render_from_bytes(&db, "ChartSummary", chart_bytes).expect("failed to render ChartSummary");
    assert_eq!(
        rendered,
        "SunPlacement: (Body: Sun, Position: Aries, HouseNum: First), MoonPlacement: (Body: Moon, Position: Cancer, HouseNum: Fourth), DominantElement: Fire",
        "Nested ChartSummary should render from actual rkyv bytes"
    );

    // Cleanup
    let _ = std::fs::remove_dir_all(&proj_dir);
    let _ = std::fs::remove_file(&rs_path);
    let _ = std::fs::remove_file(&bin_path);
}
