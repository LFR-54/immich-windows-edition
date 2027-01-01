-- Run as the private cluster administrator in postgres, before Immich starts.
-- Password supplied through the psql environment only. Never enable query echo.
\set ON_ERROR_STOP on
\getenv app_password VITRINE_DATABASE_PASSWORD
-- Do not log the ALTER ROLE statement or its password on failure. Reconnecting resets this setting.
SET log_min_error_statement = panic;
SELECT 'CREATE ROLE vitrine' WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'vitrine') \gexec
ALTER ROLE vitrine LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS PASSWORD :'app_password';
\unset app_password
SELECT 'CREATE DATABASE immich WITH OWNER vitrine TEMPLATE template0 ENCODING ''UTF8'''
WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'immich') \gexec
DO $guard$
BEGIN
  IF (SELECT datdba FROM pg_database WHERE datname = 'immich') <> 'vitrine'::regrole THEN
    RAISE EXCEPTION 'Unexpected owner of immich';
  END IF;
END
$guard$;
REVOKE ALL ON DATABASE immich FROM PUBLIC;
\connect immich
-- The owner inherits pg_database_owner's rights on public. Keep extensions admin-owned.
-- Prevent an application-created object from intercepting a bootstrap command on upgrade.
SET search_path = pg_catalog;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
CREATE EXTENSION IF NOT EXISTS "uuid-ossp" SCHEMA public;
CREATE EXTENSION IF NOT EXISTS unaccent SCHEMA public;
CREATE EXTENSION IF NOT EXISTS cube SCHEMA public;
CREATE EXTENSION IF NOT EXISTS earthdistance SCHEMA public;
CREATE EXTENSION IF NOT EXISTS pg_trgm SCHEMA public;
CREATE EXTENSION IF NOT EXISTS vector SCHEMA public;
ALTER EXTENSION vector UPDATE;
