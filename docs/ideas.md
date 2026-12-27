# Idea backlog

Ideas from design sessions on keeping the spirit of the original game while
making it more modern and more fun. This file is a backlog, not a
specification. An idea becomes work only when an issue is opened for it
(`AGENTS.md` §7), and an engine or format change also needs the
specification (and, when it crosses components, an ADR).

Ideas are grouped by what they need:

| Group | Needs | Status |
|-------|-------|--------|
| [A. Scenario content](#a-scenario-content-core-patterns) | Only scenario JSON: stats, items, actions, and events (the core patterns of [`scenario-patterns.md`](scenario-patterns.md)) | Ready to pick up |
| [B. Tags, statuses, and the feed](#b-tags-statuses-and-the-feed-adr-0003) | Tags, statuses, feed | Implemented ([ADR-0003](adr/0003-format-v2-feed-statuses-tags.md)); `outrage_bubble` uses them (#88). Their limits are solved by outcomes, decks, item effects, and event memory ([ADR-0004](adr/0004-format-v3-outcomes-decks-item-effects.md)), used since #140 |
| [C. Presentation and tooling](#c-presentation-and-tooling) | Adapters only (web, CLI), no format change | After the web MVP (#24) |
| [D. Ambitious ideas](#d-ambitious-ideas) | New engine concepts or architecture | Tracked only, not planned |

All names, brands, and products in scenarios must be invented
(`outrage_bubble` uses "Urlami" for its social network). Satire targets
behaviors (consumerism, outrage, appearances), never ethnic or social
groups.

## What to keep from the spirit of the original

- Provincial life, adolescence, and social status: wanting to look cool with
  little money and too many rules.
- Satire of consumerism: then brands and the scooter, now drops, collabs, and
  followers.
- Comic failure: losing should be funny, not frustrating.
- Scarce resources that compete: money, school, reputation.

## A. Scenario content (core patterns)

These use the patterns in [`scenario-patterns.md`](scenario-patterns.md) and
need no engine change.

### Mechanics expressible today

| Idea | Pattern |
|------|---------|
| **Cognitive dissonance meter.** Contradictory actions ("taxes are theft" and "the town must pave everything for free") each raise a hidden belief stat. A dissonance stat rises when opposite beliefs are both high. Above 80, a forced choice sends the character to the bar for a "reset" turn. | Hidden stats + forced choice |
| **Skill tree ("University of Life").** Reaching a threshold of a stat sets a perk flag (`probability: 1` event). Perks unlock actions or variants of actions. Passive perks that change probabilities need statuses. | Hidden flags |
| **The rival who remembers.** A fact-checking grandchild: blocking them sets a counter, and they come back with a new account after N days. Ignoring them raises a hidden "showed the screenshot to grandma" stat. | Countdown + hidden stat |
| **Seven-minute voice messages.** A reaction with a length choice: longer messages give more fervor, but past three minutes a chance event says nobody listened. | Chance after an action |
| **The fake-grandchild scam.** The higher the fervor, the more likely a "new number, I need 400 €" event. Credulity backfires. | Event conditioned on a stat |
| **One-star reviews.** Venting on the trattoria with a QR-code menu. At the end of the month the owner recognizes you at the bar. | Day-counted countdown |
| **Digital chain letter.** Forwarding grows the bubble, and breaking the chain gives a self-inflicted bad-luck flag for 5 days. | Countdown |
| **Condominium group chat.** A second source of forced choices ("who left the bike in the hall???"). Local consensus against peace with the neighbours. | Forced choice |
| **Weekly cycle.** Saturday night unlocks the club, and Sunday lunch at the grandparents' is a source of cash. | Cycle |
| **Multiple endings.** For example: neighbourhood influencer, failed the year, rider for life, promoted but uncool. | Narrative + compound ending |

### A modern "Tabboz 2026" scenario

A 17-year-old in the provinces today, the Gen Z counterpart of
`outrage_bubble`:

- The scooter becomes the **microcar**: very high status, 45 km/h on the ring
  road, and an event where cyclists in lycra overtake you (the same cyclists
  annoy the protagonist of `outrage_bubble`).
- Phone credit becomes **battery and data**: the battery drains every turn,
  no battery means no stories, and a power bank is an item.
- Pocket money arrives through an app. **Grandma's Sunday lunch** is the
  other source of cash.
- **The electronic register betrays you.** The real grade is a hidden stat,
  and a "mum opened the app" event forces you to pick an excuse.
- **Online cool against IRL cool.** Two stats in tension: posting all day
  costs presence at the hangout spot.
- **Sneaker drop.** A time window to buy and resell, or be stuck with the
  box.
- **Viral story.** Every post has a chance to blow up or to be cringe.
- **Read and not answered.** The crush as a timed state. Every turn without a
  reply lowers mood and raises the temptation of a second message, which is
  always the wrong move.
- **AI homework.** Faster than studying, but it builds a hidden bluff debt
  that a surprise oral exam collects.
- **School-work placement.** A 10-day arc of absurd actions ("sort the paper
  clips by colour").
- **Satire targets:** trading-course gurus, dropshipping, mental coaches,
  energy drinks, scam collabs, loot boxes, school trips.

## B. Tags, statuses, and the feed (ADR-0003)

The easy, high-impact engine work. Decisions are in
[ADR-0003](adr/0003-format-v2-feed-statuses-tags.md).

`outrage_bubble` now ships the feed, the profile, the shadowban, the trends of
the day, and the perks. The limits found while writing it (an action with
several weighted outcomes, an event deck without repeats, losing an item)
are solved by outcomes, decks, item effects, and event memory
([ADR-0004](adr/0004-format-v3-outcomes-decks-item-effects.md), #109), and
`outrage_bubble` uses them (#140): the parking fine and the tow truck are
outcomes of the parking actions, the street surprises and the encounters are
decks with `once` and `cooldown` members, shares can go viral or flop, and
cars can be towed, seized, or sold.

Content examples:

- **Algorithmic feed instead of a static menu.** Each turn the screen shows a
  feed of 3 randomly dealt posts. Example card: a post about cricket-flour
  food, with reactions like "Rage" (caps-lock comment: `+15` fervor, `-5`
  sanity), "Share" (repost with a grainy cartoon GIF: `+20` consensus among
  pensioners), and "Ignore" (scroll on: engagement drops, `-5` followers).
- **The algorithm profiles you.** Angry reactions raise a hidden profile
  stat, and card weight modifiers read it. Polarizing posts become more
  frequent, the bubble narrows, and the ban risk grows.
- **Radicalization you can see.** The feed shifts from recipes and weather to
  traffic-light conspiracies, and finally only your own old posts reshared
  by yourself: an ending by loneliness.
- **Shadowban.** Overdoing spam or fake news applies a 3-step status that
  scales the positive deltas of online actions to `0%`. The countermeasure is buying a
  fake account for 50 € of pension, which clears the status but resets
  followers to 0.
- **Trend of the day.** An event at the start of each day applies a 1-day
  status. Monday: an EU directive on boiler colours doubles the followers
  from anti-Brussels actions. Wednesday: a regional train strike, so the SUV
  costs no sanity (negative sanity deltas scaled to `0%`). Friday: a hacker attack on the
  pension servers delays the pension by 2 turns (a countdown), so you bet
  at the bar to get by.
- **Passive perks.** "YouTube PhD" (level 1): your comments with grainy video
  links can't be removed. "Quantum parker" (level 2): the parking-fine event
  is 40% less likely. "And what about the others?" (level 3, ultimate):
  instantly ends any verbal clash with relatives or rivals.
- **Drip score** (Tabboz 2026). Outfit slots whose value depends on the trend
  of the day: the same bag is worth 100 on Monday and is cringe by Thursday.
  Partly expressible with statuses that scale the positive deltas of tagged
  actions.

## C. Presentation and tooling

No format change. They live in the adapters and read data the core already
returns.

- **End-of-game "Wrapped".** A yearly-recap style summary computed from the
  trajectory ("You shared 47 fake news. You are in the top 3% of the most
  outraged pensioners."). It can be a shareable card in the web game.
- **Daily challenge.** The same seed for everyone each day. A run is shared
  as its action list, and anyone can verify the score by replaying it,
  because trajectories are deterministic.
- **Theatrical replay.** A saved trajectory read back as a story, one line of
  "local news" per turn.
- **Beat the AI.** On the same seed, compare your score with the trained
  agent's (after P6).
- **Shorter CLI menus with a feed.** List only the reactions of the cards
  in the feed (noted in ADR-0003).

## D. Ambitious ideas

Tracked so they're not lost. Each needs its own design, and most need an
ADR, before any issue.

- **Characters with memory.** Non-player characters (the crush, the best
  friend, the rival) as entities with their own state and history, instead of
  one stat each.
- **Native dialogues and ending texts.** Today they're simulated with stats
  and events (narrative ending pattern).
- **Hot-seat two-player mode.** Sunday lunch as a turn-based debate on one
  screen: the grandfather's cards against the grandchild's ("Ok boomer").
  Deterministic as two interleaved action sequences, but it needs a
  multi-agent step.
- **Inheritance between runs.** The ending of a Tabboz 2026 run becomes the
  initial state of an `outrage_bubble` run almost thirty years later ("You
  became the outraged dad. What an arc."). It needs a contract for passing
  state between scenarios.
- **"Generations" anthology.** 1997 (tabboz), 2026 (Gen Z), and
  `outrage_bubble` (45 years old) as one universe with shared characters and
  crossover events. Mostly content, but cross-scenario references need
  design.
- **The recommender is a real AI.** Train an agent that chooses which cards
  to show the player to maximize engagement, so the recommender becomes
  satire of itself. In the canonical game the deal must stay a core rule
  (ADR-0003), so this needs either a separate experimental mode or a policy
  frozen into scenario weight tables.
- **Mini-games.** For example a briscola card game at the bar, whose wins
  give offline consensus (useful during a shadowban). A deck inside the deck.
- **Achievements in the scenario.** "Parked in double file 30 days in a
  row", "Never verified a source". Conditions over the whole trajectory need
  history in the core, or a declarative `achievements` section evaluated by
  the core.
- **Linear and formula-based weights.** Card weight `+= k × stat`, or a small
  expression language. Rejected for card weights in ADR-0003, and could be revisited if
  `weight_modifiers` prove too coarse.
- **Real-time multiplayer.** Out of scope for a static, backend-free web game
  (ADR-0001).
