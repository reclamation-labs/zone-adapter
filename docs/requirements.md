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
| M5 | Who walks out is missing first and out later. Who comes back plays on from the next round, or at once without rounds | `evening::who_walks_out_loses_and_who_comes_back_plays_on`, `evening::a_pilot_who_is_gone_for_good_gives_the_match_away`, `games::who_is_eliminated_may_leave_and_who_is_missing_plays_on` |
| M6 | Nobody plays without a yes, and leaving the arena leaves the queue | `evening::nobody_is_forced_to_play` |
| M7 | Staff, and nobody else, can call a match off | `evening::staff_can_call_a_match_off_and_nobody_else` |
| M8 | Who comes back during a countdown gets to their corner as well, also if the zone drops the first order | `evening::who_comes_back_during_the_countdown_gets_to_the_corner_as_well`, live |
| M9 | No match stays open, however pilots, zone and engine came and went | `referee::a_match_ends_when_zone_and_engine_were_both_restarted`, `referee::a_pilot_who_is_not_there_is_missing_however_they_left`, `referee::no_round_begins_without_an_opponent`, `referee::nobody_can_hold_a_match_for_ever` |
| M10 | Everybody goes home, also when the bot is stopped or was away | `referee::stopping_sends_everybody_home`, `referee::pilots_go_home_when_the_bot_comes_back`, `referee::who_was_away_at_the_start_goes_home_as_well`, live |
| M11 | Who is gone for good is not drawn into the match again | `referee::who_is_gone_is_not_brought_into_the_match` |

## Ways to win

| | Requirement | Test |
| --- | --- | --- |
| W1 | Kills, with a lead. Shooting a teammate is none | `fight::kills_count_for_the_side` |
| W2 | Elimination: out after so many deaths, the score is the deaths of the others, and it decides when time is up | `fight::elimination_counts_the_deaths_of_the_others`, `fight::time_ends_an_elimination_by_the_score`, live |
| W3 | The last one flying, with places in the order of leaving | `fight::the_last_one_flying_wins_and_the_first_one_out_is_last` |
| W4 | Staff names the winner or a draw, and confirms it within 30 seconds. Nobody else can, and not where the bot counts | `fight::staff_says_who_won`, `games::staff_names_the_winner_and_confirms_it`, `games::staff_can_say_that_it_was_a_draw`, `games::staff_does_not_decide_what_the_bot_can_count`, live |
| W5 | Matches share nothing but the settings | `fight::matches_share_nothing` |
| W6 | A mode that the engine does not have or that does not fit on every field takes nobody in | `games::a_mode_that_does_not_fit_is_closed` |

## Base duels

| | Requirement | Test |
| --- | --- | --- |
| B1 | Without these settings rounds are as in 0.1.0 | The tests of 0.1.0 in `evening` and `fight` |
| B2 | A round is decided after the time that the zone wants. Both sides out in it: nobody gets the round | `fight::a_round_is_decided_as_late_as_the_zone_wants`, `fight::a_side_in_a_safe_zone_is_out`, live |
| B3 | Who is in a safe zone counts as out, but not at the start, and not by old news | `games::a_safe_zone_counts_as_out_after_somebody_left_it`, `games::a_safe_zone_is_forgotten_without_news`, live |
| B4 | Who reaches the start of the others wins the round, if they are in it and came there in it | `fight::the_start_of_the_others_wins_the_round`, `games::who_gets_to_the_start_of_the_others_wins_the_round`, live |
| B5 | A lead to win by | `fight::rounds_can_need_a_lead` |
| B6 | Sides change ends, and rounds go from base to base | `games::rounds_go_from_base_to_base_and_sides_change_ends`, `games::every_base_is_played_from_both_ends`, live |
| B7 | Who is out waits in their place, and comes back on a teammate who is in the round | `fight::a_teammate_brings_back_who_waits`, `games::who_is_out_waits_and_comes_back_on_a_teammate`, `games::who_was_missing_waits_as_well`, live |
| B8 | The bot looks at each pilot in turn, and only for modes that need it | `games::the_bot_looks_at_everybody_who_flies` |
| B9 | Who waits cannot shoot anybody out | `games::who_waits_cannot_shoot_anybody_out` |
| B10 | All of it together over the network, with both ways in which servers open a connection | `evening::a_base_duel_with_places_and_friends` |

