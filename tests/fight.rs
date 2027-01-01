// SPDX-License-Identifier: MIT

//! The course of a match, without a zone.

use zone_adapter::fight::{Fight, Outcome, Step, TRADE_MS};
use zone_adapter::settings::Win;

fn rounds(to: u32, lives: u32, sizes: &[usize]) -> Fight {
    let mut fight = Fight::new(Win::Rounds { to, lives }, sizes, None, None);
    fight.begin(0);
    fight
}

fn outcome(ranks: &[u32], margin: f64) -> Outcome {
    Outcome {
        ranks: ranks.to_vec(),
        margin,
    }
}

#[test]
fn the_last_side_flying_takes_the_round() {
    let mut fight = rounds(2, 1, &[2, 2]);
    let out = |side, seat| vec![Step::Out { side, seat }];
    assert_eq!(fight.died((0, 0), Some((1, 0)), 1_000), out(0, 0));
    assert_eq!(fight.died((0, 0), Some((1, 0)), 1_100), [], "dead already");
    assert_eq!(fight.died((0, 1), Some((1, 0)), 2_000), out(0, 1));
    // Not at once: the last shot of the other side may still hit.
    assert_eq!(fight.tick(2_000 + TRADE_MS - 1), []);
    let won = [Step::Round { winner: Some(1) }];
    assert_eq!(fight.tick(2_000 + TRADE_MS), won);
    assert_eq!(
        fight.died((1, 1), Some((0, 0)), 3_100),
        [],
        "between rounds"
    );
    fight.begin(6_000);
    fight.died((0, 0), None, 7_000);
    fight.died((0, 1), Some((1, 1)), 7_000);
    let end = [Step::Round { winner: Some(1) }, Step::Over];
    assert_eq!(fight.tick(8_000), end);
    assert_eq!(fight.outcome(), outcome(&[2, 1], 1.0));
    assert_eq!(fight.sides[1][0].kills, 2);
}

#[test]
fn who_shoot_each_other_both_lose_the_round() {
    let mut fight = rounds(1, 1, &[1, 1]);
    fight.died((0, 0), Some((1, 0)), 100);
    fight.died((1, 0), Some((0, 0)), 100 + TRADE_MS - 1);
    assert_eq!(fight.tick(100 + TRADE_MS), [Step::Round { winner: None }]);
    assert_eq!(fight.score, [0, 0]);
    assert_eq!((fight.sides[0][0].kills, fight.sides[1][0].kills), (1, 1));
}

#[test]
fn lives_bring_pilots_back_and_deaths_say_how_clear_it_was() {
    let mut fight = rounds(1, 3, &[1, 1]);
    let again = [Step::Again { side: 0, seat: 0 }];
    assert_eq!(fight.died((0, 0), Some((1, 0)), 1), again);
    fight.died((1, 0), Some((0, 0)), 2);
    assert_eq!(fight.died((0, 0), Some((1, 0)), 3), again);
    assert_eq!(
        fight.died((0, 0), Some((1, 0)), 4),
        [Step::Out { side: 0, seat: 0 }]
    );
    assert_eq!(
        fight.tick(5_000),
        [Step::Round { winner: Some(1) }, Step::Over]
    );
    assert_eq!(fight.outcome(), outcome(&[2, 1], 0.667));
}

#[test]
fn a_shot_in_the_back_costs_a_life_and_is_no_kill() {
    let mut fight = rounds(1, 2, &[2, 2]);
    fight.died((0, 0), Some((0, 1)), 1);
    assert_eq!((fight.sides[0][1].kills, fight.sides[0][0].lives), (0, 1));
}

#[test]
fn a_side_without_anybody_loses_whatever_the_score() {
    let mut fight = rounds(5, 1, &[1, 2]);
    fight.score = vec![4, 0];
    fight.missing((0, 0), true, 100);
    // Missing is out of the round, and back is back.
    fight.missing((0, 0), false, 200);
    assert_eq!(fight.tick(5_000), []);
    fight.missing((0, 0), true, 6_000);
    assert_eq!(fight.tick(7_000), [Step::Round { winner: Some(1) }]);
    assert_eq!(fight.gone((1, 0), 7_100), [], "one is left");
    assert_eq!(fight.gone((0, 0), 7_200), [Step::Over]);
    // Nobody won clearly by the other walking out.
    assert_eq!(fight.outcome(), outcome(&[2, 1], 0.0));
    assert_eq!(fight.gone((1, 1), 7_300), [], "it is over once");
}

#[test]
fn goals_need_a_lead() {
    let win = Win::Goals { to: 6, ahead: 2 };
    let mut fight = Fight::new(win, &[1, 1], None, None);
    assert_eq!(fight.goal(0), [], "not yet");
    fight.begin(0);
    assert_eq!(fight.died((0, 0), Some((1, 0)), 10), [], "goals count here");
    for _ in 0..5 {
        fight.goal(0);
        fight.goal(1);
    }
    assert_eq!(fight.goal(0), [Step::Goal { side: 0 }]);
    assert_eq!(fight.goal(9), []);
    assert_eq!(fight.goal(0), [Step::Goal { side: 0 }, Step::Over]);
    assert_eq!(fight.outcome(), outcome(&[1, 2], 0.286));
}

#[test]
fn time_ends_rounds_and_matches() {
    let win = Win::Rounds { to: 9, lives: 2 };
    let mut fight = Fight::new(win, &[2, 2], Some(60_000), Some(100_000));
    fight.begin(0);
    fight.died((0, 0), Some((1, 1)), 10);
    assert_eq!(fight.tick(59_999), []);
    assert_eq!(fight.tick(60_000), [Step::Round { winner: Some(1) }]);
    fight.begin(63_000);
    // Everybody has the same lives, so nobody takes the last one.
    let end = [Step::Round { winner: None }, Step::Over];
    assert_eq!(fight.tick(100_000), end);
    assert_eq!(fight.outcome(), outcome(&[2, 1], 1.0));
}

#[test]
fn many_sides_are_ranked_by_their_score() {
    let mut fight = rounds(2, 1, &[1; 4]);
    fight.score = vec![1, 0, 1, 1];
    for side in [0, 1, 3] {
        fight.died((side, 0), Some((2, 0)), 5);
    }
    fight.tick(5_000);
    assert_eq!(fight.outcome(), outcome(&[2, 4, 1, 2], 0.0));
}

/// Kills, and up to half a kill for each round in flight.
#[test]
fn what_a_pilot_did_can_be_compared() {
    let mut fight = rounds(1, 1, &[2, 2]);
    fight.died((1, 0), Some((0, 0)), 2_000);
    fight.died((1, 1), Some((0, 0)), 4_000);
    fight.tick(4_000 + TRADE_MS);
    assert_eq!(fight.performance(0, 0), 2.5);
    assert_eq!(fight.performance(0, 1), 0.5);
    assert_eq!(fight.performance(1, 0), 0.2);
}
