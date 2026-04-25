use ff::PrimeField;
use nova_snark::{
    frontend::{num::AllocatedNum, ConstraintSystem, SynthesisError},
    traits::circuit::StepCircuit,
};

use crate::common::{branch_diffs, field_from_i64, Feature, StrategyParams};

#[derive(Clone, Debug)]
pub struct StrategyCircuit<F: PrimeField> {
    pub theta1: Option<F>,
    pub theta2: Option<F>,
    pub theta3: Option<F>,
    pub t_buy: Option<F>,
    pub t_sell: Option<F>,

    pub next_m: Option<F>,
    pub next_v: Option<F>,
    pub next_s: Option<F>,
    pub next_r: Option<F>,

    pub action: Option<i64>,
    pub score: Option<i64>,

    pub d_buy: Option<u64>,
    pub d_sell: Option<u64>,
    pub d_hold_low: Option<u64>,
    pub d_hold_high: Option<u64>,
}

impl<F: PrimeField> StrategyCircuit<F> {
    pub fn from_step(
        params: &StrategyParams,
        next_feature: Feature,
        score: i64,
        action: i64,
    ) -> Self {
        let diffs = branch_diffs(params, score, action);

        Self {
            theta1: Some(field_from_i64(params.theta1)),
            theta2: Some(field_from_i64(params.theta2)),
            theta3: Some(field_from_i64(params.theta3)),
            t_buy: Some(field_from_i64(params.t_buy)),
            t_sell: Some(field_from_i64(params.t_sell)),

            next_m: Some(field_from_i64(next_feature.m)),
            next_v: Some(field_from_i64(next_feature.v)),
            next_s: Some(field_from_i64(next_feature.s)),
            next_r: Some(field_from_i64(next_feature.r)),

            action: Some(action),
            score: Some(score),

            d_buy: Some(diffs.d_buy),
            d_sell: Some(diffs.d_sell),
            d_hold_low: Some(diffs.d_hold_low),
            d_hold_high: Some(diffs.d_hold_high),
        }
    }

    fn alloc_optional<CS: ConstraintSystem<F>>(
        cs: &mut CS,
        name: &'static str,
        value: Option<F>,
    ) -> Result<AllocatedNum<F>, SynthesisError> {
        AllocatedNum::alloc(cs.namespace(|| name), || {
            value.ok_or(SynthesisError::AssignmentMissing)
        })
    }

    fn alloc_bit<CS: ConstraintSystem<F>>(
        cs: &mut CS,
        name: &'static str,
        value: Option<bool>,
    ) -> Result<AllocatedNum<F>, SynthesisError> {
        let bit = AllocatedNum::alloc(cs.namespace(|| name), || {
            let value = value.ok_or(SynthesisError::AssignmentMissing)?;
            Ok(if value { F::ONE } else { F::ZERO })
        })?;

        cs.enforce(
            || "",
            |lc| lc + bit.get_variable(),
            |lc| lc + bit.get_variable() - CS::one(),
            |lc| lc,
        );

        Ok(bit)
    }

    fn alloc_range_checked_u16<CS: ConstraintSystem<F>>(
        cs: &mut CS,
        name: &'static str,
        value: Option<u64>,
    ) -> Result<AllocatedNum<F>, SynthesisError> {
        if let Some(v) = value {
            assert!(v < (1u64 << 16));
        }

        let num = AllocatedNum::alloc(cs.namespace(|| name), || {
            let value = value.ok_or(SynthesisError::AssignmentMissing)?;
            Ok(F::from(value))
        })?;

        let mut coeff = F::ONE;
        let mut bit_vars = Vec::with_capacity(16);

        for bit_index in 0..16 {
            let bit_value = value.map(|v| ((v >> bit_index) & 1) == 1);

            let bit = AllocatedNum::alloc(cs.namespace(|| ""), || {
                let bit_value = bit_value.ok_or(SynthesisError::AssignmentMissing)?;
                Ok(if bit_value { F::ONE } else { F::ZERO })
            })?;

            cs.enforce(
                || "",
                |lc| lc + bit.get_variable(),
                |lc| lc + bit.get_variable() - CS::one(),
                |lc| lc,
            );

            bit_vars.push((coeff, bit));
            coeff = coeff + coeff;
        }

        cs.enforce(
            || "",
            |mut lc| {
                for (coeff, bit) in &bit_vars {
                    lc = lc + (*coeff, bit.get_variable());
                }

                lc - num.get_variable()
            },
            |lc| lc + CS::one(),
            |lc| lc,
        );

        Ok(num)
    }
}

impl<F: PrimeField> StepCircuit<F> for StrategyCircuit<F> {
    fn arity(&self) -> usize {
        6
    }

