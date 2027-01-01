# Settings

One JSON file. A field that does not exist, or has a wrong value, is named and the bot does not start. [examples/adapter.json](../examples/adapter.json) is complete, and a test keeps it right.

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

## `modes`

What pilots can queue for.

| Field | |
| --- | --- |
| `format` | The name in Match Engine Server. Each one once |
| `names` | What pilots type after `!queue`. The first one is shown. Default: the format |
| `win` | See below |
| `ship` | From 1 to 8, if everybody has to fly the same. Without it, everybody keeps theirs |
| `round_minutes`, `match_minutes` | Optional, from 1 to 600. Then the side with more lives left takes the round, and the side that is ahead the match |

`"win": {"rounds": 5}` is first to five rounds. A round goes to the last side with somebody flying. `"lives": 5` gives everybody five lives in a round; default 1. When both sides lose their last ship within a second, nobody gets the round.

`"win": {"goals": 7, "ahead": 2}` is first to seven goals and two ahead. The arena may then have one field only.

## The rest

| Field | Default | |
| --- | --- | --- |
| `staff` | none | Names that may use `!stop` |
| `ready_check` | `true` | `false` takes a place in the queue for a yes |
| `countdown_s` | 5 | 1 to 30 |
| `pause_ms` | 3000 | Between rounds |
| `respawn_ms` | 3000 | How long the zone keeps a ship out after a death (`EnterDelay`). Only for modes with lives |
| `missing_ms` | 30000 | How long a pilot may be missing in one match, all times together |
| `chat_limit` | 8 | How many lines of chat the zone takes at once, `QuickMessageLimit` on subgame. The bot stays below it |
| `lines_per_s` | 30 | Orders and lines for the arena in a second. subgame does not limit those |
