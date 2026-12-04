-- A measured end in nanometres; NULL leaves the right end open.
ALTER TABLE room ADD COLUMN wall_length INTEGER CHECK (wall_length > 0);

CREATE TABLE reservation (
    id      TEXT PRIMARY KEY,  -- UUIDv7
    room_id TEXT NOT NULL REFERENCES room (id) ON DELETE CASCADE,
    name    TEXT NOT NULL,
    run     TEXT NOT NULL CHECK (run IN ('base', 'wall')),
    start_x INTEGER NOT NULL CHECK (start_x >= 0),  -- nanometres from the left wall end
    end_x   INTEGER NOT NULL CHECK (end_x > start_x)
) STRICT;

CREATE INDEX reservation_room_id ON reservation (room_id);
