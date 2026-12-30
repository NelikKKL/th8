//! Only ZunTimer so far. The web build runs at a fixed 60 Hz, so
//! Supervisor::framerateMultiplier is always 1.

pub const framerateMultiplier: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct ZunTimer {
    pub previous: i32,
    pub current: i32,
}

impl ZunTimer {
    pub fn Initialize(&mut self) {
        self.current = 0;
        self.previous = -999;
    }
    pub fn SetCurrent(&mut self, value: i32) {
        self.current = value;
        self.previous = -999;
    }
    pub fn Tick(&mut self) -> i32 {
        self.previous = self.current;
        self.current = self.current.wrapping_add(1);
        self.current
    }
    pub fn Decrement(&mut self, value: i32) {
        self.previous = self.current;
        self.current = self.current.wrapping_sub(value);
    }
}

impl ZunTimer {
    pub fn Add(&mut self, value: i32) {
        self.previous = self.current;
        self.current = self.current.wrapping_add(value);
    }
    pub fn JustReached(&self, value: i32) -> bool {
        self.current != self.previous && self.current == value
    }
    pub fn IsPeriodic(&self, interval: i32) -> bool {
        self.current != self.previous && self.current % interval == 0
    }
}
