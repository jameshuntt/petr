use core::ptr::NonNull;

use petr_core::TaggedNonNull;
use thiserror::Error;

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum PacError {
    /// The feature or the target is another one, or the system leaves pointer authentication
    /// off for this process. See [`native_pac_active`].
    #[error("native PAC is not available: not compiled in, or switched off by the system")]
    NativeUnavailable,
    /// The modifier, the tag or the key is not the one the pointer was signed with.
    #[error("pointer authentication failed")]
    AuthenticationFailed,
}

/// PAC modifier/context value. PETR metadata is folded into the modifier rather
/// than written into PAC-owned pointer bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PacModifier(pub u64);

impl PacModifier {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Deterministically bind domain/generation/phase style metadata into one
    /// modifier. This is a mixer, not a cryptographic KDF.
    ///
    /// The three are combined by rotation and XOR first, so they are told apart only while each
    /// stays below 2^21: generation 1 of domain 0 gives the same modifier as generation 0 of
    /// domain 2^21. [`try_from_components`](Self::try_from_components) refuses such components.
    pub fn from_components(domain: u64, generation: u64, phase: u64) -> Self {
        let x = mix64(domain ^ generation.rotate_left(21) ^ phase.rotate_left(43));
        Self(x)
    }

    /// The first value a component of [`try_from_components`](Self::try_from_components) cannot
    /// have: 2^21.
    pub const COMPONENT_LIMIT: u64 = 1 << 21;

    /// [`from_components`](Self::from_components) for components that have to be told apart.
    ///
    /// `None` when the domain, the generation or the phase is [`COMPONENT_LIMIT`](Self::COMPONENT_LIMIT)
    /// or more. Below it each component has bits of its own, and the mixer gives another modifier
    /// for every other input, so two different triples never give one modifier. A generation
    /// counter that reaches the limit is refused here, where `from_components` would give the
    /// modifier of another domain.
    ///
    /// ```
    /// use petr_hw::PacModifier;
    ///
    /// assert_eq!(PacModifier::try_from_components(3, 11, 2), Some(PacModifier::from_components(3, 11, 2)));
    /// assert_eq!(PacModifier::try_from_components(1 << 21, 0, 0), None);
    /// ```
    pub const fn try_from_components(domain: u64, generation: u64, phase: u64) -> Option<Self> {
        if domain >= Self::COMPONENT_LIMIT
            || generation >= Self::COMPONENT_LIMIT
            || phase >= Self::COMPONENT_LIMIT
        {
            return None;
        }
        Some(Self(mix64(
            domain ^ generation.rotate_left(21) ^ phase.rotate_left(43),
        )))
    }

    fn bind_low_tag(self, low_tag: usize) -> usize {
        mix64(self.0 ^ (low_tag as u64).rotate_left(17)) as usize
    }
}

/// Deterministic key for the portable PAC policy model.
///
/// This is intentionally not a cryptographic substitute for architectural PAC. `{:?}` leaves the
/// number out, as for the key of `petr-core`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SoftwarePacKey(u64);

impl core::fmt::Debug for SoftwarePacKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("SoftwarePacKey")
            .field(&format_args!("<hidden>"))
            .finish()
    }
}

impl SoftwarePacKey {
    pub fn from_seed(seed: u64) -> Self {
        Self(mix64(seed ^ 0x5041_432d_5045_5452))
    }
}

/// Portable model token. The actual pointer stays provenance-preserving and the
/// model signature is an independent check value.
pub struct SoftwarePacToken<T, const LOW_BITS: usize> {
    tagged: TaggedNonNull<T, LOW_BITS>,
    signature: u64,
}

impl<T, const LOW_BITS: usize> Copy for SoftwarePacToken<T, LOW_BITS> {}
impl<T, const LOW_BITS: usize> Clone for SoftwarePacToken<T, LOW_BITS> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, const LOW_BITS: usize> SoftwarePacToken<T, LOW_BITS> {
    pub fn tagged(self) -> TaggedNonNull<T, LOW_BITS> {
        self.tagged
    }
    pub const fn signature(self) -> u64 {
        self.signature
    }
}

#[derive(Debug)]
pub struct SoftwarePac;

impl SoftwarePac {
    pub fn sign<T, const LOW_BITS: usize>(
        tagged: TaggedNonNull<T, LOW_BITS>,
        modifier: PacModifier,
        key: SoftwarePacKey,
    ) -> SoftwarePacToken<T, LOW_BITS> {
        let signature = software_signature(tagged.clean_addr(), tagged.tag(), modifier, key);
        SoftwarePacToken { tagged, signature }
    }

