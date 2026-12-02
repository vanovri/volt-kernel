use crate::complex::Complex64;

/// Dense square real matrix with LU factorization + partial pivoting.
#[derive(Debug, Clone)]
pub struct RealMatrix {
    pub n: usize,
    pub data: Vec<f64>,
}

impl RealMatrix {
    pub fn zeros(n: usize) -> Self {
        Self {
            n,
            data: vec![0.0; n * n],
        }
    }

    #[inline]
    pub fn get(&self, r: usize, c: usize) -> f64 {
        self.data[r * self.n + c]
    }

    #[inline]
    pub fn set(&mut self, r: usize, c: usize, v: f64) {
        self.data[r * self.n + c] = v;
    }

    #[inline]
    pub fn add_assign(&mut self, r: usize, c: usize, v: f64) {
        self.data[r * self.n + c] += v;
    }

    /// Solve A * x = b via Gaussian elimination with partial pivoting.
    pub fn solve(&self, b: &[f64]) -> Result<Vec<f64>, String> {
        let n = self.n;
        if b.len() != n {
            return Err(format!("RHS length {} != matrix size {}", b.len(), n));
        }
        if n == 0 {
            return Ok(Vec::new());
        }
        let mut lu = self.data.clone();
        let mut rhs = b.to_vec();
        let mut piv: Vec<usize> = (0..n).collect();

        for k in 0..n {
            let mut max_row = k;
            let mut max_val = lu[piv[k] * n + k].abs();
            for i in (k + 1)..n {
                let v = lu[piv[i] * n + k].abs();
                if v > max_val {
                    max_val = v;
                    max_row = i;
                }
            }
            if max_val < 1e-15 {
                return Err(format!("Singular real matrix at pivot column {}", k));
            }
            piv.swap(k, max_row);
            let pk = piv[k];
            let diag = lu[pk * n + k];

            for &pi in &piv[(k + 1)..n] {
                let factor = lu[pi * n + k] / diag;
                lu[pi * n + k] = factor;
                for j in (k + 1)..n {
                    lu[pi * n + j] -= factor * lu[pk * n + j];
                }
            }
        }

        // Forward substitution (L * y = P * b)
        let mut y = vec![0.0; n];
        for i in 0..n {
            let pi = piv[i];
            let mut sum = rhs[pi];
            for j in 0..i {
                sum -= lu[pi * n + j] * y[j];
            }
            y[i] = sum;
        }

        // Back substitution (U * x = y)
        let mut x = vec![0.0; n];
        for i in (0..n).rev() {
            let pi = piv[i];
            let mut sum = y[i];
            for j in (i + 1)..n {
                sum -= lu[pi * n + j] * x[j];
            }
            x[i] = sum / lu[pi * n + i];
        }
        let _ = &mut rhs;
        Ok(x)
    }
}

/// Dense square complex matrix with LU factorization + partial pivoting for Y_bus / Z_bus.
#[derive(Debug, Clone)]
pub struct ComplexMatrix {
    pub n: usize,
    pub data: Vec<Complex64>,
}

impl ComplexMatrix {
    pub fn zeros(n: usize) -> Self {
        Self {
            n,
            data: vec![Complex64::ZERO; n * n],
        }
    }

    #[inline]
    pub fn get(&self, r: usize, c: usize) -> Complex64 {
        self.data[r * self.n + c]
    }

    #[inline]
    pub fn set(&mut self, r: usize, c: usize, v: Complex64) {
        self.data[r * self.n + c] = v;
    }

    #[inline]
    pub fn add_assign(&mut self, r: usize, c: usize, v: Complex64) {
        self.data[r * self.n + c] += v;
    }

    /// Factorize P * A = L * U with partial pivoting.
    fn lu_factor(&self) -> Result<(Vec<Complex64>, Vec<usize>), String> {
        let n = self.n;
        let mut lu = self.data.clone();
        let mut piv: Vec<usize> = (0..n).collect();

        for k in 0..n {
            let mut max_row = k;
            let mut max_val = lu[piv[k] * n + k].abs();
            for i in (k + 1)..n {
                let v = lu[piv[i] * n + k].abs();
                if v > max_val {
                    max_val = v;
                    max_row = i;
                }
            }
            if max_val < 1e-15 {
                return Err(format!("Singular complex matrix at pivot column {}", k));
            }
            piv.swap(k, max_row);
            let pk = piv[k];
            let diag = lu[pk * n + k];

            for &pi in &piv[(k + 1)..n] {
                let factor = lu[pi * n + k] / diag;
                lu[pi * n + k] = factor;
                for j in (k + 1)..n {
                    let sub = factor * lu[pk * n + j];
                    lu[pi * n + j] -= sub;
                }
            }
        }
        Ok((lu, piv))
    }

    fn lu_solve(lu: &[Complex64], piv: &[usize], n: usize, b: &[Complex64]) -> Vec<Complex64> {
        let mut y = vec![Complex64::ZERO; n];
        for i in 0..n {
            let pi = piv[i];
            let mut sum = b[pi];
            for j in 0..i {
                sum -= lu[pi * n + j] * y[j];
            }
            y[i] = sum;
        }
        let mut x = vec![Complex64::ZERO; n];
        for i in (0..n).rev() {
            let pi = piv[i];
            let mut sum = y[i];
            for j in (i + 1)..n {
                sum -= lu[pi * n + j] * x[j];
            }
            x[i] = sum / lu[pi * n + i];
        }
        x
    }

    pub fn solve(&self, b: &[Complex64]) -> Result<Vec<Complex64>, String> {
        if b.len() != self.n {
            return Err(format!("RHS length {} != matrix size {}", b.len(), self.n));
        }
        if self.n == 0 {
            return Ok(Vec::new());
        }
        let (lu, piv) = self.lu_factor()?;
        Ok(Self::lu_solve(&lu, &piv, self.n, b))
    }

    /// Compute full exact matrix inverse Z_bus = Y_bus^-1.
    pub fn invert(&self) -> Result<Self, String> {
        let n = self.n;
        if n == 0 {
            return Ok(Self::zeros(0));
        }
        let (lu, piv) = self.lu_factor()?;
        let mut inv = Self::zeros(n);
        let mut e = vec![Complex64::ZERO; n];
        for col in 0..n {
            e[col] = Complex64::ONE;
            let x = Self::lu_solve(&lu, &piv, n, &e);
            for (row, &val) in x.iter().enumerate().take(n) {
                inv.set(row, col, val);
            }
            e[col] = Complex64::ZERO;
        }
        Ok(inv)
    }

    pub fn matmul(&self, other: &Self) -> Self {
        let n = self.n;
        let mut out = Self::zeros(n);
        for i in 0..n {
            for k in 0..n {
                let a = self.get(i, k);
                for j in 0..n {
                    let b = other.get(k, j);
                    out.add_assign(i, j, a * b);
                }
            }
        }
        out
    }
}
