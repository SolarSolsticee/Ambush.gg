# Ambush.GG

A small native companion for League of Legends: player lookup and an in-game strip with gold difference
and objective timers. One Rust program drawn by the Windows compositor. No browser engine and no account; only the tier list needs a (free) Riot key.

## Using it

Run `Ambush.GG-Setup.exe` from the [releases](https://github.com/SolarSolsticee/Ambush.gg/releases/latest). It installs for you alone, without
administrator rights, and starts the app. It is not signed, so Windows may ask first: *More info*, then *Run anyway*. Remove it like any other app
under *Settings → Apps*. The setup is the same program as `ambush.exe`; that one also runs from any folder without being installed.

**Updates**: an installed copy asks GitHub for a new version when it starts and every six hours, checks its SHA-256, and changes over once the window is closed
and no game is running. It also looks when the window is opened again after a while.
*Settings* shows the version, looks at once if asked, and says what went wrong if it did; *Update ready* at the top restarts into the new one. Loose copies are not updated.

Closing the window keeps it in the tray, so the overlay works; quit it from the tray icon.
`ambush.exe --tray` starts it without the window.

The first start puts *Ambush.GG* into the Start menu, so Windows search finds it. *Settings → Show in Windows search* takes the entry away again.

| | |
|---|---|
| **Players** | Type `Name#TAG`. Needs the League client open and signed in; finds players of your own region. |
| | Every match has a score. Click one for the scoreboard and the gold graph with dragons, Baron and towers. *Analysis* takes one player apart, also against their lane opponent and what is usual for them; *Timeline* lists every kill and objective. |
| | *Champions* shows win rate, KDA and CS per champion. *Teammates* shows whom they play with and how often they win together. *Compare* puts two players side by side. |
| **Friends** | Who is in a game, with which champion and for how long. Refreshes every ten seconds. Click one who is playing to see both teams with ranks (needs a Riot key). |
| | *Live game* on any profile does the same for that player. Players who hide their name stay hidden. |
| **Champions** | Every champion, with its usual roles, win rate and games. Type to find one (Enter opens the first), or choose a role. A champion's page shows each role it is played in; click one for the runes, spells, items and matchups there. |
| **Tier list** | Win, pick and ban rates that Ambush.GG counts itself. Needs an invite or a Riot key, see below. Click a champion for runes, spells, items and matchups. |
| **Live game** | In champion select: how to build your pick, and *Use* puts the runes into the client (only the page named Ambush.GG is ever replaced). In a match: both teams, lane by lane, with recent form and who is off their usual role or champion. Players of a team who share three or more of their latest matches are marked as a duo, two as a likely one. |
| **Overlay** | Shows by itself during a game. Hold Tab for the gold difference of every lane, below the strip or on the game's own scoreboard. *Settings → Move* to place both. Shift+Tab opens both teams on top of the game, to look anybody up. When the match is over, its analysis opens by itself. |

Keys: `Ctrl+L` search, `Ctrl+1` to `Ctrl+6` pages, `F5` refresh, `Esc` back. *Settings → Patch notes* lists what changed in every version.

League has to run in **Borderless** or **Windowed** mode, because nothing can lie on top of exclusive fullscreen.

## Movement

*Settings → Movement*: playful (things rise to the pointer, give way and spring back) or calm (no bounces), in three speeds.
With *Animation effects* off in Windows, everything arrives at once. The compositor does the moving; the program sleeps in between.

## What the numbers mean

- **Gold** is the full price of the items each player carries. The game does not reveal anybody's unspent gold,
  so this is an estimate that jumps when people shop.
- **Timers** come from announced kills plus fixed respawn times, set at the top of `src/live.rs`. If a patch changes them, change them there.
  They are shown on Summoner's Rift (mode `CLASSIC`) only; Swiftplay has other times.
- **The score** of a match, nought to ten, is Ambush.GG's own recipe and only compares the ten players of that one match: KDA 28 %, part in kills 22,
  damage dealt or taken 20, gold 12, vision 10, objectives 8, and a little for winning. MVP is the best of the winners, ACE the best of the others.
- Enemy ultimates and summoner spells are **not** tracked. Riot forbids it.

## The tier list and live games

Nobody gives out finished win rates for free, so Ambush.GG counts them: ranked Solo games of the current patch in your region, through Riot's official API.

**Emerald+**, **Diamond 4+**, **Diamond 2+** and **Master+** can be chosen above the tier list and every build. Each is that rank and everything above.
A match belongs to the rank of the player it was found through; ranked games pair similar ranks, but not always equal ones.
With a key of your own the app counts only while it runs, and only the ranks you chose and above.

There are two ways in, both under *Settings*:

- **A group invite.** A link from whoever runs the relay of your group, see below. Nothing else is needed.
- **A Riot key of your own.** Sign in at https://developer.riotgames.com and copy one. A development key ends after 24 hours; for
  one that lasts, choose *Register Product* → *Personal API Key*.

Both are encrypted for your Windows account and kept in `%LOCALAPPDATA%\Ambush.GG`.

A personal key allows 100 requests in two minutes. Counting uses up to 80 of them, which makes roughly 2,300 matches an hour;
the rest is kept free for looking at live games. What was counted is kept, and
starts over with every patch. A champion is listed after 20 games in a role. The tier comes from the win rate, pulled
towards 50 % while there are few games: S from 52.5 %, A 51 %, B 49.5 %, C 48 %.

## Sharing with friends: the relay

Riot does not allow a key inside a program that is given to others. So `relay/` holds a small server for Cloudflare's free plan that keeps the key and answers only people with the code.
**It works on its own: nobody's PC has to be on.** It

- counts ranked matches day and night, for the tier list and the builds;
- passes on three questions (an account, a running game, a rank), remembers the answers for a while, and stays below Riot's limits
  for everybody together.

      powershell -ExecutionPolicy Bypass -File relay\setup.ps1

This needs Node.js and a free Cloudflare account. For a region other than NA change `REGION` in `relay\wrangler.toml` first. It
prints one invite link for you and your friends, also kept in `relay\link.json`. A list shows up once it has 300 matches, which takes an hour or more.

The app used to be called AM-BUSH; the relay keeps that name in its address and header, so that running ones go on working.

`-NewInvite` makes a new link and ends the old one; `-NewKey` changes the Riot key. A personal key is meant for a small private
group: do not post the link or the app in public. `node tools/relay-test.mjs` checks the relay without Cloudflare.

## A shared match history (optional)

The client only gives out the latest 20 matches of a player. With a free [Supabase](https://supabase.com) project the relay pools
what everybody's app has seen, which feeds the *Champions* numbers. The tables are in `supabase/migrations`:

    npx supabase login
    npx supabase link --project-ref <ref>
    npx supabase db push
    powershell -ExecutionPolicy Bypass -File relay\setup.ps1 -Database https://<ref>.supabase.co

Only the relay talks to the database, with the project's secret key; the app has none, and the public roles have no rights. Anybody
with the invite can see the pooled matches. *Settings → Share match histories* switches it off for one app. Only players somebody
looks up are shared, not everyone who happens to be in a game. The relay also keeps a copy of the tier list of every patch there.

## Champion statistics

The client only gives out the latest 20 matches of a player. Ambush.GG writes down what it sees in `%LOCALAPPDATA%\Ambush.GG\games`
(up to 1,000 matches each), so the numbers get better the more often somebody is looked up.

## Where the data comes from

- the League client's local interface (rank, matches). Riot tolerates but does not support it, so a client update can break lookup;
- the game's Live Client Data API on `127.0.0.1:2999`;
- Data Dragon for names, prices and pictures, kept in `%LOCALAPPDATA%\Ambush.GG`.

Ambush.GG reads no game memory and injects nothing. Riot asks makers of any tool that serves players to register it at
https://developer.riotgames.com. Do that before giving Ambush.GG to others.

## Building

    cargo build --release      target\release\ambush.exe
    cargo test --workspace

To release: raise `version` in `Cargo.toml`, build once, commit, and push a tag with the same number (`git tag v1.1`, `git push origin main v1.1`).
GitHub then tests, builds and publishes the setup (`.github/workflows/release.yml`).

`tools/mock.mjs` pretends to be the client and a running game, for working on Ambush.GG without League.

Drawing, springs and colours come from [Smooth](https://github.com/fursonek/smooth); see `vendor/README.md`.

Ambush.GG isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in
producing or managing Riot Games properties. Riot Games and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
