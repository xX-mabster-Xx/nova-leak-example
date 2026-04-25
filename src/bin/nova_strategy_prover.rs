use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use clap::Parser;
use nova_leak_demo::{
    common::{
        action_name, generate_features, simulate, state_to_field_vec, Checkpoint,
        DebugGroundTruth, TraceFile, DOMAIN, SECRET_PARAMS,
    },
    strategy_circuit::StrategyCircuit,
};
use nova_snark::{
    nova::{PublicParams, RecursiveSNARK},
    provider::{PallasEngine, VestaEngine},
    traits::{snark::default_ck_hint, Engine},
};

#[derive(Parser)]
struct Args {
    #[arg(long)]
    steps: usize,

    #[arg(long)]
    seed: u64,

    #[arg(long)]
    out: PathBuf,
}

type E1 = PallasEngine;
type E2 = VestaEngine;
type F = <E1 as Engine>::Scalar;

fn main() -> Result<()> {
    let args = Args::parse();

    if args.steps == 0 {
        anyhow::bail!("steps");
    }

    let features = generate_features(args.steps, args.seed);
    let steps = simulate(&features, args.steps);

    let z0 = steps[0].state_before;
    let z0_field = state_to_field_vec::<F>(z0);

    let first_circuit = StrategyCircuit::<F>::from_step(
        &SECRET_PARAMS,
        features[1],
        steps[0].score,
        steps[0].action,
    );

    let pp = PublicParams::<E1, E2, StrategyCircuit<F>>::setup(
        &first_circuit,
        &*default_ck_hint(),
        &*default_ck_hint(),
    )
    .context("setup")?;

    let mut proof = RecursiveSNARK::<E1, E2, StrategyCircuit<F>>::new(
        &pp,
        &first_circuit,
        &z0_field,
    )
    .context("new")?;

    println!("p {} {}", args.steps, args.seed);
    println!(
        "t {:?} {:?} {:?} tb {} ts {}",
        SECRET_PARAMS.theta1,
        SECRET_PARAMS.theta2,
        SECRET_PARAMS.theta3,
        SECRET_PARAMS.t_buy,
        SECRET_PARAMS.t_sell
    );

    let mut checkpoints = Vec::new();
    let mut actions = Vec::new();

    for i in 0..args.steps {
        let info = steps[i];

        let circuit = StrategyCircuit::<F>::from_step(
            &SECRET_PARAMS,
            features[i + 1],
            info.score,
            info.action,
        );

        proof
            .prove_step(&pp, &circuit)
            .with_context(|| format!("ps {i}"))?;

        let expected = state_to_field_vec::<F>(info.state_after);

        if proof.outputs() != expected.as_slice() {
            anyhow::bail!("out {i}");
        }

        println!(
            "{} {:?} {} {} {} {} {} {}",
            i,
            (info.feature.m, info.feature.v, info.feature.s, info.feature.r),
            info.score,
            action_name(info.action),
            info.state_before.pos,
            info.state_after.pos,
            info.state_before.pnl,
            info.state_after.pnl,
        );

        actions.push(info.action);

        checkpoints.push(Checkpoint {
            step: i,
            output_state: info.state_after,
        });
    }

    let final_output = proof.verify(&pp, args.steps, &z0_field)?;

    let last_state = steps[args.steps - 1].state_after;
    let expected_final_output = state_to_field_vec::<F>(last_state);

    if final_output != expected_final_output {
        anyhow::bail!("fin");
    }

    let trace = TraceFile {
        version: 1,
        curve_cycle: "Pallas/Vesta".to_string(),
        num_steps: args.steps,
        candidate_domain: DOMAIN,
        public_initial_state: z0,
        features,
        checkpoints,
        debug_ground_truth: DebugGroundTruth {
            theta: SECRET_PARAMS,
            actions,
        },
    };

    if let Some(parent) = args.out.parent() {
        fs::create_dir_all(parent)?;
    }

    let json = serde_json::to_string_pretty(&trace)?;
    fs::write(&args.out, json)?;

    println!("ok {}", args.out.display());

    Ok(())
}
