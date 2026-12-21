use super::Pressed;

/// USB HID usage from a physical PC set-1 scan code, independent of the active IME.
fn usage(scan: u16, extended: bool) -> Option<u8> {
    if extended {
        return Some(match scan {
            0x1c => 88,
            0x1d => 228,
            0x35 => 84,
            0x37 => 70,
            0x38 => 230,
            0x47 => 74,
            0x48 => 82,
            0x49 => 75,
            0x4b => 80,
            0x4d => 79,
            0x4f => 77,
            0x50 => 81,
            0x51 => 78,
            0x52 => 73,
            0x53 => 76,
            0x5b => 227,
            0x5c => 231,
            0x5d => 101,
            _ => return None,
        });
    }
    const SET1: [u8; 89] = [
        0, 41, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 45, 46, 42, 43, 20, 26, 8, 21, 23, 28, 24,
        12, 18, 19, 47, 48, 40, 224, 4, 22, 7, 9, 10, 11, 13, 14, 15, 51, 52, 53, 225, 49, 29, 27,
        6, 25, 5, 17, 16, 54, 55, 56, 229, 85, 226, 44, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67,
        83, 71, 95, 96, 97, 86, 92, 93, 94, 87, 89, 90, 91, 98, 99, 0, 0, 100, 68, 69,
    ];
    SET1.get(scan as usize).copied().filter(|v| *v != 0)
}

impl Pressed {
    pub fn key(&mut self, scan: u16, extended: bool, down: bool) -> Option<[u8; 8]> {
        let code = usage(scan, extended)?;
        if !self.update(7, code.into(), down) {
            return None;
        }
        let mut data = [0; 8];
        let mut index = 2;
        for &(_, v) in &self.0 {
            if v >= 224 {
                data[0] |= 1 << (v - 224);
            } else if index < 8 {
                data[index] = v as u8;
                index += 1;
            } else {
                data[2..].fill(1);
            } // HID ErrorRollOver
        }
        Some(data)
    }
}

#[derive(Default)]
pub struct Pointer {
    dx: i64,
    dy: i64,
    buttons: u8,
    wheel: i32,
    pan: i32,
    dirty: bool,
}
impl Pointer {
    pub fn dragging(&self) -> bool {
        self.buttons != 0
    }
    pub fn pending(&self) -> bool {
        self.dx != 0 || self.dy != 0
    }
    pub fn motion(&mut self, x: i32, y: i32) {
        self.dx += x as i64;
        self.dy += y as i64;
    }
    pub fn buttons(&mut self, flags: u16, delta: i16) {
        let old = self.buttons;
        for i in 0..5 {
            if flags & (1 << (2 * i)) != 0 {
                self.buttons |= 1 << i;
            }
            if flags & (2 << (2 * i)) != 0 {
                self.buttons &= !(1 << i);
            }
        }
        if flags & 1024 != 0 {
            self.wheel += delta as i32;
        }
        if flags & 2048 != 0 {
            self.pan += delta as i32;
        }
        self.dirty |= old != self.buttons;
    }
    pub fn report(&mut self) -> Option<[u8; 7]> {
        let x = self.dx.clamp(-32767, 32767);
        let y = self.dy.clamp(-32767, 32767);
        let wheel = (self.wheel / 120).clamp(-127, 127);
        let pan = (self.pan / 120).clamp(-127, 127);
        if !self.dirty && (x, y, wheel, pan) == (0, 0, 0, 0) {
            return None;
        }
        self.dx -= x;
        self.dy -= y;
        self.wheel -= wheel * 120;
        self.pan -= pan * 120;
        self.dirty = false;
        let [a, b] = (x as i16).to_le_bytes();
        let [c, d] = (y as i16).to_le_bytes();
        Some([self.buttons, a, b, c, d, wheel as u8, pan as u8])
    }
}
#[test]
fn precision_and_drag() {
    let mut p = Pointer::default();
    for _ in 0..8000 {
        p.motion(5, -1);
    }
    assert_eq!(p.report().unwrap()[1..3], [255, 127]);
    assert_eq!(p.report().unwrap()[1..3], 7233i16.to_le_bytes());
    p.buttons(1024, 60);
    assert!(p.report().is_none());
    p.buttons(1024, 60);
    assert_eq!(p.report().unwrap()[5], 1);
    p.buttons(1, 0);
    assert!(p.dragging());
    assert_eq!(p.report().unwrap()[0], 1);
    p.buttons(2, 0);
    assert!(!p.dragging());
    assert_eq!(p.report().unwrap()[0], 0);
}
#[test]
fn physical_keys() {
    let mut keys = Pressed::default();
    assert_eq!(keys.key(29, true, true).unwrap()[0], 16);
    assert_eq!(keys.key(30, false, true).unwrap()[2], 4);
    assert_eq!(keys.key(30, false, true), None);
    assert_eq!(keys.key(30, false, false).unwrap()[2], 0);
    assert_eq!(keys.key(29, true, false), Some([0; 8]));
}
