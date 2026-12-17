//! The title's own upscaler at the output size: its render scale is a constant, two thirds on a Series X, written by
//! the upscaler's slot +0x48 (`+0x28f1e70`, `mov dword [rcx+0x90], 0x3f2aaaab`), and the largest scale (+0x94), at
//! which the targets are made, is the larger of it and the device's (1.0 on a Series S only). With 1.0 there the
//! title draws the scene at the output size and its own temporal pass anti-aliases it, as on a Series S at its size:
//! native rendering without the layer's upscaler (`CLANCY_UPSCALER=off`). Build 1.0.2.1 only (`gi_ultra::BUILD`);
//! the instruction is compared before its immediate is written, in the loader's copy of the image.

/// The `mov dword [rcx+0x90], imm32` that sets the render scale.
pub(crate) const AT: u32 = 0x28f_1e78;
/// Its bytes as shipped: the immediate is 2/3 (0x3f2aaaab).
const SHIPPED: [u8; 10] = [0xc7, 0x81, 0x90, 0x00, 0x00, 0x00, 0xab, 0xaa, 0x2a, 0x3f];
pub(crate) const SIZE: usize = SHIPPED.len();

/// Writes 1.0 as the render scale. False, and nothing written, unless `code` is the instruction as shipped.
pub(crate) fn native(code: &mut [u8]) -> bool {
    if code != SHIPPED {
        return false;
    }
    code[6..10].copy_from_slice(&1.0f32.to_le_bytes());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_one_only_over_the_shipped_instruction() {
        let mut code = SHIPPED;
        assert!(native(&mut code));
        assert_eq!(code[..6], SHIPPED[..6]);
        assert_eq!(f32::from_le_bytes(code[6..10].try_into().unwrap()), 1.0);
        assert!(!native(&mut code), "not twice");
        let mut other = SHIPPED;
        other[2] = 0x94;
        assert!(!native(&mut other));
    }
}
