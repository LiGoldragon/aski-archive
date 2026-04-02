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

    // No FFI stubs — peek and atEnd are pure aski now

    // Add a test that exercises skipNewlines and peek
    let rust_code = rust_code.replace(
        "fn main() {",
        r#"fn test_parser_core() {
    let tokens = vec![
        Token::Newline, Token::Newline, Token::Newline,
        Token::LParen,
        Token::PascalIdent("Fire".to_string()),
        Token::RParen,
    ];
    let t = Tokens { stream: tokens, pos: 0 };

    // Test atEnd
    assert!(!t.at_end(), "should not be at end");

    // Test peek
    assert!(matches!(t.peek(), Token::Newline), "should peek Newline");

    // Test skipNewlines (pure aski, no FFI)
    let t2 = t.skip_newlines();
    assert_eq!(t2.pos, 3, "should skip 3 newlines, got {}", t2.pos);
    assert!(matches!(t2.peek(), Token::LParen), "should be at LParen");

    // Test advance
    let t3 = t2.advance();
    assert_eq!(t3.pos, 4);

    // Test atEnd on consumed stream
    let t4 = Tokens { stream: vec![], pos: 0 };
    assert!(t4.at_end(), "empty stream should be at end");

    println!("  atEnd: OK");
    println!("  peek: OK");
    println!("  skipNewlines: OK (pure aski)");
    println!("  advance: OK");
}

fn main() {"#,
    );
    let rust_code = rust_code.replace(
        "println!(\"aski bootstrap parser\");",
        "test_parser_core();\n    println!(\"aski bootstrap parser\");",
    );

    // Verify no FFI stubs remain
    assert!(!rust_code.contains("todo!()"), "should have no todo!() stubs:\n{rust_code}");

    // Verify key signatures
    assert!(rust_code.contains("fn skip_newlines(self)"), "skipNewlines should take owned self:\n{rust_code}");
    assert!(rust_code.contains("fn at_end(&self)"), "atEnd should borrow self:\n{rust_code}");
    assert!(rust_code.contains("fn peek(&self)"), "peek should borrow self:\n{rust_code}");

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
            assert!(stdout.contains("atEnd: OK"));
            assert!(stdout.contains("peek: OK"));
            assert!(stdout.contains("skipNewlines: OK (pure aski)"));
            assert!(stdout.contains("advance: OK"));
        }
    }

    let _ = std::fs::remove_file(&rs_path);
    let _ = std::fs::remove_file(&bin_path);
}
