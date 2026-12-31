//! Proofs of the rules that depend on the pools of a proposal step.

use crate::privacy::code as privacy;

#[allow(
    dead_code,
    reason = "each build uses only the items that its proofs examine"
)]
#[path = "../../../zallet-core/src/components/json_rpc/payments/step_pools.rs"]
mod code;

#[cfg(test)]
mod tests {
    use zcash_protocol::{
        PoolType,
        ShieldedPool::{self, Ironwood, Orchard, Sapling},
    };

    use super::{
        code::{StepPools, breaks_sapling_deposit_rule},
        privacy::TransparentInputs,
    };

    const SHIELDED: [ShieldedPool; 3] = [Sapling, Orchard, Ironwood];
    const POOLS: [PoolType; 4] = [
        PoolType::Transparent,
        PoolType::Shielded(Sapling),
        PoolType::Shielded(Orchard),
        PoolType::Shielded(Ironwood),
    ];

    /// The largest number of transparent inputs, and of spent notes.
    const MAX_INPUTS: usize = 3;
    /// The largest number of payments, and of change outputs.
    const MAX_OUTPUTS: usize = 2;
    /// The steps of the longest proposal.
    const MAX_STEPS: usize = 3;

    /// Returns each list of at most `max` items of `choices`.
    fn lists<T: Clone>(choices: &[T], max: usize) -> Vec<Vec<T>> {
        let mut all = vec![vec![]];
        let mut longest = all.clone();
        for _ in 0..max {
            longest = longest
                .iter()
                .flat_map(|list| {
                    choices
                        .iter()
                        .map(|choice| [list.as_slice(), std::slice::from_ref(choice)].concat())
                })
                .collect();
            all.extend(longest.iter().cloned());
        }
        all
    }

    /// Calls `examine` with each step in the limits.
    ///
    /// The code can only compare the receivers, thus these numbers stand for each receiver.
    fn for_each_step(mut examine: impl FnMut(&StepPools<usize>)) {
        let receivers: [usize; MAX_INPUTS] = std::array::from_fn(|i| i);
        let outputs = lists(&POOLS, MAX_OUTPUTS);
        for transparent_inputs in lists(&receivers, MAX_INPUTS) {
            for spent_notes in lists(&SHIELDED, MAX_INPUTS) {
                for spends_prior_step in [false, true] {
                    for payments in &outputs {
                        for change in &outputs {
                            examine(&StepPools {
                                transparent_inputs: transparent_inputs.clone(),
                                spends_prior_step,
                                spent_notes: spent_notes.clone(),
                                payments: payments.clone(),
                                change: change.clone(),
                            });
                        }
                    }
                }
            }
        }
    }

    /// PF-1: each fact about a step is true exactly when the inputs and the outputs of the step
    /// make it true.
    #[test]
    fn the_facts_are_those_of_the_step() {
        for_each_step(|step| {
            let flows = step.flows();

            let received_at = |receiver| step.transparent_inputs.contains(&receiver);
            let addresses = (0..MAX_INPUTS).filter(|r| received_at(*r)).count();
            let expected = match addresses {
                0 => TransparentInputs::None,
                1 => TransparentInputs::OneAddress,
                _ => TransparentInputs::SeveralAddresses,
            };
            assert_eq!(flows.transparent_inputs, expected, "{step:?}");

            let outputs_in = |outputs: &[PoolType], pool| outputs.contains(&pool);
            let transparent = PoolType::Transparent;
            assert_eq!(
                (flows.transparent_recipient, flows.transparent_change),
                (
                    outputs_in(&step.payments, transparent),
                    outputs_in(&step.change, transparent),
                ),
                "{step:?}",
            );

            // Value enters `into` if an output is there and a note of a different pool is spent.
            let entered = |into: ShieldedPool| {
                let pool = PoolType::Shielded(into);
                (outputs_in(&step.payments, pool) || outputs_in(&step.change, pool))
                    && step.spent_notes.iter().any(|from| *from != into)
            };
            match flows.shielded_pool_crossed_into {
                Some(into) => assert!(entered(into), "{step:?}"),
                None => assert!(!SHIELDED.into_iter().any(entered), "{step:?}"),
            }
        });
    }

    /// Model: the step has a Sapling output, and an input that is not a Sapling note.
    fn is_deposit(step: &StepPools<usize>) -> bool {
        let outputs = step.payments.iter().chain(&step.change);
        let sapling_outputs = outputs
            .filter(|pool| matches!(pool, PoolType::Shielded(Sapling)))
            .count();
        let other_notes = step.spent_notes.iter().filter(|pool| **pool != Sapling);
        let other_inputs = step.transparent_inputs.len()
            + usize::from(step.spends_prior_step)
            + other_notes.count();
        sapling_outputs > 0 && other_inputs > 0
    }

