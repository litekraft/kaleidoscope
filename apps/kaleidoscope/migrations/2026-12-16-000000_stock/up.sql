-- Legacy panels are 3/4 inch. The two 1/2 inch values do not change purchased drawers.
ALTER TABLE room ADD COLUMN stock TEXT NOT NULL
    DEFAULT '{"carcass":19050000,"back":19050000,"shelf":19050000,"front":19050000,"drawer_box":12700000,"drawer_bottom":12700000}'
    CHECK (json_valid(stock));

UPDATE cabinet SET spec = json_insert(spec, '$.stock', json(
    (SELECT stock FROM room WHERE room.id = cabinet.room_id)
));
