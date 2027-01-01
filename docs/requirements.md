# Requirements, and how they are tested

What Zone Adapter must do. The last column names the test, in `tests/`. Tests in `evening.rs` play whole matches: a small zone for tests, the real Match Engine Server and the real program, over the network of this computer.

## Principles

1. **The server stays as it is.** No plugin and no patch. The bot is a pilot with the rights of staff, and its owner lets it in with the lists that the server has for that.
2. **No second set of rules.** Who plays whom, penalties and ratings are Match Engine's. The bot counts what happened and reports it.
3. **Pilots come first.** Whatever breaks, nobody stays stuck in a base, on a frequency or as a spectator, and everybody is told whether a match counts.
4. **A pilot's words are data.** Nothing that somebody types can become a command.

## In the zone

| | Requirement | Test |
| --- | --- | --- |
| Z0 | Plays on subgame and on newer servers, without a setting | `evening::a_duel_on_subgame_has_the_same_end`, live |
| Z1 | Speaks the original protocol with its encryption, as bots do | `reference::the_cipher_is_that_of_the_game`, live |
| Z2 | What is sent arrives once and in order, with 30 % of the datagrams lost, some doubled, and all in the wrong order | `link::everything_arrives_once_and_in_order` |
| Z3 | Datagrams of any content do no harm | `link::nobody_can_stop_it`, `link::messages_in_messages_have_an_end`, `reference::a_strange_map_is_no_problem` |
| Z4 | Answers the zone's question for checksums of settings, map and program | `reference::the_checksums_are_those_of_the_game`. **Not seen live** |
| Z5 | Notices silence and comes back after a lost connection, with longer and longer waits | `link::silence_and_goodbye_are_noticed`, `evening::the_zone_starts_again_and_the_bot_comes_back` |
| Z6 | Goes away for good when the zone does not want it | `evening::a_bot_that_is_not_wanted_goes_away` |
| Z7 | Is never thrown out for saying too much, also with eight pilots and with a connection that stands still every second | `evening::eight_pilots_on_subgame_do_not_get_the_bot_thrown_out`, `referee::a_bad_connection_does_not_get_the_bot_thrown_out`, live |
| Z8 | Keeps up with a zone that never stops sending | `referee::a_busy_zone_does_not_stop_the_bot` |

## Matches

| | Requirement | Test |
| --- | --- | --- |
| M1 | From `!queue` to the new rating, with a ready check, teams, corners and a countdown | `evening::a_duel_from_the_queue_to_the_rating`, `evening::four_against_four_in_one_ship` |
| M2 | Rounds go to the last side flying. Those who shoot each other both lose it | `fight::the_last_side_flying_takes_the_round`, `fight::who_shoot_each_other_both_lose_the_round` |
| M3 | Several lives, goals with a lead, limits of time, more than two sides | `fight::lives_…`, `fight::goals_…`, `fight::time_…`, `fight::many_sides_…`, `evening::goals_decide_powerball` |
| M4 | After a match everybody is back on their frequency, in their ship or watching | `evening::a_duel_from_the_queue_to_the_rating` |
| M5 | Who walks out is missing first and out later. Who comes back plays on from the next round | `evening::who_walks_out_loses_and_who_comes_back_plays_on`, `evening::a_pilot_who_is_gone_for_good_gives_the_match_away` |
| M6 | Nobody plays without a yes, and leaving the arena leaves the queue | `evening::nobody_is_forced_to_play` |
| M7 | Staff, and nobody else, can call a match off | `evening::staff_can_call_a_match_off_and_nobody_else` |
| M8 | Who comes back during a countdown gets to their corner as well, also if the zone drops the first order | `evening::who_comes_back_during_the_countdown_gets_to_the_corner_as_well`, live |
| M9 | No match stays open, however pilots, zone and engine came and went | `referee::a_match_ends_when_zone_and_engine_were_both_restarted`, `referee::a_pilot_who_is_not_there_is_missing_however_they_left`, `referee::no_round_begins_without_an_opponent`, `referee::nobody_can_hold_a_match_for_ever` |
| M10 | Everybody goes home, also when the bot is stopped or was away | `referee::stopping_sends_everybody_home`, `referee::pilots_go_home_when_the_bot_comes_back`, `referee::who_was_away_at_the_start_goes_home_as_well`, live |
| M11 | Who is gone for good is not drawn into the match again | `referee::who_is_gone_is_not_brought_into_the_match` |

## When the match server is away

| | Requirement | Test |
| --- | --- | --- |
| E1 | A match goes on. If its result is lost, pilots are told that it does not count | `evening::a_match_goes_on_while_the_match_server_is_away_and_does_not_count` |
| E2 | Pilots in the queue are put back into it by themselves | `evening::the_match_server_starts_again_and_the_queue_is_still_there` |
| E3 | Places of matches that ended without us are given back | `evening::the_zone_starts_again_and_the_bot_comes_back` |
| E4 | After a lost connection the bot goes by what the engine has: matches begin, go on or end accordingly | `referee::a_match_starts_when_the_answer_to_start_was_lost`, `referee::a_match_that_the_engine_does_not_have_any_more_is_over`, `referee::a_match_that_may_not_start_moves_nobody` |
| E5 | Two matches are never on one field | `referee::two_matches_are_never_on_one_field` |
| E6 | A result that was saved counts, also if the engine stopped before it could say so | `referee::a_result_that_was_counted_by_the_run_before_counts` |
| E7 | Calling off, or stopping the bot, during a ready check leaves nobody in the queue and punishes nobody | `referee::stopping_during_the_ready_check_punishes_nobody`, `referee::staff_can_call_off_a_ready_check` |

## Trust

| | Requirement | Test |
| --- | --- | --- |
| T1 | Only an order of our own reaches the zone as a command | `evening::only_an_order_is_a_command`, `referee::a_bar_in_a_name_is_no_command`, `evening::chat_cannot_hurt_the_bot` |
| T2 | A pilot gets five answers in ten seconds. `!yes`, `!no` and `!back` always work | `evening::chat_cannot_hurt_the_bot` |
| T3 | Secrets come from the environment or a file, and are never shown | `settings::mistakes_are_named`, `settings::check_reads_everything_and_tells_no_secret` |
| T4 | A mistake in the settings is named with its field before the bot starts | `settings::mistakes_are_named` |
| T5 | A crowd that asks for help does not make others miss their match | `referee::chat_of_others_does_not_make_pilots_miss_their_match` |
| T6 | One pilot is one player in any case of their name, and two names are never taken for one | `referee::a_name_in_another_case_is_the_same_player`, `referee::another_name_is_not_the_name_of_staff`, `referee::a_space_at_the_end_does_not_make_staff` |

## Tried by hand

On 2026-12-31 with Match Engine Server 0.2.0 and `examples/evening.rs`, whose pilots are programs, on **subgame2 1.34.14** (under Wine) and on **SubspaceServer .NET**:

- Rated matches of 1v1 with five lives, and of 4v4 to five rounds, one after the other, with a queue in between.
- Ten minutes of 4v4 without a pause on subgame.
- The bot stopped in the middle of a match.
- A pilot who left in the middle of a 4v4.
- The zone killed and started again.
- On subgame: both pilots of a duel gone and back again and again, at different moments.
- On SubspaceServer .NET: Match Engine Server killed during a match.

**Not tried:** goals on a real server, ASSS, Continuum, people, and a connection over the internet.
