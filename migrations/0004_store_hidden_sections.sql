-- Sections a store doesn't carry (no pharmacy at the grocery store). Their items are tucked away
-- under "Not at <store>" when that store is picked.
ALTER TABLE stores ADD COLUMN hidden_sections uuid[] NOT NULL DEFAULT '{}';
