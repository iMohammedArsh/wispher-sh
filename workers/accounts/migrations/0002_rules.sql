-- The writing rules the apps download (emoji names, voice commands, prompts): one signed
-- file per version, the same for everyone. Nothing about any user. Old versions stay; to
-- roll back, publish an older body again under a new version.
CREATE TABLE rules (
  schema       INTEGER NOT NULL,
  version      INTEGER NOT NULL,
  body         TEXT NOT NULL,
  signature    TEXT NOT NULL,
  published_at INTEGER NOT NULL,
  PRIMARY KEY (schema, version)
);
