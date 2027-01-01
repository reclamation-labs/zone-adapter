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
| `zone` | Pilots, ships, frequencies, chat, deaths | Matches |
| `fight` | Sides, seats, lives, rounds, goals | Zones, names, chat |
| `referee` | Everything between a pilot's `!queue` and their new rating | Sockets, clocks |
| `engine`, `run` | Sockets, threads, the clock | Rules |

Everything above the last line is a plain state machine: what happened and the time go in, what to do comes out. So a whole evening can be tested without a wait, and a lost datagram is one line in a test.

## Decisions

**A bot, not a plugin.** subgame has no plugins and will get none. Every server of the game has bots, and one dialect of staff commands works on all we know of.

**Two programs.** The rules, the ratings and their safety on disk are Match Engine Server's. The bot keeps nothing on disk and can be replaced at any time. Several zones can share one server.

**Open only after the map.** At the login the zone sends its map, several seconds of it, and every reliable message queues behind it. A bot that greets pilots before would leave them without an answer. So it says that matches are open when the map is there.

**Trades.** When two ships shoot each other, the zone reports two deaths, one after the other. A round therefore ends one second after the shot that decided it. If the winner dies within that second, nobody gets the round.

**Missing, then gone.** A lost connection is common and is no crime. The pilot is out of the round but not of the match. The report says who left for good, and Match Engine decides what that costs.

**Commands are a type of their own.** Private chat is also how staff gives orders: `*setship 1` sent to a pilot moves that pilot. A bot that repeats what was typed, such as `!rank *something`, would hand its rights to anybody. In the code an order and a line of chat are therefore different things, and a line of chat always begins with a letter, a digit or `- `.

**Orders and chat have a pace of their own.** subgame takes any number of staff orders, and throws out who sends more than eight lines of chat in about 1.6 seconds. It counts when it takes a line, not when the line was sent: after a lost datagram it gets everything behind it at once. So a line counts from the moment in which the zone confirmed it. Lines about matches go before answers to questions, or a few pilots with `!help` could make others miss their match. What a whole side should know goes to its frequency, in one line.

**The engine decides what there is.** Events can be lost with a connection, and each program can be started again at any moment. So after each connection the bot asks which matches there are, and compares: what it does not know is cancelled and cleared, what the engine does not know is over, and what should have begun begins. Nobody is moved before the engine has said that the match is on.

**Look, do not only listen.** Pilots can vanish without a goodbye, for example when the zone starts an arena again. Who is not in the list is missing, whatever the zone did or did not say.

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
