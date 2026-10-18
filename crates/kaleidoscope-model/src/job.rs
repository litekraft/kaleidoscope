/// Where a job stands. A fixed list, unlike choice properties (see `docs/decisions.md`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Quoting,
    Approved,
    Design,
    Build,
    OnHold,
    Completed,
}

impl Status {
    /// In the order a job usually moves through them.
    pub const ALL: [Status; 6] = [
        Status::Quoting,
        Status::Approved,
        Status::Design,
        Status::Build,
        Status::OnHold,
        Status::Completed,
    ];

    /// Stable key for storage and command parameters. Never renamed once released.
    pub const fn key(self) -> &'static str {
        match self {
            Status::Quoting => "quoting",
            Status::Approved => "approved",
            Status::Design => "design",
            Status::Build => "build",
            Status::OnHold => "on_hold",
            Status::Completed => "completed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Status::Quoting => "Quoting",
            Status::Approved => "Approved",
            Status::Design => "Design",
            Status::Build => "Build",
            Status::OnHold => "On Hold",
            Status::Completed => "Completed",
        }
    }

    pub fn from_key(key: &str) -> Option<Status> {
        Status::ALL.into_iter().find(|s| s.key() == key)
    }
}
