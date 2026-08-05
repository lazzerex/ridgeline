drop table if exists sessions;
drop table if exists bookmarks;
drop table if exists votes;
drop table if exists comments;
drop table if exists articles;
drop table if exists users;
drop table if exists sources;

-- citext is left installed: other schemas in the same database may rely on it,
-- and dropping an extension is not this migration's to undo.
