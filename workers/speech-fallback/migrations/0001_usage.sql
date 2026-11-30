-- Seconds of audio sent to Hams cloud speech, per day. No audio, no text.
-- subject is an account id, or '*backup' for everyone's use of the Cloudflare backup.
CREATE TABLE usage (
  subject TEXT NOT NULL,
  day     TEXT NOT NULL,
  seconds INTEGER NOT NULL,
  PRIMARY KEY (subject, day)
);
