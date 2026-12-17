use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::ToPrimitive;
use rand::{Rng, SeedableRng, rngs::StdRng};

const PERIOD: i64 = 86_400_000;
const PERIOD_F64: f64 = PERIOD as f64;
const DEDUP_EPS_MS: f64 = 1e-6;

type Point = (f64, f64);

fn wrap_time(t: f64) -> f64 {
    let wrapped = t.rem_euclid(PERIOD_F64);
    if wrapped >= PERIOD_F64 || wrapped == 0.0 {
        0.0
    } else {
        wrapped
    }
}

fn eval_f64(f: &[Point], t: f64) -> f64 {
    let t = wrap_time(t);
    let i = f.partition_point(|a| a.0 <= t);
    let (a, b) = if i == 0 {
        let last = f[f.len() - 1];
        ((last.0 - PERIOD_F64, last.1), f[0])
    } else if i == f.len() {
        let last = f[f.len() - 1];
        (last, (f[0].0 + PERIOD_F64, f[0].1))
    } else {
        (f[i - 1], f[i])
    };
    a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
}

fn eval_rat(f: &[(i64, i64)], t: &BigRational) -> BigRational {
    let per = BigRational::from_integer(BigInt::from(PERIOD));
    let mut tt = t.clone();
    while tt >= per {
        tt -= &per;
    }
    let i = f.partition_point(|a| BigRational::from_integer(BigInt::from(a.0)) <= tt);
    let (a, b) = if i == 0 {
        let last = f[f.len() - 1];
        ((last.0 - PERIOD, last.1), f[0])
    } else if i == f.len() {
        let last = f[f.len() - 1];
        (last, (f[0].0 + PERIOD, f[0].1))
    } else {
        (f[i - 1], f[i])
    };
    let (ax, ay, bx, by) = (
        BigInt::from(a.0),
        BigInt::from(a.1),
        BigInt::from(b.0),
        BigInt::from(b.1),
    );
    BigRational::from_integer(ay.clone())
        + BigRational::new(by - &ay, bx - &ax) * (&tt - BigRational::from_integer(ax))
}

fn dedup_x(xs: &mut Vec<f64>, round: bool) {
    if round {
        for x in xs.iter_mut() {
            *x = wrap_time(x.round());
        }
    } else {
        for x in xs.iter_mut() {
            *x = wrap_time(*x);
        }
    }
    xs.sort_by(f64::total_cmp);
    let eps = if round { 0.0 } else { DEDUP_EPS_MS };
    let mut out: Vec<f64> = Vec::with_capacity(xs.len());
    for &x in xs.iter() {
        if let Some(&prev) = out.last()
            && (x - prev).abs() <= eps
        {
            continue;
        }
        out.push(x);
    }
    if out.len() > 1 && (PERIOD_F64 - out[out.len() - 1] + out[0]) <= eps {
        out.pop();
    }
    *xs = out;
}

fn link(f: &[Point], g: &[Point], round: bool) -> Vec<Point> {
    let mut xs: Vec<f64> = f.iter().map(|a| a.0).collect();
    let n = f.len();
    for i in 0..n {
        let a = f[i];
        let b = if i + 1 < n {
            f[i + 1]
        } else {
            (f[0].0 + PERIOD_F64, f[0].1)
        };
        let (aa, ab) = (a.0 + a.1, b.0 + b.1);
        if ab <= aa {
            continue;
        }
        let k_start = (aa / PERIOD_F64).floor() as i64;
        let k_end = (ab / PERIOD_F64).floor() as i64;
        for w in k_start..=k_end {
            let shift = w as f64 * PERIOD_F64;
            for gp in g {
                let y = gp.0 + shift;
                if y >= aa && y <= ab {
                    let x = a.0 + (y - aa) * (b.0 - a.0) / (ab - aa);
                    xs.push(x);
                }
            }
        }
    }
    dedup_x(&mut xs, round);
    xs.into_iter()
        .map(|x| {
            let fv = eval_f64(f, x);
            let mut y = fv + eval_f64(g, x + fv);
            if round {
                y = y.round();
            }
            (x, y)
        })
        .collect()
}

fn merge(f: &[Point], g: &[Point], round: bool) -> Vec<Point> {
    let mut grid: Vec<f64> = f.iter().chain(g.iter()).map(|p| p.0).collect();
    dedup_x(&mut grid, round);
    let mut xs = grid.clone();
    let m = grid.len();
    for i in 0..m {
        let x0 = grid[i];
        let x1 = if i + 1 < m {
            grid[i + 1]
        } else {
            grid[0] + PERIOD_F64
        };
        let dx = x1 - x0;
        if dx <= DEDUP_EPS_MS {
            continue;
        }
        let d0 = eval_f64(f, x0) - eval_f64(g, x0);
        let d1 = eval_f64(f, x1) - eval_f64(g, x1);
        if (d0 < 0.0 && d1 > 0.0) || (d0 > 0.0 && d1 < 0.0) {
            let cross = x0 + dx * (-d0) / (d1 - d0);
            xs.push(cross);
        }
    }
    dedup_x(&mut xs, round);
    xs.into_iter()
        .map(|x| {
            let mut y = eval_f64(f, x).min(eval_f64(g, x));
            if round {
                y = y.round();
            }
            (x, y)
        })
        .collect()
}

fn fifo_violations(f: &[Point]) -> (usize, f64) {
    let n = f.len();
    let mut count = 0usize;
    let mut worst = 0.0f64;
    for i in 0..n {
        let a = f[i];
        let b = if i + 1 < n {
            f[i + 1]
        } else {
            (f[0].0 + PERIOD_F64, f[0].1)
        };
        let drop = (a.0 + a.1) - (b.0 + b.1);
        if drop > 0.0 {
            count += 1;
            worst = worst.max(drop);
        }
    }
    (count, worst)
}