    pub fn authenticate<T, const LOW_BITS: usize>(
        token: SoftwarePacToken<T, LOW_BITS>,
        modifier: PacModifier,
        key: SoftwarePacKey,
    ) -> Result<NonNull<T>, PacError> {
        let expected =
            software_signature(token.tagged.clean_addr(), token.tagged.tag(), modifier, key);
        if expected == token.signature {
            Ok(token.tagged.clean())
        } else {
            Err(PacError::AuthenticationFailed)
        }
    }
}

fn software_signature(
    addr: usize,
    low_tag: usize,
    modifier: PacModifier,
    key: SoftwarePacKey,
) -> u64 {
    mix64(
        key.0
            ^ (addr as u64).rotate_left(9)
            ^ (low_tag as u64).rotate_left(31)
            ^ modifier.0.rotate_left(47),
    )
}

/// Opaque native PAC token. Even when PAC is enabled, PETR retains the clean
/// pointer for provenance and treats the signed address as a check token rather
/// than a dereferenceable Rust pointer.
///
/// To authenticate, the clean address is signed again and the two are compared. The AUTIA
/// instruction is not used: on processors with FEAT_FPAC it ends the process when it fails.
///
/// The instruction works on 64 bits, so this is for targets with 64-bit pointers. With 32-bit
/// pointers (ILP32 Linux, arm64_32) a signature need not repeat, and a good token can be refused.
pub struct NativePacToken<T, const LOW_BITS: usize> {
    tagged: TaggedNonNull<T, LOW_BITS>,
    signed_addr: usize,
}

impl<T, const LOW_BITS: usize> Copy for NativePacToken<T, LOW_BITS> {}
impl<T, const LOW_BITS: usize> Clone for NativePacToken<T, LOW_BITS> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, const LOW_BITS: usize> NativePacToken<T, LOW_BITS> {
    /// Sign the clean address. [`PacError::NativeUnavailable`] unless [`native_pac_active`].
    pub fn sign(
        tagged: TaggedNonNull<T, LOW_BITS>,
        modifier: PacModifier,
    ) -> Result<Self, PacError> {
        if !native_pac_active() {
            return Err(PacError::NativeUnavailable);
        }
        let bound = modifier.bind_low_tag(tagged.tag());
        let signed_addr =
            native_sign_addr(tagged.clean_addr(), bound).ok_or(PacError::NativeUnavailable)?;
        Ok(Self {
            tagged,
            signed_addr,
        })
    }

    /// The clean pointer, if `modifier` is the one it was signed with. Another one passes by
    /// chance once in as many times as the signature has values: 2^7 or more.
    pub fn authenticate(self, modifier: PacModifier) -> Result<NonNull<T>, PacError> {
        let bound = modifier.bind_low_tag(self.tagged.tag());
        let expected =
            native_sign_addr(self.tagged.clean_addr(), bound).ok_or(PacError::NativeUnavailable)?;
        if expected == self.signed_addr {
            Ok(self.tagged.clean())
        } else {
            Err(PacError::AuthenticationFailed)
        }
    }

    pub const fn signed_addr(self) -> usize {
        self.signed_addr
    }
    pub fn tagged(self) -> TaggedNonNull<T, LOW_BITS> {
        self.tagged
    }
}

crate::debug_without_bound! {
    SoftwarePacToken: signature;
    NativePacToken: signed_addr;
}

/// Whether this binary was compiled with native AArch64 PAC support enabled.
///
/// That says nothing about the machine it runs on. [`native_pac_active`] does.
pub const fn native_pac_compiled() -> bool {
    cfg!(all(target_arch = "aarch64", feature = "aarch64-pac"))
}

/// Whether native pointer authentication does something in this process.
///
/// The instructions can be compiled in and the processor can have them, and still they return
/// the address as it was, because the system leaves the key off. macOS does that for ordinary
/// programs. An address signed that way passes with every modifier. So this signs a few times
/// and looks for a difference; [`NativePacToken::sign`] refuses to sign without one.
pub fn native_pac_active() -> bool {
    // A signature has 7 bits or more. One of them can be zero by chance, sixteen cannot.
    const PROBE: usize = 0x1000;
    (0..16).any(|context| native_sign_addr(PROBE, context).is_some_and(|signed| signed != PROBE))
}

