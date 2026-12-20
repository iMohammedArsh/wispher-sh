-- "My style": one short writing guide per user, so a person's style follows them to every device.
-- It is a few sentences describing how they write (tone, length, punctuation), written on one of
-- their devices after they agreed. The messages it came from stay on that device and are never sent
-- here. `stats` are plain counts (for example the share of messages with an emoji). Times are unix
-- seconds, except `studied_at`, which is the device's clock in milliseconds.
CREATE TABLE style_profiles (
  user_id    TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  guide      TEXT NOT NULL,
  stats      TEXT NOT NULL,
  studied_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
