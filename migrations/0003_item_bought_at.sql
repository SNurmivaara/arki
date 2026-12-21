-- When an item was ticked off on the Shopping screen. Drives the shared
-- "In cart" group; cleared by "Done shopping" or when the item goes back on the list.
ALTER TABLE items ADD COLUMN bought_at timestamptz;
