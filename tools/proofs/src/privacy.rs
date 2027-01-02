//! Proofs of the privacy policy rules.

#[allow(
    dead_code,
    reason = "each build uses only the items that its proofs examine"
)]
#[path = "../../../zallet-core/src/components/json_rpc/payments/privacy.rs"]
pub(crate) mod code;

use code::PrivacyPolicy;

/// The policies, with the names that the JSON-RPC interface uses.
const NAMED: [(&str, PrivacyPolicy); 7] = [
    ("FullPrivacy", PrivacyPolicy::FullPrivacy),
    ("AllowRevealedAmounts", PrivacyPolicy::AllowRevealedAmounts),
    (
        "AllowRevealedRecipients",
        PrivacyPolicy::AllowRevealedRecipients,
    ),
    ("AllowRevealedSenders", PrivacyPolicy::AllowRevealedSenders),
    (
        "AllowFullyTransparent",
        PrivacyPolicy::AllowFullyTransparent,
    ),
    (
        "AllowLinkingAccountAddresses",
        PrivacyPolicy::AllowLinkingAccountAddresses,
    ),
    ("NoPrivacy", PrivacyPolicy::NoPrivacy),
];

/// PP-7: each policy has one name, and the name parses to the same policy.
#[cfg(test)]
#[test]
fn names_round_trip() {
    for (name, policy) in NAMED {
        assert_eq!(<&'static str>::from(policy), name);
        assert_eq!(policy.to_string(), name);
        assert_eq!(PrivacyPolicy::from_str(name), Some(policy));
    }
}

#[cfg(test)]
mod tests {
    use proptest::{prelude::*, sample::select};

    use super::{NAMED, PrivacyPolicy};

    /// Returns a name with one more character, with one character less, or in lower case.
    fn almost_a_name() -> impl Strategy<Value = String> {
        let character = prop_oneof![Just(' '), any::<char>()];
        (
            select(&NAMED[..]),
            0..3,
            any::<prop::sample::Index>(),
            character,
        )
            .prop_map(|((name, _), change, index, character)| {
                let mut text = name.to_owned();
                match change {
                    0 => text.insert(index.index(name.len() + 1), character),
                    1 => drop(text.remove(index.index(name.len()))),
                    _ => text.make_ascii_lowercase(),
                }
                text
            })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        /// PP-8: a text that is not the name of a policy is refused.
        #[test]
        fn other_names_are_refused(text in prop_oneof![any::<String>(), almost_a_name()]) {
            let named = NAMED.iter().find(|(name, _)| *name == text);
            prop_assert_eq!(PrivacyPolicy::from_str(&text), named.map(|(_, policy)| *policy));
        }
    }
}

#[cfg(kani)]
mod proofs {
    use zcash_protocol::ShieldedPool;

    use super::{
        NAMED,
        code::{self, IncompatiblePrivacyPolicy, PrivacyPolicy, StepFlows, TransparentInputs},
    };

    /// The amount that crosses between two shielded pools.
    const AMOUNTS: u8 = 1;
    /// A transparent recipient.
    const RECIPIENTS: u8 = 1 << 1;
    /// A transparent sender.
    const SENDERS: u8 = 1 << 2;
    /// A link between two transparent addresses of one account.
    const LINKS: u8 = 1 << 3;

    /// The steps of the longest proposal that the proofs examine.
    const MAX_STEPS: usize = 3;

    /// Model: the information that a policy allows a transaction to reveal.
    fn allowed(policy: PrivacyPolicy) -> u8 {
        match policy {
            PrivacyPolicy::FullPrivacy => 0,
            PrivacyPolicy::AllowRevealedAmounts => AMOUNTS,
            PrivacyPolicy::AllowRevealedRecipients => AMOUNTS | RECIPIENTS,
            PrivacyPolicy::AllowRevealedSenders => AMOUNTS | SENDERS,
            PrivacyPolicy::AllowFullyTransparent => AMOUNTS | RECIPIENTS | SENDERS,
            PrivacyPolicy::AllowLinkingAccountAddresses => AMOUNTS | SENDERS | LINKS,
            PrivacyPolicy::NoPrivacy => AMOUNTS | RECIPIENTS | SENDERS | LINKS,
        }
    }

    /// Model: the information that a step reveals.
    fn revealed(step: StepFlows) -> u8 {
        let senders = match step.transparent_inputs {
            TransparentInputs::None => 0,
            TransparentInputs::OneAddress => AMOUNTS | SENDERS,
            TransparentInputs::SeveralAddresses => AMOUNTS | SENDERS | LINKS,
        };
        let recipients = if step.transparent_recipient || step.transparent_change {
            AMOUNTS | RECIPIENTS
        } else {
            0
        };
        let amounts = if step.shielded_pool_crossed_into.is_some() {
            AMOUNTS
        } else {
            0
        };
        senders | recipients | amounts
    }

    /// Model: the policy that the documentation of each error names as missing.
    fn missing(error: &IncompatiblePrivacyPolicy) -> PrivacyPolicy {
        match error {
            IncompatiblePrivacyPolicy::NoPrivacy => PrivacyPolicy::NoPrivacy,
            IncompatiblePrivacyPolicy::LinkingAccountAddresses => {
                PrivacyPolicy::AllowLinkingAccountAddresses
            }
            IncompatiblePrivacyPolicy::FullyTransparent => PrivacyPolicy::AllowFullyTransparent,
            IncompatiblePrivacyPolicy::TransparentSender => PrivacyPolicy::AllowRevealedSenders,
            IncompatiblePrivacyPolicy::TransparentRecipient
            | IncompatiblePrivacyPolicy::TransparentChange
            | IncompatiblePrivacyPolicy::TransparentReceiver => {
                PrivacyPolicy::AllowRevealedRecipients
            }
            IncompatiblePrivacyPolicy::RevealingShieldedAmount(_)
            | IncompatiblePrivacyPolicy::RevealingReceiverAmounts => {
                PrivacyPolicy::AllowRevealedAmounts
            }
        }
    }

    fn any_policy() -> PrivacyPolicy {
        let i: usize = kani::any();
        kani::assume(i < NAMED.len());
        NAMED[i].1
    }

    fn any_pool() -> ShieldedPool {
        match kani::any::<u8>() {
            0 => ShieldedPool::Sapling,
            1 => ShieldedPool::Orchard,
            _ => ShieldedPool::Ironwood,
        }
    }

    fn any_step() -> StepFlows {
        StepFlows {
            transparent_inputs: match kani::any::<u8>() {
                0 => TransparentInputs::None,
                1 => TransparentInputs::OneAddress,
                _ => TransparentInputs::SeveralAddresses,
            },
            transparent_recipient: kani::any(),
            transparent_change: kani::any(),
            shielded_pool_crossed_into: kani::any::<bool>().then(any_pool),
        }
    }

    /// Returns a proposal of zero to [`MAX_STEPS`] steps.
    fn any_steps() -> impl Iterator<Item = StepFlows> + Clone {
        let steps: [StepFlows; MAX_STEPS] = [any_step(), any_step(), any_step()];
        let len: usize = kani::any();
        kani::assume(len <= MAX_STEPS);
        steps.into_iter().take(len)
    }

    /// PP-1: `meet` allows exactly the information that its arguments allow together.
    #[kani::proof]
    fn meet_is_the_union_of_permissions() {
        let (a, b) = (any_policy(), any_policy());
        kani::cover!(a.meet(b) != a && a.meet(b) != b);
        assert!(allowed(a.meet(b)) == allowed(a) | allowed(b));
    }

    /// PP-2: a policy is compatible with a requirement exactly when it allows all of it.
    #[kani::proof]
    fn compatibility_is_permission_inclusion() {
        let (policy, required) = (any_policy(), any_policy());
        let compatible = policy.is_compatible_with(required);
        kani::cover!(compatible);
        kani::cover!(!compatible);
        assert!(compatible == (allowed(required) & !allowed(policy) == 0));
        assert!(policy.allow_revealed_amounts() == (allowed(policy) & AMOUNTS != 0));
        assert!(policy.allow_revealed_recipients() == (allowed(policy) & RECIPIENTS != 0));
    }

    /// PP-3: a step requires the policy that allows exactly what the step reveals.
    ///
    /// The error names that policy, and it tells requested outputs from change.
    #[kani::proof]
    fn a_step_requires_exactly_what_it_reveals() {
        let step = any_step();
        let requirement = step.requirement();
        kani::cover!(requirement.is_none());
        kani::cover!(requirement.is_some());
        match requirement {
            None => assert!(revealed(step) == 0),
            Some((policy, error)) => {
                assert!(allowed(policy) == revealed(step));
                assert!(missing(&error) == policy);
                match error {
                    IncompatiblePrivacyPolicy::TransparentRecipient => {
                        assert!(step.transparent_recipient)
                    }
                    IncompatiblePrivacyPolicy::TransparentChange => {
                        assert!(step.transparent_change && !step.transparent_recipient)
                    }
                    IncompatiblePrivacyPolicy::RevealingShieldedAmount(pool) => {
                        assert!(step.shielded_pool_crossed_into == Some(pool))
                    }
                    IncompatiblePrivacyPolicy::TransparentReceiver
                    | IncompatiblePrivacyPolicy::RevealingReceiverAmounts => {
                        panic!("only the recipient check reports this error")
                    }
                    _ => (),
                }
            }
        }
    }

    /// PP-4: the check accepts a proposal exactly when the policy allows all that it reveals.
    /// A refusal has the error of the first step that the policy does not allow.
    ///
    /// PP-3 proves the error of one step.
    #[kani::proof]
    #[kani::unwind(8)]
    fn enforcement_accepts_exactly_the_allowed_proposals() {
        let (steps, policy) = (any_steps(), any_policy());
        let leaks = steps.clone().fold(0, |all, step| all | revealed(step));
        let mut refused = steps
            .clone()
            .filter(|step| revealed(*step) & !allowed(policy) != 0);
        let (first, second) = (refused.next(), refused.next());
        let error = |step: StepFlows| step.requirement().map(|(_, error)| error);

        let result = code::enforce_policy(steps, policy);
        kani::cover!(result.is_ok() && leaks != 0);
        kani::cover!(second.is_some() && first.and_then(error) != second.and_then(error));
        assert!(result.is_ok() == (leaks & !allowed(policy) == 0));
        assert!(result.err() == first.and_then(error));
    }

    /// PP-5: the reported policy allows exactly what the proposal reveals.
    ///
    /// With PP-2 and PP-4, a policy passes the check exactly when it is compatible with the
    /// reported policy.
    #[kani::proof]
    #[kani::unwind(8)]
    fn the_reported_policy_is_the_strictest_sufficient_one() {
        let steps = any_steps();
        let leaks = steps.clone().fold(0, |all, step| all | revealed(step));
        let required = code::required_policy(steps);
        kani::cover!(required == PrivacyPolicy::NoPrivacy);
        assert!(allowed(required) == leaks);
    }

    /// PP-6: a crossing is reported exactly when value can enter a pool from a different pool.
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_crossing_is_reported_exactly_when_two_pools_differ() {
        let spends: [bool; 3] = kani::any();
        let pays: [bool; 3] = kani::any();
        let index = |pool| match pool {
            ShieldedPool::Sapling => 0,
            ShieldedPool::Orchard => 1,
            ShieldedPool::Ironwood => 2,
        };
        let entered = |into: usize| pays[into] && (0..3).any(|from| from != into && spends[from]);
        let crossed = code::shielded_pool_crossed_into(|p| spends[index(p)], |p| pays[index(p)]);
        kani::cover!(crossed.is_some());
        kani::cover!(crossed.is_none());
        match crossed {
            Some(pool) => assert!(entered(index(pool))),
            None => assert!(!entered(0) && !entered(1) && !entered(2)),
        }
    }
}
