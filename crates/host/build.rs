use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::process::Command;

use spirv_builder::MetadataPrintout;
use spirv_builder::SpirvBuilder;

const TARGET: &str = "spirv-unknown-vulkan1.2";

/// Compile the shader crate to SPIR-V, exporting its path as `shader.spv`.
fn build_shader(path_to_crate: &str) -> Result<(), Box<dyn Error>> {
    let builder = SpirvBuilder::new(path_to_crate, TARGET).print_metadata(MetadataPrintout::Full);

    let _result = builder.build()?;
    Ok(())
}

/// Whether to reuse the last compiled shader instead of building it.
///
/// True when `RTX_SKIP_SHADER_BUILD` is set, and under rust-analyzer, where the nested
/// cargo build deadlocks on the package cache lock.
fn skip_shader_build() -> bool {
    if env::var_os("RTX_SKIP_SHADER_BUILD").is_some() {
        return true;
    }

    env::var("RUSTC_WRAPPER").is_ok_and(|wrapper| wrapper.contains("rust-analyzer"))
}

/// The shader left by an earlier build, if there is one.
fn previously_built_shader() -> Option<PathBuf> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").ok()?);
    let path = manifest
        .join("../../target/spirv-builder")
        .join(TARGET)
        .join("release/deps/shader.spv");

    path.exists().then_some(path)
}

/// Export the current commit as `GIT_SHA`, rebuilding when it changes.
fn set_git_sha() {
    println!("cargo::rerun-if-changed=../../.git/HEAD");

    if let Ok(head_contents) = std::fs::read_to_string("../../.git/HEAD")
        && let Some(ref_path) = head_contents.trim().strip_prefix("ref: ")
    {
        println!("cargo::rerun-if-changed=../../.git/{ref_path}");
    }

    let sha = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo::rustc-env=GIT_SHA={sha}");
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-env-changed=RTX_SKIP_SHADER_BUILD");

    if skip_shader_build() {
        match previously_built_shader() {
            Some(path) => println!("cargo::rustc-env=shader.spv={}", path.display()),
            None => {
                println!("cargo::warning=skipped the shader build, and none was found to reuse")
            }
        }
    } else {
        build_shader("../shader")?;
    }

    set_git_sha();

    Ok(())
}
