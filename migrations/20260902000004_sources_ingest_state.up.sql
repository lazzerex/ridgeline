-- conditional requests need the validators to survive a restart, so they are
-- columns rather than process memory
alter table sources
    add column etag          text,
    add column last_modified text;

insert into sources (name, homepage, rss_url, fetch_every) values
    ('Rust Blog', 'https://blog.rust-lang.org', 'https://blog.rust-lang.org/feed.xml', '30 minutes')
on conflict (name) do nothing;
