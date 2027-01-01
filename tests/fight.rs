// SPDX-License-Identifier: MIT

//! The course of a match, without a zone.

use zone_adapter::fight::elimination::Elimination;
use zone_adapter::fight::goals::Goals;
use zone_adapter::fight::kills::Kills;
use zone_adapter::fight::rounds::{Rounds, Rules};
use zone_adapter::fight::staff::Staff;
use zone_adapter::fight::{Fight, Outcome, Step, TRADE_MS, Way};

fn rounds(to: u32, lives: u32, sizes: &[usize]) -> Fight {
    let way = Rounds::new(Rules {
        to,
        lives,
        ..Rules::default()
    });
    begun(way, sizes)
}

fn begun(way: impl Way + 'static, sizes: &[usize]) -> Fight {
    let mut fight = Fight::new(Box::new(way), sizes, None, None);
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
    assert_eq!(fight.seat((1, 0)).kills, 2);
}

#[test]
fn who_shoot_each_other_both_lose_the_round() {
    let mut fight = rounds(1, 1, &[1, 1]);
    fight.died((0, 0), Some((1, 0)), 100);
    fight.died((1, 0), Some((0, 0)), 100 + TRADE_MS - 1);
    assert_eq!(fight.tick(100 + TRADE_MS), [Step::Round { winner: None }]);
    assert_eq!(fight.score(), [0, 0]);
    assert_eq!((fight.seat((0, 0)).kills, fight.seat((1, 0)).kills), (1, 1));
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
    assert_eq!((fight.seat((0, 1)).kills, fight.seat((0, 0)).lives), (0, 1));
}

#[test]
fn a_side_without_anybody_loses_whatever_the_score() {
    let mut fight = rounds(5, 1, &[1, 2]);
    fight.table.score = vec![4, 0];
    fight.missing((0, 0), true, 100);
    // Missing is out of the round, and back is back.
    fight.missing((0, 0), false, 200);
    assert_eq!(fight.tick(5_000), []);
    fight.missing((0, 0), true, 6_000);
    assert_eq!(fight.tick(7_000), [Step::Round { winner: Some(1) }]);
    fight.gone(&[(1, 0)], 7_100);
    assert_eq!(fight.judge(7_100), [], "one is left");
    fight.gone(&[(0, 0)], 7_200);
    assert_eq!(fight.judge(7_200), [Step::Over]);
    // Nobody won clearly by the other walking out.
    assert_eq!(fight.outcome(), outcome(&[2, 1], 0.0));
    fight.gone(&[(1, 1)], 7_300);
    assert_eq!(fight.judge(7_300), [], "it is over once");
}

#[test]
fn goals_need_a_lead() {
    let way = Box::new(Goals { to: 6, ahead: 2 });
    let mut fight = Fight::new(way, &[1, 1], None, None);
    assert_eq!(fight.goal(0, 20), [], "not yet");
    fight.begin(0);
    assert_eq!(fight.died((0, 0), Some((1, 0)), 10), [], "goals count here");
    for _ in 0..5 {
        fight.goal(0, 20);
        fight.goal(1, 20);
    }
    assert_eq!(fight.goal(0, 20), [Step::Goal { side: 0 }]);
    assert_eq!(fight.goal(9, 20), []);
    assert_eq!(fight.goal(0, 20), [Step::Goal { side: 0 }, Step::Over]);
    assert_eq!(fight.outcome(), outcome(&[1, 2], 0.286));
}

#[test]
fn time_ends_rounds_and_matches() {
    let way = Rounds::new(Rules {
        to: 9,
        lives: 2,
        ..Rules::default()
    });
    let mut fight = Fight::new(Box::new(way), &[2, 2], Some(60_000), Some(100_000));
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
    fight.table.score = vec![1, 0, 1, 1];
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
    assert_eq!(fight.performance((0, 0)), 2.5);
    assert_eq!(fight.performance((0, 1)), 0.5);
    assert_eq!(fight.performance((1, 0)), 0.2);
}