fn gen_ttf(r: &mut StdRng, k: usize) -> Vec<(i64, i64)> {
    let mut x: Vec<i64> = (0..k).map(|_| r.gen_range(0..PERIOD)).collect();
    x.push(0);
    x.sort();
    x.dedup();
    let base = r.gen_range(5_000..120_000i64);
    let mut v: Vec<(i64, i64)> = Vec::with_capacity(x.len());
    let mut y = base;
    for (i, &xi) in x.iter().enumerate() {
        if i > 0 {
            let dx = xi - x[i - 1];
            let dy = r.gen_range(-(base / 2).min(dx - 1)..=base / 2);
            y = (y + dy).clamp(base / 2, base * 4);
        }
        v.push((xi, y));
    }
    let n = v.len();
    for _ in 0..2 {
        for i in 0..n {
            let next = (i + 1) % n;
            let dx = if next > i {
                v[next].0 - v[i].0
            } else {
                PERIOD - v[i].0 + v[next].0
            };
            let min_next_y = v[i].1 - dx;
            if v[next].1 < min_next_y {
                v[next].1 = min_next_y;
            }
        }
    }
    let f64_view: Vec<Point> = v.iter().map(|&(a, b)| (a as f64, b as f64)).collect();
    let (viol, _) = fifo_violations(&f64_view);
    assert_eq!(viol, 0, "generator produced non-FIFO TTF");
    v
}

fn to_f64(f: &[(i64, i64)]) -> Vec<Point> {
    f.iter().map(|&(a, b)| (a as f64, b as f64)).collect()
}

fn eval_chain_rat(chain: &[Vec<(i64, i64)>], depth: usize, t: i64) -> f64 {
    let tr = BigRational::from_integer(BigInt::from(t));
    let mut a = tr.clone();
    for h in chain.iter().take(depth) {
        a = &a + eval_rat(h, &a);
        if a.denom().bits() > 4096 {
            let s = a.to_f64().unwrap();
            a = BigRational::from_float(s).unwrap();
        }
    }
    (&a - &tr).to_f64().unwrap()
}

fn main() {
    let mut r = StdRng::seed_from_u64(42);
    println!("=== LINK CHAIN ===");
    println!(
        "run depth pts_f64 pts_int |  max_err_f64_ms  max_err_int_ms | fifo_f64(worst_ms) fifo_int(worst_ms)"
    );
    for run in 0..3 {
        let chain: Vec<_> = (0..256).map(|_| gen_ttf(&mut r, 24)).collect();
        let mut ff = to_f64(&chain[0]);
        let mut fi = ff.clone();
        for d in 1..chain.len() {
            let g = to_f64(&chain[d]);
            ff = link(&ff, &g, false);
            fi = link(&fi, &g, true);
            let dd = d + 1;
            if [2, 16, 64, 128, 256].contains(&dd) {
                let (mut ef, mut ei) = (0f64, 0f64);
                let samples = if dd <= 64 { 200 } else { 40 };
                let mut sr = StdRng::seed_from_u64(7);
                for _ in 0..samples {
                    let t: i64 = sr.gen_range(0..PERIOD);
                    let truth = eval_chain_rat(&chain, dd, t);
                    ef = ef.max((eval_f64(&ff, t as f64) - truth).abs());
                    ei = ei.max((eval_f64(&fi, t as f64) - truth).abs());
                }
                let (vf, wf) = fifo_violations(&ff);
                let (vi, wi) = fifo_violations(&fi);
                println!(
                    "r{run} {dd:5} {:7} {:7} | {ef:14.2e} {ei:14.3} | {vf:3} ({wf:8.2e})   {vi:3} ({wi:8.2e})",
                    ff.len(),
                    fi.len()
                );
            }
        }
    }

    println!("\n=== LINK + MERGE (8 parallel 8-edge paths) ===");
    println!(
        "run paths pts_f64 pts_int |  max_err_f64_ms  max_err_int_ms | fifo_f64(worst_ms) fifo_int(worst_ms)"
    );
    for run in 0..3 {
        let paths: Vec<Vec<Vec<(i64, i64)>>> = (0..8)
            .map(|_| (0..8).map(|_| gen_ttf(&mut r, 24)).collect())
            .collect();
        let link_path = |p: &[Vec<(i64, i64)>], round: bool| {
            let mut acc = to_f64(&p[0]);
            for h in &p[1..] {
                acc = link(&acc, &to_f64(h), round);
            }
            acc
        };
        let mut mf = link_path(&paths[0], false);
        let mut mi = link_path(&paths[0], true);
        for p in &paths[1..] {
            mf = merge(&mf, &link_path(p, false), false);
            mi = merge(&mi, &link_path(p, true), true);
        }
        let (mut ef, mut ei) = (0f64, 0f64);
        let mut sr = StdRng::seed_from_u64(19);
        for _ in 0..200 {
            let t: i64 = sr.gen_range(0..PERIOD);
            let truth = paths
                .iter()
                .map(|p| eval_chain_rat(p, p.len(), t))
                .fold(f64::INFINITY, f64::min);
            ef = ef.max((eval_f64(&mf, t as f64) - truth).abs());
            ei = ei.max((eval_f64(&mi, t as f64) - truth).abs());
        }
        let (vf, wf) = fifo_violations(&mf);
        let (vi, wi) = fifo_violations(&mi);
        println!(
            "r{run} {:5} {:7} {:7} | {ef:14.2e} {ei:14.3} | {vf:3} ({wf:8.2e})   {vi:3} ({wi:8.2e})",
            paths.len(),
            mf.len(),
            mi.len()
        );
    }
}
