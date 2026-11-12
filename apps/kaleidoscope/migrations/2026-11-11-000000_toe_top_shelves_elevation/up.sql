-- Every saved cabinet spec gains toe, top, shelves and elevation, set by its type. A type this does not know takes the base values.
UPDATE cabinet SET spec = json_set(
    spec,
    '$.toe', json_object(
        'height', CASE json_extract(spec, '$.type') WHEN 'wall' THEN 0 ELSE 101600000 END,  -- 4"
        'setback', CASE json_extract(spec, '$.type') WHEN 'wall' THEN 0 ELSE 76200000 END   -- 3"
    ),
    '$.top', CASE json_extract(spec, '$.type') WHEN 'wall' THEN 'full top' WHEN 'tall' THEN 'full top' ELSE 'stretchers' END,
    '$.shelves', 0,
    '$.elevation', CASE json_extract(spec, '$.type') WHEN 'wall' THEN 1371600000 ELSE 0 END  -- 54"
);
