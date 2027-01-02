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
