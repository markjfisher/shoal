//! Disposable, confirmed, mono round trip. Samples never leave this process.
use super::*;
use std::os::fd::{AsFd, IntoRawFd};
#[repr(C)]
#[derive(Default)]
struct Clock {
    rate: u32,
    quantum: u32,
    driver: u32,
    send: f64,
    receive: f64,
}
unsafe extern "C" {
    fn measure_path(
        fd: i32,
        input: u32,
        a: u64,
        output: u32,
        b: u64,
        pulse: *const f32,
        samples: *mut f32,
        clock: *mut Clock,
    ) -> i32;
}
fn pulse() -> [f32; 1023] {
    let mut seed = 1234567u32;
    std::array::from_fn(|_| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        if seed & 1 == 0 { 0.0039 } else { -0.0039 }
    })
}
fn correlate(data: &[f32], offset: i32) -> Result<(usize, usize, f64)> {
    let pulse = pulse();
    let mut lags = [0usize; 3];
    let mut confidence = 1.0f64;
    let energy = pulse.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>();
    for (i, lag) in lags.iter_mut().enumerate() {
        let start = (12000 + offset) as usize + i * 24000;
        let mut scores = Vec::new();
        for y in data[start..].windows(pulse.len()).take(19201) {
            let mut dot = 0.;
            let mut power = 0.;
            for (&a, &b) in pulse.iter().zip(y) {
                let v = f64::from(b);
                dot += v * f64::from(a);
                power += v * v;
            }
            if !power.is_finite() {
                return Err("Invalid captured signal".into());
            }
            scores.push(if power < 1e-12 {
                0.
            } else {
                dot.abs() / (power * energy).sqrt()
            });
        }
        let (best, &score) = scores
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .ok_or("No return")?;
        if score < 0.35 {
            return Err("No clear return within 400 ms. Check the route and any gates.".into());
        }
        if scores
            .iter()
            .enumerate()
            .any(|(j, &x)| j.abs_diff(best) > 3 && x > score * 0.8)
        {
            return Err("Multiple returns. Isolate a single path.".into());
        }
        *lag = best;
        confidence = confidence.min(score);
    }
    lags.sort();
    let spread = lags[2] - lags[0];
    if spread > 2 {
        return Err("Timing changed between probes. Retry on a stable path.".into());
    }
    Ok((lags[1], spread, confidence))
}
pub(super) fn run(args: &[String]) -> Result<()> {
    let [a, b, c, d] = args else {
        return Err("Select two ports".into());
    };
    let input = a.parse().map_err(|_| "Invalid input")?;
    let output = c.parse().map_err(|_| "Invalid output")?;
    let sa = b.parse().map_err(|_| "Invalid serial")?;
    let sb = d.parse().map_err(|_| "Invalid serial")?;
    let mut samples = vec![0f32; 96000];
    let fd = io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|e| e.to_string())?;
    let mut clock = Clock::default();
    // SAFETY: dedicated connected socket, 1023-frame reference and writable
    // 96000-frame recording. Both filters are destroyed before returning.
    let n = unsafe {
        measure_path(
            fd.into_raw_fd(),
            input,
            sa,
            output,
            sb,
            pulse().as_ptr(),
            samples.as_mut_ptr(),
            &mut clock,
        )
    };
    if n < 0 {
        return Err(if n == -2 {
            "Route, driver or clock changed, unsupported rate or xrun. Retry at 48 kHz."
        } else {
            "Could not establish both probe links. Check the selected ports."
        }
        .into());
    }
    let (lag, spread, confidence) = correlate(&samples, n - 8192)?;
    send(
        &json!({"frames":lag,"spread":spread,"confidence":confidence,"rate":clock.rate,"quantum":clock.quantum,"driver":clock.driver,"send":clock.send,"receive":clock.receive}),
    )
}
#[cfg(test)]
#[test]
fn loop_and_ambiguous_echo() {
    let mut x = vec![0.; 96000];
    for i in [12000, 36000, 60000] {
        x[i + 333..i + 333 + 1023].copy_from_slice(&pulse())
    }
    assert_eq!(correlate(&x, 0).unwrap().0, 333);
    x[16000..17023].copy_from_slice(&pulse());
    assert!(correlate(&x, 0).is_err());
}
