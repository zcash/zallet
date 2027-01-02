//! Proofs of the transparent output rules.

#[path = "../../../zallet-core/src/components/json_rpc/payments/transparent_outputs.rs"]
mod code;

use zcash_protocol::value::{MAX_MONEY, Zatoshis};

use code::{PqOutputError, RecordedSource, TransparentOutputError};

/// The transparent outputs of the largest transaction that the proofs examine.
const MAX_OUTPUTS: usize = 3;
/// The payments of the largest request that the proofs examine.
const MAX_PAYMENTS: usize = 3;
/// The derivation paths that a record can name.
const PATHS: usize = 2;

/// An address. The check can only compare addresses, because their type is a parameter of it.
/// This type has more values than a case has addresses, so it stands for each other type.
type Address = u8;

/// What the wallet answers when the check asks for the record of an address.
#[derive(Clone, Copy)]
enum Record {
    LookupFails(u8),
    Absent,
    NotDerived,
    Path(usize),
}

/// One transaction, the payments that it must make, and the wallet that built it.
struct Case {
    outputs: [(Option<Address>, Zatoshis); MAX_OUTPUTS],
    output_count: usize,
    payments: [(Address, Zatoshis); MAX_PAYMENTS],
    payment_count: usize,
    /// The record for the address of the output at the same position.
    records: [Record; MAX_OUTPUTS],
    /// The address that the account key derives at each path.
    derived: [Option<Address>; PATHS],
    has_key: bool,
}

fn any_value() -> Zatoshis {
    let value: u64 = kani::any();
    kani::assume(value <= MAX_MONEY);
    Zatoshis::const_from_u64(value)
}

fn any_record() -> Record {
    match kani::any::<u8>() {
        0 => Record::LookupFails(kani::any()),
        1 => Record::Absent,
        2 => Record::NotDerived,
        _ => {
            let path = kani::any();
            kani::assume(path < PATHS);
            Record::Path(path)
        }
    }
}

fn any_case() -> Case {
    let case = Case {
        outputs: std::array::from_fn(|_| (kani::any(), any_value())),
        output_count: kani::any(),
        payments: std::array::from_fn(|_| (kani::any(), any_value())),
        payment_count: kani::any(),
        records: std::array::from_fn(|_| any_record()),
        derived: std::array::from_fn(|_| kani::any()),
        has_key: kani::any(),
    };
    kani::assume(case.output_count <= MAX_OUTPUTS);
    kani::assume(case.payment_count <= MAX_PAYMENTS);
    case
}

impl Case {
    fn check(&self) -> Result<(), TransparentOutputError<Address, u8>> {
        let mut payments = self.payments.to_vec();
        payments.truncate(self.payment_count);
        code::account_for_outputs(
            self.outputs.into_iter().take(self.output_count),
            payments,
            self.has_key.then_some(|path: usize| self.derived[path]),
            |addr| match self.record(addr) {
                Record::LookupFails(error) => Err(error),
                Record::Absent => Ok(None),
                Record::NotDerived => Ok(Some(RecordedSource::NotDerived)),
                Record::Path(path) => Ok(Some(RecordedSource::Derived(path))),
            },
        )
    }

    /// The one record of an address. The check can ask only for the address of an output.
    fn record(&self, addr: &Address) -> Record {
        for i in 0..MAX_OUTPUTS {
            if i < self.output_count && self.outputs[i].0 == Some(*addr) {
                return self.records[i];
            }
        }
        panic!("the address belongs to no output")
    }

    /// Model: the number of payments of `value` to `addr`.
    fn requested(&self, addr: Address, value: Zatoshis) -> usize {
        let mut count = 0;
        for i in 0..MAX_PAYMENTS {
            let (to, amount) = self.payments[i];
            count += usize::from(i < self.payment_count && to == addr && amount == value);
        }
        count
    }

    /// Model: the number of the first `end` outputs that pay `value` to `addr`.
    fn paid(&self, addr: Address, value: Zatoshis, end: usize) -> usize {
        let mut count = 0;
        for i in 0..MAX_OUTPUTS {
            let (to, amount) = self.outputs[i];
            count += usize::from(i < end && to == Some(addr) && amount == value);
        }
        count
    }

