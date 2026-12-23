//! Palette word port and DMA. The display cache is distinct from palette
//! RAM: DMA leaves the extra RGB565 green bit clear, direct writes expand it.

use super::PALETTE_CYCLES;

const ENTRIES: usize = 0x20000;

pub(super) struct Palette {
    ram: Box<[u16]>,
    rgb: Box<[u16]>,
    parameters: [u16; 7],
    busy: bool,
}

impl Palette {
    pub fn new() -> Self {
        Self {
            ram: vec![0; ENTRIES].into_boxed_slice(),
            rgb: vec![0; ENTRIES].into_boxed_slice(),
            parameters: [0; 7],
            busy: false,
        }
    }

    pub fn reset(&mut self) {
        // The driver's display cache lies outside its reset RAM range.
        self.ram.fill(0);
        self.parameters.fill(0);
        self.busy = false;
    }

    pub fn word(&self, index: usize) -> u16 {
        self.ram[index]
    }

    pub fn write(&mut self, index: usize, value: u16) {
        self.ram[index] = value;
        self.rgb[index] = rgb565(value) | ((value & 0x200) >> 4);
    }

    pub fn colors(&self) -> &[u16] {
        &self.rgb
    }

    pub fn status(&self) -> u16 {
        u16::from(self.busy) << 2
    }

    pub fn complete(&mut self) -> bool {
        std::mem::take(&mut self.busy)
    }

    pub fn command(
        &mut self,
        index: usize,
        value: u16,
        data: &[u8],
    ) -> Result<Option<u32>, &'static str> {
        if let Some(parameter) = self.parameters.get_mut(index) {
            *parameter = value;
            return Ok(None);
        }
        if value & 2 == 0 {
            return Ok(None);
        }
        let [sh, sl, dh, dl, rg, b, count] = self.parameters;
        if count != 0 {
            let src = (u32::from(sh) << 16) | u32::from(sl);
            let dst = (u32::from(dh) << 16) | u32::from(dl);
            let controls = [(rg >> 8) as u8, rg as u8, b as u8];
            self.transfer(data, src, dst, usize::from(count), controls)?;
        }
        self.busy = true;
        Ok(Some(PALETTE_CYCLES))
    }

    fn transfer(
        &mut self,
        data: &[u8],
        source: u32,
        dest: u32,
        count: usize,
        controls: [u8; 3],
    ) -> Result<(), &'static str> {
        let bytes = source
            .checked_sub(0x20_0000)
            .and_then(|word| (word as usize).checked_mul(2))
            .and_then(|start| data.get(start..))
            .and_then(|remaining| remaining.get(..count * 2))
            .ok_or("palette DMA source outside user data")?;
        let start = dest as usize;
        if start > ENTRIES - count {
            return Err("palette DMA destination outside palette RAM");
        }
        for (i, &pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
            let raw = u16::from_be_bytes(pair);
            let mut color = raw & 0x8000;
            for (shift, control) in [0, 5, 10].into_iter().zip(controls) {
                color |= fade((raw >> shift) & 31, control) << shift;
            }
            self.ram[start + i] = color;
            self.rgb[start + i] = rgb565(color);
        }
        Ok(())
    }
}

fn fade(channel: u16, control: u8) -> u16 {
    let scale = u16::from(control & 31);
    match control & 0x60 {
        0x40 => channel * scale / 32,
        0x60 => 31 - (31 - channel) * (31 - scale) / 32,
        _ => channel,
    }
}

fn rgb565(color: u16) -> u16 {
    ((color & 31) << 11) | ((color & 0x3e0) << 1) | ((color >> 10) & 31)
}
