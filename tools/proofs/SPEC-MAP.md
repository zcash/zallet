# SPEC-MAP

This file connects each rule to its code and to its proof. `check.py` compares this file with
the source in both directions:

- **Spec to code:** each rule has a proof, and each proof passes.
- **Code to spec:** each function in the files below has a rule. `mutants.py` then changes the
  code, and each change must break a proof.

Levels:

- **Proved:** Kani examined all inputs, within the limits below.
- **Exhaustive:** a test examined each input of a finite set.
- **Property:** a test examined random inputs.

## Rules

| ID | Rule | Source of the rule | Code | Proof | Level |
| --- | --- | --- | --- | --- | --- |
| PP-1 | `meet` allows exactly what its two policies allow together | zcash/zcash#6240, `PrivacyPolicy` variants | `meet` | `meet_is_the_union_of_permissions` | Proved |
| PP-2 | A policy is compatible with a requirement exactly when it allows all of it | `is_compatible_with` | `is_compatible_with`, `allow_revealed_amounts`, `allow_revealed_recipients` | `compatibility_is_permission_inclusion` | Proved |
| PP-3 | A step requires the policy that allows exactly what the step reveals | `PrivacyPolicy` and `IncompatiblePrivacyPolicy` variants | `requirement` | `a_step_requires_exactly_what_it_reveals` | Proved |
| PP-4 | A proposal is accepted exactly when the policy allows all that it reveals. A refusal has the error of the first step that the policy does not allow | `enforce_privacy_policy` | `enforce_policy` | `enforcement_accepts_exactly_the_allowed_proposals` | Proved |
| PP-5 | The reported policy is the strictest one that is accepted | `required_privacy_policy` | `required_policy` | `the_reported_policy_is_the_strictest_sufficient_one` | Proved |
| PP-6 | A crossing is reported exactly when value can enter a pool from a different pool | `shielded_pool_crossed_into` | `shielded_pool_crossed_into`, `all_shielded_pools` | `a_crossing_is_reported_exactly_when_two_pools_differ` | Proved |
| PP-7 | Each policy has one name, and the name parses to the same policy | `z_sendmany` parameter `privacyPolicy` | `from`, `fmt`, `from_str` | `names_round_trip` | Exhaustive |
| PF-1 | Each fact about a step is true exactly when the inputs and the outputs of the step make it true | `StepFlows` fields | `flows` | `the_facts_are_those_of_the_step` | Exhaustive |
| SD-1 | A proposal is refused exactly when NU8 is active and one of its steps has a Sapling output and an input from outside the Sapling pool | `check_sapling_pool_deposit` | `breaks_sapling_deposit_rule`, `deposits_into_sapling` | `a_deposit_into_sapling_is_refused_exactly_from_nu8` | Exhaustive |
| SD-2 | From NU8, an accepted step adds no value to the Sapling pool | ZIP 219 | `breaks_sapling_deposit_rule`, `deposits_into_sapling` | `an_accepted_step_adds_no_value_to_sapling` | Proved |
| DU-1 | A transparent output is refused exactly when the node calls it dust | `Output::is_dust` in Zebra, `CTxOut::GetDustThreshold` in `zcashd` | `transparent_dust_threshold` | `the_threshold_is_the_node_rule` | Proved |
| AL-1 | The action limit is exceeded exactly when one side of the bundle exceeds it | `check_shielded_action_limits` | `exceeded` | `the_limit_applies_to_each_side` | Proved |
| SB-1 | The scan covers exactly the blocks of the range that are below the boundary | `clamp_to_boundary` | `clamp_to_boundary` | `the_scan_stops_at_the_boundary` | Proved |
| TO-1 | A transaction is accepted exactly when each transparent output is a requested payment or an address that the account key derives, and each payment is made | `check_transparent_outputs` | `account_for_outputs` | `a_transaction_is_accepted_exactly_when_all_is_accounted_for` | Proved |
| TO-2 | A refusal names the first output that is not accounted for and the reason, or else a payment that is absent | `TransparentOutputError` variants | `account_for_outputs` | `a_refusal_names_the_first_cause` | Proved |
| FP-1 | One more digit gives `10 * value + digit`, or a refusal | `ParseFixedPoint` in `zcashd` | `process_mantissa_digit` | `one_digit_extends_the_value_exactly` | Proved |
| FP-2 | The parser returns the exact value or refuses, for each text of 0 to 6 characters | JSON number grammar, `ParseFixedPoint` in `zcashd` | `parse_fixed_point` | `the_parser_equals_the_model_for_each_short_text` | Exhaustive |
| FP-3 | The parser returns the exact value or refuses, for long texts | JSON number grammar, `ParseFixedPoint` in `zcashd` | `parse_fixed_point` | `the_parser_equals_the_model_for_long_numbers`, `the_parser_equals_the_model_for_long_exponents`, `the_parser_equals_the_model_for_extreme_exponents`, `the_parser_equals_the_model_when_zeros_and_exponent_cancel` | Property |
| FP-4 | The parser returns each amount in the format that Zallet prints | `value_from_zatoshis` | `parse_fixed_point` | `the_parser_returns_each_printed_amount` | Property |

## Limits

- PP-4 and PP-5 examine proposals of at most three steps.
- PF-1 and SD-1 examine each step with at most three transparent inputs, three notes, two
  payments and two change outputs. The code is generic over the receivers, thus it can only
  compare them. SD-1 also examines combinations of at most three steps.
- PF-1 has the transparent inputs that a step spends from the chain. The facts do not tell that
  a step spends an output of a prior step, as the second step of a payment to a TEX address
  does.
- SD-2 examines one step with two notes, two payments, one change output, at most one
  transparent input and at most one input from a prior step. It assumes that the outputs of a
  step are not worth more than its inputs. `Step::from_parts` in `zcash_client_backend` checks
  this.
- PF-1, SD-1 and SD-2 start from the pools in `StepPools`. The function `step_pools` in
  `payments.rs` reads them from a proposal. `check_sapling_pool_deposit` reads whether NU8 is
  active at the target height. Both have unit tests and no proof.
- SB-1 examines ranges that have a block. For an empty range, `clamp_to_boundary` returns
  `Break` also when no boundary is set.
- TO-1 and TO-2 examine at most three outputs, three payments and two derivation paths.
- TO-1 and TO-2 use a small address type. The code is generic over this type, thus it can only
  compare addresses. The type has more values than a case has addresses. The proofs also assume
  that two equal addresses have the same record.
- TO-1 and TO-2 start from the record of an address and from the address at a path. The function
  `check_transparent_outputs` in `payments.rs` reads the record and derives the address with
  secp256k1. It has unit tests and no proof.
- The callers of `check_transparent_outputs` have no proof. `verify_transactions` supplies the
  outputs, and `proposed_transparent_payments` supplies the payments.
- FP-1 examines at most 17 pending zeros. With more zeros, each mantissa other than zero is
  refused.
- FP-2 uses `x` for all characters that are not in the grammar.
- DU-1 has a copy of the Zebra formula. The proof does not call Zebra.

## Equivalent changes

These changes to the code have no effect on a result. No proof can find them.

- `dust.rs: replace > with ==`: the two output sizes have the same threshold.
- `dust.rs: replace > with <`: the two output sizes have the same threshold.
- `dust.rs: replace > with >=`: the two output sizes have the same threshold.
- `fixed_point.rs: replace > with >= in parse_fixed_point`: an exponent of 17 digits is
  refused with each comparison.
