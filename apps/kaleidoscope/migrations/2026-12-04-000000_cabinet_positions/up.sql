-- Pre-alpha: do not invent positions for old cabinets or discard their specs.
CREATE TEMP TABLE cabinet_position_upgrade (
    has_cabinets INTEGER CONSTRAINT reset_pre_alpha_database_for_cabinet_positions CHECK (has_cabinets = 0)
) STRICT;
INSERT INTO cabinet_position_upgrade SELECT EXISTS (SELECT 1 FROM cabinet);
DROP TABLE cabinet_position_upgrade;
