//! Crate layering rules from `docs/architecture.md`.
//!
//! The rules run on a small model ([`Crate`], [`Dep`]) so they can be unit-tested without Cargo; [`from_metadata`] builds that model from `cargo metadata`.

use std::fmt;

use serde_json::Value;

const PREFIX: &str = "kaleidoscope-";

/// Where a workspace crate sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// A regular crate at the given layer.
    Layer(u8),
    /// An open-standard format crate: layer 1, and its only workspace dependency may be `core`.
    Format,
    /// Apps and tooling: registered, but exempt from the rules.
    Exempt,
}

impl Class {
    fn layer(self) -> Option<u8> {
        match self {
            Class::Layer(l) => Some(l),
            Class::Format => Some(1),
            Class::Exempt => None,
        }
    }
}

/// Every workspace crate, by name without the `kaleidoscope-` prefix. A new crate must be added here.
pub const TABLE: &[(&str, Class)] = &[
    ("core", Class::Layer(0)),
    ("doc", Class::Layer(1)),
    ("library", Class::Layer(1)),
    ("dxf", Class::Format),
    ("gcode", Class::Format),
    ("model", Class::Layer(2)),
    ("interop", Class::Layer(2)),
    ("nest", Class::Layer(3)),
    ("cam", Class::Layer(3)),
    ("report", Class::Layer(3)),
    ("commands", Class::Layer(4)),
    ("kaleidoscope", Class::Exempt),
    ("xtask", Class::Exempt),
];

/// UI toolkit and windowing crates. Only exempt crates (the apps) may depend on them.
pub const UI_CRATES: &[&str] = &["egui", "eframe", "winit", "rfd", "egui_kittest"];

pub fn short_name(pkg: &str) -> &str {
    pkg.strip_prefix(PREFIX).unwrap_or(pkg)
}

