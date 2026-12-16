UPDATE cabinet SET spec = json_remove(spec, '$.stock');
ALTER TABLE room DROP COLUMN stock;
