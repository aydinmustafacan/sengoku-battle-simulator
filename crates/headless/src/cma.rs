//! CMA-ES (Hansen's (mu/mu_w, lambda) form): searches for the best point in the
//! unit cube when all we can do is try points and get a noisy score.
use rand::RngExt;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cma {
    pub generation: u32,
    pub mean: Vec<f64>,
    pub sigma: f64,
    /// Covariance, row by row.
    cov: Vec<Vec<f64>>,
    path_c: Vec<f64>,
    path_s: Vec<f64>,
}

impl Cma {
    pub fn new(mean: Vec<f64>, sigma: f64) -> Self {
        let n = mean.len();
        let cov = (0..n).map(|i| (0..n).map(|j| (i == j) as u8 as f64).collect()).collect();
        Cma { generation: 0, mean, sigma, cov, path_c: vec![0.0; n], path_s: vec![0.0; n] }
    }

    /// The customary number of points per generation.
    pub fn population(&self) -> usize {
        4 + (3.0 * (self.mean.len() as f64).ln()) as usize
    }

    /// Points to try, all within the unit cube.
    pub fn ask(&self, count: usize, rng: &mut impl RngExt) -> Vec<Vec<f64>> {
        let n = self.mean.len();
        let (values, vectors) = eigen(&self.cov);
        (0..count)
            .map(|_| {
                let z: Vec<f64> = (0..n).map(|k| gauss(rng) * values[k].max(1e-14).sqrt()).collect();
                (0..n)
                    .map(|i| {
                        let y: f64 = (0..n).map(|k| vectors[i][k] * z[k]).sum();
                        (self.mean[i] + self.sigma * y).clamp(0.0, 1.0)
                    })
                    .collect()
            })
            .collect()
    }

    /// Learn from the points and their scores (higher is better).
    pub fn tell(&mut self, points: &[Vec<f64>], scores: &[f64]) {
        let n = self.mean.len();
        let nf = n as f64;
        let mut order: Vec<usize> = (0..points.len()).collect();
        order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        let mu = points.len() / 2;
        let raw: Vec<f64> = (0..mu).map(|i| (mu as f64 + 0.5).ln() - (i as f64 + 1.0).ln()).collect();
        let total: f64 = raw.iter().sum();
        let w: Vec<f64> = raw.iter().map(|x| x / total).collect();
        let mu_eff = 1.0 / w.iter().map(|x| x * x).sum::<f64>();

        let cs = (mu_eff + 2.0) / (nf + mu_eff + 5.0);
        let damps = 1.0 + 2.0 * (((mu_eff - 1.0) / (nf + 1.0)).sqrt() - 1.0).max(0.0) + cs;
        let cc = (4.0 + mu_eff / nf) / (nf + 4.0 + 2.0 * mu_eff / nf);
        let c1 = 2.0 / ((nf + 1.3).powi(2) + mu_eff);
        let cmu = (1.0 - c1).min(2.0 * (mu_eff - 2.0 + 1.0 / mu_eff) / ((nf + 2.0).powi(2) + mu_eff));
        let chi = nf.sqrt() * (1.0 - 1.0 / (4.0 * nf) + 1.0 / (21.0 * nf * nf));

        // Steps in units of sigma.
        let steps: Vec<Vec<f64>> =
            order[..mu].iter().map(|&k| (0..n).map(|i| (points[k][i] - self.mean[i]) / self.sigma).collect()).collect();
        let mean_step: Vec<f64> = (0..n).map(|i| steps.iter().zip(&w).map(|(s, w)| s[i] * w).sum()).collect();
        for (m, step) in self.mean.iter_mut().zip(&mean_step) {
            *m = (*m + self.sigma * step).clamp(0.0, 1.0);
        }

        // cov^(-1/2) * mean_step
        let (values, vectors) = eigen(&self.cov);
        let along: Vec<f64> =
            (0..n).map(|k| (0..n).map(|i| vectors[i][k] * mean_step[i]).sum::<f64>() / values[k].max(1e-14).sqrt()).collect();
        let whitened: Vec<f64> = (0..n).map(|i| (0..n).map(|k| vectors[i][k] * along[k]).sum()).collect();
        for (p, x) in self.path_s.iter_mut().zip(&whitened) {
            *p = (1.0 - cs) * *p + (cs * (2.0 - cs) * mu_eff).sqrt() * x;
        }
        let length = self.path_s.iter().map(|x| x * x).sum::<f64>().sqrt();
        let g = self.generation as i32 + 1;
        let settled = length / (1.0 - (1.0 - cs).powi(2 * g)).sqrt() / chi < 1.4 + 2.0 / (nf + 1.0);
        for (p, x) in self.path_c.iter_mut().zip(&mean_step) {
            *p = (1.0 - cc) * *p + if settled { (cc * (2.0 - cc) * mu_eff).sqrt() * x } else { 0.0 };
        }
        let lost = if settled { 0.0 } else { cc * (2.0 - cc) };
        for i in 0..n {
            for j in 0..n {
                let rank_mu: f64 = steps.iter().zip(&w).map(|(s, w)| w * s[i] * s[j]).sum();
                let old = self.cov[i][j];
                self.cov[i][j] = (1.0 - c1 - cmu) * old + c1 * (self.path_c[i] * self.path_c[j] + lost * old) + cmu * rank_mu;
            }
        }
        self.sigma = (self.sigma * ((cs / damps) * (length / chi - 1.0)).exp()).clamp(0.01, 0.5);
        self.generation += 1;
    }
}

