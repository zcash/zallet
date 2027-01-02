//! The decision that every transparent output of a built transaction is accounted for.

use zcash_protocol::value::Zatoshis;

/// Why a transparent output of a built transaction failed verification against the
/// account's seed-derived key material.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TransparentOutputError<A, E> {
    /// The output's script does not have a recognizable transparent address form.
    UnrecognizedScript { vout: usize },
    /// The wallet has no derivation record for the output's address.
    UnknownAddress(A),
    /// The wallet's record for the output's address does not claim derivation from the
    /// account key.
    NotDerived(A),
    /// Re-derivation at the recorded derivation path does not reproduce the output's
    /// address.
    DerivationMismatch(A),
    /// The account key has no transparent component to derive from.
    NoTransparentKey(A),
    /// A requested payment output is absent from the transaction.
    MissingPayment(A),
    /// The derivation-record lookup failed.
    Lookup(E),
}

/// What the wallet records about the origin of a transparent address.
///
/// The record is not integrity-protected, so it is a claim that the check must verify.
pub(crate) enum RecordedSource<P> {
    /// The address is derived from the account's transparent key at the path `P`.
    Derived(P),
    /// The address is not derived from the account's transparent key.
    NotDerived,
}

/// Checks that every transparent output of a built transaction is accounted for.
///
/// Each output must either exactly match one of `expected_payments` (consuming it, so a
/// payment vouches for at most one output), or be the address that `derive_address` returns
/// for the path that `recorded_source` returns for it. All of `expected_payments` must be
/// consumed.
///
/// `derive_address` derives an address from the account's transparent key, and returns `None`
/// for a path that has no address. It is `None` if the account has no transparent key.
///
/// The address type `A` is a parameter, so that the check can only compare addresses.
pub(crate) fn account_for_outputs<A: Copy + PartialEq, P, E>(
    outputs: impl IntoIterator<Item = (Option<A>, Zatoshis)>,
    mut expected_payments: Vec<(A, Zatoshis)>,
    derive_address: Option<impl Fn(P) -> Option<A>>,
    mut recorded_source: impl FnMut(&A) -> Result<Option<RecordedSource<P>>, E>,
) -> Result<(), TransparentOutputError<A, E>> {
    for (vout, (addr, value)) in outputs.into_iter().enumerate() {
        let addr = addr.ok_or(TransparentOutputError::UnrecognizedScript { vout })?;

        if take_payment(&mut expected_payments, &(addr, value)) {
            continue;
        }

        match recorded_source(&addr).map_err(TransparentOutputError::Lookup)? {
            None => return Err(TransparentOutputError::UnknownAddress(addr)),
            Some(RecordedSource::NotDerived) => {
                return Err(TransparentOutputError::NotDerived(addr));
            }
            Some(RecordedSource::Derived(path)) => {
                let derive_address = derive_address
                    .as_ref()
                    .ok_or(TransparentOutputError::NoTransparentKey(addr))?;
                if derive_address(path) != Some(addr) {
                    return Err(TransparentOutputError::DerivationMismatch(addr));
                }
            }
        }
    }

    if let Some((addr, _)) = expected_payments.first() {
        return Err(TransparentOutputError::MissingPayment(*addr));
    }

    Ok(())
}

/// Removes one payment that is equal to `output`, and returns whether there was one.
///
/// A payment thus vouches for at most one output.
fn take_payment<A: PartialEq>(payments: &mut Vec<(A, Zatoshis)>, output: &(A, Zatoshis)) -> bool {
    let index = payments.iter().position(|payment| payment == output);
    if let Some(index) = index {
        payments.swap_remove(index);
    }
    index.is_some()
}

/// Why a post-quantum output of a built transaction failed verification against the
/// proposal.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PqOutputError<R> {
    /// The post-quantum output at this position pays no requested payment.
    Unrequested { index: usize },
    /// A requested payment output is absent from the transaction.
    MissingPayment(R),
}

