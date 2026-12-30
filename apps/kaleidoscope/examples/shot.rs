//! Renders the app to PNG with no window, for PR screenshots: `cargo xtask shot --help`.
//!
//! Steps run in order against a job database that lives only as long as the run, so a script builds its own sample jobs by clicking and typing.

use std::path::PathBuf;
use std::process::ExitCode;

use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Key, Modifiers, Theme, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use kaleidoscope::{Kaleidoscope, LOGO_PNG};

const USAGE: &str = "\
usage: cargo xtask shot [--size WxH] [--scale N] [--light] STEP...

Renders the app with no window, against a job database that lives only as long as the run.
The window is 1280x800 points at scale 2, in the dark theme, unless set otherwise.

steps, run in order:
  --click LABEL  click the button, field or other widget labelled LABEL
  --hover LABEL  rest the pointer on it, to show its tooltip
  --type TEXT    type into the focused field
  --key KEY      press a key, such as Enter, Escape, Cmd+Z or Cmd+Shift+Z
  --shot PATH    write the window as it looks to PATH as PNG

example:
  cargo xtask shot --click 'New job' --type 'Smith kitchen' --key Enter \\
    --click 'Base, 1 door' --click 'Wall, 2 doors' --shot target/job.png
";

/// Frames to run after resting the pointer, so a tooltip has time to appear.
const HOVER_FRAMES: usize = 8;

struct Script {
    size: Vec2,
    scale: f32,
    theme: Theme,
    steps: Vec<Step>,
}

enum Step {
    Click(String),
    Hover(String),
    Type(String),
    Key(Modifiers, Key),
    Shot(PathBuf),
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match parse(args).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse(args: Vec<String>) -> Result<Script, String> {
    let mut script = Script {
        size: vec2(1280.0, 800.0),
        scale: 2.0,
        theme: Theme::Dark,
        steps: Vec::new(),
    };
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        if flag == "--light" {
            script.theme = Theme::Light;
            continue;
        }
        let value = args
            .next()
            .ok_or_else(|| format!("`{flag}` needs a value"))?;
        match flag.as_str() {
            "--size" => script.size = size(&value)?,
            "--scale" => {
                script.scale = value
                    .parse()
                    .ok()
                    .filter(|s: &f32| s.is_finite() && *s > 0.0)
                    .ok_or_else(|| format!("`--scale {value}` is not a positive number"))?;
            }
            "--click" => script.steps.push(Step::Click(value)),
            "--hover" => script.steps.push(Step::Hover(value)),
            "--type" => script.steps.push(Step::Type(value)),
            "--key" => {
                let (modifiers, key) = key(&value)?;
                script.steps.push(Step::Key(modifiers, key));
            }
            "--shot" => script.steps.push(Step::Shot(PathBuf::from(value))),
            _ => return Err(format!("unknown argument `{flag}`; see --help")),
        }
    }
    if !script.steps.iter().any(|s| matches!(s, Step::Shot(_))) {
        return Err("no `--shot PATH`, so nothing would be written".into());
    }
    Ok(script)
}

/// `1280x800` in points.
fn size(text: &str) -> Result<Vec2, String> {
    let bad = || format!("`--size {text}` is not WIDTHxHEIGHT, such as 1280x800");
    let (w, h) = text.split_once('x').ok_or_else(bad)?;
    let side = |s: &str| s.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 1.0);
    Ok(vec2(side(w).ok_or_else(bad)?, side(h).ok_or_else(bad)?))
}

/// `Cmd+Shift+Z`: modifiers, then one key named as egui names it.
fn key(text: &str) -> Result<(Modifiers, Key), String> {
    let mut parts: Vec<&str> = text.split('+').collect();
    let name = parts.pop().unwrap_or_default();
    let key = Key::from_name(name).ok_or_else(|| format!("unknown key `{name}` in `{text}`"))?;
    let mut modifiers = Modifiers::NONE;
    for part in parts {
        modifiers |= match part {
            "Cmd" => Modifiers::COMMAND,
            "Shift" => Modifiers::SHIFT,
            "Alt" => Modifiers::ALT,
            "Ctrl" => Modifiers::CTRL,
            _ => return Err(format!("unknown modifier `{part}` in `{text}`")),
        };
    }
    Ok((modifiers, key))
}

fn run(script: Script) -> Result<(), String> {
    let logo = eframe::icon_data::from_png_bytes(LOGO_PNG).map_err(|e| format!("logo: {e}"))?;
    let mut app = Harness::builder()
        .with_size(script.size)
        .with_pixels_per_point(script.scale)
        .with_theme(script.theme)
        .with_render_cursor(false)
        .wgpu()
        .build_eframe(|cc| {
            if let Some(state) = &cc.wgpu_render_state {
                let adapter = state.adapter.get_info();
                eprintln!("rendering on {} ({:?})", adapter.name, adapter.backend);
            }
            Kaleidoscope::new(cc, &logo, Some(PathBuf::from(":memory:")))
        });
    settle(&mut app)?;
    for step in script.steps {
        match step {
            Step::Click(label) => find(&app, &label)?.click(),
            Step::Hover(label) => {
                find(&app, &label)?.hover();
                app.run_steps(HOVER_FRAMES);
            }
            Step::Type(text) => app.event(Event::Text(text)),
            Step::Key(modifiers, key) => app.key_press_modifiers(modifiers, key),
            Step::Shot(path) => {
                let image = app.render()?;
                image
                    .save(&path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                eprintln!("wrote {}", path.display());
            }
        }
        settle(&mut app)?;
    }
    Ok(())
}

/// Runs frames until the app stops asking for more.
fn settle(app: &mut Harness<'_, Kaleidoscope>) -> Result<(), String> {
    app.try_run().map(|_| ()).map_err(|e| e.to_string())
}

/// The widget labelled `label`. Where text and a widget share a label, such as the Jobs heading and the Jobs button, the widget wins.
fn find<'a>(
    app: &'a Harness<'_, Kaleidoscope>,
    label: &'a str,
) -> Result<egui_kittest::Node<'a>, String> {
    let (widgets, text): (Vec<_>, Vec<_>) = app
        .query_all_by_label(label)
        .partition(|n| n.accesskit_node().role() != Role::Label);
    let mut found = if widgets.is_empty() { text } else { widgets };
    match found.len() {
        1 => found.pop().ok_or_else(|| label.to_string()),
        0 => Err(format!(
            "nothing labelled `{label}`; widgets on screen: {}",
            on_screen(app).join(", ")
        )),
        n => Err(format!("{n} widgets are labelled `{label}`")),
    }
}

/// Labels of the widgets on screen, for an error that says what could be clicked instead.
fn on_screen(app: &Harness<'_, Kaleidoscope>) -> Vec<String> {
    let mut labels: Vec<String> = app
        .query_all(egui_kittest::kittest::By::new().predicate(|n| {
            !matches!(
                n.role(),
                Role::Label | Role::Window | Role::GenericContainer
            )
        }))
        .filter_map(|n| n.accesskit_node().label())
        .collect();
    labels.sort();
    labels.dedup();
    labels.into_iter().map(|l| format!("`{l}`")).collect()
}