fn gauss(rng: &mut impl RngExt) -> f64 {
    let (u, v): (f64, f64) = (rng.random_range(1e-12..1.0), rng.random_range(0.0..1.0));
    (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
}

/// Eigenvalues and eigenvectors (as columns) of a symmetric matrix, by Jacobi
/// rotations.
fn eigen(m: &[Vec<f64>]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = m.len();
    let mut a = m.to_vec();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| (i == j) as u8 as f64).collect()).collect();
    for _ in 0..60 {
        let off: f64 = (0..n).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        if off < 1e-20 {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q].abs() < 1e-18 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut() {
                    let (x, y) = (row[p], row[q]);
                    (row[p], row[q]) = (c * x - s * y, s * x + c * y);
                }
                for k in 0..n {
                    let (x, y) = (a[p][k], a[q][k]);
                    (a[p][k], a[q][k]) = (c * x - s * y, s * x + c * y);
                }
                for row in v.iter_mut() {
                    let (x, y) = (row[p], row[q]);
                    (row[p], row[q]) = (c * x - s * y, s * x + c * y);
                }
            }
        }
    }
    ((0..n).map(|i| a[i][i]).collect(), v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn eigen_takes_a_matrix_apart_and_back_together() {
        let m = vec![vec![4.0, 1.0, 0.5], vec![1.0, 3.0, -0.7], vec![0.5, -0.7, 2.0]];
        let (values, v) = eigen(&m);
        for i in 0..3 {
            for j in 0..3 {
                let back: f64 = (0..3).map(|k| v[i][k] * values[k] * v[j][k]).sum();
                assert!((back - m[i][j]).abs() < 1e-9, "{i},{j}: {back} vs {}", m[i][j]);
            }
        }
    }

    #[test]
    fn finds_a_noisy_optimum() {
        let best = [0.8, 0.3, 0.55, 0.2, 0.7, 0.45];
        let mut rng = ChaCha8Rng::seed_from_u64(1);
        let mut cma = Cma::new(vec![0.5; 6], 0.2);
        for _ in 0..80 {
            let points = cma.ask(12, &mut rng);
            // A valley ten times as steep one way, plus noise.
            let scores: Vec<f64> = points
                .iter()
                .map(|p| {
                    let d: f64 = p.iter().zip(best).enumerate().map(|(i, (x, b))| (x - b).powi(2) * if i == 0 { 10.0 } else { 1.0 }).sum();
                    -d + gauss(&mut rng) * 0.003
                })
                .collect();
            cma.tell(&points, &scores);
        }
        for (x, b) in cma.mean.iter().zip(best) {
            assert!((x - b).abs() < 0.1, "{:?}", cma.mean);
        }
    }
}
