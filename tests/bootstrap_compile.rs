use std::io::Write;
use std::process::Command;

use aski::codegen::CodegenConfig;
use aski::compiler::compile_directory;

#[test]
fn bootstrap_parser_compiles() {
    let config = CodegenConfig { rkyv: false };
    let rust_code = compile_directory(
        &[
            "bootstrap/token.aski",
            "bootstrap/tokens.aski",
            "bootstrap/ast.aski",
            "bootstrap/main.aski",
        ],
        &config,
    )
    .expect("failed to compile bootstrap parser");

    eprintln!("=== Generated Rust ({} lines) ===", rust_code.lines().count());

    // Replace todo!() stubs with real FFI implementations
    let rust_code = rust_code.replace(
        "    pub fn peek(&self) -> Token {\n        todo!()\n    }",
        "    pub fn peek(&self) -> Token {\n        self.stream[self.pos as usize].clone()\n    }",
    );
    let rust_code = rust_code.replace(
        "    pub fn at_end(&self) -> bool {\n        todo!()\n    }",
        "    pub fn at_end(&self) -> bool {\n        self.pos as usize >= self.stream.len()\n    }",
    );
    let rust_code = rust_code.replace(
        "    pub fn do_skip_newlines(&self) -> Tokens {\n        todo!()\n    }",
        "    pub fn do_skip_newlines(&self) -> Tokens {\n        let mut t = self.clone();\n        while (t.pos as usize) < t.stream.len() && matches!(t.stream[t.pos as usize], Token::Newline) {\n            t.pos += 1;\n        }\n        t\n    }",
    );

    // Verify key types exist
    assert!(rust_code.contains("pub enum Token"), "should have Token enum: {rust_code}");
    assert!(rust_code.contains("pub struct Tokens"), "should have Tokens struct: {rust_code}");
    assert!(rust_code.contains("fn main()"), "should have main: {rust_code}");
    assert!(rust_code.contains("fn advance"), "should have advance method: {rust_code}");
    assert!(rust_code.contains("fn peek"), "should have peek method: {rust_code}");

    // Write and compile with rustc
    let dir = std::env::temp_dir();
    let rs_path = dir.join("aski_bootstrap_test.rs");
    let bin_path = dir.join("aski_bootstrap_test_bin");
    {
        let mut f = std::fs::File::create(&rs_path).expect("failed to create temp file");
        f.write_all(rust_code.as_bytes()).expect("failed to write");
    }

    if let Ok(output) = Command::new("rustc")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
    {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "rustc failed to compile bootstrap parser:\n{stderr}\n\nGenerated code:\n{rust_code}"
        );
        eprintln!("Bootstrap parser compiled successfully!");

        // Run it
        if let Ok(run_output) = Command::new(&bin_path).output() {
            let stdout = String::from_utf8_lossy(&run_output.stdout);
            eprintln!("Output: {stdout}");
            assert!(stdout.contains("aski bootstrap parser"), "should print bootstrap message");
        }
    }

    let _ = std::fs::remove_file(&rs_path);
    let _ = std::fs::remove_file(&bin_path);
}
