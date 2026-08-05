-- demo content for the link-board era of this project. phase 2 replaces it with
-- aggregated articles; drop this migration's rows then.
--
-- the seed accounts carry an unusable password hash: '!' is not a valid argon2
-- string, so verification always fails and nobody can sign in as them.

insert into users (username, email, password_hash) values
    ('maintainer',        'maintainer@ridgeline.invalid',        '!'),
    ('jscholz',           'jscholz@ridgeline.invalid',           '!'),
    ('curious_rustacean', 'curious_rustacean@ridgeline.invalid', '!'),
    ('async_fan',         'async_fan@ridgeline.invalid',         '!'),
    ('css_enjoyer',       'css_enjoyer@ridgeline.invalid',       '!'),
    ('lurker99',          'lurker99@ridgeline.invalid',          '!'),
    ('skeptical_dev',     'skeptical_dev@ridgeline.invalid',     '!')
on conflict (username) do nothing;

insert into articles (title, slug, url, canonical_url, body, submitted_by, tags, score, vote_count, published_at)
select v.title, v.slug, v.url, v.url, v.body, u.id, v.tags, v.score, v.score::int, now() - v.age
from (values
    (
        'Show RL: I built this link board with Topcoat',
        'show-rl-link-board-topcoat',
        null::text,
        'A small Hacker News style board built to exercise Topcoat: module routing, nested layouts, shards, signals, procedures, cookies, and an RSS feed. No database at first, which is exactly the decision this post is about.',
        'maintainer',
        array['show', 'topcoat'],
        18.0,
        interval '2 hours'
    ),
    (
        'Topcoat just shipped: a full full-stack Rust framework',
        'topcoat-just-shipped',
        null,
        'Topcoat is an early-stage, server-rendered Rust framework from the Tokio project. Pages are HTML from the server, with islands of interactivity declared as signals and procedures rather than a client-side application.',
        'jscholz',
        array['topcoat', 'rust'],
        42.0,
        interval '9 hours'
    ),
    (
        'Ask RL: thoughts on server-rendered reactivity without wasm?',
        'ask-rl-server-rendered-reactivity',
        null,
        'Most Rust web frontends reach for wasm. Topcoat compiles a small expression vocabulary to JavaScript instead and keeps rendering on the server. Curious what people make of that tradeoff.',
        'curious_rustacean',
        array['ask', 'rust'],
        27.0,
        interval '20 hours'
    ),
    (
        'Tokio: a runtime for writing reliable network applications',
        'tokio-runtime',
        'https://tokio.rs',
        null,
        'async_fan',
        array['rust'],
        31.0,
        interval '30 hours'
    ),
    (
        'Tailwind CSS: a utility-first CSS framework',
        'tailwind-css',
        'https://tailwindcss.com',
        null,
        'css_enjoyer',
        array['show'],
        9.0,
        interval '48 hours'
    ),
    (
        'shadcn/ui: build your component library',
        'shadcn-ui',
        'https://ui.shadcn.com',
        null,
        'css_enjoyer',
        array['show'],
        6.0,
        interval '52 hours'
    )
) as v(title, slug, url, body, author, tags, score, age)
join users u on u.username = v.author::citext
on conflict (slug) do nothing;

insert into comments (article_id, user_id, parent_id, body, created_at)
select a.id, u.id, null, 'The tag-pill filter working without JavaScript is a nice touch. Most demos skip the no-JS path entirely.', now() - interval '1 hour'
from articles a, users u
where a.slug = 'show-rl-link-board-topcoat' and u.username = 'lurker99'::citext;

insert into comments (article_id, user_id, parent_id, body, created_at)
select a.id, u.id, null, 'Doesn''t the comment tree hit Rust''s "recursion in an async fn requires boxing" error? `view!` needs async.', now() - interval '1 hour'
from articles a, users u
where a.slug = 'show-rl-link-board-topcoat' and u.username = 'async_fan'::citext;

insert into comments (article_id, user_id, parent_id, body, created_at)
select a.id, u.id, parent.id, 'It would, so the recursive call is wrapped in `Box::pin(...).await`. That moves one call to the heap, which is enough to give the compiler a finite size again.', now() - interval '50 minutes'
from articles a
join users u on u.username = 'maintainer'::citext
join comments parent on parent.article_id = a.id and parent.body like 'Doesn''t the comment tree%'
where a.slug = 'show-rl-link-board-topcoat';

insert into comments (article_id, user_id, parent_id, body, created_at)
select a.id, u.id, null, '"Early-stage and experimental" right in the README is refreshingly honest. Curious how the `$()` vocabulary grows from here.', now() - interval '6 hours'
from articles a, users u
where a.slug = 'topcoat-just-shipped' and u.username = 'skeptical_dev'::citext;

update articles a
set comment_count = (select count(*) from comments c where c.article_id = a.id);
