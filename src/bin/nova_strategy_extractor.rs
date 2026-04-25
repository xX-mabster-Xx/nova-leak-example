use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use clap::Parser;
use nova_leak_demo::common::{action_name, all_candidates, candidate_ok, TraceFile};

#[derive(Parser)]
struct Args {
    #[arg(long = "in")]
    input: PathBuf,
}

fn main() -> Result<()> {
    let args = Args::parse();

    let text = fs::read_to_string(&args.input)
        .with_context(|| format!("cannot read {}", args.input.display()))?;

    let trace: TraceFile = serde_json::from_str(&text)
        .with_context(|| format!("cannot parse {}", args.input.display()))?;

    if trace.checkpoints.len() != trace.num_steps {
        anyhow::bail!("bad trace: wrong number of checkpoints");
    }

    if trace.features.len() < trace.num_steps {
        anyhow::bail!("bad trace: not enough features");
    }

    let mut actions = Vec::new();

    let mut prev_pos = trace.public_initial_state.pos;

    for checkpoint in &trace.checkpoints {
        let next_pos = checkpoint.output_state.pos;
        let action = next_pos - prev_pos;

        if action != -1 && action != 0 && action != 1 {
            anyhow::bail!("bad action at step {}", checkpoint.step);
        }

        actions.push(action);
        prev_pos = next_pos;
    }

    println!("NOVA STRATEGY EXTRACTOR");
    println!();
    println!("trace: {}", args.input.display());
    println!("steps: {}", trace.num_steps);
    println!();

    println!("recovered actions:");
    println!("{:?}", actions);
    println!();

    let mut candidates = all_candidates();

    println!("initial candidates: {}", candidates.len());
    println!();

    println!("step | action | candidates left");
    println!("-------------------------------");

    for i in 0..trace.num_steps {
        let f = trace.features[i];
        let a = actions[i];

        candidates.retain(|c| candidate_ok(*c, f, a));

        println!(
            "{:<4} | {:<6} | {}",
            i,
            action_name(a),
            candidates.len()
        );
    }

    println!();
    println!("final candidates: {}", candidates.len());

    if candidates.len() <= 20 {
        println!();

        for c in &candidates {
            println!(
                "theta1 = {}, theta2 = {}, theta3 = {}, T_sell = {}, T_buy = {}",
                c.theta1, c.theta2, c.theta3, c.t_sell, c.t_buy
            );
        }
    }

    Ok(())
}