//! Math that must round the way JavaScript's does. `Math.log10` in V8 and
//! the C runtime's `log10` agree on the inputs used here (1 + an integer
//! count); kept behind one function so a port of fdlibm can replace it if a
//! parity run ever shows a difference.
#[inline]
pub fn log10(x: f64) -> f64 {
    x.log10()
}
