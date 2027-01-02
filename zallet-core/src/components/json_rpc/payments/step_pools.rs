//! The pools that a proposal step spends from and pays into, and the decisions that depend
//! only on them.

use zcash_protocol::{PoolType, ShieldedPool};

use super::privacy::{StepFlows, TransparentInputs, shielded_pool_crossed_into};

/// The inputs and the outputs of one proposal step, without their values.
///
/// `R` is the type of a transparent receiver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StepPools<R> {
    /// The receiver of each transparent input that the step spends from the chain.
    pub(crate) transparent_inputs: Vec<R>,
    /// The step spends an output of a prior step.
    pub(crate) spends_prior_step: bool,
    /// The pool of each shielded note that the step spends.
    pub(crate) spent_notes: Vec<ShieldedPool>,
    /// The pool of each payment.
    pub(crate) payments: Vec<PoolType>,
    /// The pool of each change output.
    pub(crate) change: Vec<PoolType>,
}

impl<R: PartialEq> StepPools<R> {
    /// The facts that decide what the step reveals.
    pub(crate) fn flows(&self) -> StepFlows {
        let transparent_inputs = match self.transparent_inputs.split_first() {
            None => TransparentInputs::None,
            Some((first, rest)) if rest.iter().all(|receiver| receiver == first) => {
                TransparentInputs::OneAddress
            }
            Some(_) => TransparentInputs::SeveralAddresses,
        };

        StepFlows {
            transparent_inputs,
            transparent_recipient: self.payments.contains(&PoolType::Transparent),
            transparent_change: self.change.contains(&PoolType::Transparent),
            shielded_pool_crossed_into: shielded_pool_crossed_into(
                |pool| self.spent_notes.contains(&pool),
                |pool| {
                    let pool = PoolType::Shielded(pool);
                    self.payments.contains(&pool) || self.change.contains(&pool)
                },
            ),
        }
    }

    /// Whether the step creates a Sapling output and spends value from outside the Sapling
    /// pool.
    ///
    /// Values are not consulted, so a zero-value memo-only payment to a Sapling receiver
    /// counts as an output. An output of a prior step is outside the Sapling pool, because the
    /// transaction builder spends only the transparent outputs of a prior step.
    fn deposits_into_sapling(&self) -> bool {
        let creates_sapling_output =
            self.payments.contains(&PoolType::SAPLING) || self.change.contains(&PoolType::SAPLING);

        let spends_outside_sapling = !self.transparent_inputs.is_empty()
            || self.spends_prior_step
            || self
                .spent_notes
                .iter()
                .any(|pool| *pool != ShieldedPool::Sapling);

        creates_sapling_output && spends_outside_sapling
    }
}

/// Whether a step breaks the rule that no wallet adds value to the Sapling pool from NU8.
pub(crate) fn breaks_sapling_deposit_rule<R: PartialEq>(
    nu8_active: bool,
    steps: impl IntoIterator<Item = StepPools<R>>,
) -> bool {
    nu8_active && steps.into_iter().any(|step| step.deposits_into_sapling())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The proofs examine at most three inputs, two outputs and three steps. These tests
    /// examine longer lists.
    const MAX_LEN: usize = 40;

    const SAPLING: PoolType = PoolType::SAPLING;

    /// A step that spends notes of `pool` into outputs of the same pool.
    fn within(pool: ShieldedPool, length: usize) -> StepPools<u8> {
        StepPools {
            transparent_inputs: vec![],
            spends_prior_step: false,
            spent_notes: vec![pool; length],
            payments: vec![PoolType::Shielded(pool); length],
            change: vec![PoolType::Shielded(pool); length],
        }
    }

    proptest! {
        /// One different input or output in a long step changes the facts that decide what the
        /// step reveals.
        #[test]
        fn each_input_and_output_of_a_long_step_is_a_fact(
            length in 1..=MAX_LEN,
            position in any::<prop::sample::Index>(),
        ) {
            let position = position.index(length);
            let private = within(ShieldedPool::Orchard, length);
            let facts = private.flows();
            prop_assert_eq!(facts, StepFlows {
                transparent_inputs: TransparentInputs::None,
                transparent_recipient: false,
                transparent_change: false,
                shielded_pool_crossed_into: None,
            });

            let mut step = private.clone();
            step.transparent_inputs = vec![1; length];
            prop_assert_eq!(step.flows(), StepFlows {
                transparent_inputs: TransparentInputs::OneAddress,
                ..facts
            });
            step.transparent_inputs.insert(position, 2);
            prop_assert_eq!(step.flows(), StepFlows {
                transparent_inputs: TransparentInputs::SeveralAddresses,
                ..facts
            });

            let mut step = private.clone();
            step.payments[position] = PoolType::Transparent;
            prop_assert_eq!(step.flows(), StepFlows { transparent_recipient: true, ..facts });

            let mut step = private.clone();
            step.change[position] = PoolType::Transparent;
            prop_assert_eq!(step.flows(), StepFlows { transparent_change: true, ..facts });

            let crossed = |pool| StepFlows { shielded_pool_crossed_into: Some(pool), ..facts };
            let mut step = private.clone();
            step.spent_notes.insert(position, ShieldedPool::Sapling);
            prop_assert_eq!(step.flows(), crossed(ShieldedPool::Orchard));

            let mut step = private.clone();
            step.payments[position] = SAPLING;
            prop_assert_eq!(step.flows(), crossed(ShieldedPool::Sapling));

            let mut step = private;
            step.change[position] = SAPLING;
            prop_assert_eq!(step.flows(), crossed(ShieldedPool::Sapling));
        }

        /// One deposit into Sapling is found in a long step, and in each step of a long
        /// proposal.
        #[test]
        fn each_deposit_of_a_long_proposal_is_found(
            length in 1..=MAX_LEN,
            position in any::<prop::sample::Index>(),
        ) {
            let position = position.index(length);
            let orchard = within(ShieldedPool::Orchard, length);
            let sapling = within(ShieldedPool::Sapling, length);
            let refused = |steps: Vec<StepPools<u8>>| breaks_sapling_deposit_rule(true, steps);
            prop_assert!(!refused(vec![orchard.clone(), sapling.clone()]));

            let mut payment = orchard.clone();
            payment.payments[position] = SAPLING;
            let mut change = orchard.clone();
            change.change[position] = SAPLING;
            let mut note = sapling;
            note.spent_notes.insert(position, ShieldedPool::Orchard);
            for deposit in [payment, change, note] {
                let mut steps = vec![orchard.clone(); length];
                prop_assert!(!refused(steps.clone()));
                steps[position] = deposit;
                prop_assert!(refused(steps));
            }
        }
    }
}
