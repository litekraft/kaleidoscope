CREATE TABLE opening (
    id         TEXT PRIMARY KEY,  -- UUIDv7
    cabinet_id TEXT NOT NULL REFERENCES cabinet (id) ON DELETE CASCADE,
    position   TEXT NOT NULL,     -- fractional index: the cabinet's openings sort top to bottom by it as text
    spec       TEXT NOT NULL CHECK (json_valid(spec))  -- kind, doors and a fixed height or a share, as JSON; lengths in nanometres
) STRICT;

CREATE INDEX opening_cabinet_id ON opening (cabinet_id);