    /// Model: the reason why `addr` is not an address of the account, if it is not.
    fn not_own(&self, addr: Address) -> Option<TransparentOutputError<Address, u8>> {
        match self.record(&addr) {
            Record::LookupFails(error) => Some(TransparentOutputError::Lookup(error)),
            Record::Absent => Some(TransparentOutputError::UnknownAddress(addr)),
            Record::NotDerived => Some(TransparentOutputError::NotDerived(addr)),
            Record::Path(_) if !self.has_key => {
                Some(TransparentOutputError::NoTransparentKey(addr))
            }
            Record::Path(path) if self.derived[path] == Some(addr) => None,
            Record::Path(_) => Some(TransparentOutputError::DerivationMismatch(addr)),
        }
    }

    /// Model: all payments of `value` to `addr` are in the transaction.
    fn all_paid(&self, addr: Address, value: Zatoshis) -> bool {
        self.requested(addr, value) <= self.paid(addr, value, self.output_count)
    }
}

/// TO-1: a transaction is accepted exactly when each output is accounted for and each
/// payment is made.
///
/// Of a group of equal outputs, the payments account for as many outputs as there are equal
/// payments. Each other output must pay an address that the account key derives.
#[kani::proof]
#[kani::unwind(4)]
fn a_transaction_is_accepted_exactly_when_all_is_accounted_for() {
    let case = any_case();
    let mut outputs_accounted_for = true;
    for i in 0..MAX_OUTPUTS {
        if i < case.output_count {
            outputs_accounted_for &= match case.outputs[i] {
                (None, _) => false,
                (Some(addr), value) => {
                    case.paid(addr, value, case.output_count) <= case.requested(addr, value)
                        || case.not_own(addr).is_none()
                }
            };
        }
    }
    let mut payments_made = true;
    for i in 0..MAX_PAYMENTS {
        let (addr, value) = case.payments[i];
        payments_made &= i >= case.payment_count || case.all_paid(addr, value);
    }

    let accepted = case.check().is_ok();
    kani::cover!(accepted && case.output_count == MAX_OUTPUTS && case.payment_count == 0);
    kani::cover!(accepted && case.output_count == MAX_OUTPUTS && case.payment_count == 2);
    kani::cover!(accepted && case.payment_count == MAX_PAYMENTS);
    kani::cover!(!outputs_accounted_for && payments_made);
    kani::cover!(outputs_accounted_for && !payments_made);
    assert!(accepted == (outputs_accounted_for && payments_made));
}

/// TO-2: a refusal names the first output that is not accounted for, and the reason. If there
/// is no such output, it names a payment that the transaction does not make.
#[kani::proof]
#[kani::unwind(4)]
fn a_refusal_names_the_first_cause() {
    let case = any_case();
    let first_cause = (0..case.output_count).find_map(|vout| match case.outputs[vout] {
        (None, _) => Some(TransparentOutputError::UnrecognizedScript { vout }),
        (Some(addr), value) if case.paid(addr, value, vout + 1) <= case.requested(addr, value) => {
            None
        }
        (Some(addr), _) => case.not_own(addr),
    });

    let result = case.check();
    kani::cover!(matches!(
        result,
        Err(TransparentOutputError::UnrecognizedScript { vout: 2 })
    ));
    kani::cover!(matches!(result, Err(TransparentOutputError::Lookup(_))));
    kani::cover!(matches!(
        result,
        Err(TransparentOutputError::UnknownAddress(_))
    ));
    kani::cover!(matches!(result, Err(TransparentOutputError::NotDerived(_))));
    kani::cover!(matches!(
        result,
        Err(TransparentOutputError::NoTransparentKey(_))
    ));
    kani::cover!(matches!(
        result,
        Err(TransparentOutputError::DerivationMismatch(_))
    ));
    kani::cover!(matches!(
        result,
        Err(TransparentOutputError::MissingPayment(_))
    ));
    match (first_cause, result) {
        (Some(cause), result) => assert!(result == Err(cause)),
        (None, Err(TransparentOutputError::MissingPayment(addr))) => {
            assert!((0..case.payment_count).any(|i| {
                case.payments[i].0 == addr && !case.all_paid(addr, case.payments[i].1)
            }));
        }
        (None, result) => assert!(result.is_ok()),
    }
}

