use serde::Serialize;

pub const MAX_ALIQUOT_ANALYSIS_VALUE: u64 = 1_000_000_000_000;
pub const MAX_AMICABLE_SIEVE_LIMIT: u64 = 1_000_000;

const SMALL_PRIMES: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
// This seven-base set is deterministic over the complete u64 domain.
const MILLER_RABIN_U64_BASES: [u64; 7] = [2, 325, 9_375, 28_178, 450_775, 9_780_504, 1_795_265_022];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NumberTheoryReport {
    pub number: u64,
    pub is_prime: bool,
    pub primality_method: &'static str,
    pub proper_divisor_sum: u64,
    pub classification: &'static str,
    pub amicable_partner: Option<u64>,
    pub amicable_status: &'static str,
    pub analysis_limit: u64,
    pub proof_status: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AmicablePair {
    pub smaller: u64,
    pub larger: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AliquotSequenceReport {
    pub start: u64,
    pub terms: Vec<u64>,
    pub termination_status: &'static str,
    pub cycle_start_index: Option<usize>,
    pub cycle_length: Option<usize>,
    pub analysis_limit: u64,
    pub proof_status: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AmicableSearchReport {
    pub search_limit: u64,
    pub pair_count: usize,
    pub pairs: Vec<AmicablePair>,
    pub algorithm: &'static str,
    pub proof_status: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PrimePowerFactor {
    pub prime: u64,
    pub exponent: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ArithmeticFunctionsReport {
    pub number: u64,
    pub prime_factorization: Vec<PrimePowerFactor>,
    pub divisor_count: u64,
    pub euler_totient: u64,
    pub mobius: i8,
    pub sigma: u64,
    pub proper_divisor_sum: u64,
    pub radical: u64,
    pub analysis_limit: u64,
    pub algorithm: &'static str,
    pub proof_status: &'static str,
}

fn modular_multiply(left: u64, right: u64, modulus: u64) -> u64 {
    ((u128::from(left) * u128::from(right)) % u128::from(modulus)) as u64
}

fn modular_power(mut base: u64, mut exponent: u64, modulus: u64) -> u64 {
    let mut result = 1_u64;
    base %= modulus;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = modular_multiply(result, base, modulus);
        }
        base = modular_multiply(base, base, modulus);
        exponent >>= 1;
    }
    result
}

/// Deterministic Miller-Rabin primality test for every unsigned 64-bit integer.
pub fn is_prime_u64(value: u64) -> bool {
    if value < 2 {
        return false;
    }
    for prime in SMALL_PRIMES {
        if value % prime == 0 {
            return value == prime;
        }
    }

    let mut odd_part = value - 1;
    let mut power_of_two = 0_u32;
    while odd_part & 1 == 0 {
        odd_part >>= 1;
        power_of_two += 1;
    }

    for witness in MILLER_RABIN_U64_BASES {
        let base = witness % value;
        if base == 0 {
            continue;
        }
        let mut result = modular_power(base, odd_part, value);
        if result == 1 || result == value - 1 {
            continue;
        }
        let mut reached_minus_one = false;
        for _ in 1..power_of_two {
            result = modular_multiply(result, result, value);
            if result == value - 1 {
                reached_minus_one = true;
                break;
            }
        }
        if !reached_minus_one {
            return false;
        }
    }
    true
}

fn proper_divisor_sum(value: u64) -> Result<u64, String> {
    if value == 0 {
        return Err("zero has no finite positive-integer proper-divisor sum".into());
    }
    if value == 1 {
        return Ok(0);
    }

    let mut remaining = value;
    let mut sigma = 1_u128;
    let mut factor = 2_u64;

    while factor <= remaining / factor {
        if remaining % factor == 0 {
            let mut term = 1_u128;
            let mut geometric_sum = 1_u128;
            while remaining % factor == 0 {
                remaining /= factor;
                term = term.checked_mul(u128::from(factor))
                    .ok_or_else(|| "divisor-sum factor overflow".to_string())?;
                geometric_sum = geometric_sum.checked_add(term)
                    .ok_or_else(|| "divisor-sum geometric-series overflow".to_string())?;
            }
            sigma = sigma.checked_mul(geometric_sum)
                .ok_or_else(|| "divisor-sum product overflow".to_string())?;
        }
        factor = if factor == 2 { 3 } else {
            factor.checked_add(2).ok_or_else(|| "factor iteration overflow".to_string())?
        };
    }
    if remaining > 1 {
        sigma = sigma.checked_mul(1 + u128::from(remaining))
            .ok_or_else(|| "divisor-sum final factor overflow".to_string())?;
    }

    let sum = sigma.checked_sub(u128::from(value))
        .ok_or_else(|| "proper-divisor sum underflow".to_string())?;
    u64::try_from(sum).map_err(|_| "proper-divisor sum exceeds u64".into())
}


/// Exact prime factorization by bounded trial division.
pub fn factorize_positive_integer(value: u64) -> Result<Vec<PrimePowerFactor>, String> {
    if value == 0 {
        return Err("prime factorization requires a positive integer".into());
    }
    if value > MAX_ALIQUOT_ANALYSIS_VALUE {
        return Err(format!("prime factorization is bounded to {MAX_ALIQUOT_ANALYSIS_VALUE}"));
    }

    let mut remaining = value;
    let mut factors = Vec::new();
    let mut candidate = 2_u64;
    while candidate <= remaining / candidate {
        if remaining % candidate == 0 {
            let mut exponent = 0_u32;
            while remaining % candidate == 0 {
                remaining /= candidate;
                exponent = exponent.checked_add(1)
                    .ok_or_else(|| "prime factor exponent overflow".to_string())?;
            }
            factors.push(PrimePowerFactor { prime: candidate, exponent });
        }
        candidate = if candidate == 2 {
            3
        } else {
            candidate.checked_add(2)
                .ok_or_else(|| "prime factor candidate overflow".to_string())?
        };
    }
    if remaining > 1 {
        factors.push(PrimePowerFactor { prime: remaining, exponent: 1 });
    }
    Ok(factors)
}

/// Compute multiplicative arithmetic functions exactly on 1..=10^12.
/// These are algorithmically exact results, not Lean-kernel formal proofs.
pub fn analyze_arithmetic_functions(value: u64) -> Result<ArithmeticFunctionsReport, String> {
    let factors = factorize_positive_integer(value)?;
    let mut divisor_count = 1_u128;
    let mut euler_totient = u128::from(value);
    let mut mobius = 1_i8;
    let mut sigma = 1_u128;
    let mut radical = 1_u128;

    for factor in &factors {
        let prime = u128::from(factor.prime);
        let exponent_plus_one = factor.exponent.checked_add(1)
            .ok_or_else(|| "divisor-count exponent overflow".to_string())?;
        divisor_count = divisor_count.checked_mul(u128::from(exponent_plus_one))
            .ok_or_else(|| "divisor-count product overflow".to_string())?;

        euler_totient = (euler_totient / prime).checked_mul(prime - 1)
            .ok_or_else(|| "Euler totient product overflow".to_string())?;

        if factor.exponent > 1 {
            mobius = 0;
        } else if mobius != 0 {
            mobius = -mobius;
        }

        let mut prime_power = 1_u128;
        let mut geometric_sum = 1_u128;
        for _ in 0..factor.exponent {
            prime_power = prime_power.checked_mul(prime)
                .ok_or_else(|| "sigma prime-power overflow".to_string())?;
            geometric_sum = geometric_sum.checked_add(prime_power)
                .ok_or_else(|| "sigma geometric-series overflow".to_string())?;
        }
        sigma = sigma.checked_mul(geometric_sum)
            .ok_or_else(|| "sigma product overflow".to_string())?;
        radical = radical.checked_mul(prime)
            .ok_or_else(|| "radical product overflow".to_string())?;
    }

    let proper_divisor_sum = sigma.checked_sub(u128::from(value))
        .ok_or_else(|| "proper-divisor sum underflow".to_string())?;

    Ok(ArithmeticFunctionsReport {
        number: value,
        prime_factorization: factors,
        divisor_count: u64::try_from(divisor_count)
            .map_err(|_| "divisor count exceeds u64".to_string())?,
        euler_totient: u64::try_from(euler_totient)
            .map_err(|_| "Euler totient exceeds u64".to_string())?,
        mobius,
        sigma: u64::try_from(sigma).map_err(|_| "sigma exceeds u64".to_string())?,
        proper_divisor_sum: u64::try_from(proper_divisor_sum)
            .map_err(|_| "proper-divisor sum exceeds u64".to_string())?,
        radical: u64::try_from(radical).map_err(|_| "radical exceeds u64".to_string())?,
        analysis_limit: MAX_ALIQUOT_ANALYSIS_VALUE,
        algorithm: "BOUNDED_TRIAL_DIVISION_MULTIPLICATIVE_ARITHMETIC_FUNCTIONS",
        proof_status: "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF",
    })
}

fn classification(value: u64, divisor_sum: u64) -> &'static str {
    match divisor_sum.cmp(&value) {
        std::cmp::Ordering::Less => "DEFICIENT",
        std::cmp::Ordering::Equal => "PERFECT",
        std::cmp::Ordering::Greater => "ABUNDANT",
    }
}

/// Exact integer classification. Divisor-sum analysis is deliberately bounded;
/// primality itself remains available over the full u64 domain via is_prime_u64.
pub fn analyze_positive_integer(value: u64) -> Result<NumberTheoryReport, String> {
    if value == 0 {
        return Err("number-theory requires a positive integer".into());
    }
    if value > MAX_ALIQUOT_ANALYSIS_VALUE {
        return Err(format!(
            "proper-divisor analysis is bounded to {MAX_ALIQUOT_ANALYSIS_VALUE}; use is-prime for the full u64 primality domain"
        ));
    }

    let divisor_sum = proper_divisor_sum(value)?;
    let amicable_partner = if divisor_sum == 0 || divisor_sum == value
        || divisor_sum > MAX_ALIQUOT_ANALYSIS_VALUE {
        None
    } else if proper_divisor_sum(divisor_sum)? == value {
        Some(divisor_sum)
    } else {
        None
    };
    let amicable_status = if divisor_sum == value {
        "PERFECT_NUMBER_NOT_A_DISTINCT_AMICABLE_PAIR"
    } else if divisor_sum > MAX_ALIQUOT_ANALYSIS_VALUE {
        "PARTNER_OUTSIDE_ANALYSIS_BOUND"
    } else if amicable_partner.is_some() {
        "AMICABLE_PAIR_MEMBER"
    } else {
        "NOT_AMICABLE"
    };

    Ok(NumberTheoryReport {
        number: value,
        is_prime: is_prime_u64(value),
        primality_method: "DETERMINISTIC_MILLER_RABIN_U64",
        proper_divisor_sum: divisor_sum,
        classification: classification(value, divisor_sum),
        amicable_partner,
        amicable_status,
        analysis_limit: MAX_ALIQUOT_ANALYSIS_VALUE,
        proof_status: "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF",
    })
}

/// Follow the exact aliquot-sum map within the bounded factorization domain.
/// Repeated values identify a cycle; reaching zero identifies a terminating chain.
pub fn analyze_aliquot_sequence(start: u64, max_terms: usize) -> Result<AliquotSequenceReport, String> {
    if start == 0 || start > MAX_ALIQUOT_ANALYSIS_VALUE {
        return Err(format!("aliquot-sequence start must be in 1..={MAX_ALIQUOT_ANALYSIS_VALUE}"));
    }
    if !(1..=1_000).contains(&max_terms) {
        return Err("aliquot-sequence max-terms must be in 1..=1000".into());
    }

    let mut terms = Vec::new();
    let mut seen = std::collections::BTreeMap::<u64, usize>::new();
    let mut current = start;

    for _ in 0..max_terms {
        seen.insert(current, terms.len());
        terms.push(current);

        let next = proper_divisor_sum(current)?;
        if next == 0 {
            return Ok(AliquotSequenceReport {
                start, terms, termination_status: "TERMINATES_AT_ZERO",
                cycle_start_index: None, cycle_length: None,
                analysis_limit: MAX_ALIQUOT_ANALYSIS_VALUE,
                proof_status: "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF",
            });
        }
        if next > MAX_ALIQUOT_ANALYSIS_VALUE {
            terms.push(next);
            return Ok(AliquotSequenceReport {
                start, terms, termination_status: "NEXT_TERM_OUTSIDE_ANALYSIS_BOUND",
                cycle_start_index: None, cycle_length: None,
                analysis_limit: MAX_ALIQUOT_ANALYSIS_VALUE,
                proof_status: "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF",
            });
        }
        if let Some(&cycle_start_index) = seen.get(&next) {
            let cycle_length = terms.len() - cycle_start_index;
            return Ok(AliquotSequenceReport {
                start, terms,
                termination_status: if cycle_length == 1 { "PERFECT_NUMBER_FIXED_POINT" } else if cycle_length == 2 { "AMICABLE_PAIR_CYCLE" } else { "SOCIABLE_CYCLE" },
                cycle_start_index: Some(cycle_start_index), cycle_length: Some(cycle_length),
                analysis_limit: MAX_ALIQUOT_ANALYSIS_VALUE,
                proof_status: "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF",
            });
        }
        current = next;
    }

    Ok(AliquotSequenceReport {
        start, terms, termination_status: "STEP_LIMIT_REACHED",
        cycle_start_index: None, cycle_length: None,
        analysis_limit: MAX_ALIQUOT_ANALYSIS_VALUE,
        proof_status: "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF",
    })
}

pub fn search_amicable_pairs(limit: u64) -> Result<AmicableSearchReport, String> {
    if limit < 2 || limit > MAX_AMICABLE_SIEVE_LIMIT {
        return Err(format!(
            "amicable-pairs limit must be in 2..={MAX_AMICABLE_SIEVE_LIMIT}"
        ));
    }
    let size = usize::try_from(limit)
        .map_err(|_| "amicable-pairs limit does not fit this platform".to_string())?;
    let mut sums = vec![0_u64; size + 1];

    for divisor in 1..=(size / 2) {
        let mut multiple = divisor * 2;
        while multiple <= size {
            sums[multiple] = sums[multiple].checked_add(divisor as u64)
                .ok_or_else(|| "aliquot-sum sieve overflow".to_string())?;
            multiple += divisor;
        }
    }

    let mut pairs = Vec::new();
    for smaller in 2..=size {
        let larger = sums[smaller];
        if larger > smaller as u64
            && larger <= limit
            && sums[larger as usize] == smaller as u64
        {
            pairs.push(AmicablePair {
                smaller: smaller as u64,
                larger,
            });
        }
    }

    Ok(AmicableSearchReport {
        search_limit: limit,
        pair_count: pairs.len(),
        pairs,
        algorithm: "BOUNDED_ALIQUOT_SUM_SIEVE_O_N_LOG_N",
        proof_status: "EXACT_ALGORITHMIC_SEARCH_NOT_A_LEAN_FORMAL_PROOF",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_miller_rabin_handles_u64_boundaries_and_pseudoprimes() {
        assert!(!is_prime_u64(0));
        assert!(!is_prime_u64(1));
        assert!(is_prime_u64(2));
        assert!(is_prime_u64(37));
        assert!(is_prime_u64(18_446_744_073_709_551_557));
        assert!(!is_prime_u64(u64::MAX));
        assert!(!is_prime_u64(561));
        assert!(!is_prime_u64(341_550_071_728_321));
        assert!(!is_prime_u64(3_825_123_056_546_413_051));
    }

    #[test]
    fn exact_proper_divisor_sums_cover_known_values() {
        assert_eq!(proper_divisor_sum(1).unwrap(), 0);
        assert_eq!(proper_divisor_sum(6).unwrap(), 6);
        assert_eq!(proper_divisor_sum(12).unwrap(), 16);
        assert_eq!(proper_divisor_sum(28).unwrap(), 28);
        assert_eq!(proper_divisor_sum(220).unwrap(), 284);
        assert_eq!(proper_divisor_sum(284).unwrap(), 220);
        assert!(proper_divisor_sum(0).is_err());
    }

    #[test]
    fn classifies_deficient_perfect_and_abundant_numbers() {
        assert_eq!(analyze_positive_integer(8).unwrap().classification, "DEFICIENT");
        assert_eq!(analyze_positive_integer(6).unwrap().classification, "PERFECT");
        assert_eq!(analyze_positive_integer(12).unwrap().classification, "ABUNDANT");
        assert_eq!(analyze_positive_integer(220).unwrap().amicable_partner, Some(284));
    }

    #[test]
    fn amicable_sieve_finds_the_220_284_pair_without_duplicate_orientation() {
        let result = search_amicable_pairs(300).unwrap();
        assert_eq!(result.pair_count, 1);
        assert_eq!(result.pairs[0], AmicablePair { smaller: 220, larger: 284 });
    }

    #[test]
    fn aliquot_sequences_identify_perfect_and_amicable_cycles() {
        let perfect = analyze_aliquot_sequence(6, 10).unwrap();
        assert_eq!(perfect.terms, vec![6]);
        assert_eq!(perfect.termination_status, "PERFECT_NUMBER_FIXED_POINT");
        assert_eq!(perfect.cycle_length, Some(1));
        assert_eq!(analyze_aliquot_sequence(6, 1).unwrap().termination_status, "PERFECT_NUMBER_FIXED_POINT");

        let amicable = analyze_aliquot_sequence(220, 10).unwrap();
        assert_eq!(amicable.terms, vec![220, 284]);
        assert_eq!(amicable.termination_status, "AMICABLE_PAIR_CYCLE");
        assert_eq!(amicable.cycle_length, Some(2));
    }

    #[test]
    fn aliquot_sequences_identify_terminating_chains_and_step_limits() {
        let terminating = analyze_aliquot_sequence(12, 20).unwrap();
        assert_eq!(terminating.terms, vec![12, 16, 15, 9, 4, 3, 1]);
        assert_eq!(terminating.termination_status, "TERMINATES_AT_ZERO");

        let limited = analyze_aliquot_sequence(12, 2).unwrap();
        assert_eq!(limited.terms, vec![12, 16]);
        assert_eq!(limited.termination_status, "STEP_LIMIT_REACHED");
    }

    #[test]
    fn aliquot_sequence_rejects_values_outside_its_declared_domain() {
        assert!(analyze_aliquot_sequence(0, 10).is_err());
        assert!(analyze_aliquot_sequence(MAX_ALIQUOT_ANALYSIS_VALUE + 1, 10).is_err());
        assert!(analyze_aliquot_sequence(12, 0).is_err());
        assert!(analyze_aliquot_sequence(12, 1_001).is_err());
    }

    #[test]
    fn rejects_zero_oversized_factorization_and_unbounded_sieve_requests() {
        assert!(analyze_positive_integer(0).is_err());
        assert!(analyze_positive_integer(MAX_ALIQUOT_ANALYSIS_VALUE + 1).is_err());
        assert!(search_amicable_pairs(1).is_err());
        assert!(search_amicable_pairs(MAX_AMICABLE_SIEVE_LIMIT + 1).is_err());
    }
    #[test]
    fn arithmetic_functions_match_known_values_and_unit_edge_case() {
        let one = analyze_arithmetic_functions(1).unwrap();
        assert!(one.prime_factorization.is_empty());
        assert_eq!(one.divisor_count, 1);
        assert_eq!(one.euler_totient, 1);
        assert_eq!(one.mobius, 1);
        assert_eq!(one.sigma, 1);
        assert_eq!(one.proper_divisor_sum, 0);
        assert_eq!(one.radical, 1);

        let twelve = analyze_arithmetic_functions(12).unwrap();
        assert_eq!(twelve.prime_factorization, vec![
            PrimePowerFactor { prime: 2, exponent: 2 },
            PrimePowerFactor { prime: 3, exponent: 1 },
        ]);
        assert_eq!(twelve.divisor_count, 6);
        assert_eq!(twelve.euler_totient, 4);
        assert_eq!(twelve.mobius, 0);
        assert_eq!(twelve.sigma, 28);
        assert_eq!(twelve.proper_divisor_sum, 16);
        assert_eq!(twelve.radical, 6);

        let thirty = analyze_arithmetic_functions(30).unwrap();
        assert_eq!(thirty.divisor_count, 8);
        assert_eq!(thirty.euler_totient, 8);
        assert_eq!(thirty.mobius, -1);
        assert_eq!(thirty.sigma, 72);
        assert_eq!(thirty.proper_divisor_sum, 42);
        assert_eq!(thirty.radical, 30);

        let prime = analyze_arithmetic_functions(13).unwrap();
        assert_eq!(prime.divisor_count, 2);
        assert_eq!(prime.euler_totient, 12);
        assert_eq!(prime.mobius, -1);
        assert_eq!(prime.sigma, 14);
        assert_eq!(prime.proper_divisor_sum, 1);
        assert_eq!(prime.radical, 13);

        let amicable_member = analyze_arithmetic_functions(220).unwrap();
        assert_eq!(amicable_member.divisor_count, 12);
        assert_eq!(amicable_member.euler_totient, 80);
        assert_eq!(amicable_member.mobius, 0);
        assert_eq!(amicable_member.sigma, 504);
        assert_eq!(amicable_member.proper_divisor_sum, 284);
        assert_eq!(amicable_member.radical, 110);
        assert_eq!(amicable_member.proof_status, "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF");
    }

    fn reference_gcd(mut left: u64, mut right: u64) -> u64 {
        while right != 0 {
            let remainder = left % right;
            left = right;
            right = remainder;
        }
        left
    }

    fn reference_is_prime(value: u64) -> bool {
        if value < 2 {
            return false;
        }
        let mut divisor = 2_u64;
        while divisor <= value / divisor {
            if value % divisor == 0 {
                return false;
            }
            divisor += 1;
        }
        true
    }

    fn reference_mobius_and_radical(value: u64) -> (i8, u64) {
        let mut remaining = value;
        let mut distinct = 0_u32;
        let mut square_factor = false;
        let mut radical = 1_u64;
        let mut candidate = 2_u64;
        while candidate <= remaining {
            if reference_is_prime(candidate) && value % candidate == 0 {
                distinct += 1;
                radical *= candidate;
                let mut exponent = 0_u32;
                while remaining % candidate == 0 {
                    remaining /= candidate;
                    exponent += 1;
                }
                if exponent > 1 {
                    square_factor = true;
                }
            }
            candidate += 1;
        }
        let mobius = if square_factor {
            0
        } else if distinct % 2 == 0 {
            1
        } else {
            -1
        };
        (mobius, radical)
    }

    #[test]
    fn arithmetic_functions_match_independent_brute_force_for_one_through_five_hundred() {
        for value in 1_u64..=500 {
            let report = analyze_arithmetic_functions(value).unwrap();
            let divisors = (1..=value).filter(|candidate| value % candidate == 0).collect::<Vec<_>>();
            let expected_sigma = divisors.iter().copied().sum::<u64>();
            let expected_phi = (1..=value).filter(|candidate| reference_gcd(*candidate, value) == 1).count() as u64;
            let (expected_mobius, expected_radical) = reference_mobius_and_radical(value);

            assert_eq!(report.divisor_count, divisors.len() as u64, "divisor_count({value})");
            assert_eq!(report.euler_totient, expected_phi, "phi({value})");
            assert_eq!(report.mobius, expected_mobius, "mu({value})");
            assert_eq!(report.sigma, expected_sigma, "sigma({value})");
            assert_eq!(report.proper_divisor_sum, expected_sigma - value, "aliquot({value})");
            assert_eq!(report.radical, expected_radical, "radical({value})");

            let reconstructed = report.prime_factorization.iter().fold(1_u128, |product, factor| {
                product * u128::from(factor.prime).pow(factor.exponent)
            });
            assert_eq!(reconstructed, u128::from(value), "factorization({value})");
        }
    }

    #[test]
    fn arithmetic_factorization_respects_positive_and_declared_upper_bounds() {
        assert!(factorize_positive_integer(0).is_err());
        assert!(analyze_arithmetic_functions(0).is_err());
        assert!(factorize_positive_integer(MAX_ALIQUOT_ANALYSIS_VALUE + 1).is_err());
        assert!(analyze_arithmetic_functions(MAX_ALIQUOT_ANALYSIS_VALUE + 1).is_err());

        let boundary = analyze_arithmetic_functions(MAX_ALIQUOT_ANALYSIS_VALUE).unwrap();
        assert_eq!(boundary.number, MAX_ALIQUOT_ANALYSIS_VALUE);
        assert_eq!(boundary.proper_divisor_sum + boundary.number, boundary.sigma);
    }

}
