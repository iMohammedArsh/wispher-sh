-- Account data only. No dictations, audio, words or settings are ever stored here.
-- Times are unix seconds.
CREATE TABLE users (
  id           TEXT PRIMARY KEY,
  email        TEXT NOT NULL UNIQUE,
  name         TEXT,
  google_sub   TEXT UNIQUE,
  plan         TEXT NOT NULL DEFAULT 'free',
  created_at   INTEGER NOT NULL,
  last_seen_at INTEGER NOT NULL
);

-- One live code per address; a new one replaces the old.
CREATE TABLE email_codes (
  email      TEXT PRIMARY KEY,
  code_hash  TEXT NOT NULL,
  expires_at INTEGER NOT NULL,
  attempts   INTEGER NOT NULL DEFAULT 0
);

-- One row per signed-in device. Only the hash of the token is kept.
CREATE TABLE sessions (
  id           TEXT PRIMARY KEY,
  user_id      TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  token_hash   TEXT NOT NULL UNIQUE,
  device_id    TEXT NOT NULL,
  platform     TEXT NOT NULL,
  device_name  TEXT NOT NULL,
  app_version  TEXT NOT NULL,
  created_at   INTEGER NOT NULL,
  last_used_at INTEGER NOT NULL,
  revoked_at   INTEGER
);
CREATE INDEX sessions_user ON sessions(user_id);

CREATE TABLE email_prefs (
  user_id    TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  news       INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL
);

-- Rate-limit counters. `key` is a keyed hash, so no address or IP is readable here.
CREATE TABLE rate_counts (
  key        TEXT PRIMARY KEY,
  count      INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);
