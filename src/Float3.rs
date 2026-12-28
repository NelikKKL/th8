use crate::ZunMath::sincos;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Float3 {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Float3 { x, y, z }
    }

    pub fn FromAngleMagnitude(&mut self, angle: f32, magnitude: f32) {
        self.FromRotatedVec2(angle, magnitude, magnitude);
    }

    pub fn FromRotatedVec2(&mut self, angle: f32, vecX: f32, vecY: f32) {
        let (sine, cosine) = sincos(angle);
        self.x = (cosine * vecX as f64) as f32;
        self.y = (sine * vecY as f64) as f32;
    }
}

impl std::ops::AddAssign for Float3 {
    fn add_assign(&mut self, other: Float3) {
        self.x += other.x;
        self.y += other.y;
        self.z += other.z;
    }
}

impl std::ops::SubAssign for Float3 {
    fn sub_assign(&mut self, other: Float3) {
        self.x -= other.x;
        self.y -= other.y;
        self.z -= other.z;
    }
}

impl std::ops::Add for Float3 {
    type Output = Float3;
    fn add(self, other: Float3) -> Float3 {
        Float3::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl std::ops::Sub for Float3 {
    type Output = Float3;
    fn sub(self, other: Float3) -> Float3 {
        Float3::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl std::ops::Mul<f32> for Float3 {
    type Output = Float3;
    fn mul(self, scalar: f32) -> Float3 {
        Float3::new(self.x * scalar, self.y * scalar, self.z * scalar)
    }
}
