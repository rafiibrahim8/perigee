-- Tables that wg-easy does not know. It ignores them.

CREATE TABLE IF NOT EXISTS panel_sessions (
    id INTEGER PRIMARY KEY,
    token_hash TEXT NOT NULL UNIQUE,
    user_id INTEGER NOT NULL REFERENCES users_table (id) ON UPDATE CASCADE ON DELETE CASCADE,
    credentials TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    expires_at INTEGER,
    confirmed_at INTEGER NOT NULL,
    address TEXT NOT NULL,
    browser TEXT NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS panel_used_codes (
    user_id INTEGER PRIMARY KEY REFERENCES users_table (id) ON UPDATE CASCADE ON DELETE CASCADE,
    latest_period INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS panel_security_events (
    id INTEGER PRIMARY KEY,
    happened_at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    is_failure INTEGER NOT NULL,
    detail TEXT,
    username TEXT,
    address TEXT NOT NULL,
    times INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS panel_known_devices (
    id INTEGER PRIMARY KEY,
    token_hash TEXT NOT NULL UNIQUE,
    user_id INTEGER NOT NULL REFERENCES users_table (id) ON UPDATE CASCADE ON DELETE CASCADE,
    last_used_at INTEGER NOT NULL
) STRICT;
