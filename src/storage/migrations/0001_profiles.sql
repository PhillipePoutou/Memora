CREATE TABLE profiles (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX profiles_created ON profiles(created_utc);
