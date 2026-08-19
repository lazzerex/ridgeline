delete from votes v
using users u
where v.user_id = u.id and u.email like '%@ridgeline.invalid';

-- restores the invented seed scores. articles created after the seed keep
-- whatever their remaining votes add up to, which for them is correct.
update articles a
set score = seed.score, vote_count = seed.score::int
from (values
    ('show-rl-link-board-topcoat',        18.0),
    ('topcoat-just-shipped',              42.0),
    ('ask-rl-server-rendered-reactivity', 27.0),
    ('tokio-runtime',                     31.0),
    ('tailwind-css',                       9.0),
    ('shadcn-ui',                          6.0)
) as seed(slug, score)
where a.slug = seed.slug;
