# Settings

One JSON file. A field that does not exist, or has a wrong value, is named and the bot does not start. [examples/adapter.json](../examples/adapter.json) is a small one, and [examples](../examples) has one for each kind of game. Tests keep them right.

## `zone`

| Field | |
| --- | --- |
| `address` | Where the zone is, such as `127.0.0.1:5000` |
| `name` | The name of the bot, up to 19 letters |
| `password` | `{"env": "NAME"}` or `{"file": "PATH"}`, relative to the settings file. Never the password itself |
| `arena` | The arena. Without it, the first public one that the zone chooses |
| `create` | `true` creates the name if the zone does not know it. Default `false` |

## `match_engine`

| Field | |
| --- | --- |
| `address` | Of Match Engine Server |
| `token` | Like `password` |
| `server` | The `server` of our `places` in its settings. Several zones can share one Match Engine Server, each with a name of its own |
| `arena` | The `arena` of those places. Default: the arena of the zone, or `public` |

## `fields`

Where matches are played. The name of each is the `slot` of a place in Match Engine Server; have the same ones on both sides.

```json
"fields": { "1": { "teams": [100, 101], "spawns": [[300, 300], [360, 300]] } }
```

`teams` are the frequencies of the sides, from 0 to 9999, each used once in the whole file. `spawns` is where each side starts, in tiles from 1 to 1022. Choose frequencies that pilots do not use otherwise.

A field can have several bases. The rounds of a match go from one to the next, and the next match on this field begins where the last one stopped:

```json
"fields": { "1": { "teams": [100, 101], "bases": [
  { "name": "Canyon", "spawns": [[200, 300], [330, 300]], "waits": [[40, 40], [60, 40]] },
  { "name": "Harbor", "spawns": [[500, 300], [620, 340]], "waits": [[40, 40], [60, 40]] }
] } }
```

`name` is what pilots see, up to 24 letters. `waits` is where those wait who are out, for each side, and only needed for `"dead": "wait"`. A field without `bases` can have `waits` beside its `spawns`.

The match server may put any mode on any field. So every field needs as many teams as the mode with the most sides. Modes that do not fit are closed.

## `modes`

What pilots can queue for.

| Field | |
| --- | --- |
| `format` | The name in Match Engine Server. Each one once |
| `names` | What pilots type after `!queue`. The first one is shown. Default: the format |
| `win` | See below |
| `ship` | From 1 to 8, if everybody has to fly the same. Without it, everybody keeps theirs |
| `round_minutes`, `match_minutes` | Optional, from 1 to 600. Then the side with more lives left takes the round, and the side that is ahead the match. `round_minutes` is for modes with rounds only |

### `win`

One of these five. All of them work with any number of sides.

| | Won by |
| --- | --- |
| `{"rounds": 5}` | The first side with five rounds. A round goes to the last side with somebody flying |
| `{"goals": 7}` | The first side with seven goals. The arena may then have one field only |
| `{"kills": 20}` | The first side with 20 kills. Everybody always comes back. Who leaves alive gives a kill to each other side |
| `{"elimination": 10}` | The last side with somebody left. Everybody is out at ten deaths, and leaving alive is one. With two sides the score is the deaths of the other one, and with more it is the kills. At the end of `match_minutes` the score decides |
| `"staff"` | Whom staff names, with `!winner Name` or `!draw Name` and then `!confirm` within 30 seconds. It cannot go with `match_minutes` |

In `kills` and `elimination` the first lost connection of a pilot in a match is forgiven. Every later one, and each time they go to watch, counts as a death. Watching is no death in the first five seconds after a pilot came into the arena, because zones send pilots to watch while they still load it.

`"ahead": 2` beside `rounds`, `goals` or `kills` asks for a lead of two as well. Default 1.

Rounds have more settings. Without them they are as plain as above:

| Field | Default | |
| --- | --- | --- |
| `lives` | 1 | Of everybody in a round |
| `decide_ms` | 1000 | From the moment in which one side is out to the end of the round, up to 10000. If the last ones of the other side are out as well by then, nobody gets the round |
| `swap_sides` | `false` | Sides change ends, so that each base is played from both ends. With an even number of bases they stay for one round after each time through the list |
| `safe_is_out` | `false` | Who is in a safe zone counts as out while they are in there. It counts from the first time they left it in this round, so the start may be a safe zone |
| `reach_tiles` | none | From 1 to 100. Who comes so near to the start of another side wins the round |
| `dead` | `"watch"` | `"wait"` puts who is out into the `waits` of the base, in a ship. They are back in the round when they attach to a teammate who is still in it. **They can shoot from there, so `waits` has to be a closed area** out of reach of the base. The bot does not count a death by somebody who waits, and puts the one who was shot back at their start |

`safe_is_out` and `reach_tiles` need a zone that tells the bot where ships are. If it hears nothing for 15 seconds of a match, it says so in its log, and both do nothing. What it heard more than five seconds ago does not count.

## `texts`

The words of your zone. All of it is optional. A line has up to 200 letters.

| Field | |
| --- | --- |
| `name` | Of your league, as in "Base Duel League: 1v1, 2v2". Default `Matches` |
| `greeting` | To the arena when the bot opens |
| `welcome` | To a pilot who comes into the arena, once in an hour |
| `info` | Up to ten lines for `!info`, in place of ours, which explain the mode from its settings |

These lines are chat like any other: a line that begins with the sign of a command is shown, and not carried out.

## The rest

| Field | Default | |
| --- | --- | --- |
| `staff` | none | Names that may use `!stop`, `!winner`, `!draw` and `!confirm` |
| `ready_check` | `true` | `false` takes a place in the queue for a yes |
| `countdown_s` | 5 | 1 to 30 |
| `pause_ms` | 3000 | Between rounds |
| `respawn_ms` | 3000 | How long the zone keeps a ship out after a death (`EnterDelay`). For modes where pilots come back, or wait in a ship |
| `missing_ms` | 30000 | How long a pilot may be missing in one match, all times together. They can come back three times. The fourth absence ends the match for them: as soon as they come back from it, or when `missing_ms` is used up, whichever is first. |
| `chat_limit` | 8 | How many lines of chat the zone takes at once, `QuickMessageLimit` on subgame. The bot stays below it |
| `lines_per_s` | 30 | Orders and lines for the arena in a second. subgame does not limit those |
