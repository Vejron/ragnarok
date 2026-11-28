use super::*;

const FOOT: [f32; 3] = [10.0, 2.0, -5.0];

fn points(chains: &Chains, key: u32) -> Vec<f32> {
    let mut out = vec![0.0; CHAIN_FLOATS];
    assert!(chains.points(key, &mut out));
    out
}

/// The furthest any point of `a` is from the same point of `b`, metres.
fn apart(a: &[f32], b: &[f32]) -> f32 {
    a.chunks_exact(3).zip(b.chunks_exact(3)).map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()).fold(0.0, f32::max)
}

/// Steps `chains` for `seconds`, a tick at a time; says how many ticks they were moving in.
fn run(chains: &mut Chains, seconds: f32) -> u32 {
    (0..(seconds / TICK_DT) as u32).filter(|_| chains.step(TICK_DT)).count() as u32
}

#[test]
fn a_baskets_chains_hang_where_they_are_laid_out_and_fall_asleep() {
    let mut chains = Chains::new();
    chains.spawn(1, FOOT);
    let laid = layout(FOOT);
    assert_eq!(laid.len(), CHAIN_FLOATS);
    let moving = run(&mut chains, 6.0);
    assert!(chains.asleep(1), "at rest after six seconds");
    assert!(moving < 5 * 60, "asleep well before then: moving for {moving} ticks");
    let hung = points(&chains, 1);
    assert!(apart(&hung, &laid) < 0.05, "they settle within centimetres of the layout: {} m", apart(&hung, &laid));
    // Every chain still ends on the band and at the pole.
    for rope in 0..CHAIN_ROPES {
        for end in [0, CHAIN_POINTS - 1] {
            let i = (rope * CHAIN_POINTS + end) * 3;
            assert_eq!(hung[i..i + 3], laid[i..i + 3]);
        }
    }
    assert!(!chains.step(TICK_DT), "asleep, a step is no work");
}

#[test]
fn a_kick_wakes_sleeping_chains_swings_them_the_way_the_disc_flew_and_they_settle_back() {
    let mut chains = Chains::new();
    chains.spawn(1, FOOT);
    run(&mut chains, 6.0);
    let rest = points(&chains, 1);
    // A putt along +X into the middle of the chains.
    let middle = [FOOT[0], FOOT[1] + 1.0, FOOT[2]];
    chains.kick(1, middle, [8.0, 0.0, 0.0]);
    assert!(!chains.asleep(1));
    run(&mut chains, 0.1);
    let swung = points(&chains, 1);
    let drift: f32 = swung.chunks_exact(3).zip(rest.chunks_exact(3)).map(|(now, then)| now[0] - then[0]).sum();
    assert!(drift > 0.2, "the chains swung along +X: {drift} m between them");
    assert!(apart(&swung, &rest) < 0.5, "and stayed in the basket");
    run(&mut chains, 10.0);
    assert!(chains.asleep(1), "at rest again");
    assert!(apart(&points(&chains, 1), &rest) < 0.03, "where they hung before");
}

#[test]
fn a_disc_pushed_through_moves_the_chains_aside() {
    let mut chains = Chains::new();
    chains.spawn(1, FOOT);
    run(&mut chains, 6.0);
    let rest = points(&chains, 1);
    // A disc at putting speed, 8 m/s, along +X through the chains at their middle height.
    let mut most: f32 = 0.0;
    for tick in 0..12 {
        chains.strike(Some([FOOT[0] - 0.6 + tick as f32 * 8.0 * TICK_DT, FOOT[1] + 1.0, FOOT[2]]));
        chains.step(TICK_DT);
        most = most.max(apart(&points(&chains, 1), &rest));
    }
    chains.strike(None);
    assert!(most > 0.02, "the disc moved the chains {most} m");
    run(&mut chains, 10.0);
    assert!(chains.asleep(1));
}

#[test]
fn a_fast_disc_and_a_hard_kick_do_not_blow_the_chains_up() {
    let mut chains = Chains::new();
    chains.spawn(1, FOOT);
    for tick in 0..6 {
        chains.strike(Some([FOOT[0] - 1.0 + tick as f32 * 24.0 * TICK_DT, FOOT[1] + 1.0, FOOT[2]]));
        chains.step(TICK_DT);
    }
    chains.strike(None);
    chains.kick(1, [FOOT[0], FOOT[1] + 1.0, FOOT[2]], [24.0, 0.0, 0.0]);
    run(&mut chains, 3.0);
    let hung = points(&chains, 1);
    assert!(hung.iter().all(|v| v.is_finite()));
    assert!(apart(&hung, &layout(FOOT)) < 0.7, "still hanging in the basket");
}

#[test]
fn taking_a_basket_down_leaves_nothing_of_its_chains() {
    let mut chains = Chains::new();
    chains.spawn(1, FOOT);
    chains.spawn(2, [20.0, 0.0, 0.0]);
    chains.remove(1);
    assert_eq!(chains.len(), 1);
    assert!(!chains.points(1, &mut vec![0.0; CHAIN_FLOATS]) && chains.asleep(1));
    chains.remove(2);
    assert!(chains.is_empty() && chains.soft.is_empty());
    assert!(!chains.step(TICK_DT));
}