## Commands and words

| | Requirement | Test |
| --- | --- | --- |
| C1 | Friends queue as one, are on one side, and leave the queue together | `games::friends_queue_together`, `games::a_friend_who_says_no_takes_the_group_out`, `evening::a_base_duel_with_places_and_friends`, live |
| C2 | Nobody gets into a queue without their own yes | `games::an_invitation_alone_does_nothing` |
| C3 | A group ends when one wants or is gone, and survives a new start of the match server | `games::a_group_ends_when_they_want_or_go`, `games::a_group_is_put_back_into_the_queue_as_one`, `games::who_ungroups_during_the_ready_check_is_not_queued_again` |
| C4 | Words that pilots know from elsewhere work, and the mode is the last one without a word | `games::habits_of_players_are_understood` |
| C5 | `!help` and `!info` say what is true for this zone, in lines that fit | `games::help_and_info_say_what_is_true` |
| C6 | The result names kills, deaths and ratings of all | `games::the_result_has_kills_deaths_and_ratings`, live |
| C7 | A zone has its own words, and none of them is a command | `games::a_zone_can_put_its_own_words_in`, `settings::mistakes_in_bases_and_words_are_named` |

## Pilots who come and go

| | Requirement | Test |
| --- | --- | --- |
| P1 | Nobody can fill the chat or the orders by coming and going | `games::nobody_can_fill_the_chat_by_coming_and_going`, `games::the_arena_hears_who_is_back` |
| P2 | A pilot can come back three times in a match. The fourth absence ends the match for them: as soon as they come back from it, or when `missing_ms` is used up, whichever is first. They hear why. So being away holds it up for `missing_ms` and four seconds after each of three returns at most, 42 seconds with the default. For a whole side it is that much for each of its pilots | `games::who_comes_back_again_and_again_is_gone_at_last`, `games::who_is_out_for_leaving_hears_why`, `games::one_pilot_cannot_hold_up_a_match`, `games::a_whole_side_cannot_hold_up_a_match` |
| P3 | GO! goes before lines to one pilot, and few of those can wait. At most one look around waits | `lines_for_one_do_not_hold_up_a_match` and `one_look_waits_at_most` in `src/run.rs` |
| P4 | Where deaths decide, leaving alive is one. The first lost connection is forgiven | `games::leaving_the_ship_costs_a_life`, `games::leaving_gives_the_others_a_kill`, `games::one_lost_connection_is_forgiven`, `games::nobody_dies_twice_by_leaving`, live |
| P5 | Nobody wins when nobody is there, in whatever order they left. A decided score stays | `games::nobody_wins_when_both_are_gone`, `games::who_is_missing_wins_only_by_coming_back`, `games::a_decided_score_stays`, `games::in_no_game_does_an_absent_side_win`, live |
| P6 | Who is out for good does not win because the others vanish | `games::who_was_shot_out_does_not_win_when_the_last_ones_vanish`, `games::the_last_one_flying_wins_by_coming_back`, `games::nobody_wins_an_elimination_that_everybody_left` |
| P7 | The zone may send somebody to watch who just came and is still loading the arena. That is no death, and they get their ship again | `games::the_zone_may_take_the_ship_of_who_just_came`, live |
| P8 | Who gets no ship from the zone in ten seconds is missing, and the order does not go out without end | `games::who_never_gets_a_ship_is_missing` |
| P9 | An order to watch from the last round does not count as leaving the next one | `games::an_order_to_watch_does_not_last_into_the_next_round` |

## When the match server is away

