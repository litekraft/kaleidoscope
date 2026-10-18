//! Workspace tooling: `cargo xtask <command>`. Uses only std and serde_json; Cargo is run as a subprocess.

mod layers;

use std::path::PathBuf;
use std::process::{Command, ExitCode};

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  layers   check crate dependencies against the layers in docs/architecture.md
  wasm     build every layered crate for wasm32-unknown-unknown
  package  build the desktop installers for this OS into target/packages (needs cargo-packager)
  ci       fmt --check, clippy -D warnings, test, layers, wasm (stops at the first failure)
";

fn main() -> ExitCode {
    let result = match std::env::args().nth(1).as_deref() {
        Some("layers") => layers_cmd(),
        Some("wasm") => wasm_cmd(),
        Some("package") => package_cmd(),
        Some("ci") => ci_cmd(),
        Some("-h" | "--help" | "help") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command `{other}`\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Workspace root: the parent of the xtask crate.
fn root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().map(PathBuf::from).unwrap_or(manifest)
}

fn cargo(args: &[&str]) -> Command {
    let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    c.current_dir(root()).args(args);
    c
}

fn run(args: &[&str]) -> Result<(), String> {
    let what = format!("cargo {}", args.join(" "));
    eprintln!("$ {what}");
    let status = cargo(args)
        .status()
        .map_err(|e| format!("{what}: failed to start: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what}: {status}"))
    }
}

fn workspace_crates() -> Result<Vec<layers::Crate>, String> {
    let out = cargo(&["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let meta = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("cargo metadata: bad JSON: {e}"))?;
    layers::from_metadata(&meta)
}

fn layers_cmd() -> Result<(), String> {
    let crates = workspace_crates()?;
    println!("{:<26} {:<14} workspace deps", "crate", "layer");
    for c in &crates {
        let deps: Vec<&str> = c
            .deps
            .iter()
            .filter(|d| d.workspace)
            .map(|d| layers::short_name(&d.name))
            .collect();
        println!(
            "{:<26} {:<14} {}",
            c.name,
            layers::describe(layers::classify(&c.name)),
            deps.join(", ")
        );
    }
    let violations = layers::check(&crates);
    if violations.is_empty() {
        println!("\nOK: {} crates, no layering violations.", crates.len());
        return Ok(());
    }
    println!();
    for v in &violations {
        println!("  - {v}");
    }
    Err(format!("{} layering violation(s)", violations.len()))
}

fn wasm_cmd() -> Result<(), String> {
    let crates: Vec<String> = workspace_crates()?
        .into_iter()
        .filter(|c| {
            matches!(
                layers::classify(&c.name),
                Some(layers::Class::Layer(_) | layers::Class::Format)
            )
        })
        .map(|c| c.name)
        .collect();
    let mut args = vec!["build", "--target", "wasm32-unknown-unknown"];
    for c in &crates {
        args.extend(["-p", c.as_str()]);
    }
    run(&args)
}

fn package_cmd() -> Result<(), String> {
    let formats = match std::env::consts::OS {
        "macos" => "dmg",
        "windows" => "nsis",
        "linux" => "deb,appimage",
        os => return Err(format!("no installer formats for `{os}`")),
    };
    run(&["packager", "--release", "-p", "kaleidoscope", "-f", formats])
}

fn ci_cmd() -> Result<(), String> {
    type Step = (&'static str, fn() -> Result<(), String>);
    let steps: [Step; 5] = [
        ("fmt", || run(&["fmt", "--all", "--", "--check"])),
        ("clippy", || {
            run(&[
                "clippy",
                "--workspace",
                "--all-targets",
                "--profile",
                "ci",
                "--",
                "-D",
                "warnings",
            ])
        }),
        ("test", || run(&["test", "--workspace", "--profile", "ci"])),
        ("layers", layers_cmd),
        ("wasm", wasm_cmd),
    ];
    for (name, step) in steps {
        eprintln!("\n=== ci: {name} ===");
        step().map_err(|e| format!("ci failed at `{name}`: {e}"))?;
    }
    eprintln!("\nci: all steps passed");
    Ok(())
}
