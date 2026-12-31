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

        if let Some(index) = expected_payments
            .iter()
            .position(|(expected_addr, expected_value)| {
                *expected_addr == addr && *expected_value == value
            })
        {
            expected_payments.swap_remove(index);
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