| | Requirement | Test |
| --- | --- | --- |
| E1 | A match goes on. If its result is lost, pilots are told that it does not count | `evening::a_match_goes_on_while_the_match_server_is_away_and_does_not_count` |
| E2 | Pilots in the queue are put back into it by themselves | `evening::the_match_server_starts_again_and_the_queue_is_still_there` |
| E8 | Who is refused then is told, and is not in the queue | `games::who_is_refused_after_a_new_start_is_not_in_the_queue` |
| E3 | Places of matches that ended without us are given back | `evening::the_zone_starts_again_and_the_bot_comes_back` |
| E4 | After a lost connection the bot goes by what the engine has: matches begin, go on or end accordingly | `referee::a_match_starts_when_the_answer_to_start_was_lost`, `referee::a_match_that_the_engine_does_not_have_any_more_is_over`, `referee::a_match_that_may_not_start_moves_nobody` |
| E5 | Two matches are never on one field | `referee::two_matches_are_never_on_one_field` |
| E6 | A result that was saved counts, also if the engine stopped before it could say so | `referee::a_result_that_was_counted_by_the_run_before_counts` |
| E7 | Calling off, or stopping the bot, during a ready check leaves nobody in the queue and punishes nobody | `referee::stopping_during_the_ready_check_punishes_nobody`, `referee::staff_can_call_off_a_ready_check` |

## Trust

| | Requirement | Test |
| --- | --- | --- |
| T1 | Only an order of our own reaches the zone as a command | `evening::only_an_order_is_a_command`, `referee::a_bar_in_a_name_is_no_command`, `evening::chat_cannot_hurt_the_bot` |
| T2 | A pilot gets five answers in ten seconds, and two of the long ones. `!yes`, `!no` and `!back` always work | `evening::chat_cannot_hurt_the_bot` |
| T3 | Secrets come from the environment or a file, and are never shown | `settings::mistakes_are_named`, `settings::check_reads_everything_and_tells_no_secret` |
| T4 | A mistake in the settings is named with its field before the bot starts. The examples have none | `settings::mistakes_are_named`, `settings::mistakes_in_bases_and_words_are_named`, `settings::the_examples_are_right_and_belong_together` |
| T5 | A crowd that asks for help does not make others miss their match | `referee::chat_of_others_does_not_make_pilots_miss_their_match` |
| T6 | One pilot is one player in any case of their name, and two names are never taken for one | `referee::a_name_in_another_case_is_the_same_player`, `referee::another_name_is_not_the_name_of_staff`, `referee::a_space_at_the_end_does_not_make_staff` |

## The package

`tools/package.sh` refuses to finish if a dependency has no license, if a link in a document leads nowhere, or if a file names a folder of the computer that built it. The release workflow starts both programs out of the package before it adds it to a draft.

## Tried by hand

**0.2.0**, on 2027-01-01 with Match Engine Server 0.2.0 on **SubspaceServer .NET**, with five programs as pilots:

- A base duel of 2v2 with two friends, two bases, changing ends, a place to wait, a return on a teammate, a round won at the start of the others, and one won because the last one hid in a safe zone. In the third round one pilot left their ship and came back: they were put in the place to wait until the round ended, and played the next one.
- A match that staff decided, and an elimination of 2v2.
- An elimination of 1v1, in which one pilot went to watch while alive (a death), came back, lost the connection (forgiven), came back, lost it again (a death) and came back. Then both disconnected, two seconds apart. 30 seconds after the second one the match was called off without a result, and no rating changed. All connections ended with a goodbye, and none by silence.

**0.1.0**, on 2026-12-31 with Match Engine Server 0.2.0 and `examples/evening.rs`, whose pilots are programs, on **subgame2 1.34.14** (under Wine) and on **SubspaceServer .NET**:

- Rated matches of 1v1 with five lives, and of 4v4 to five rounds, one after the other, with a queue in between.
- Ten minutes of 4v4 without a pause on subgame.
- The bot stopped in the middle of a match.
- A pilot who left in the middle of a 4v4.
- The zone killed and started again.
- On subgame: both pilots of a duel gone and back again and again, at different moments.
- On SubspaceServer .NET: Match Engine Server killed during a match.

**Not tried:** the other rules for leaving on a real server, which ran in tests only: in games of kills, in free-for-all, both sides gone in the same moment, the limit of three returns, a ship that the zone never gives, and the limit for lines about one pilot. The Linux package was built, tested and started by the release workflow, but has not been in a zone. Also not tried: what is new in 0.2.0 on subgame, goals, kills and free-for-all on a real server, ASSS, Continuum, people, and a connection over the internet.
