//! Workspace tooling: `cargo xtask <command>`. Cargo is run as a subprocess.

mod ids;
mod layers;

use std::path::PathBuf;
use std::process::{Command, ExitCode};

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  ids      give every Library entry without an `id` a new UUIDv7, printing each file changed
  layers   check crate dependencies against the layers in docs/architecture.md
  schema   check that the app's Diesel schema file matches its migrations (needs diesel_cli)
  package  build the desktop installers for this OS into target/packages (needs cargo-packager)
  shot     render the app to PNG with no window, for PR screenshots (`cargo xtask shot --help`)
  ci       fmt --check, clippy -D warnings, test, layers, schema (stops at the first failure)
";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        Some("ids") => ids_cmd(),
        Some("layers") => layers_cmd(),
        Some("schema") => schema_cmd(),
        Some("package") => package_cmd(),
        Some("shot") => shot_cmd(args),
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

fn ids_cmd() -> Result<(), String> {
    let root = root();
    for path in ids::mint(&root.join("library"))? {
        println!("{}", path.strip_prefix(&root).unwrap_or(&path).display());
    }
    Ok(())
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

const DIESEL_INSTALL: &str =
    "cargo install diesel_cli --locked --no-default-features --features sqlite-bundled";

/// Runs the migrations into a scratch database; `--locked-schema` fails if that would change `schema.rs`.
fn schema_cmd() -> Result<(), String> {
    let root = root();
    let db = root.join("target").join("xtask-schema.db");
    let _ = std::fs::remove_file(&db);
    let url = db.to_str().ok_or("target path is not valid UTF-8")?;
    let status = Command::new("diesel")
        .current_dir(root.join("apps").join("kaleidoscope"))
        .args(["migration", "run", "--locked-schema", "--database-url", url])
        .status()
        .map_err(|e| {
            format!("diesel: failed to start ({e}); install it with `{DIESEL_INSTALL}`")
        })?;
    let _ = std::fs::remove_file(&db);
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "apps/kaleidoscope/src/store/schema.rs is out of date with the migrations: {status}; run `diesel migration run` in apps/kaleidoscope to regenerate it"
        ))
    }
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

/// Runs in the caller's directory, so relative `--shot` paths land where the caller expects.
fn shot_cmd(args: impl Iterator<Item = String>) -> Result<(), String> {
    let here = std::env::current_dir().map_err(|e| format!("current directory: {e}"))?;
    let status = cargo(&["run", "-q", "-p", "kaleidoscope", "--example", "shot", "--"])
        .current_dir(here)
        .args(args)
        .status()
        .map_err(|e| format!("cargo run: failed to start: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("shot: {status}"))
    }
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
        ("schema", schema_cmd),
    ];
    for (name, step) in steps {
        eprintln!("\n=== ci: {name} ===");
        step().map_err(|e| format!("ci failed at `{name}`: {e}"))?;
    }
    eprintln!("\nci: all steps passed");
    Ok(())
}
