-- A neutral starting point; households rename, add and reorder in Settings.
INSERT INTO sections (id, name, pos, seq)
SELECT gen_random_uuid(), name, ord, nextval('change_seq')
FROM unnest(ARRAY[
    'Produce',
    'Bakery',
    'Meat & fish',
    'Dairy & eggs',
    'Dry goods & canned',
    'Baking',
    'Drinks',
    'Frozen',
    'Household & hygiene',
    'Pharmacy'
]) WITH ORDINALITY AS s (name, ord);

INSERT INTO stores (id, name, pos, section_order, seq)
SELECT gen_random_uuid(), 'Grocery store', 1,
       (SELECT array_agg(id ORDER BY pos) FROM sections),
       nextval('change_seq');
