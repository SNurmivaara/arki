-- Run once against your Postgres as a superuser:
--   psql -h <host> -U postgres -f create-db.sql
-- Arki creates its own tables on startup.
CREATE ROLE arki LOGIN PASSWORD 'CHANGE_ME';
CREATE DATABASE arki OWNER arki;
