UPDATE cabinet SET spec = json_remove(spec, '$.joint_overrides');
ALTER TABLE room DROP COLUMN joint_defaults;
