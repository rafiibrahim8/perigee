-- Only for a new database. Whoever comes from wg-easy keeps their settings.

-- A week. After wg-easy's hour, "Stay signed in" would end sooner than a
-- session without it.
UPDATE general_table SET session_timeout = 604800;
