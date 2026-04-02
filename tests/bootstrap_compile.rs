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

    // Replace FFI stubs with real implementations
    let rust_code = rust_code.replace(
        "    pub fn peek(&self) -> Token {\n        todo!()\n    }",
        "    pub fn peek(&self) -> Token {\n        self.stream[self.pos as usize].clone()\n    }",
    );
    let rust_code = rust_code.replace(
        "    pub fn at_end(&self) -> bool {\n        todo!()\n    }",
        "    pub fn at_end(&self) -> bool {\n        (self.pos as usize) >= self.stream.len()\n    }",
    );

    // Add a test that exercises skipNewlines
    let rust_code = rust_code.replace(
        "fn main() {",
        r#"fn test_skip_newlines() {
    let tokens = vec![
        Token::Newline, Token::Newline, Token::Newline,
        Token::LParen,
        Token::PascalIdent("Fire".to_string()),
        Token::RParen,
    ];
    let t = Tokens { stream: tokens, pos: 0 };
    let t2 = t.skip_newlines();
    assert_eq!(t2.pos, 3, "should skip 3 newlines");
    assert!(matches!(t2.peek(), Token::LParen), "should be at LParen");

    println!("  skipNewlines: OK");

    // Test peekIsLParen + advance
    assert!(t2.peek_is_l_paren(), "should see LParen");
    println!("  peekIsLParen: OK");
}

fn main() {"#,
    );
    let rust_code = rust_code.replace(
        "println!(\"aski bootstrap parser\");",
        "test_skip_newlines();\n    println!(\"aski bootstrap parser\");",
    );

    // Verify key features
    assert!(rust_code.contains("fn skip_newlines(self)"), "skipNewlines should take owned self: {rust_code}");
    assert!(rust_code.contains("fn at_end(&self)"), "atEnd should borrow self");
    assert!(rust_code.contains("fn peek(&self)"), "peek should borrow self");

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
            "rustc failed:\n{stderr}\n\nGenerated code:\n{rust_code}"
        );
        eprintln!("Bootstrap parser compiled successfully!");

        // Run it
        if let Ok(run_output) = Command::new(&bin_path).output() {
            let stdout = String::from_utf8_lossy(&run_output.stdout);
            eprintln!("Output: {stdout}");
            assert!(stdout.contains("skipNewlines: OK"), "skipNewlines test should pass");
            assert!(stdout.contains("peekIsLParen: OK"), "peekIsLParen test should pass");
            assert!(stdout.contains("aski bootstrap parser"), "should print bootstrap message");
        }
    }

    let _ = std::fs::remove_file(&rs_path);
    let _ = std::fs::remove_file(&bin_path);
}
