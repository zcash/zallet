//! Privacy policies, and the decision of which policy a proposal needs.

use std::fmt;

use zcash_protocol::ShieldedPool;

/// A strategy to use for managing privacy when constructing a transaction.
///
/// Policy for what information leakage is acceptable in a transaction created via a
/// JSON-RPC method.
///
/// This should only be used with existing JSON-RPC methods; it was introduced in `zcashd`
/// because shoe-horning cross-pool controls into existing methods was hard. A better
/// approach for new JSON-RPC methods is to design the interaction pattern such that the
/// caller receives a "transaction proposal", and they can consider the privacy
/// implications of a proposal before committing to it.
//
// Note: This intentionally does not implement `PartialOrd`. See `Self::meet` for a
// correct comparison.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PrivacyPolicy {
    /// Only allow fully-shielded transactions (involving a single shielded value pool).
    FullPrivacy,

    /// Allow funds to cross between shielded value pools, revealing the amount that
    /// crosses pools.
    AllowRevealedAmounts,

    /// Allow transparent recipients.
    ///
    /// This also implies revealing information described under
    /// [`PrivacyPolicy::AllowRevealedAmounts`].
    AllowRevealedRecipients,

    /// Allow transparent funds to be spent, revealing the sending addresses and amounts.
    ///
    /// This implies revealing information described under
    /// [`PrivacyPolicy::AllowRevealedAmounts`].
    AllowRevealedSenders,

    /// Allow transaction to both spend transparent funds and have transparent recipients.
    ///
    /// This implies revealing information described under
    /// [`PrivacyPolicy::AllowRevealedSenders`] and
    /// [`PrivacyPolicy::AllowRevealedRecipients`].
    AllowFullyTransparent,

    /// Allow selecting transparent coins from the full account, rather than just the
    /// funds sent to the transparent receiver in the provided Unified Address.
    ///
    /// This implies revealing information described under
    /// [`PrivacyPolicy::AllowRevealedSenders`].
    AllowLinkingAccountAddresses,

    /// Allow the transaction to reveal any information necessary to create it.
    ///
    /// This implies revealing information described under
    /// [`PrivacyPolicy::AllowFullyTransparent`] and
    /// [`PrivacyPolicy::AllowLinkingAccountAddresses`].
    NoPrivacy,
}

impl From<PrivacyPolicy> for &'static str {
    fn from(value: PrivacyPolicy) -> Self {
        match value {
            PrivacyPolicy::FullPrivacy => "FullPrivacy",
            PrivacyPolicy::AllowRevealedAmounts => "AllowRevealedAmounts",
            PrivacyPolicy::AllowRevealedRecipients => "AllowRevealedRecipients",
            PrivacyPolicy::AllowRevealedSenders => "AllowRevealedSenders",
            PrivacyPolicy::AllowFullyTransparent => "AllowFullyTransparent",
            PrivacyPolicy::AllowLinkingAccountAddresses => "AllowLinkingAccountAddresses",
            PrivacyPolicy::NoPrivacy => "NoPrivacy",
        }
    }
}

impl fmt::Display for PrivacyPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", <&'static str>::from(*self))
    }
}

impl PrivacyPolicy {
    pub(crate) fn from_str(s: &str) -> Option<Self> {
        match s {
            "FullPrivacy" => Some(Self::FullPrivacy),
            "AllowRevealedAmounts" => Some(Self::AllowRevealedAmounts),
            "AllowRevealedRecipients" => Some(Self::AllowRevealedRecipients),
            "AllowRevealedSenders" => Some(Self::AllowRevealedSenders),
            "AllowFullyTransparent" => Some(Self::AllowFullyTransparent),
            "AllowLinkingAccountAddresses" => Some(Self::AllowLinkingAccountAddresses),
            "NoPrivacy" => Some(Self::NoPrivacy),
            // Unknown privacy policy.
            _ => None,
        }
    }