// Base duels ------------------------------------------------------------------

fn base_duel() -> Rounds {
    Rounds::new(Rules {
        to: 2,
        ahead: 2,
        decide_ms: 2_500,
        safe_is_out: true,
        reach_tiles: Some(5),
        waits: true,
        ..Rules::default()
    })
}

#[test]
fn a_round_is_decided_as_late_as_the_zone_wants() {
    let mut fight = begun(base_duel(), &[1, 1]);
    fight.died((0, 0), Some((1, 0)), 1_000);
    assert_eq!(fight.tick(3_499), []);
    assert_eq!(fight.tick(3_500), [Step::Round { winner: Some(1) }]);
}

/// Shot or in a safe zone, all of them: the round is lost. If it is so for
/// both sides, nobody gets it.
#[test]
fn a_side_in_a_safe_zone_is_out() {
    let mut fight = begun(base_duel(), &[2, 2]);
    fight.died((0, 0), None, 1_000);
    fight.safe((0, 1), true, 2_000);
    // Out of there in time.
    fight.safe((0, 1), false, 4_000);
    assert_eq!(fight.tick(9_000), []);
    fight.safe((0, 1), true, 10_000);
    assert_eq!(fight.tick(12_500), [Step::Round { winner: Some(1) }]);
    fight.begin(20_000);
    assert!(!fight.seat((0, 1)).is_safe, "a new round");
    fight.died((0, 0), None, 21_000);
    fight.died((0, 1), None, 21_000);
    fight.safe((1, 0), true, 22_000);
    fight.safe((1, 1), true, 23_000);
    assert_eq!(fight.tick(23_500), [Step::Round { winner: None }]);
}

#[test]
fn the_start_of_the_others_wins_the_round() {
    let mut fight = begun(base_duel(), &[1, 1]);
    assert_eq!(fight.reached(1, 500), [Step::Round { winner: Some(1) }]);
    assert_eq!(fight.reached(1, 600), [], "between rounds");
    let mut plain = rounds(2, 1, &[1, 1]);
    assert_eq!(plain.reached(1, 500), [], "only where it counts");
}

#[test]
fn rounds_can_need_a_lead() {
    let mut fight = begun(base_duel(), &[1, 1]);
    for (side, is_end) in [
        (0, false),
        (1, false),
        (0, false),
        (1, false),
        (1, false),
        (1, true),
    ] {
        let steps = fight.reached(side, 10);
        assert_eq!(steps.contains(&Step::Over), is_end, "{:?}", fight.score());
        fight.begin(20);
    }
    assert_eq!(fight.score(), [2, 4]);
}

#[test]
fn a_teammate_brings_back_who_waits() {
    let mut fight = begun(base_duel(), &[3, 1]);
    fight.died((0, 0), Some((1, 0)), 100);
    fight.died((0, 1), Some((1, 0)), 100);
    assert!(
        !fight.attached((0, 0), (0, 1), 200),
        "on somebody who is out"
    );
    assert!(fight.attached((0, 0), (0, 2), 300));
    assert!(!fight.attached((0, 2), (0, 0), 400), "was not out");
    fight.died((0, 2), Some((1, 0)), 500);
    assert_eq!(fight.tick(9_000), [], "one is back");
    // From a ship in a safe zone they are in there as well.
    fight.safe((0, 0), true, 9_100);
    assert!(fight.attached((0, 1), (0, 0), 9_200));
    assert_eq!(fight.tick(11_600), [Step::Round { winner: Some(1) }]);
    let mut plain = rounds(2, 1, &[2, 1]);
    plain.died((0, 0), None, 100);
    assert!(!plain.attached((0, 0), (0, 1), 200), "only where it counts");
}

// Other ways --------------------------------------------------------------------

