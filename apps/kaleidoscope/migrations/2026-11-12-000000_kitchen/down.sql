CREATE TABLE cabinet_old (
    id           TEXT PRIMARY KEY,
    job_id       TEXT NOT NULL REFERENCES job (id) ON DELETE CASCADE,
    template_ref TEXT NOT NULL,
    spec         TEXT NOT NULL CHECK (json_valid(spec))
) STRICT;

INSERT INTO cabinet_old (id, job_id, template_ref, spec)
SELECT id, job_id, template_ref, spec FROM cabinet;

DROP TABLE cabinet;
ALTER TABLE cabinet_old RENAME TO cabinet;

CREATE INDEX cabinet_job_id ON cabinet (job_id);

DROP TABLE room;