    /// Returns the meet (greatest lower bound) of `self` and `other`.
    ///
    /// Privacy policies form a lattice where the relation is "strictness". I.e., `x ≤ y`
    /// means "Policy `x` allows at least everything that policy `y` allows."
    ///
    /// This function returns the strictest policy that allows everything allowed by
    /// `self` and also everything allowed by `other`.
    ///
    /// See [zcash/zcash#6240] for the graph that this models.
    ///
    /// [zcash/zcash#6240]: https://github.com/zcash/zcash/issues/6240
    pub(crate) fn meet(self, other: Self) -> Self {
        match self {
            PrivacyPolicy::FullPrivacy => other,
            PrivacyPolicy::AllowRevealedAmounts => match other {
                PrivacyPolicy::FullPrivacy => self,
                _ => other,
            },
            PrivacyPolicy::AllowRevealedRecipients => match other {
                PrivacyPolicy::FullPrivacy | PrivacyPolicy::AllowRevealedAmounts => self,
                PrivacyPolicy::AllowRevealedSenders => PrivacyPolicy::AllowFullyTransparent,
                PrivacyPolicy::AllowLinkingAccountAddresses => PrivacyPolicy::NoPrivacy,
                _ => other,
            },
            PrivacyPolicy::AllowRevealedSenders => match other {
                PrivacyPolicy::FullPrivacy | PrivacyPolicy::AllowRevealedAmounts => self,
                PrivacyPolicy::AllowRevealedRecipients => PrivacyPolicy::AllowFullyTransparent,
                _ => other,
            },
            PrivacyPolicy::AllowFullyTransparent => match other {
                PrivacyPolicy::FullPrivacy
                | PrivacyPolicy::AllowRevealedAmounts
                | PrivacyPolicy::AllowRevealedRecipients
                | PrivacyPolicy::AllowRevealedSenders => self,
                PrivacyPolicy::AllowLinkingAccountAddresses => PrivacyPolicy::NoPrivacy,
                _ => other,
            },
            PrivacyPolicy::AllowLinkingAccountAddresses => match other {
                PrivacyPolicy::FullPrivacy
                | PrivacyPolicy::AllowRevealedAmounts
                | PrivacyPolicy::AllowRevealedSenders => self,
                PrivacyPolicy::AllowRevealedRecipients | PrivacyPolicy::AllowFullyTransparent => {
                    PrivacyPolicy::NoPrivacy
                }
                _ => other,
            },
            PrivacyPolicy::NoPrivacy => self,
        }
    }

    /// This policy is compatible with a given policy if it is identical to or less strict
    /// than the given policy.
    ///
    /// For example, if a transaction requires a policy no stricter than
    /// [`PrivacyPolicy::AllowRevealedSenders`], then that transaction can safely be
    /// constructed if the user specifies [`PrivacyPolicy::AllowLinkingAccountAddresses`],
    /// because `AllowLinkingAccountAddresses` is compatible with `AllowRevealedSenders`
    /// (the transaction will not link addresses anyway). However, if the transaction
    /// required [`PrivacyPolicy::AllowRevealedRecipients`], it could not be constructed,
    /// because `AllowLinkingAccountAddresses` is _not_ compatible with
    /// `AllowRevealedRecipients` (the transaction reveals recipients, which is not
    /// allowed by `AllowLinkingAccountAddresses`.
    pub(crate) fn is_compatible_with(&self, other: Self) -> bool {
        self == &self.meet(other)
    }

    pub(crate) fn allow_revealed_amounts(&self) -> bool {
        self.is_compatible_with(PrivacyPolicy::AllowRevealedAmounts)
    }

