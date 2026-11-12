UPDATE cabinet SET spec = json_remove(spec, '$.toe', '$.top', '$.shelves', '$.elevation');
