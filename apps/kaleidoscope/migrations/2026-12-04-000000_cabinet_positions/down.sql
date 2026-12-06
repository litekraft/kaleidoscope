-- Older apps cannot read cabinet specs with stored positions.
CREATE TEMP TABLE cabinet_position_downgrade (
    has_cabinets INTEGER CONSTRAINT cabinet_positions_cannot_be_downgraded CHECK (has_cabinets = 0)
) STRICT;
INSERT INTO cabinet_position_downgrade SELECT EXISTS (SELECT 1 FROM cabinet);
DROP TABLE cabinet_position_downgrade;
