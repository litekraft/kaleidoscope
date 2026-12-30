ALTER TABLE room ADD COLUMN joint_defaults TEXT NOT NULL
    DEFAULT '{"bottom":"butt","full_top":"butt"}'
    CHECK (json_valid(joint_defaults));

UPDATE cabinet SET spec = json_insert(spec, '$.joint_overrides', json('{"bottom":null,"full_top":null}'));
