use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("burhan-self-host-{}-{unique}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bootstrap(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_burhan_bootstrap"));
    cmd.current_dir(dir);
    cmd
}

fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn advance(workspace: &Path, seed: &Path, source: &Path, output: &Path) -> Output {
    bootstrap(workspace)
        .args(["--self-host", "--from-seed"])
        .arg(seed)
        .arg("--source")
        .arg(source)
        .arg("--output")
        .arg(output)
        .output()
        .unwrap()
}

#[test]
fn seed_three_reproduces_seed_four_from_an_external_source() {
    let tmp = Scratch::new();
    let worktree = tmp.0.join("isolated-worktree");
    fs::create_dir(&worktree).unwrap();
    let checkout_source = Path::new(env!("CARGO_MANIFEST_DIR")).join("compiler.burhan");
    let original_bytes = fs::read(&checkout_source).unwrap();

    let seed_three = tmp.0.join("Seed-3.bin");
    let seed_four = tmp.0.join("Seed-4.bin");
    // Use the already-built executable; do not run --rebuild-seed or Cargo.
    let first_output = succeeded(
        bootstrap(&worktree)
            .arg("--self-host")
            .arg(&seed_three)
            .output()
            .unwrap(),
    );
    assert!(first_output.contains("Seed-2 = Seed-3"), "{first_output}");

    // Move the source out of a disposable worktree. Never rename the real
    // checkout's file: builds and other tests may use it concurrently.
    let original = worktree.join("compiler.burhan");
    fs::copy(&checkout_source, &original).unwrap();
    let relocated = tmp.0.join("relocated-compiler.burhan");
    fs::rename(&original, &relocated).unwrap();
    assert!(!original.exists());
    println!("compiler.burhan غائب من شجرة الاختبار؛ الترجمة من النسخة المؤقتة.");

    // A missing source and an invalid external seed both fail without any
    // output. Neither the embedded source nor the built-in seed is a fallback.
    let missing = advance(&worktree, &seed_three, &original, &seed_four);
    assert!(!missing.status.success() && !seed_four.exists());
    let invalid_seed = tmp.0.join("invalid.bin");
    fs::write(&invalid_seed, [0xCD, 0x20]).unwrap();
    let refused = advance(&worktree, &invalid_seed, &relocated, &seed_four);
    assert!(!refused.status.success() && !seed_four.exists());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("BRH1"));

    let different = tmp.0.join("different.burhan");
    fs::write(&different, "اطبع \"اختبار\"\n").unwrap();
    let mismatch = advance(&worktree, &seed_three, &different, &seed_four);
    assert!(!mismatch.status.success() && !seed_four.exists());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("اختلف Seed-N"));

    let result = advance(&worktree, &seed_three, &relocated, &seed_four);
    // Restore the scratch original before checking the subprocess outcome.
    fs::rename(&relocated, &original).unwrap();
    let stdout = succeeded(result);
    let third = fs::read(&seed_three).unwrap();
    let fourth = fs::read(&seed_four).unwrap();
    assert!(!third.is_empty());
    assert!(third == fourth, "Seed-3 and Seed-4 differ byte-for-byte");
    assert!(stdout.contains("Seed-N = Seed-(N+1)"), "{stdout}");
    assert_eq!(original_bytes, fs::read(&original).unwrap());
    assert_eq!(original_bytes, fs::read(&checkout_source).unwrap());
    println!("Seed-3 = Seed-4: تطابق بايتي ({} بايت).", fourth.len());
}
