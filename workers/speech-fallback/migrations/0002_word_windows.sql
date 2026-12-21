-- Words Hams cloud speech has written for an account, in two windows like Claude's usage: a
-- 5-hour session ('5h') and a week ('week'). A window starts with the first counted words and
-- ends by itself (`started_at` plus its length, in the Worker). Numbers only: no audio, no text,
-- not even which words. Old rows are deleted by the daily cron.
CREATE TABLE windows (
  subject    TEXT NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('5h', 'week')),
  started_at INTEGER NOT NULL,
  words      INTEGER NOT NULL,
  PRIMARY KEY (subject, kind)
);