#[test]
fn kills_count_for_the_side() {
    let mut fight = begun(Kills { to: 2, ahead: 1 }, &[2, 2]);
    let again = |side, seat| Step::Again { side, seat };
    assert_eq!(fight.died((1, 0), Some((0, 0)), 1), [again(1, 0)]);
    assert_eq!(fight.died((0, 1), Some((0, 0)), 2), [again(0, 1)]);
    assert_eq!(fight.score(), [1, 0], "not for a teammate");
    assert_eq!(
        fight.died((1, 0), Some((0, 1)), 3),
        [again(1, 0), Step::Over]
    );
    assert_eq!(fight.outcome(), outcome(&[1, 2], 1.0));
}

#[test]
fn elimination_counts_the_deaths_of_the_others() {
    let mut fight = begun(Elimination::new(2), &[2, 2]);
    assert_eq!(
        fight.died((0, 0), Some((1, 0)), 1),
        [Step::Again { side: 0, seat: 0 }]
    );
    // By a teammate, or by nobody, it is a death as well.
    assert_eq!(
        fight.died((0, 0), Some((0, 1)), 2),
        [Step::Out { side: 0, seat: 0 }]
    );
    fight.died((1, 0), Some((0, 1)), 3);
    assert_eq!(fight.score(), [1, 2]);
    // Who is missing may come back.
    fight.missing((0, 1), true, 10);
    assert_eq!(fight.tick(60_000), []);
    fight.missing((0, 1), false, 60_000);
    fight.died((0, 1), None, 61_000);
    fight.died((0, 1), None, 62_000);
    assert_eq!(fight.tick(62_000), []);
    assert_eq!(fight.tick(62_000 + TRADE_MS), [Step::Over]);
    assert_eq!(fight.outcome(), outcome(&[2, 1], 0.75));
}

#[test]
fn time_ends_an_elimination_by_the_score() {
    let way = Box::new(Elimination::new(9));
    let mut fight = Fight::new(way, &[1, 1], None, Some(60_000));
    fight.begin(0);
    fight.died((1, 0), Some((0, 0)), 5);
    assert_eq!(fight.tick(60_000), [Step::Over]);
    assert_eq!(fight.outcome().ranks, [1, 2]);
}

/// Everybody for themselves: the places are in the order in which they left.
#[test]
fn the_last_one_flying_wins_and_the_first_one_out_is_last() {
    let mut fight = begun(Elimination::new(1), &[1; 5]);
    fight.died((3, 0), Some((0, 0)), 1_000);
    fight.died((1, 0), Some((2, 0)), 5_000);
    // These two shot each other.
    fight.died((0, 0), Some((4, 0)), 9_000);
    fight.died((4, 0), Some((0, 0)), 9_400);
    assert_eq!(fight.tick(10_400), [Step::Over]);
    assert_eq!(fight.outcome().ranks, [2, 4, 1, 5, 2]);
    assert_eq!(fight.score(), [2, 0, 1, 0, 1]);
}

#[test]
fn staff_says_who_won() {
    let mut fight = begun(Staff, &[1, 1]);
    fight.died((0, 0), Some((1, 0)), 1);
    assert_eq!(fight.tick(9_000_000), []);
    assert_eq!(fight.named(Some(1), 9), [Step::Over]);
    assert_eq!(fight.named(Some(0), 9), [], "it is over once");
    assert_eq!(fight.outcome(), outcome(&[2, 1], 0.0));
    let mut fight = begun(Staff, &[1, 1]);
    fight.named(None, 9);
    assert_eq!(fight.outcome().ranks, [1, 1]);
}

/// A match begins with a fresh way, whatever the one before did.
#[test]
fn matches_share_nothing() {
    let first = Elimination::new(1);
    let mut fight = Fight::new(first.fresh(), &[1, 1], None, None);
    fight.begin(0);
    fight.died((0, 0), None, 1);
    let mut next = Fight::new(first.fresh(), &[1, 1], None, None);
    next.begin(5_000);
    assert_eq!(next.tick(9_000), []);
}
