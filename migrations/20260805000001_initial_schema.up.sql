-- case-insensitive usernames and emails without lower() on every lookup
create extension if not exists citext;

create table sources (
    id           bigint generated always as identity primary key,
    name         text        not null unique,
    homepage     text        not null,
    rss_url      text,
    api_endpoint text,
    logo         text,
    enabled      boolean     not null default true,
    fetch_every  interval    not null default '10 minutes',
    last_fetched timestamptz,
    created_at   timestamptz not null default now(),
    constraint sources_have_an_ingest_route check (rss_url is not null or api_endpoint is not null)
);

create index sources_due_for_fetch on sources (last_fetched nulls first) where enabled;

create table users (
    id            bigint generated always as identity primary key,
    username      citext      not null unique,
    email         citext      not null unique,
    password_hash text        not null,
    avatar        text,
    bio           text,
    role          text        not null default 'member',
    created_at    timestamptz not null default now(),
    constraint users_role_is_known check (role in ('member', 'moderator', 'admin')),
    constraint users_username_is_reasonable check (char_length(username) between 2 and 32)
);

create table articles (
    id            bigint generated always as identity primary key,
    title         text        not null,
    slug          text        not null unique,
    summary       text,
    body          text,
    url           text,
    canonical_url text,
    source_id     bigint      references sources (id) on delete set null,
    submitted_by  bigint      references users (id) on delete set null,
    category      text,
    tags          text[]      not null default '{}',
    status        text        not null default 'published',
    score         double precision not null default 0,
    view_count    integer     not null default 0,
    click_count   integer     not null default 0,
    comment_count integer     not null default 0,
    vote_count    integer     not null default 0,
    published_at  timestamptz not null default now(),
    created_at    timestamptz not null default now(),
    updated_at    timestamptz not null default now(),
    -- the regconfig cast is required: without it the lookup depends on the
    -- session's default config and postgres rejects the expression. tags are
    -- excluded because array_to_string is stable, not immutable; they are
    -- searchable through the gin index on the array instead.
    search_vector tsvector generated always as (
        setweight(to_tsvector('english'::regconfig, coalesce(title, '')), 'A') ||
        setweight(to_tsvector('english'::regconfig, coalesce(summary, '')), 'B')
    ) stored,
    constraint articles_status_is_known check (status in ('pending', 'published', 'rejected')),
    constraint articles_category_is_known check (category is null or category in (
        'Rust', 'Go', 'AI', 'Web Development', 'JavaScript', 'TypeScript',
        'DevOps', 'Cloud', 'Security', 'Linux', 'Databases', 'Mobile'
    )),
    constraint articles_link_or_text check (url is not null or body is not null)
);

-- dedup key. partial, because self-posts have no url and multiple nulls would
-- otherwise be rejected by a plain unique constraint on some engines.
create unique index articles_canonical_url_unique on articles (canonical_url)
    where canonical_url is not null;

-- front page and category pages read published rows in rank order; the id tail
-- makes the sort total so keyset pagination cannot skip or repeat a row.
create index articles_ranked on articles (score desc, id desc) where status = 'published';
create index articles_recent on articles (published_at desc, id desc) where status = 'published';
create index articles_by_category on articles (category, score desc, id desc) where status = 'published';
create index articles_search on articles using gin (search_vector);
create index articles_tags on articles using gin (tags);
create index articles_moderation_queue on articles (created_at desc) where status = 'pending';

create table comments (
    id         bigint generated always as identity primary key,
    article_id bigint      not null references articles (id) on delete cascade,
    user_id    bigint      references users (id) on delete set null,
    parent_id  bigint      references comments (id) on delete cascade,
    body       text        not null,
    created_at timestamptz not null default now(),
    constraint comments_body_not_empty check (char_length(btrim(body)) > 0)
);

create index comments_by_article on comments (article_id, created_at);
create index comments_by_parent on comments (parent_id) where parent_id is not null;

create table votes (
    user_id    bigint      not null references users (id) on delete cascade,
    article_id bigint      not null references articles (id) on delete cascade,
    value      smallint    not null,
    created_at timestamptz not null default now(),
    primary key (user_id, article_id),
    constraint votes_are_up_or_down check (value in (-1, 1))
);

create index votes_by_article on votes (article_id);

create table bookmarks (
    user_id    bigint      not null references users (id) on delete cascade,
    article_id bigint      not null references articles (id) on delete cascade,
    created_at timestamptz not null default now(),
    primary key (user_id, article_id)
);

create index bookmarks_by_user on bookmarks (user_id, created_at desc);

create table sessions (
    token_hash bytea       primary key,
    user_id    bigint      not null references users (id) on delete cascade,
    expires_at timestamptz not null,
    created_at timestamptz not null default now()
);

create index sessions_by_user on sessions (user_id);
create index sessions_expiry on sessions (expires_at);
