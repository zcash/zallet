//! Proofs of the rules that connect each proposal step to its transaction.
//!
//! The code is generic over the types that it moves, thus it cannot read or change their
//! values. The small types here stand for each other type.

#[allow(
    dead_code,
    reason = "each build uses only the items that its proofs examine"
)]
#[path = "../../../zallet-core/src/components/json_rpc/payments/steps.rs"]
mod code;

#[cfg(test)]
mod tests {
    use zcash_protocol::{PoolType, ShieldedPool};

    use super::code::{PaymentError, transparent_payments};

    /// One payment of a step: its pool, and what the request has at its index.
    #[derive(Clone, Copy, Debug)]
    enum Payment {
        Shielded(ShieldedPool),
        Absent,
        WithoutAmount,
        ToUnifiedWithoutReceiver,
        ToOtherKind,
        Payable,
    }

    const PAYMENTS: [Payment; 8] = [
        Payment::Shielded(ShieldedPool::Sapling),
        Payment::Shielded(ShieldedPool::Orchard),
        Payment::Shielded(ShieldedPool::Ironwood),
        Payment::Absent,
        Payment::WithoutAmount,
        Payment::ToUnifiedWithoutReceiver,
        Payment::ToOtherKind,
        Payment::Payable,
    ];

    /// Returns each list of at most `max` items of `choices`.
    fn lists<T: Clone>(choices: &[T], max: usize) -> Vec<Vec<T>> {
        let mut all = vec![vec![]];
        let mut start = 0;
        for _ in 0..max {
            let end = all.len();
            for i in start..end {
                for choice in choices {
                    let mut list = all[i].clone();
                    list.push(choice.clone());
                    all.push(list);
                }
            }
            start = end;
        }
        all
    }

    /// The address of a payment. Each payment of a case has a different address.
    type Address = (usize, usize);

    /// The value of a payment. Each payment of a case has a different value.
    #[derive(Debug, PartialEq)]
    struct Value(usize, usize);

    /// The payment index of a position.
    type IndexOf = fn(usize) -> usize;

    /// The payment indices of the cases. They ascend. They are the positions, or they have gaps
    /// and do not start at zero.
    const INDICES: [IndexOf; 2] = [|position| position, |position| 2 * position + 1];

    /// The answer of the request of step `s` at a payment index.
    ///
    /// The answer for a shielded payment is a refusal. The code must not use it, because only
    /// the payments of the transparent pool need an amount and a transparent receiver.
    fn request(
        s: usize,
        step: &[Payment],
        index_of: IndexOf,
        index: usize,
    ) -> Option<(Option<Value>, Result<Address, PaymentError>)> {
        let position = (0..step.len()).find(|p| index_of(*p) == index)?;
        let value = Some(Value(s, position));
        match step[position] {
            Payment::Absent | Payment::Shielded(ShieldedPool::Sapling) => None,
            // The amount is examined first, so this receiver has no effect.
            Payment::WithoutAmount | Payment::Shielded(ShieldedPool::Orchard) => {
                Some((None, Err(PaymentError::NotTransparent)))
            }
            Payment::ToUnifiedWithoutReceiver => {
                Some((value, Err(PaymentError::NoTransparentReceiver)))
            }
            Payment::ToOtherKind | Payment::Shielded(ShieldedPool::Ironwood) => {
                Some((value, Err(PaymentError::NotTransparent)))
            }
            Payment::Payable => Some((value, Ok((s, position)))),
        }
    }