pub fn classify(pkg: &str) -> Option<Class> {
    let name = short_name(pkg);
    TABLE.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

pub fn describe(class: Option<Class>) -> String {
    match class {
        Some(Class::Layer(l)) => format!("L{l}"),
        Some(Class::Format) => "L1 (format)".into(),
        Some(Class::Exempt) => "exempt".into(),
        None => "UNREGISTERED".into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepKind {
    Normal,
    Dev,
    Build,
}

#[derive(Debug, Clone)]
pub struct Dep {
    pub name: String,
    pub kind: DepKind,
    /// The dependency is a member of this workspace.
    pub workspace: bool,
}

#[derive(Debug, Clone)]
pub struct Crate {
    pub name: String,
    pub deps: Vec<Dep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    Unregistered {
        krate: String,
    },
    NotLower {
        krate: String,
        dep: String,
        from: u8,
        to: u8,
    },
    FormatDep {
        krate: String,
        dep: String,
    },
    UiBelowApp {
        krate: String,
        dep: String,
    },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Violation::Unregistered { krate } => {
                write!(f, "{krate} is not registered in xtask/src/layers.rs")
            }
            Violation::NotLower {
                krate,
                dep,
                from,
                to,
            } => {
                write!(
                    f,
                    "{krate} (L{from}) depends on {dep} (L{to}); dependencies must be in a lower layer"
                )
            }
            Violation::FormatDep { krate, dep } => {
                write!(
                    f,
                    "{krate} is a format crate and may only depend on kaleidoscope-core, not {dep}"
                )
            }
            Violation::UiBelowApp { krate, dep } => {
                write!(f, "{krate} uses UI crate {dep}; only apps may")
            }
        }
    }
}

pub fn check(crates: &[Crate]) -> Vec<Violation> {
    let mut out = Vec::new();
    for c in crates {
        let Some(class) = classify(&c.name) else {
            out.push(Violation::Unregistered {
                krate: c.name.clone(),
            });
            continue;
        };
        let Some(from) = class.layer() else { continue };
        for d in &c.deps {
            if !d.workspace {
                if UI_CRATES.contains(&d.name.as_str()) {
                    out.push(Violation::UiBelowApp {
                        krate: c.name.clone(),
                        dep: d.name.clone(),
                    });
                }
                continue;
            }
            if d.name == c.name && d.kind == DepKind::Dev {
                continue;
            }
            if class == Class::Format && short_name(&d.name) != "core" {
                out.push(Violation::FormatDep {
                    krate: c.name.clone(),
                    dep: d.name.clone(),
                });
                continue;
            }
            // Unregistered deps are reported on their own entry; exempt deps count as the top layer.
            let to = match classify(&d.name) {
                Some(dc) => dc.layer().unwrap_or(u8::MAX),
                None => continue,
            };
            if to >= from {
                out.push(Violation::NotLower {
                    krate: c.name.clone(),
                    dep: d.name.clone(),
                    from,
                    to,
                });
            }
        }
    }
    out
}

/// Builds the model from `cargo metadata --format-version 1 --no-deps`.
pub fn from_metadata(meta: &Value) -> Result<Vec<Crate>, String> {
    let packages = meta
        .get("packages")
        .and_then(Value::as_array)
        .ok_or("cargo metadata: no `packages` array")?;
    let names: Vec<&str> = packages
        .iter()
        .filter_map(|p| p.get("name").and_then(Value::as_str))
        .collect();
    let mut crates = Vec::new();
    for p in packages {
        let name = p
            .get("name")
            .and_then(Value::as_str)
            .ok_or("cargo metadata: package without a name")?;
        let deps = p
            .get("dependencies")
            .and_then(Value::as_array)
            .map(|ds| {
                ds.iter()
                    .filter_map(|d| {
                        let dn = d.get("name").and_then(Value::as_str)?;
                        let kind = match d.get("kind").and_then(Value::as_str) {
                            Some("dev") => DepKind::Dev,
                            Some("build") => DepKind::Build,
                            _ => DepKind::Normal,
                        };
                        Some(Dep {
                            name: dn.to_string(),
                            kind,
                            workspace: names.contains(&dn),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        crates.push(Crate {
            name: name.to_string(),
            deps,
        });
    }
    crates.sort_by_key(|c| {
        (
            classify(&c.name).and_then(Class::layer).unwrap_or(u8::MAX),
            c.name.clone(),
        )
    });
    Ok(crates)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn krate(name: &str, deps: &[(&str, DepKind, bool)]) -> Crate {
        Crate {
            name: name.into(),
            deps: deps
                .iter()
                .map(|(n, k, w)| Dep {
                    name: (*n).into(),
                    kind: *k,
                    workspace: *w,
                })
                .collect(),
        }
    }

    const N: DepKind = DepKind::Normal;

    #[test]
    fn downward_graph_passes() {
        let crates = [
            krate("kaleidoscope-core", &[("serde", N, false)]),
            krate("kaleidoscope-doc", &[("kaleidoscope-core", N, true)]),
            krate(
                "kaleidoscope-commands",
                &[
                    ("kaleidoscope-doc", N, true),
                    ("kaleidoscope-core", N, true),
                ],
            ),
            krate(
                "kaleidoscope",
                &[("kaleidoscope-commands", N, true), ("eframe", N, false)],
            ),
        ];
        assert_eq!(check(&crates), vec![]);
    }

    #[test]
    fn upward_dependency_flagged() {
        let v = check(&[krate("kaleidoscope-core", &[("kaleidoscope-doc", N, true)])]);
        assert!(matches!(
            v.as_slice(),
            [Violation::NotLower { from: 0, to: 1, .. }]
        ));
    }

    #[test]
    fn same_layer_dependency_flagged() {
        let v = check(&[krate("kaleidoscope-nest", &[("kaleidoscope-cam", N, true)])]);
        assert!(matches!(
            v.as_slice(),
            [Violation::NotLower { from: 3, to: 3, .. }]
        ));
    }

    #[test]
    fn upward_dev_dependency_flagged() {
        let v = check(&[krate(
            "kaleidoscope-doc",
            &[("kaleidoscope-commands", DepKind::Dev, true)],
        )]);
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn depending_on_an_app_is_flagged() {
        let v = check(&[krate("kaleidoscope-commands", &[("kaleidoscope", N, true)])]);
        assert!(matches!(
            v.as_slice(),
            [Violation::NotLower { to: u8::MAX, .. }]
        ));
    }

    #[test]
    fn format_crates_depend_only_on_core() {
        let ok = krate("kaleidoscope-dxf", &[("kaleidoscope-core", N, true)]);
        let bad = krate("kaleidoscope-gcode", &[("kaleidoscope-doc", N, true)]);
        let v = check(&[ok, bad]);
        assert!(matches!(v.as_slice(), [Violation::FormatDep { .. }]));
    }

    #[test]
    fn ui_crates_only_in_apps() {
        let v = check(&[krate("kaleidoscope-model", &[("egui", N, false)])]);
        assert!(matches!(v.as_slice(), [Violation::UiBelowApp { .. }]));
    }

    #[test]
    fn unregistered_crate_flagged() {
        let v = check(&[krate("kaleidoscope-mystery", &[])]);
        assert!(matches!(v.as_slice(), [Violation::Unregistered { .. }]));
    }

    #[test]
    fn exempt_crates_skip_rules() {
        let v = check(&[krate(
            "xtask",
            &[("kaleidoscope", N, true), ("egui", N, false)],
        )]);
        assert_eq!(v, vec![]);
    }

    #[test]
    fn parses_cargo_metadata() {
        let meta = serde_json::json!({
            "packages": [
                { "name": "kaleidoscope-core", "dependencies": [] },
                { "name": "kaleidoscope-doc", "dependencies": [
                    { "name": "kaleidoscope-core", "kind": null },
                    { "name": "proptest", "kind": "dev" }
                ]}
            ]
        });
        let crates = from_metadata(&meta).unwrap();
        assert_eq!(crates.len(), 2);
        let doc = &crates[1];
        assert_eq!(doc.name, "kaleidoscope-doc");
        assert!(doc.deps[0].workspace);
        assert_eq!(doc.deps[1].kind, DepKind::Dev);
        assert!(!doc.deps[1].workspace);
    }
}
