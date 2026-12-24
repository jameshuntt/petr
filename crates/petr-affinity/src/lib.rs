//! CPU placement policy for PETR.
//!
//! Selection is portable and deterministic. Actual OS thread pinning is an
//! optional adapter behind the `core-affinity` feature.

#![deny(unsafe_code)]

#[cfg(feature = "liaise")]
mod diagnostics;

use thiserror::Error;

/// The number that the system gives a logical CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CpuId(pub usize);

impl core::fmt::Display for CpuId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

/// CPUs that may be used: at least one, sorted, each once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuSet {
    cpus: Vec<CpuId>,
}
impl CpuSet {
    /// The set of these CPUs, in any order and with repetitions.
    pub fn new(mut cpus: Vec<CpuId>) -> Result<Self, AffinityError> {
        cpus.sort_unstable();
        cpus.dedup();
        if cpus.is_empty() {
            return Err(AffinityError::EmptyCpuSet);
        }
        Ok(Self { cpus })
    }
    /// CPUs 0 to `count - 1`. They are listed in memory, so keep `count` to what a machine has:
    /// with an absurd one this panics or runs out of memory, as `Vec::with_capacity` does.
    pub fn from_count(count: usize) -> Result<Self, AffinityError> {
        if count == 0 {
            return Err(AffinityError::EmptyCpuSet);
        }
        Self::new((0..count).map(CpuId).collect())
    }
    /// The CPUs that the system lets this process use. With the feature `core-affinity` they are
    /// asked for by number; without it only their count is known, and the numbers start at 0.
    pub fn system_visible() -> Result<Self, AffinityError> {
        #[cfg(feature = "core-affinity")]
        {
            let ids = core_affinity::get_core_ids().ok_or(AffinityError::DiscoveryUnavailable)?;
            Self::new(ids.into_iter().map(|id| CpuId(id.id)).collect())
        }
        #[cfg(not(feature = "core-affinity"))]
        {
            let count = std::thread::available_parallelism()
                .map_err(|_| AffinityError::DiscoveryUnavailable)?
                .get();
            Self::from_count(count)
        }
    }
    pub fn contains(&self, cpu: CpuId) -> bool {
        self.cpus.binary_search(&cpu).is_ok()
    }
    pub fn as_slice(&self) -> &[CpuId] {
        &self.cpus
    }
    pub fn len(&self) -> usize {
        self.cpus.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cpus.is_empty()
    }
    /// The CPU with the lowest number that is not in `occupied`.
    pub fn first_free(&self, occupied: &[CpuId]) -> Option<CpuId> {
        self.cpus
            .iter()
            .copied()
            .find(|cpu| !occupied.contains(cpu))
    }
}

/// Where something wants to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// On this CPU or not at all.
    Require(CpuId),
    /// On this CPU if it is allowed and free, or else as [`Any`](Self::Any).
    Prefer(CpuId),
    /// On the free CPU with the lowest number.
    Any,
}

impl Placement {
    /// The CPU to use, or `None` if all are occupied. Only [`Require`](Self::Require) can fail.
    /// Nothing is reserved: adding the result to `occupied` is up to the caller.
    pub fn resolve(
        self,
        allowed: &CpuSet,
        occupied: &[CpuId],
    ) -> Result<Option<CpuId>, AffinityError> {
        match self {
            Self::Require(cpu) => {
                if !allowed.contains(cpu) {
                    return Err(AffinityError::CpuNotAllowed(cpu));
                }
                if occupied.contains(&cpu) {
                    return Err(AffinityError::CpuBusy(cpu));
                }
                Ok(Some(cpu))
            }
            Self::Prefer(cpu) => {
                if allowed.contains(cpu) && !occupied.contains(&cpu) {
                    Ok(Some(cpu))
                } else {
                    Ok(allowed.first_free(occupied))
                }
            }
            Self::Any => Ok(allowed.first_free(occupied)),
        }
    }
}

/// Why a CPU could not be chosen or used.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AffinityError {
    /// A [`CpuSet`] was to have no CPUs.
    #[error("CPU set cannot be empty")]
    EmptyCpuSet,
    /// The system does not say which CPUs there are.
    #[error("CPU discovery is unavailable")]
    DiscoveryUnavailable,
    /// The required CPU is not in the [`CpuSet`].
    #[error("CPU {0} is outside the allowed set")]
    CpuNotAllowed(CpuId),
    /// The required CPU is taken.
    #[error("CPU {0} is already occupied")]
    CpuBusy(CpuId),
    /// This crate was built without the feature `core-affinity`.
    #[error(
        "OS thread pinning support is not enabled: build petr-affinity with the feature `core-affinity`"
    )]
    PinningUnsupported,
    /// The system refused: there is no such CPU, this process may not use it, or, as on macOS,
    /// threads cannot be pinned at all.
    #[error("failed to pin current thread to CPU {0}")]
    PinningFailed(CpuId),
}

/// Keep the calling thread on one CPU from now on.
///
/// Works on Linux, Android, Windows, FreeBSD and NetBSD with the feature `core-affinity`, and is
/// an error without it. On macOS it is [`AffinityError::PinningFailed`]: the system has no
/// pinning. An error leaves the thread as it was.
pub fn pin_current(cpu: CpuId) -> Result<(), AffinityError> {
    #[cfg(feature = "core-affinity")]
    {
        // How many CPUs the set has places for that `core_affinity` passes to the system. It takes
        // the number as an index or a shift: past the end it panics, or pins to another CPU.
        let places = match std::env::consts::OS {
            "android" if cfg!(target_pointer_width = "32") => 32,
            "linux" | "android" => 1024,
            "freebsd" => 256,
            "windows" => 64,
            _ => usize::MAX,
        };
        if cpu.0 >= places {
            return Err(AffinityError::PinningFailed(cpu));
        }
        if core_affinity::set_for_current(core_affinity::CoreId { id: cpu.0 }) {
            Ok(())
        } else {
            Err(AffinityError::PinningFailed(cpu))
        }
    }
    #[cfg(not(feature = "core-affinity"))]
    {
        let _ = cpu;
        Err(AffinityError::PinningUnsupported)
    }
}

/// Compiles and runs the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
