//! The figures that tell a link from a coincidence.

/// Lower end of the 95 % confidence interval of a share, after Wilson (1927).
pub fn wilson_lower(right: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    const Z: f64 = 1.96;
    let n = total as f64;
    let p = right as f64 / n;
    let spread = Z * (p * (1.0 - p) / n + Z * Z / (4.0 * n * n)).sqrt();
    (p + Z * Z / (2.0 * n) - spread) / (1.0 + Z * Z / n)
}

/// How a rule that proposes relations has done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// What it says counts as stated.
    Trusted,
    /// What it says is asked about.
    Asked,
    /// It was wrong too often and is not heard any more.
    Off,
}

pub fn trust(right: u64, wrong: u64) -> Trust {
    let total = right + wrong;
    if wilson_lower(right, total) >= 0.90 {
        Trust::Trusted
    } else if total >= 10 && right * 2 < total {
        Trust::Off
    } else {
        Trust::Asked
    }
}

/// Logarithms of the factorials up to a number, for exact probabilities.
pub struct Factorials(Vec<f64>);

impl Factorials {
    pub fn up_to(n: usize) -> Self {
        let mut table = Vec::with_capacity(n + 1);
        table.push(0.0);
        for i in 1..=n {
            table.push(table[i - 1] + (i as f64).ln());
        }
        Self(table)
    }

    fn choose(&self, n: usize, k: usize) -> f64 {
        self.0[n] - self.0[k] - self.0[n - k]
    }

    /// The chance that two who are in `a` and `b` of `n` events share at least `shared` of them
    /// when nothing links them: the upper tail of the hypergeometric distribution.
    pub fn chance(&self, n: usize, a: usize, b: usize, shared: usize) -> f64 {
        let all = self.choose(n, b);
        let mut sum = 0.0;
        for x in shared.max((a + b).saturating_sub(n))..=a.min(b) {
            let term = (self.choose(a, x) + self.choose(n - a, b - x) - all).exp();
            sum += term;
            if term < sum * 1e-12 {
                break;
            }
        }
        sum.min(1.0)
    }
}

/// Normalised pointwise mutual information, from -1 (never together) to 1 (always).
pub fn npmi(n: usize, a: usize, b: usize, shared: usize) -> f64 {
    if shared == 0 {
        return -1.0;
    }
    if shared == n {
        return 1.0;
    }
    let (n, a, b, shared) = (n as f64, a as f64, b as f64, shared as f64);
    (shared * n / (a * b)).log2() / -(shared / n).log2()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-3 * b.abs().max(1e-9), "{a} is not {b}");
    }

    #[test]
    fn trust_takes_thirty_five_in_a_row() {
        close(wilson_lower(8, 10), 0.4902);
        assert_eq!(trust(34, 0), Trust::Asked);
        assert_eq!(trust(35, 0), Trust::Trusted);
        assert_eq!(trust(35, 1), Trust::Asked);
        assert_eq!(trust(4, 5), Trust::Asked);
        assert_eq!(trust(4, 6), Trust::Off);
        assert_eq!(trust(5, 5), Trust::Asked);
    }

    #[test]
    fn the_chance_of_meeting_is_exact() {
        // Of 10 events, one is in 4 and the other in 3. Sharing 2 or more:
        // (C(4,2)·C(6,1) + C(4,3)) / C(10,3) = (36 + 4) / 120.
        let f = Factorials::up_to(10);
        close(f.chance(10, 4, 3, 2), 40.0 / 120.0);
        close(f.chance(10, 4, 3, 3), 4.0 / 120.0);
        close(f.chance(10, 4, 3, 0), 1.0);
        // Two who fill the events between them cannot but meet.
        close(f.chance(10, 8, 7, 5), 1.0);
    }

    #[test]
    fn meeting_someone_who_is_everywhere_is_no_link() {
        // An archive of 41,000 events and 60,000 pairs that ever met.
        let f = Factorials::up_to(41_000);
        let limit = 0.01 / 60_000.0;
        // Twenty papers, three with the power company that is in 4,000.
        assert!(f.chance(41_000, 20, 4_000, 3) > 0.3);
        // Five papers each, two of them shared: 10 · 20 / 41,000².
        close(f.chance(41_000, 5, 5, 2), 10.0 * 20.0 / 41_000f64.powi(2));
        assert!(f.chance(41_000, 5, 5, 2) < limit);
    }

    #[test]
    fn npmi_runs_from_never_to_always() {
        assert_eq!(npmi(100, 5, 5, 0), -1.0);
        close(npmi(100, 5, 5, 5), 1.0);
        // log2(2·100/25) / -log2(2/100) = 3 / 5.644
        close(npmi(100, 5, 5, 2), 0.5315);
    }
}
