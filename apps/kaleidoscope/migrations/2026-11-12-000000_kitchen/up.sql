CREATE TABLE room (
    id     TEXT PRIMARY KEY,  -- UUIDv7
    job_id TEXT NOT NULL REFERENCES job (id) ON DELETE CASCADE,
    name   TEXT NOT NULL,
    UNIQUE (id, job_id)       -- lets a cabinet's room and job references agree
) STRICT;

CREATE INDEX room_job_id ON room (job_id);

-- UUIDv7 from the current second and random bytes.
INSERT INTO room (id, job_id, name)
SELECT
    substr(ts, 1, 8) || '-' || substr(ts, 9, 4) || '-7' ||
    substr(lower(hex(randomblob(2))), 2) || '-8' ||
    substr(lower(hex(randomblob(2))), 2) || '-' || lower(hex(randomblob(6))),
    job.id,
    'Kitchen'
FROM job, (SELECT printf('%012x', CAST(strftime('%s', 'now') AS INTEGER) * 1000) AS ts);

CREATE TABLE cabinet_new (
    id           TEXT PRIMARY KEY,  -- UUIDv7
    job_id       TEXT NOT NULL REFERENCES job (id) ON DELETE CASCADE,
    room_id      TEXT NOT NULL,     -- the room in this same job
    template_ref TEXT NOT NULL,     -- UUID of the Library template it was copied from
    spec         TEXT NOT NULL CHECK (json_valid(spec)),  -- everything else, as JSON; lengths in nanometres
    FOREIGN KEY (room_id, job_id) REFERENCES room (id, job_id) ON DELETE CASCADE
) STRICT;

INSERT INTO cabinet_new (id, job_id, room_id, template_ref, spec)
SELECT cabinet.id, cabinet.job_id, room.id, cabinet.template_ref, cabinet.spec
FROM cabinet
JOIN room ON room.job_id = cabinet.job_id;

DROP TABLE cabinet;
ALTER TABLE cabinet_new RENAME TO cabinet;

CREATE INDEX cabinet_job_id ON cabinet (job_id);
CREATE INDEX cabinet_room_id ON cabinet (room_id);
