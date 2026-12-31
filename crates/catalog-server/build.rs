use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=web");
    println!("cargo:rerun-if-env-changed=CATALOG_GIT_SHA");
    println!("cargo:rerun-if-env-changed=GIT_COMMIT_SHA");

    // Watch git HEAD and current branch ref so local commits refresh the embedded short hash
    let git_head = std::path::Path::new("../../.git/HEAD");
    if git_head.exists() {
        println!("cargo:rerun-if-changed=../../.git/HEAD");
        if let Ok(head_content) = std::fs::read_to_string(git_head) {
            if let Some(ref_path) = head_content.trim().strip_prefix("ref: ") {
                let full_ref = format!("../../.git/{ref_path}");
                if std::path::Path::new(&full_ref).exists() {
                    println!("cargo:rerun-if-changed={full_ref}");
                }
            }
        }
    }

    let env_sha = std::env::var("CATALOG_GIT_SHA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("GIT_COMMIT_SHA")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });

    let raw_sha = env_sha.or_else(|| {
        Command::new("git")
            .args(["rev-parse", "--short=7", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
    });

    let short_sha = raw_sha
        .map(|s| s.trim().chars().take(7).collect::<String>())
        .unwrap_or_default();

    println!("cargo:rustc-env=CATALOG_GIT_SHA={short_sha}");
}
