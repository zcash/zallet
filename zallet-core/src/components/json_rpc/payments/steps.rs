//! The decisions that connect each step of a proposal to the transaction built for it.

use zcash_protocol::PoolType;

/// Why the transparent payments of a proposal are not known.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PaymentError {
    /// A step pays a payment index that its request does not have.
    Nonexistent,
    /// The payment has no amount.
    NoAmount,
    /// The payment is to a unified address without a transparent receiver.
    NoTransparentReceiver,
    /// The payment is to an address of a different kind.
    NotTransparent,
}

/// Returns the payments that each step makes through the transparent pool, in step order.
///
/// A step is the pool of each payment index, and a lookup of the amount and the receiver at an
/// index.
pub(crate) fn transparent_payments<A, V, Pools, Lookup>(
    steps: impl IntoIterator<Item = (Pools, Lookup)>,
) -> Result<Vec<Vec<(A, V)>>, PaymentError>
where
    Pools: IntoIterator<Item = (usize, PoolType)>,
    Lookup: Fn(usize) -> Option<(Option<V>, Result<A, PaymentError>)>,
{
    let mut payments_by_step = vec![];
    for (pools, payment) in steps {
        let mut payments = vec![];
        for (index, pool) in pools {
            if pool == PoolType::Transparent {
                let (amount, receiver) = payment(index).ok_or(PaymentError::Nonexistent)?;
                let amount = amount.ok_or(PaymentError::NoAmount)?;
                payments.push((receiver?, amount));
            }
        }
        payments_by_step.push(payments);
    }
    Ok(payments_by_step)
}

/// Why the built transactions are refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StepError<E> {
    /// The number of transactions is not the number of proposal steps.
    CountMismatch,
    /// The transaction of one step is refused.
    Refused(E),
}

/// Checks each transaction against the payments of its own step, and returns the checked
/// transactions in step order.
///
/// The transaction at a position of `txids` belongs to the step at the same position of
/// `expected_payments`. `outputs` returns the outputs to check.
pub(crate) fn verify_each_step<Id, Tx, Outputs, Payments, E>(
    txids: &[Id],
    expected_payments: Vec<Payments>,
    read: impl Fn(&Id) -> Result<Tx, E>,
    outputs: impl Fn(&Tx) -> Outputs,
    check: impl Fn(Outputs, Payments) -> Result<(), E>,
) -> Result<Vec<Tx>, StepError<E>> {
    if txids.len() != expected_payments.len() {
        return Err(StepError::CountMismatch);
    }

    let mut transactions = Vec::with_capacity(txids.len());
    for (txid, expected) in txids.iter().zip(expected_payments) {
        let tx = read(txid).map_err(StepError::Refused)?;
        check(outputs(&tx), expected).map_err(StepError::Refused)?;
        transactions.push(tx);
    }
    Ok(transactions)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The proofs examine at most three steps and three payments. These tests examine longer
    /// proposals.
    const MAX_LEN: usize = 40;

    proptest! {
        /// Each step of a long proposal has a list with all of its payments.
        #[test]
        fn each_payment_of_a_long_proposal_is_listed(
            lengths in prop::collection::vec(0..=MAX_LEN, 0..=MAX_LEN),
        ) {
            let listed = transparent_payments(lengths.iter().enumerate().map(|(step, length)| {
                let pools = (0..*length).map(|index| (index, PoolType::Transparent));
                (pools, move |index| Some((Some(index), Ok(step))))
            }));
            let expected = lengths
                .iter()
                .enumerate()
                .map(|(step, length)| (0..*length).map(|index| (step, index)).collect())
                .collect();
            prop_assert_eq!(listed, Ok(expected));
        }

        /// Each transaction of a long proposal is checked and returned. A refusal at each
        /// position is reported.
        #[test]
        fn each_step_of_a_long_proposal_is_verified(
            length in 1..=MAX_LEN,
            position in any::<prop::sample::Index>(),
        ) {
            let txids = (0..length).collect::<Vec<_>>();
            let refused = position.index(length);
            let verify = |refused: Option<usize>| {
                verify_each_step(
                    &txids,
                    txids.clone(),
                    |txid| Ok(*txid),
                    |tx| *tx,
                    |outputs, payments| {
                        if outputs == payments && Some(outputs) != refused {
                            Ok(())
                        } else {
                            Err(outputs)
                        }
                    },
                )
            };
            prop_assert_eq!(verify(None), Ok(txids.clone()));
            prop_assert_eq!(verify(Some(refused)), Err(StepError::Refused(refused)));
        }
    }
}