    pub(crate) fn allow_revealed_recipients(&self) -> bool {
        self.is_compatible_with(PrivacyPolicy::AllowRevealedRecipients)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum IncompatiblePrivacyPolicy {
    /// Requested [`PrivacyPolicy`] doesn’t include `NoPrivacy`.
    NoPrivacy,

    /// Requested [`PrivacyPolicy`] doesn’t include `AllowLinkingAccountAddresses`.
    LinkingAccountAddresses,

    /// Requested [`PrivacyPolicy`] doesn’t include `AllowFullyTransparent`.
    FullyTransparent,

    /// Requested [`PrivacyPolicy`] doesn’t include `AllowRevealedSenders`.
    TransparentSender,

    /// Requested [`PrivacyPolicy`] doesn’t include `AllowRevealedRecipients`.
    TransparentRecipient,

    /// Requested [`PrivacyPolicy`] doesn’t include `AllowRevealedRecipients`.
    TransparentChange,

    /// Requested [`PrivacyPolicy`] doesn’t include `AllowRevealedRecipients`, but we are
    /// trying to pay a UA where we can only select a transparent receiver.
    TransparentReceiver,

    /// Requested [`PrivacyPolicy`] doesn’t include `AllowRevealedAmounts`, but we don’t
    /// have enough funds in the given shielded pool to avoid revealing amounts by
    /// crossing into it from another pool.
    RevealingShieldedAmount(ShieldedPool),

    /// Requested [`PrivacyPolicy`] doesn’t include `AllowRevealedAmounts`, but we are
    /// trying to pay a UA where we don’t have enough funds in any single pool that it has
    /// a receiver for.
    RevealingReceiverAmounts,
}

/// The transparent addresses that one proposal step spends from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TransparentInputs {
    /// The step spends no transparent funds.
    None,
    /// All transparent inputs were received at one address.
    OneAddress,
    /// The transparent inputs were received at more than one address.
    SeveralAddresses,
}

/// The facts about one proposal step that decide what the step reveals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StepFlows {
    /// The transparent addresses that the step spends from.
    pub(crate) transparent_inputs: TransparentInputs,
    /// The step pays a transparent recipient.
    pub(crate) transparent_recipient: bool,
    /// The step returns change to the transparent pool.
    pub(crate) transparent_change: bool,
    /// The result of [`shielded_pool_crossed_into`] for the step.
    pub(crate) shielded_pool_crossed_into: Option<ShieldedPool>,
}

impl StepFlows {
    /// What a single proposal step reveals: the least permissive [`PrivacyPolicy`] that still
    /// allows it, and the error describing the leak if the caller's policy does not reach it.
    ///
    /// Returns `None` when the step reveals nothing, which every policy permits.
    ///
    /// This is the single source of truth for the privacy implications of a step.
    /// [`enforce_policy`] and [`required_policy`] are both derived from it, so
    /// the check and the report cannot disagree about what a proposal leaks.
    pub(crate) fn requirement(self) -> Option<(PrivacyPolicy, IncompatiblePrivacyPolicy)> {
        let transparent_output = self.transparent_recipient || self.transparent_change;

        match self.transparent_inputs {
            TransparentInputs::SeveralAddresses if transparent_output => Some((
                PrivacyPolicy::NoPrivacy,
                IncompatiblePrivacyPolicy::NoPrivacy,
            )),
            TransparentInputs::SeveralAddresses => Some((
                PrivacyPolicy::AllowLinkingAccountAddresses,
                IncompatiblePrivacyPolicy::LinkingAccountAddresses,
            )),
            TransparentInputs::OneAddress if transparent_output => Some((
                PrivacyPolicy::AllowFullyTransparent,
                IncompatiblePrivacyPolicy::FullyTransparent,
            )),
            TransparentInputs::OneAddress => Some((
                PrivacyPolicy::AllowRevealedSenders,
                IncompatiblePrivacyPolicy::TransparentSender,
            )),
            TransparentInputs::None if self.transparent_recipient => Some((
                PrivacyPolicy::AllowRevealedRecipients,
                IncompatiblePrivacyPolicy::TransparentRecipient,
            )),
            // The same policy as an explicit transparent recipient, but reported separately:
            // the caller did not ask for this output.
            TransparentInputs::None if self.transparent_change => Some((
                PrivacyPolicy::AllowRevealedRecipients,
                IncompatiblePrivacyPolicy::TransparentChange,
            )),
            TransparentInputs::None => self.shielded_pool_crossed_into.map(|pool| {
                // TODO: This should only trigger when there is a non-fee valueBalance.
                // TODO: Determine whether this is due to the presence of an explicit
                // recipient address in that pool, or having insufficient funds to pay a
                // UA within a single pool.
                (
                    PrivacyPolicy::AllowRevealedAmounts,
                    IncompatiblePrivacyPolicy::RevealingShieldedAmount(pool),
                )
            }),
        }
    }
}

/// Every shielded pool, for the privacy checks below, which must consider all cross-pool
/// value flows.
///
/// Written as a match so that adding a `ShieldedPool` variant fails compilation here,
/// forcing the new pool to be modeled by the privacy policy rather than bypassing it.
pub(crate) fn all_shielded_pools() -> [ShieldedPool; 3] {
    match ShieldedPool::Sapling {
        ShieldedPool::Sapling | ShieldedPool::Orchard | ShieldedPool::Ironwood => [
            ShieldedPool::Sapling,
            ShieldedPool::Orchard,
            ShieldedPool::Ironwood,
        ],
    }
}