/// Checks that the post-quantum outputs of a built transaction are exactly the requested
/// payments to post-quantum P2SH receivers.
///
/// Each output must match one of `expected_payments` by receiver and value, consuming
/// it, and all of `expected_payments` must be consumed. Unlike [`account_for_outputs`], an
/// output that matches no payment is never accepted as the account's own: a transaction
/// sends change to a post-quantum receiver only when it spends post-quantum coins, which
/// Zallet does not do.
///
/// The receiver type `R` is a parameter, so that the check can only compare receivers.
pub(crate) fn check_pq_outputs<R: Copy + PartialEq>(
    outputs: impl IntoIterator<Item = (R, Zatoshis)>,
    mut expected_payments: Vec<(R, Zatoshis)>,
) -> Result<(), PqOutputError<R>> {
    for (index, output) in outputs.into_iter().enumerate() {
        if !take_payment(&mut expected_payments, &output) {
            return Err(PqOutputError::Unrequested { index });
        }
    }

    match expected_payments.first() {
        Some((receiver, _)) => Err(PqOutputError::MissingPayment(*receiver)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use proptest::prelude::*;

    use super::*;

    /// The proofs examine at most three outputs. These tests examine longer transactions.
    const MAX_OUTPUTS: usize = 40;
    /// The addresses from here are derived from the account key. The others are not.
    const FIRST_OWN: u8 = 100;
    /// An address that the wallet does not know and that no payment names.
    const STRANGER: u8 = 50;

    /// Checks `outputs` in a wallet that records the correct path for each of its addresses.
    fn check(
        outputs: &[(u8, u64)],
        payments: &[(u8, u64)],
    ) -> Result<(), TransparentOutputError<u8, Infallible>> {
        let value = |v| Zatoshis::const_from_u64(v);
        account_for_outputs(
            outputs.iter().map(|(addr, v)| (Some(*addr), value(*v))),
            payments
                .iter()
                .map(|(addr, v)| (*addr, value(*v)))
                .collect(),
            Some(|path: u8| Some(path)),
            |addr| Ok((*addr >= FIRST_OWN).then_some(RecordedSource::Derived(*addr))),
        )
    }

    /// The outputs of a correct transaction. Equal outputs are frequent, because there are few
    /// addresses and values.
    fn arb_outputs() -> impl Strategy<Value = Vec<(u8, u64)>> {
        let addr = prop_oneof![0u8..4, FIRST_OWN..FIRST_OWN + 4];
        prop::collection::vec((addr, 0u64..3), 0..=MAX_OUTPUTS)
    }

    /// The payments that a transaction with `outputs` makes, in the opposite order.
    fn payments_of(outputs: &[(u8, u64)]) -> Vec<(u8, u64)> {
        outputs
            .iter()
            .rev()
            .filter(|(addr, _)| *addr < FIRST_OWN)
            .copied()
            .collect()
    }

    proptest! {
        /// A correct transaction of each length is accepted. One more output to a stranger is
        /// refused at each position.
        #[test]
        fn each_output_of_a_long_transaction_is_checked(
            outputs in arb_outputs(),
            position in any::<prop::sample::Index>(),
        ) {
            let payments = payments_of(&outputs);
            prop_assert_eq!(check(&outputs, &payments), Ok(()));

            let mut changed = outputs;
            changed.insert(position.index(changed.len() + 1), (STRANGER, 1));
            prop_assert_eq!(
                check(&changed, &payments),
                Err(TransparentOutputError::UnknownAddress(STRANGER)),
            );
        }

        /// A payment that a long transaction does not make is refused.
        #[test]
        fn each_payment_of_a_long_request_is_checked(
            outputs in arb_outputs(),
            position in any::<prop::sample::Index>(),
        ) {
            let mut payments = payments_of(&outputs);
            payments.insert(position.index(payments.len() + 1), (STRANGER, 1));
            prop_assert_eq!(
                check(&outputs, &payments),
                Err(TransparentOutputError::MissingPayment(STRANGER)),
            );
        }

        /// The same rules for the post-quantum outputs, which have no own addresses.
        #[test]
        fn each_post_quantum_output_of_a_long_transaction_is_checked(
            outputs in arb_outputs(),
            position in any::<prop::sample::Index>(),
        ) {
            let value = |list: &[(u8, u64)]| {
                list.iter()
                    .map(|(receiver, v)| (*receiver, Zatoshis::const_from_u64(*v)))
                    .collect::<Vec<_>>()
            };
            let outputs = value(&outputs);
            let mut payments = outputs.clone();
            payments.reverse();
            prop_assert_eq!(check_pq_outputs(outputs.clone(), payments.clone()), Ok(()));

            let index = position.index(outputs.len() + 1);
            let stranger = (STRANGER, Zatoshis::ZERO);
            let mut changed = outputs.clone();
            changed.insert(index, stranger);
            prop_assert_eq!(
                check_pq_outputs(changed, payments.clone()),
                Err(PqOutputError::Unrequested { index }),
            );
            payments.insert(index, stranger);
            prop_assert_eq!(
                check_pq_outputs(outputs, payments),
                Err(PqOutputError::MissingPayment(STRANGER)),
            );
        }
    }
}