    fn synthesize<CS: ConstraintSystem<F>>(
        &self,
        cs: &mut CS,
        z: &[AllocatedNum<F>],
    ) -> Result<Vec<AllocatedNum<F>>, SynthesisError> {
        assert_eq!(z.len(), 6);

        let pos = z[0].clone();
        let pnl = z[1].clone();
        let m = z[2].clone();
        let v = z[3].clone();
        let s = z[4].clone();
        let r = z[5].clone();

        let theta1 = Self::alloc_optional(cs, "t1", self.theta1)?;
        let theta2 = Self::alloc_optional(cs, "t2", self.theta2)?;
        let theta3 = Self::alloc_optional(cs, "t3", self.theta3)?;
        let t_buy = Self::alloc_optional(cs, "tb", self.t_buy)?;
        let t_sell = Self::alloc_optional(cs, "ts", self.t_sell)?;

        let term1 = theta1.mul(cs.namespace(|| "m1"), &m)?;
        let term2 = theta2.mul(cs.namespace(|| "m2"), &v)?;
        let term3 = theta3.mul(cs.namespace(|| "m3"), &s)?;

        let q = AllocatedNum::alloc(cs.namespace(|| "q"), || {
            let q = self.score.ok_or(SynthesisError::AssignmentMissing)?;
            Ok(field_from_i64(q))
        })?;

        cs.enforce(
            || "",
            |lc| {
                lc + term1.get_variable()
                    + term2.get_variable()
                    + term3.get_variable()
                    - q.get_variable()
            },
            |lc| lc + CS::one(),
            |lc| lc,
        );

        let b_buy = Self::alloc_bit(cs, "bb", self.action.map(|a| a == 1))?;
        let b_hold = Self::alloc_bit(cs, "bh", self.action.map(|a| a == 0))?;
        let b_sell = Self::alloc_bit(cs, "bs", self.action.map(|a| a == -1))?;

        cs.enforce(
            || "",
            |lc| {
                lc + b_buy.get_variable()
                    + b_hold.get_variable()
                    + b_sell.get_variable()
                    - CS::one()
            },
            |lc| lc + CS::one(),
            |lc| lc,
        );

        let d_buy = Self::alloc_range_checked_u16(cs, "db", self.d_buy)?;
        let d_sell = Self::alloc_range_checked_u16(cs, "ds", self.d_sell)?;
        let d_hold_low = Self::alloc_range_checked_u16(cs, "dl", self.d_hold_low)?;
        let d_hold_high = Self::alloc_range_checked_u16(cs, "dh", self.d_hold_high)?;

        cs.enforce(
            || "",
            |lc| lc + q.get_variable() - t_buy.get_variable() - d_buy.get_variable(),
            |lc| lc + b_buy.get_variable(),
            |lc| lc,
        );

        cs.enforce(
            || "",
            |lc| lc + t_sell.get_variable() - q.get_variable() - d_sell.get_variable(),
            |lc| lc + b_sell.get_variable(),
            |lc| lc,
        );

        cs.enforce(
            || "",
            |lc| {
                lc + q.get_variable()
                    - t_sell.get_variable()
                    - CS::one()
                    - d_hold_low.get_variable()
            },
            |lc| lc + b_hold.get_variable(),
            |lc| lc,
        );

        cs.enforce(
            || "",
            |lc| {
                lc + t_buy.get_variable()
                    - q.get_variable()
                    - CS::one()
                    - d_hold_high.get_variable()
            },
            |lc| lc + b_hold.get_variable(),
            |lc| lc,
        );

        let pos_next = AllocatedNum::alloc(cs.namespace(|| "pn"), || {
            let pos_value = pos.get_value().ok_or(SynthesisError::AssignmentMissing)?;
            let action = self.action.ok_or(SynthesisError::AssignmentMissing)?;

            Ok(pos_value + field_from_i64::<F>(action))
        })?;

        cs.enforce(
            || "",
            |lc| {
                lc + pos.get_variable()
                    + b_buy.get_variable()
                    - b_sell.get_variable()
                    - pos_next.get_variable()
            },
            |lc| lc + CS::one(),
            |lc| lc,
        );

        let pos_mul_r = pos.mul(cs.namespace(|| "pr"), &r)?;

        let pnl_next = AllocatedNum::alloc(cs.namespace(|| "pl"), || {
            let pnl_value = pnl.get_value().ok_or(SynthesisError::AssignmentMissing)?;
            let pos_mul_r_value = pos_mul_r
                .get_value()
                .ok_or(SynthesisError::AssignmentMissing)?;

            Ok(pnl_value + pos_mul_r_value)
        })?;

        cs.enforce(
            || "",
            |lc| lc + pnl.get_variable() + pos_mul_r.get_variable() - pnl_next.get_variable(),
            |lc| lc + CS::one(),
            |lc| lc,
        );

        let next_m = Self::alloc_optional(cs, "nm", self.next_m)?;
        let next_v = Self::alloc_optional(cs, "nv", self.next_v)?;
        let next_s = Self::alloc_optional(cs, "ns", self.next_s)?;
        let next_r = Self::alloc_optional(cs, "nr", self.next_r)?;

        Ok(vec![pos_next, pnl_next, next_m, next_v, next_s, next_r])
    }
}
