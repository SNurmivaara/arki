-- Staples kept at home (flour, coffee) show in the Pantry; one-off ingredients
-- are only remembered for the shopping list.
ALTER TABLE items ADD COLUMN pantry boolean NOT NULL DEFAULT false;