    /// SP-1: there is one list for each step, and it has exactly the payments that the step
    /// makes through the transparent pool.
    ///
    /// SP-2: a refusal names the first transparent payment that is absent, or that has no
    /// amount or no receiver.
    #[test]
    fn the_payments_are_exactly_those_of_each_step() {
        for index_of in INDICES {
            for (max_steps, max_payments) in [(2, 3), (3, 2)] {
                for steps in lists(&lists(&PAYMENTS, max_payments), max_steps) {
                    let result = transparent_payments(steps.iter().enumerate().map(|(s, step)| {
                        let pools = step.iter().enumerate().map(|(position, payment)| {
                            let pool = match payment {
                                Payment::Shielded(pool) => PoolType::Shielded(*pool),
                                _ => PoolType::Transparent,
                            };
                            (index_of(position), pool)
                        });
                        (pools, move |index| request(s, step, index_of, index))
                    }));

                    let cause = steps.iter().flatten().find_map(|payment| match payment {
                        Payment::Shielded(_) | Payment::Payable => None,
                        Payment::Absent => Some(PaymentError::Nonexistent),
                        Payment::WithoutAmount => Some(PaymentError::NoAmount),
                        Payment::ToUnifiedWithoutReceiver => {
                            Some(PaymentError::NoTransparentReceiver)
                        }
                        Payment::ToOtherKind => Some(PaymentError::NotTransparent),
                    });
                    let expected = match cause {
                        Some(cause) => Err(cause),
                        None => Ok((0..steps.len())
                            .map(|s| {
                                (0..steps[s].len())
                                    .filter(|p| matches!(steps[s][*p], Payment::Payable))
                                    .map(|p| ((s, p), Value(s, p)))
                                    .collect()
                            })
                            .collect()),
                    };
                    assert_eq!(
                        result,
                        expected,
                        "{steps:?} at {:?}",
                        [0, 1, 2].map(index_of)
                    );
                }
            }
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::code::{self, StepError};

    /// The largest number of transactions and of steps that the proof examines.
    const MAX_TRANSACTIONS: usize = 3;

    /// An error of the wallet or of the check. The value tells which call returned it.
    type Error = u8;

    /// SV-1: the transactions are returned exactly when there is one for each step, and each one
    /// passes the check against the payments of its own step. They are returned in step order.
    /// SV-2: a refusal names the first cause.
    #[kani::proof]
    #[kani::unwind(4)]
    fn each_transaction_is_checked_against_its_own_step() {
        /// The identifiers, the transactions, the outputs and the payments that differ.
        const N: usize = MAX_TRANSACTIONS;
        fn below_n() -> usize {
            let i = kani::any();
            kani::assume(i < N);
            i
        }

        let txids: [usize; N] = std::array::from_fn(|_| below_n());
        let payments: [usize; N] = std::array::from_fn(|_| below_n());
        let (tx_count, step_count): (usize, usize) = (kani::any(), kani::any());
        kani::assume(tx_count <= N && step_count <= N);

        // The answers of the wallet, of the output reader, and of the output check.
        let reads: [Result<usize, Error>; N] = std::array::from_fn(|_| {
            if kani::any() {
                Ok(below_n())
            } else {
                Err(kani::any())
            }
        });
        let outputs: [usize; N] = std::array::from_fn(|_| below_n());
        let checks: [[Result<(), Error>; N]; N] = kani::any();

        let mut expected = payments.to_vec();
        expected.truncate(step_count);
        let result = code::verify_each_step(
            &txids[..tx_count],
            expected,
            |id| reads[*id],
            |tx| outputs[*tx],
            |outputs, payments| checks[outputs][payments],
        );

        kani::cover!(result.is_ok() && tx_count == N);
        kani::cover!(matches!(result, Err(StepError::Refused(_))) && tx_count == N);
        if tx_count != step_count {
            assert!(result == Err(StepError::CountMismatch));
            return;
        }
        for i in 0..N {
            if i < tx_count {
                let step =
                    reads[txids[i]].and_then(|tx| checks[outputs[tx]][payments[i]].map(|()| tx));
                match step {
                    Err(cause) => {
                        assert!(result == Err(StepError::Refused(cause)));
                        return;
                    }
                    Ok(tx) => assert!(!matches!(&result, Ok(list) if list[i] != tx)),
                }
            }
        }
        assert!(matches!(&result, Ok(list) if list.len() == tx_count));
    }
}
