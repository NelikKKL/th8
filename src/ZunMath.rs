pub const ZUN_PI: f32 = std::f32::consts::PI;
pub const ZUN_2PI: f32 = ZUN_PI * 2.0;

/// x87 `fsincos`. Computed in f64 to stay close to the original precision.
/// Replay-exact equality with the x87 FPU is not verified.
pub fn sincos(angle: f32) -> (f64, f64) {
    (angle as f64).sin_cos()
}

pub fn VectorAngle(y: f32, x: f32) -> f32 {
    (y as f64).atan2(x as f64) as f32
}
