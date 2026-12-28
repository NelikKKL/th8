pub const COLOR_BLACK: u32 = 0xff000000;
pub const COLOR_LIGHT_GREY: u32 = 0xffa0a0a0;
pub const COLOR_WHITE: u32 = 0xffffffff;
pub const COLOR_TEXT_WHITE: u32 = 0x00ffffff;
pub const COLOR_RGB_MASK: u32 = 0x00ffffff;
pub const COLOR_ALPHA_MASK: u32 = 0xff000000;

pub const fn COLOR_RGB(color: u32) -> u32 {
    color & COLOR_RGB_MASK
}
pub const fn COLOR_ALPHA(color: u32) -> u32 {
    (color & COLOR_ALPHA_MASK) >> 24
}
pub const fn COLOR_SET_ALPHA(color: u32, alpha: u32) -> u32 {
    ((alpha & 0xff) << 24) | COLOR_RGB(color)
}
pub const fn COLOR_COMBINE_ALPHA(color: u32, alpha: u32) -> u32 {
    (alpha & COLOR_ALPHA_MASK) | COLOR_RGB(color)
}

/// D3DCOLOR (ARGB). Replaces the C++ union.
#[derive(Clone, Copy, Debug, Default)]
pub struct ZunColor {
    pub d3dColor: u32,
}

impl ZunColor {
    pub fn b(self) -> u8 {
        self.d3dColor.to_le_bytes()[0]
    }
    pub fn g(self) -> u8 {
        self.d3dColor.to_le_bytes()[1]
    }
    pub fn r(self) -> u8 {
        self.d3dColor.to_le_bytes()[2]
    }
    pub fn a(self) -> u8 {
        self.d3dColor.to_le_bytes()[3]
    }
}

pub const COLOR_B: usize = 0;
pub const COLOR_G: usize = 1;
pub const COLOR_R: usize = 2;
pub const COLOR_A: usize = 3;

impl ZunColor {
    pub fn Get(self, channel: usize) -> u8 {
        self.d3dColor.to_le_bytes()[channel]
    }
    pub fn Set(&mut self, channel: usize, value: u8) {
        let mut bytes = self.d3dColor.to_le_bytes();
        bytes[channel] = value;
        self.d3dColor = u32::from_le_bytes(bytes);
    }
}
