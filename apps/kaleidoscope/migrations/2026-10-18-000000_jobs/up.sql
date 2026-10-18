CREATE TABLE job (
    id         TEXT PRIMARY KEY,  -- UUIDv7
    name       TEXT NOT NULL,
    status     TEXT NOT NULL CHECK (status IN ('quoting', 'approved', 'design', 'build', 'on_hold', 'completed')),
    created_at INTEGER NOT NULL,  -- Unix time in milliseconds
    updated_at INTEGER NOT NULL   -- Unix time in milliseconds; the job list sorts by it
) STRICT;
