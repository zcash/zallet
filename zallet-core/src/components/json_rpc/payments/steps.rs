//! The decisions that connect each step of a proposal to the transaction built for it.

use zcash_protocol::PoolType;

/// Why the transparent payments of a proposal are not known.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PaymentError {
    /// A step pays a payment index that its request does not have.
    Nonexistent,
    /// The payment has no amount.
    NoAmount,
    /// The payment is to a unified address without a P2PKH or P2SH receiver.
    NoLegacyReceiver,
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
/// `expected_payments`. `outputs` returns the outputs to check, or refuses the transaction.
pub(crate) fn verify_each_step<Id, Tx, Outputs, Payments, E>(
    txids: &[Id],
    expected_payments: Vec<Payments>,
    read: impl Fn(&Id) -> Result<Tx, E>,
    outputs: impl Fn(&Tx) -> Result<Outputs, E>,
    check: impl Fn(Outputs, Payments) -> Result<(), E>,
) -> Result<Vec<Tx>, StepError<E>> {
    if txids.len() != expected_payments.len() {
        return Err(StepError::CountMismatch);
    }

    let mut transactions = Vec::with_capacity(txids.len());
    for (txid, expected) in txids.iter().zip(expected_payments) {
        let tx = read(txid).map_err(StepError::Refused)?;
        let outputs = outputs(&tx).map_err(StepError::Refused)?;
        check(outputs, expected).map_err(StepError::Refused)?;
        transactions.push(tx);
    }
    Ok(transactions)
}
