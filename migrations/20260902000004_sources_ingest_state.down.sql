delete from sources where name = 'Rust Blog';

alter table sources
    drop column last_modified,
    drop column etag;
