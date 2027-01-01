# Design

```text
 Continuum ──┐                                     ┌── ratings on disk
 Continuum ──┼── zone ══ UDP ══ Zone Adapter ══ TCP ══ Match Engine Server
 Continuum ──┘  (unchanged)      (a bot)               (who plays whom)
```

## Layers

| Module | Knows | Does not know |
| --- | --- | --- |
| `crypt`, `link` | Datagrams, encryption, repeating what was lost | What a message means |
| `zone` | Pilots, ships, frequencies, chat, deaths, places | Matches |
| `fight` | Sides, seats, lives and the score. Each way to win is a file in `fight/` | Zones, names, chat |
| `referee` | Everything between a pilot's `!queue` and their new rating | Sockets, clocks |
| `engine`, `run` | Sockets, threads, the clock | Rules |

Everything above the last line is a plain state machine: what happened and the time go in, what to do comes out. So a whole evening can be tested without a wait, and a lost datagram is one line in a test.

## Decisions

**A bot, not a plugin.** subgame has no plugins and will get none. Every server of the game has bots, and one dialect of staff commands works on all we know of.

**Two programs.** The rules, the ratings and their safety on disk are Match Engine Server's. The bot keeps nothing on disk and can be replaced at any time. Several zones can share one server.

**Open only after the map.** At the login the zone sends its map, several seconds of it, and every reliable message queues behind it. A bot that greets pilots before would leave them without an answer. So it says that matches are open when the map is there.

**A way to win is one file.** Deaths, goals, places, the word of staff and the time go in, and rounds, points, outs and the end come out. That is the trait `Way` in [fight.rs](https://github.com/reclamation-labs/zone-adapter/blob/main/src/fight.rs). Everything around it, from the queue to the rating, is the same for all games. A new way is a new file in `src/fight/`, one line in the list, and its tests. Nothing in there is made for one zone.

**Looking around.** A zone sends a bot the places of ships near the point where it looks, and of the pilot it watches, and of others now and then. So for modes that need places the bot looks at each pilot of a match in turn, four in a second. What is old does not count, and a start counts only for who has been away from it: a late message about the last round decides nothing.

**Friends are a group of the engine.** An invitation does nothing until the other one says `!accept`, and nobody can be invited into a queue that is already waiting. One of them can take all out of the queue. A group is only kept in the bot's memory.

**Staff says it twice.** Where staff names the winner, the bot repeats the whole result as a question, and only `!confirm` makes it count.

**Trades.** When two ships shoot each other, the zone reports two deaths, one after the other. A round therefore ends one second after the shot that decided it, or later if the zone wants. If the winner dies within that second, nobody gets the round.

**Missing, then gone.** A lost connection is common and is no crime. The pilot is out of the round but not of the match. The report says who left for good, and Match Engine decides what that costs.

**Commands are a type of their own.** Private chat is also how staff gives orders: `*setship 1` sent to a pilot moves that pilot. A bot that repeats what was typed, such as `!rank *something`, would hand its rights to anybody. In the code an order and a line of chat are therefore different things, and a line of chat always begins with a letter, a digit or `- `.

**Orders and chat have a pace of their own.** subgame takes any number of staff orders, and throws out who sends more than eight lines of chat in about 1.6 seconds. It counts when it takes a line, not when the line was sent: after a lost datagram it gets everything behind it at once. So a line counts from the moment in which the zone confirmed it. Lines about matches go before answers to questions, or a few pilots with `!help` could make others miss their match. What a whole side should know goes to its frequency, in one line.

**The engine decides what there is.** Events can be lost with a connection, and each program can be started again at any moment. So after each connection the bot asks which matches there are, and compares: what it does not know is cancelled and cleared, what the engine does not know is over, and what should have begun begins. Nobody is moved before the engine has said that the match is on.

**Look, do not only listen.** Pilots can vanish without a goodbye, for example when the zone starts an arena again. Who is not in the list is missing, whatever the zone did or did not say.

**Leaving saves nobody.** Where deaths decide, a pilot could watch for a moment whenever a shot is close. So leaving the ship alive is a death there: a life in elimination, and a kill for each other side in a game of kills. The zone cannot tell a lost connection from a pilot who quits. The first time in a match that somebody vanishes from the arena is forgiven, and every later one counts. Who goes to watch is not forgiven, also if the zone put them there, except in the first five seconds after they came into the arena: zones do that to pilots who are still loading it, and the bot puts them into their ship again. Whom the zone does not give a ship in ten seconds is missing, without a death.

**First who is gone, then who won.** Several pilots can run out of time in the same moment. All of them are marked before anybody looks at the sides, so the order of a list decides nothing. Only sides with somebody who can still play are in the running. In an elimination that means lives. If one such side is left, it wins when somebody of it is there. If all of it is missing, the match waits for them, and if they do not come back there is no result and no rating changes. A score that was decided before stays.

**The noise of one pilot stays small.** What one pilot can cause again and again has a limit: lines to the arena about them, lines to them, orders, and the time for which others wait. The fourth absence ends the match for them: as soon as they come back from it, or when `missing_ms` is used up, whichever is first. Lines for a whole side, such as GO!, go before all others.

**Say it until it is so.** Zones drop orders about somebody who is still loading the arena. The bot looks where pilots are, and puts those who are elsewhere after two seconds into their corner again.

## What subgame does differently

Found out by playing on subgame2 1.34.14. The bot knows subgame by the first point, so there is no setting for it.

| | subgame | SubspaceServer .NET |
| --- | --- | --- |
| Opening | Asks for the time before it gives its key | Gives its key |
| Staff | By the password, `own*staff` | By the group |
| Send to watch | `*spec`, which locks and unlocks in turns. Twice watches without a lock | `*setship 9` |
| Kills | A bot that watches hears of none before `*relkills 1` | Hears of all |
| Back in a ship | On a frequency of the zone's choice | The same |
| Ship changes | Counted, and too many throw the pilot out | Nothing seen |
| Too much chat | The bot is thrown out | The bot is silenced for a minute at a time. `unlimitedchat` prevents it |
| Places of ships | Not tried | Ten times a second near the point of view, every half to three seconds elsewhere. A safe zone is told to everybody at once |
