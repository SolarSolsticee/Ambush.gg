-- What a group shares. Only the relay reads and writes here, with the project's secret key (service_role).
-- The app has no key for this, and the public roles get nothing: no grants, and row level security without a policy.

create table public.players (
  puuid uuid primary key,
  name text not null check (char_length(name) between 1 and 40),
  tag text not null check (char_length(tag) between 1 and 10),
  region text not null check (region ~ '^[A-Z0-9]{2,5}$'),
  updated_at timestamptz not null default now()
);

-- One player's side of one match.
create table public.matches (
  puuid uuid not null references public.players (puuid) on delete cascade,
  id bigint not null check (id > 0),
  played_at timestamptz not null,
  champion integer not null,
  queue integer not null,
  win boolean not null,
  kills smallint not null,
  deaths smallint not null,
  assists smallint not null,
  cs smallint not null,
  seconds integer not null,
  primary key (puuid, id)
);
create index matches_newest on public.matches (puuid, played_at desc);

-- A copy of the relay's tier lists for every patch, renewed a few times a day.
create table public.tier_lists (
  patch text not null,
  region text not null,
  -- The lowest rank in it: "diamond4" is Diamond 4 and everything above.
  rank text not null check (rank in ('emerald', 'diamond4', 'diamond2', 'master')),
  matches integer not null,
  data jsonb not null,
  updated_at timestamptz not null default now(),
  primary key (patch, region, rank)
);

alter table public.players enable row level security;
alter table public.matches enable row level security;
alter table public.tier_lists enable row level security;
revoke all on public.players, public.matches, public.tier_lists from public, anon, authenticated;
grant select, insert, update, delete on public.players, public.matches, public.tier_lists to service_role;

-- Adds what one app has seen of a player and gives back what everybody has seen: the latest 1,000.
-- A match is [id, milliseconds since 1970, champion, queue, won (0 or 1), kills, deaths, assists, cs, seconds].
create function public.share_matches(who uuid, player_name text, player_tag text, player_region text, games jsonb)
returns jsonb
language plpgsql
security invoker
set search_path = ''
as $$
begin
  insert into public.players as p (puuid, name, tag, region)
  values (who, player_name, player_tag, player_region)
  on conflict (puuid) do update set name = excluded.name, tag = excluded.tag, region = excluded.region, updated_at = now()
  where (p.name, p.tag, p.region) is distinct from (excluded.name, excluded.tag, excluded.region);

  insert into public.matches
  select who, (g ->> 0)::bigint, to_timestamp((g ->> 1)::bigint / 1000.0), (g ->> 2)::integer, (g ->> 3)::integer, (g ->> 4) = '1',
    (g ->> 5)::smallint, (g ->> 6)::smallint, (g ->> 7)::smallint, (g ->> 8)::smallint, (g ->> 9)::integer
  from jsonb_array_elements(games) as g
  on conflict do nothing;

  return coalesce((
    select jsonb_agg(jsonb_build_array(m.id, (extract(epoch from m.played_at) * 1000)::bigint, m.champion, m.queue, m.win::integer, m.kills, m.deaths, m.assists, m.cs, m.seconds) order by m.played_at desc)
    from (select * from public.matches where puuid = who order by played_at desc limit 1000) as m
  ), '[]'::jsonb);
end;
$$;
revoke execute on function public.share_matches from public, anon, authenticated;
grant execute on function public.share_matches to service_role;
