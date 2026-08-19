-- votes are rows from here on. the seeded scores were invented numbers with no
-- voters behind them, so once the votes table is the source of truth they have
-- to be backed by real rows or dropped. the demo accounts supply them: the
-- highest-ranked seeded article gets the most voters, preserving the order of
-- the demo front page at a smaller magnitude.
with ranked as (
    select a.id, row_number() over (order by a.score desc, a.id) as rank
    from articles a
    join users u on u.id = a.submitted_by
    where u.email like '%@ridgeline.invalid'
),
voters as (
    select id, row_number() over (order by id) as seat
    from users
    where email like '%@ridgeline.invalid'
)
insert into votes (user_id, article_id, value)
select voters.id, ranked.id, 1
from ranked
join voters on voters.seat <= 8 - ranked.rank
on conflict (user_id, article_id) do nothing;

-- recompute every article from its rows, so no invented score survives
update articles a
set score = t.score, vote_count = t.vote_count
from (
    select a2.id,
           coalesce(sum(v.value), 0)::double precision as score,
           count(v.*)::int as vote_count
    from articles a2
    left join votes v on v.article_id = a2.id
    group by a2.id
) t
where t.id = a.id;
