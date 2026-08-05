delete from comments c
using articles a
where c.article_id = a.id
  and a.slug in (
      'show-rl-link-board-topcoat',
      'topcoat-just-shipped',
      'ask-rl-server-rendered-reactivity',
      'tokio-runtime',
      'tailwind-css',
      'shadcn-ui'
  );

delete from articles where slug in (
    'show-rl-link-board-topcoat',
    'topcoat-just-shipped',
    'ask-rl-server-rendered-reactivity',
    'tokio-runtime',
    'tailwind-css',
    'shadcn-ui'
);

delete from users where email like '%@ridgeline.invalid';