/// The post-quantum outputs of one transaction, and the payments that it must make.
struct PqCase {
    outputs: [(Address, Zatoshis); MAX_OUTPUTS],
    output_count: usize,
    payments: [(Address, Zatoshis); MAX_PAYMENTS],
    payment_count: usize,
}

fn any_pq_case() -> PqCase {
    let case = PqCase {
        outputs: std::array::from_fn(|_| (kani::any(), any_value())),
        output_count: kani::any(),
        payments: std::array::from_fn(|_| (kani::any(), any_value())),
        payment_count: kani::any(),
    };
    kani::assume(case.output_count <= MAX_OUTPUTS);
    kani::assume(case.payment_count <= MAX_PAYMENTS);
    case
}

impl PqCase {
    fn check(&self) -> Result<(), PqOutputError<Address>> {
        let mut payments = self.payments.to_vec();
        payments.truncate(self.payment_count);
        code::check_pq_outputs(self.outputs.into_iter().take(self.output_count), payments)
    }

    /// Model: the number of payments that are equal to `item`.
    fn requested(&self, item: (Address, Zatoshis)) -> usize {
        let mut count = 0;
        for i in 0..MAX_PAYMENTS {
            count += usize::from(i < self.payment_count && self.payments[i] == item);
        }
        count
    }

    /// Model: the number of the first `end` outputs that are equal to `item`.
    fn paid(&self, item: (Address, Zatoshis), end: usize) -> usize {
        let mut count = 0;
        for i in 0..MAX_OUTPUTS {
            count += usize::from(i < end && self.outputs[i] == item);
        }
        count
    }
}

/// PQ-1: a transaction is accepted exactly when its post-quantum outputs are the requested
/// payments, in any order. Equal payments need an equal number of outputs.
#[kani::proof]
#[kani::unwind(4)]
fn post_quantum_outputs_are_exactly_the_payments() {
    let case = any_pq_case();
    let mut same = true;
    for i in 0..MAX_OUTPUTS {
        let output = case.outputs[i];
        same &= i >= case.output_count
            || case.paid(output, case.output_count) == case.requested(output);
    }
    for i in 0..MAX_PAYMENTS {
        let payment = case.payments[i];
        same &= i >= case.payment_count
            || case.paid(payment, case.output_count) == case.requested(payment);
    }

    let accepted = case.check().is_ok();
    kani::cover!(accepted && case.output_count == MAX_OUTPUTS);
    kani::cover!(accepted && case.output_count == 0);
    kani::cover!(!accepted && case.output_count == case.payment_count);
    assert!(accepted == same);
}

/// PQ-2: a refusal names the first output that no payment vouches for. If there is no such
/// output, it names a payment that the transaction does not make.
#[kani::proof]
#[kani::unwind(4)]
fn a_post_quantum_refusal_names_the_first_cause() {
    let case = any_pq_case();
    let first = (0..case.output_count)
        .find(|i| case.paid(case.outputs[*i], i + 1) > case.requested(case.outputs[*i]));

    let result = case.check();
    kani::cover!(matches!(
        result,
        Err(PqOutputError::Unrequested { index: 2 })
    ));
    kani::cover!(matches!(result, Err(PqOutputError::MissingPayment(_))));
    match (first, result) {
        (Some(index), result) => assert!(result == Err(PqOutputError::Unrequested { index })),
        (None, Err(PqOutputError::MissingPayment(receiver))) => {
            assert!((0..case.payment_count).any(|i| {
                let payment = case.payments[i];
                payment.0 == receiver
                    && case.paid(payment, case.output_count) < case.requested(payment)
            }));
        }
        (None, result) => assert!(result.is_ok()),
    }
}