    /// SD-1: a proposal is refused exactly when NU8 is active and one of its steps has a Sapling
    /// output and an input from outside the Sapling pool.
    #[test]
    fn a_deposit_into_sapling_is_refused_exactly_from_nu8() {
        for_each_step(|step| {
            for nu8_active in [false, true] {
                assert_eq!(
                    breaks_sapling_deposit_rule(nu8_active, [step.clone()]),
                    nu8_active && is_deposit(step),
                    "{step:?}",
                );
            }
        });

        // Each combination of steps that are deposits, and of steps that are not.
        let step = |note, change| StepPools::<usize> {
            transparent_inputs: vec![],
            spends_prior_step: false,
            spent_notes: vec![note],
            payments: vec![],
            change: vec![PoolType::Shielded(change)],
        };
        let steps = [
            step(Orchard, Sapling),
            step(Sapling, Sapling),
            step(Orchard, Orchard),
        ];
        for proposal in lists(&steps, MAX_STEPS) {
            for nu8_active in [false, true] {
                assert_eq!(
                    breaks_sapling_deposit_rule(nu8_active, proposal.clone()),
                    nu8_active && proposal.iter().any(is_deposit),
                    "{proposal:?}",
                );
            }
        }
    }
}

#[cfg(kani)]
mod proofs {
    use zcash_protocol::{PoolType, ShieldedPool, value::MAX_MONEY};

    use super::code::{StepPools, breaks_sapling_deposit_rule};

    fn any_shielded_pool() -> ShieldedPool {
        match kani::any::<u8>() {
            0 => ShieldedPool::Sapling,
            1 => ShieldedPool::Orchard,
            _ => ShieldedPool::Ironwood,
        }
    }

    fn any_pool() -> PoolType {
        if kani::any() {
            PoolType::Transparent
        } else {
            PoolType::Shielded(any_shielded_pool())
        }
    }

    fn any_value() -> u64 {
        let value = kani::any();
        kani::assume(value <= MAX_MONEY);
        value
    }

    /// The value of the items that are in the Sapling pool, and the value of the other items.
    fn split<T: Copy, const N: usize>(items: [(T, u64); N], sapling: fn(T) -> bool) -> (u64, u64) {
        let (mut inside, mut outside) = (0, 0);
        for (pool, value) in items {
            if sapling(pool) {
                inside += value;
            } else {
                outside += value;
            }
        }
        (inside, outside)
    }

    /// SD-2: from NU8, a proposal that is accepted adds no value to the Sapling pool, for all
    /// values of its inputs and outputs.
    ///
    /// A step cannot pay out more value than it spends. `Step::from_parts` in
    /// `zcash_client_backend` checks this.
    #[kani::proof]
    #[kani::unwind(3)]
    fn an_accepted_step_adds_no_value_to_sapling() {
        let notes = [(); 2].map(|()| (any_shielded_pool(), any_value()));
        let payments = [(); 2].map(|()| (any_pool(), any_value()));
        let change = [(any_pool(), any_value())];
        let transparent: Option<u64> = kani::any::<bool>().then(any_value);
        let prior_step: Option<u64> = kani::any::<bool>().then(any_value);

        let in_sapling = |pool| pool == PoolType::SAPLING;
        let (sapling_in, other_in) = split(notes, |pool| pool == ShieldedPool::Sapling);
        let (paid_in_sapling, paid_elsewhere) = split(payments, in_sapling);
        let (kept_in_sapling, kept_elsewhere) = split(change, in_sapling);
        let sapling_out = paid_in_sapling + kept_in_sapling;
        let spent = sapling_in + other_in + transparent.unwrap_or(0) + prior_step.unwrap_or(0);
        kani::assume(spent >= sapling_out + paid_elsewhere + kept_elsewhere);

        let refused = breaks_sapling_deposit_rule(
            true,
            [StepPools::<()> {
                transparent_inputs: transparent.map(|_| ()).into_iter().collect(),
                spends_prior_step: prior_step.is_some(),
                spent_notes: notes.map(|(pool, _)| pool).to_vec(),
                payments: payments.map(|(pool, _)| pool).to_vec(),
                change: change.map(|(pool, _)| pool).to_vec(),
            }],
        );
        kani::cover!(!refused && sapling_out > 0 && sapling_in > sapling_out);
        kani::cover!(!refused && sapling_out == 0 && other_in > 0);
        kani::cover!(refused && sapling_out > sapling_in);
        assert!(refused || sapling_out <= sapling_in);
    }
}
