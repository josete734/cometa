-- Seed individual objects lazily at their already-accounted size. Updates
-- and the corresponding change to the user's total must commit together.
CREATE TABLE file_usage (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  bytes INTEGER NOT NULL CHECK (bytes >= 0),
  revision INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (user_id, path)
);

CREATE TRIGGER file_usage_changed AFTER UPDATE OF bytes ON file_usage
WHEN OLD.bytes <> NEW.bytes
BEGIN
  UPDATE users SET storage_used = MAX(0, storage_used - OLD.bytes) + NEW.bytes,
                   updated_at = unixepoch()
  WHERE id = NEW.user_id;
END;