/// Returns a shielded pool that the given step moves value into from a different
/// shielded pool, if any.
///
/// Crossing between shielded pools reveals the crossing amount in the transaction's
/// public value balances, so it requires [`PrivacyPolicy::AllowRevealedAmounts`].
///
/// `spends_from` and `pays_into` tell whether the step has an input or an output in a pool.
pub(crate) fn shielded_pool_crossed_into(
    spends_from: impl Fn(ShieldedPool) -> bool,
    pays_into: impl Fn(ShieldedPool) -> bool,
) -> Option<ShieldedPool> {
    all_shielded_pools().into_iter().find(|into| {
        pays_into(*into)
            && all_shielded_pools()
                .into_iter()
                .any(|from| from != *into && spends_from(from))
    })
}

/// Checks the information that a proposal reveals against the policy of the caller.
///
/// The error names the first leak that `policy` does not allow.
pub(crate) fn enforce_policy(
    steps: impl IntoIterator<Item = StepFlows>,
    policy: PrivacyPolicy,
) -> Result<(), IncompatiblePrivacyPolicy> {
    for step in steps {
        if let Some((required, incompatible)) = step.requirement()
            && !policy.is_compatible_with(required)
        {
            return Err(incompatible);
        }
    }

    Ok(())
}

/// Returns the strictest policy that permits a proposal with the given steps.
pub(crate) fn required_policy(steps: impl IntoIterator<Item = StepFlows>) -> PrivacyPolicy {
    // The required policy for the whole proposal is the meet (greatest lower bound, i.e.
    // most-permissive-needed) of the policies required by each step. We start from
    // `FullPrivacy` (the strictest policy, the lattice top); `meet` with each step's
    // requirement relaxes it exactly as much as that step's leakage demands. A step that
    // reveals nothing has no requirement, and leaves the running policy alone.
    steps
        .into_iter()
        .filter_map(StepFlows::requirement)
        .fold(PrivacyPolicy::FullPrivacy, |policy, (required, _)| {
            policy.meet(required)
        })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The proofs examine at most three steps. These tests examine longer proposals.
    const MAX_STEPS: usize = 40;

    /// A step that reveals nothing.
    const PRIVATE: StepFlows = StepFlows {
        transparent_inputs: TransparentInputs::None,
        transparent_recipient: false,
        transparent_change: false,
        shielded_pool_crossed_into: None,
    };

    proptest! {
        /// The leak of each step counts in a long proposal: for the check, for its error, and
        /// for the reported policy.
        #[test]
        fn each_step_of_a_long_proposal_counts(
            length in 2..=MAX_STEPS,
            sender in any::<prop::sample::Index>(),
            distance in any::<prop::sample::Index>(),
        ) {
            let sender = sender.index(length);
            let recipient = (sender + 1 + distance.index(length - 1)) % length;
            let mut steps = vec![PRIVATE; length];
            let enforce = |steps: &[StepFlows], policy| enforce_policy(steps.to_vec(), policy);
            prop_assert_eq!(enforce(&steps, PrivacyPolicy::FullPrivacy), Ok(()));
            prop_assert_eq!(required_policy(steps.clone()), PrivacyPolicy::FullPrivacy);

            steps[sender].transparent_inputs = TransparentInputs::OneAddress;
            prop_assert_eq!(
                enforce(&steps, PrivacyPolicy::FullPrivacy),
                Err(IncompatiblePrivacyPolicy::TransparentSender),
            );
            prop_assert_eq!(required_policy(steps.clone()), PrivacyPolicy::AllowRevealedSenders);

            steps[recipient].transparent_recipient = true;
            prop_assert_eq!(
                enforce(&steps, PrivacyPolicy::AllowRevealedSenders),
                Err(IncompatiblePrivacyPolicy::TransparentRecipient),
            );
            prop_assert_eq!(required_policy(steps.clone()), PrivacyPolicy::AllowFullyTransparent);
            prop_assert_eq!(enforce(&steps, PrivacyPolicy::AllowFullyTransparent), Ok(()));
        }
    }
}