/// `None` if this build or this processor does not have the instruction.
#[cfg(all(not(test), target_arch = "aarch64", feature = "aarch64-pac"))]
fn native_sign_addr(value: usize, context: usize) -> Option<usize> {
    // An `unsafe fn`: Rust 1.85, the declared minimum, takes `target_feature` on no other.
    #[target_feature(enable = "paca,pacg")]
    unsafe fn pacia(value: usize, context: usize) -> usize {
        let mut word = value;
        // SAFETY: PACIA changes the register it is given and touches no memory. Here it is given
        // an integer, and the result is a check word that is never dereferenced.
        unsafe {
            core::arch::asm!(
                "pacia {word}, {context}",
                word = inout(reg) word,
                context = in(reg) context,
                options(pure, nomem, nostack, preserves_flags),
            );
        }
        word
    }

    let supported = std::arch::is_aarch64_feature_detected!("paca")
        && std::arch::is_aarch64_feature_detected!("pacg");
    // SAFETY: the processor has the features that the function is compiled for.
    supported.then(|| unsafe { pacia(value, context) })
}

#[cfg(all(not(test), not(all(target_arch = "aarch64", feature = "aarch64-pac"))))]
fn native_sign_addr(_value: usize, _context: usize) -> Option<usize> {
    None
}

const fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// In the unit tests: a processor to order. The integration tests run the real instruction.
#[cfg(test)]
fn native_sign_addr(value: usize, context: usize) -> Option<usize> {
    tests::PROCESSOR.with(|processor| match processor.get() {
        tests::Processor::WithoutPac => None,
        tests::Processor::KeyOff => Some(value),
        tests::Processor::Signing(key) => {
            // Seven bits above the address, as with 48 bits of address and a top byte that the
            // system uses.
            let signature = mix64(key ^ mix64(context as u64) ^ value as u64) >> 57;
            Some(value | (signature as usize).checked_shl(48).unwrap_or(0))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    #[derive(Clone, Copy)]
    pub(super) enum Processor {
        WithoutPac,
        KeyOff,
        Signing(u64),
    }
    thread_local! {
        pub(super) static PROCESSOR: Cell<Processor> = const { Cell::new(Processor::WithoutPac) };
    }

    fn pointer(tag: usize) -> TaggedNonNull<u8, 4> {
        let address = core::ptr::without_provenance_mut(0x7F12_3450);
        TaggedNonNull::new(NonNull::new(address).unwrap(), tag).unwrap()
    }

    #[test]
    fn nothing_is_signed_where_signing_does_nothing() {
        for processor in [Processor::WithoutPac, Processor::KeyOff] {
            PROCESSOR.set(processor);
            assert!(!native_pac_active());
            assert_eq!(
                NativePacToken::sign(pointer(1), PacModifier::new(1)).unwrap_err(),
                PacError::NativeUnavailable
            );
        }
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_token_passes_with_its_modifier_and_tag_and_key() {
        for key in 1..if cfg!(miri) { 3 } else { 50 } {
            PROCESSOR.set(Processor::Signing(key));
            assert!(native_pac_active());
            let (tagged, modifier) = (pointer(3), PacModifier::new(key));
            let token = NativePacToken::sign(tagged, modifier).unwrap();
            assert_eq!(token.authenticate(modifier), Ok(tagged.clean()));
            assert_eq!(token.signed_addr() & 0xFFFF_FFFF_FFFF, tagged.clean_addr());

            // One of 128 passes by chance: among 256, more than 12 do not.
            let wrong = (1000..1256).map(|n| token.authenticate(PacModifier::new(n)));
            let refused = wrong.filter(|result| *result == Err(PacError::AuthenticationFailed));
            assert!(refused.count() > 244);

            let other_tag = NativePacToken {
                tagged: pointer(4),
                ..token
            };
            let moved = (0..64u64).filter(|n| {
                PROCESSOR.set(Processor::Signing(key + 1000 * n));
                let token = NativePacToken::sign(tagged, modifier).unwrap();
                NativePacToken {
                    signed_addr: token.signed_addr,
                    ..other_tag
                }
                .authenticate(modifier)
                .is_ok()
            });
            assert!(moved.count() < 8);
            PROCESSOR.set(Processor::KeyOff);
            // Signed while the key was on, and then on a thread where it is off.
            let off = token.authenticate(modifier);
            assert_eq!(off.is_ok(), token.signed_addr() == tagged.clean_addr());
            PROCESSOR.set(Processor::WithoutPac);
            assert_eq!(
                token.authenticate(modifier),
                Err(PacError::NativeUnavailable)
            );
        }
    }
}
