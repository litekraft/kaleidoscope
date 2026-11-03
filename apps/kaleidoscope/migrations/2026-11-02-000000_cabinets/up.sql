CREATE TABLE cabinet (
    id           TEXT PRIMARY KEY,  -- UUIDv7
    job_id       TEXT NOT NULL REFERENCES job (id) ON DELETE CASCADE,
    template_ref TEXT NOT NULL,     -- UUID of the Library template it was copied from
    spec         TEXT NOT NULL CHECK (json_valid(spec))  -- everything else, as JSON; lengths in nanometres
) STRICT;

CREATE INDEX cabinet_job_id ON cabinet (job_id);
