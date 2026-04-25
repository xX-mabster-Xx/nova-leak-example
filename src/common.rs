use ff::PrimeField;
use rand::{rngs::StdRng, Rng, SeedableRng};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Feature {
    pub m: i64,
    pub v: i64,
    pub s: i64,
    pub r: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct State {
    pub pos: i64,
    pub pnl: i64,
    pub m: i64,
    pub v: i64,
    pub s: i64,
    pub r: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct StrategyParams {
    pub theta1: i64,
    pub theta2: i64,
    pub theta3: i64,

    #[serde(rename = "T_buy")]
    pub t_buy: i64,

    #[serde(rename = "T_sell")]
    pub t_sell: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct CandidateDomain {
    pub theta_min: i64,
    pub theta_max: i64,
    pub threshold_min: i64,
    pub threshold_max: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub theta1: i64,
    pub theta2: i64,
    pub theta3: i64,
    pub t_sell: i64,
    pub t_buy: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Checkpoint {
    pub step: usize,
    pub output_state: State,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DebugGroundTruth {
    pub theta: StrategyParams,
    pub actions: Vec<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TraceFile {
    pub version: u32,
    pub curve_cycle: String,
    pub num_steps: usize,
    pub candidate_domain: CandidateDomain,
    pub public_initial_state: State,
    pub features: Vec<Feature>,
    pub checkpoints: Vec<Checkpoint>,
    pub debug_ground_truth: DebugGroundTruth,
}

#[derive(Clone, Copy, Debug)]
pub struct StepInfo {
    pub feature: Feature,
    pub score: i64,
    pub action: i64,
    pub state_before: State,
    pub state_after: State,
}

pub struct BranchDiffs {
    pub d_buy: u64,
    pub d_sell: u64,
    pub d_hold_low: u64,
    pub d_hold_high: u64,
}

pub const SECRET_PARAMS: StrategyParams = StrategyParams {
    theta1: 3,
    theta2: -2,
    theta3: 1,
    t_buy: 7,
    t_sell: -5,
};

pub const DOMAIN: CandidateDomain = CandidateDomain {
    theta_min: -5,
    theta_max: 5,
    threshold_min: -20,
    threshold_max: 20,
};

pub fn field_from_i64<F: PrimeField>(x: i64) -> F {
    if x >= 0 {
        F::from(x as u64)
    } else {
        -F::from((-x) as u64)
    }
}

pub fn state_to_field_vec<F: PrimeField>(s: State) -> Vec<F> {
    vec![
        field_from_i64(s.pos),
        field_from_i64(s.pnl),
        field_from_i64(s.m),
        field_from_i64(s.v),
        field_from_i64(s.s),
        field_from_i64(s.r),
    ]
}

pub fn generate_features(steps: usize, seed: u64) -> Vec<Feature> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut out = Vec::new();

    for _ in 0..=steps {
        out.push(Feature {
            m: rng.gen_range(-10..=10),
            v: rng.gen_range(-10..=10),
            s: rng.gen_range(-10..=10),
            r: rng.gen_range(-5..=5),
        });
    }

    out
}

pub fn score(p: StrategyParams, f: Feature) -> i64 {
    p.theta1 * f.m + p.theta2 * f.v + p.theta3 * f.s
}

pub fn action_from_score(p: StrategyParams, q: i64) -> i64 {
    if q >= p.t_buy {
        1
    } else if q <= p.t_sell {
        -1
    } else {
        0
    }
}

pub fn action_name(a: i64) -> &'static str {
    match a {
        1 => "b",
        0 => "h",
        -1 => "s",
        _ => "?",
    }
}

pub fn branch_diffs(p: &StrategyParams, q: i64, action: i64) -> BranchDiffs {
    let mut d_buy = 0;
    let mut d_sell = 0;
    let mut d_hold_low = 0;
    let mut d_hold_high = 0;

    if action == 1 {
        d_buy = q - p.t_buy;
    }

    if action == -1 {
        d_sell = p.t_sell - q;
    }

    if action == 0 {
        d_hold_low = q - p.t_sell - 1;
        d_hold_high = p.t_buy - q - 1;
    }

    assert!(d_buy >= 0);
    assert!(d_sell >= 0);
    assert!(d_hold_low >= 0);
    assert!(d_hold_high >= 0);

    BranchDiffs {
        d_buy: d_buy as u64,
        d_sell: d_sell as u64,
        d_hold_low: d_hold_low as u64,
        d_hold_high: d_hold_high as u64,
    }
}

pub fn simulate(features: &[Feature], steps: usize) -> Vec<StepInfo> {
    let mut res = Vec::new();

    let mut state = State {
        pos: 0,
        pnl: 0,
        m: features[0].m,
        v: features[0].v,
        s: features[0].s,
        r: features[0].r,
    };

    for i in 0..steps {
        let f = features[i];
        let q = score(SECRET_PARAMS, f);
        let a = action_from_score(SECRET_PARAMS, q);

        let next_f = features[i + 1];

        let next_state = State {
            pos: state.pos + a,
            pnl: state.pnl + state.pos * f.r,
            m: next_f.m,
            v: next_f.v,
            s: next_f.s,
            r: next_f.r,
        };

        res.push(StepInfo {
            feature: f,
            score: q,
            action: a,
            state_before: state,
            state_after: next_state,
        });

        state = next_state;
    }

    res
}

pub fn all_candidates() -> Vec<Candidate> {
    let mut res = Vec::new();

    for theta1 in DOMAIN.theta_min..=DOMAIN.theta_max {
        for theta2 in DOMAIN.theta_min..=DOMAIN.theta_max {
            for theta3 in DOMAIN.theta_min..=DOMAIN.theta_max {
                for t_sell in DOMAIN.threshold_min..=DOMAIN.threshold_max {
                    for t_buy in DOMAIN.threshold_min..=DOMAIN.threshold_max {
                        if t_sell < t_buy {
                            res.push(Candidate {
                                theta1,
                                theta2,
                                theta3,
                                t_sell,
                                t_buy,
                            });
                        }
                    }
                }
            }
        }
    }

    res
}

pub fn candidate_ok(c: Candidate, f: Feature, action: i64) -> bool {
    let q = c.theta1 * f.m + c.theta2 * f.v + c.theta3 * f.s;

    if action == 1 {
        q >= c.t_buy
    } else if action == -1 {
        q <= c.t_sell
    } else {
        c.t_sell < q && q < c.t_buy
    }
}