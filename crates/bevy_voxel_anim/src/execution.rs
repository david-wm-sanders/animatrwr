//! Startup selection is independent of the pose policy on each character.
use bevy::{prelude::*, tasks::ComputeTaskPool};

/// Insert before [`crate::VoxelPlaybackPlugin`] or [`crate::VoxelAnimPlugin`].
/// Changing the request later does not replace the installed systems.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoxelPlaybackExecution {
    /// Evaluate poses sequentially in ECS query order.
    #[default]
    Serial,
    /// Use the host's Bevy compute workers. Requires the `parallel-playback`
    /// crate feature and at least two workers on a supported target.
    /// Check [`VoxelPlaybackStatus`] for the actual startup choice.
    Parallel,
}

/// Why a parallel request resolved to serial playback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoxelPlaybackFallback {
    /// The host built this crate without `parallel-playback`.
    FeatureDisabled,
    /// Bevy queries run sequentially on this target.
    UnsupportedTarget,
    /// The host had not initialised Bevy's compute pool at registration.
    MissingPool,
    /// The compute pool has fewer than two workers.
    SingleWorker,
}

/// Startup decision recorded by either public plugin, including CPU-only hosts.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoxelPlaybackStatus {
    /// Original request, or [`VoxelPlaybackExecution::Serial`] when absent.
    pub requested: VoxelPlaybackExecution,
    /// Executor registered in [`crate::VoxelAnimSet::Animate`].
    pub effective: VoxelPlaybackExecution,
    /// Compute pool size at registration, if the host had installed one.
    pub workers: Option<usize>,
    /// Present only when a parallel request could not be honoured.
    pub fallback: Option<VoxelPlaybackFallback>,
}

impl VoxelPlaybackStatus {
    pub(crate) fn install(app: &mut App) {
        let requested = app
            .world()
            .get_resource::<VoxelPlaybackExecution>()
            .copied()
            .unwrap_or_default();
        let workers = ComputeTaskPool::try_get().map(|pool| pool.thread_num());
        app.insert_resource(Self::resolve(requested, workers));
    }

    fn resolve(requested: VoxelPlaybackExecution, workers: Option<usize>) -> Self {
        use VoxelPlaybackFallback as Reason;

        let fallback = match requested {
            VoxelPlaybackExecution::Serial => None,
            VoxelPlaybackExecution::Parallel if !cfg!(feature = "parallel-playback") => {
                Some(Reason::FeatureDisabled)
            }
            VoxelPlaybackExecution::Parallel if cfg!(target_arch = "wasm32") => {
                Some(Reason::UnsupportedTarget)
            }
            VoxelPlaybackExecution::Parallel => match workers {
                None => Some(Reason::MissingPool),
                Some(0 | 1) => Some(Reason::SingleWorker),
                Some(_) => None,
            },
        };
        Self {
            requested,
            effective: if fallback.is_some() {
                VoxelPlaybackExecution::Serial
            } else {
                requested
            },
            workers,
            fallback,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use VoxelPlaybackExecution::{Parallel, Serial};

    #[test]
    fn serial_never_requires_a_pool_or_reports_a_fallback() {
        for workers in [None, Some(1), Some(8)] {
            let status = VoxelPlaybackStatus::resolve(Serial, workers);
            assert_eq!(status.effective, Serial);
            assert_eq!(status.fallback, None);
            assert_eq!(status.workers, workers);
        }
    }

    #[test]
    fn parallel_requires_both_build_support_and_available_workers() {
        use VoxelPlaybackFallback as Reason;

        for (workers, reason) in [
            (None, Some(Reason::MissingPool)),
            (Some(1), Some(Reason::SingleWorker)),
            (Some(2), None),
        ] {
            let fallback = if !cfg!(feature = "parallel-playback") {
                Some(Reason::FeatureDisabled)
            } else if cfg!(target_arch = "wasm32") {
                Some(Reason::UnsupportedTarget)
            } else {
                reason
            };
            let status = VoxelPlaybackStatus::resolve(Parallel, workers);
            assert_eq!(status.requested, Parallel);
            assert_eq!(status.fallback, fallback);
            assert_eq!(
                status.effective,
                if fallback.is_some() { Serial } else { Parallel }
            );
        }
    }
}
